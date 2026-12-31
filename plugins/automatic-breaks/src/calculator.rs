//! `Calculation/BreakCalculator.php` and `Repository/`: gives a record its
//! break when the user completes it.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::{Arc, Weak};

use kimai_rs::doctrine::entity::{id, id_of, read, read_text, text, write};
use kimai_rs::doctrine::mapping::{TIMESHEET, TIMESHEET_META};
use kimai_rs::doctrine::rows;
use kimai_rs::own_field;
use kimai_rs::timesheet::calculators::{Calculation, RecordCalculator};
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::user::teams_of;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::numeric::is_numeric;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{
    Key, Object, PhpArray, PhpObject, Thrown, Value, php_array,
};
use php2rs_doctrine_dbal::LockMode;
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::query::context::{HINT_LOCK_MODE, HYDRATE_OBJECT, Hint};
use php2rs_doctrine_orm::run_now::run_now;

use crate::engine::{self, Block, Outcome, Status};
use crate::notice::{self, Notice};
use crate::policy::Policy;

/// The break after the calculation. A record with it is not calculated again.
pub(crate) const ORIGINAL: &str = "automatic_breaks_original";
/// The minutes that the plugin added.
pub(crate) const ADDED: &str = "automatic_breaks_added";
pub(crate) const STATUS: &str = "automatic_breaks_status";
/// If a person must look at the record.
pub(crate) const REVIEW: &str = "automatic_breaks_review";
pub(crate) const NOTICE: &str = "automatic_breaks_notification";
const MINUTE: i64 = 60;
/// How long a request waits for another one of the same user.
const PATIENCE: i64 = 10;

thread_local! {
    /// `$processed`: a record of an import can need another one first, so its
    /// turn comes two times.
    static PROCESSED: RefCell<Vec<Weak<dyn PhpObject>>> = const { RefCell::new(Vec::new()) };
}

/// Remembers a record, and tells if it is new.
fn is_first_turn(record: &Timesheet) -> bool {
    PROCESSED.with_borrow_mut(|processed| {
        processed.retain(|known| known.strong_count() > 0);
        let new = Arc::downgrade(record.object());
        let is_new = !processed.iter().any(|known| known.ptr_eq(&new));
        if is_new {
            processed.push(new);
        }
        is_new
    })
}

fn has_turn(record: &Timesheet) -> bool {
    let this = Arc::downgrade(record.object());
    PROCESSED.with_borrow(|processed| processed.iter().any(|known| known.ptr_eq(&this)))
}

/// The value of an own field of a record.
pub(crate) fn stored(record: &Timesheet, name: &str) -> Result<Option<String>, Thrown> {
    let field = own_field::field(record.object(), name)?;
    let value = field.map(|field| read(&field, "value")).transpose()?;
    Ok(value.as_ref().and_then(text))
}

fn user_id(record: &Timesheet) -> Result<Option<i64>, Thrown> {
    record.user()?.map_or(Ok(None), |user| id_of(&user))
}

/// `pending()`: the records that this flush stores.
fn pending(calculation: &Calculation<'_>) -> Vec<Timesheet> {
    let unit_of_work = calculation.manager.get_unit_of_work();
    let insertions = unit_of_work.get_scheduled_entity_insertions();
    let updates = unit_of_work.get_scheduled_entity_updates();
    insertions
        .into_iter()
        .chain(updates)
        .filter(|entity| entity.class() == TIMESHEET)
        .map(Timesheet::from_object)
        .collect()
}

/// `eligible($record, $changeset)`: a completed record that the plugin did not
/// calculate yet. After that, each change is a correction by a person.
fn is_eligible(record: &Timesheet, changes: &PhpArray) -> Result<bool, Thrown> {
    if record.id()?.is_none() {
        return Ok(true);
    }
    let end = changes.get(&Key::from("end")).and_then(Value::as_array);
    let was_running = end.is_some_and(|end| end.get(&Key::from(0)).is_none_or(Value::is_null));
    Ok(was_running && own_field::field(record.object(), ORIGINAL)?.is_none())
}

/// `CalculationLock::acquire($users)`: only one request at a time calculates
/// for a user. The database releases the locks when the request disconnects.
fn lock(calculation: &Calculation<'_>, users: BTreeSet<i64>) -> Result<(), Thrown> {
    for user in users {
        let sql =
            "SELECT GET_LOCK(CONCAT('kimai-ab-', LEFT(SHA2(DATABASE(), 256), 16), '-', ?), ?)";
        let rows = rows(calculation.connection, sql, &php_array![user, PATIENCE])?;
        let answer = rows.first().and_then(|row| row.values().next());
        if answer.is_none_or(|answer| to_int(answer) != 1) {
            let message = "Automatic break calculation is busy. The entry was not saved.";
            return Err(Thrown::new("RuntimeException", message, 0));
        }
    }
    Ok(())
}

/// If another request completed the same record while this one waited. The
/// record then gets the stored values.
fn is_completed_already(calculation: &Calculation<'_>, record: &Timesheet) -> Result<bool, Thrown> {
    let Some(id) = record.id()? else {
        return Ok(false);
    };
    let sql = "SELECT end_time FROM kimai2_timesheet WHERE id = ? FOR UPDATE";
    let rows = rows(calculation.connection, sql, &php_array![id])?;
    let end = rows.first().and_then(|row| row.values().next());
    if end.is_none_or(Value::is_null) {
        return Ok(false);
    }
    let mode = if calculation.connection.is_transaction_active() {
        LockMode::PessimisticRead
    } else {
        LockMode::None
    };
    let manager = calculation.manager;
    run_now(manager.refresh_with_lock(record.object(), Some(mode)))?;
    recompute(calculation, record)?;
    Ok(true)
}

fn recompute(calculation: &Calculation<'_>, record: &Timesheet) -> Result<(), Thrown> {
    let metadata = calculation.manager.get_class_metadata(TIMESHEET)?;
    let unit_of_work = calculation.manager.get_unit_of_work();
    unit_of_work.recompute_single_entity_change_set(&metadata, record.object())
}

/// The begin and the end of a record. A running one lasts until `end`.
fn times(record: &Timesheet, end: i64) -> Result<Option<(i64, i64)>, Thrown> {
    let Some(begin) = record.begin()? else {
        return Ok(None);
    };
    let end = record.end()?.map_or(end, |end| end.get_timestamp());
    Ok(Some((begin.get_timestamp(), end)))
}

/// `HistoryRepository::before($current, $policy)`: the records of the user
/// back to the last long pause, with those that this flush stores.
fn history(
    calculation: &Calculation<'_>,
    current: &Timesheet,
    policy: &Policy,
) -> Result<Vec<Block>, Thrown> {
    let (Some(begin), Some(last)) = (current.begin()?, current.end()?) else {
        return Ok(Vec::new());
    };
    let Some(user) = user_id(current)? else {
        return Ok(Vec::new());
    };
    let end = last.get_timestamp();
    let deleted = calculation
        .manager
        .get_unit_of_work()
        .get_scheduled_entity_deletions();
    let mut found: Vec<Timesheet> = Vec::new();
    let mut start = begin.get_timestamp();
    loop {
        let previous = start;
        let lower = start - policy.workday_gap;
        let stored = stored_records(calculation, user, lower, end)?;
        for record in stored.into_iter().chain(pending(calculation)) {
            let is_same = |other: &Object| Arc::ptr_eq(other, record.object());
            let is_known = found.iter().any(|known| is_same(known.object()));
            if is_known
                || is_same(current.object())
                || deleted.iter().any(is_same)
                || user_id(&record)? != Some(user)
            {
                continue;
            }
            let Some(times) = times(&record, end)? else {
                continue;
            };
            if times.0 < end && times.1 > lower {
                start = start.min(times.0);
                found.push(record);
            }
        }
        if start >= previous {
            break;
        }
    }

    let mut blocks = Vec::new();
    for record in found {
        let Some((begin, end)) = times(&record, end)? else {
            continue;
        };
        // A break that a person removed must not come back in a later record.
        let original = stored_number(&record)?;
        let pause = record.pause()?.max(original);
        blocks.push(Block {
            begin,
            end,
            pause: pause.min(end - begin),
        });
    }
    Ok(blocks)
}

/// The break that a record got, or 0.
fn stored_number(record: &Timesheet) -> Result<i64, Thrown> {
    let original = stored(record, ORIGINAL)?;
    let original = original.filter(|original| is_numeric(original.as_bytes()));
    Ok(original.map_or(0, |original| to_int(&original.into())))
}

/// The object for a time in the database.
fn utc(timestamp: i64) -> Value {
    let time = DateTimeImmutable::now().set_timezone(&DateTimeZone::utc());
    DateTime::object(time.set_timestamp(timestamp))
}

fn stored_records(
    calculation: &Calculation<'_>,
    user: i64,
    lower: i64,
    end: i64,
) -> Result<Vec<Timesheet>, Thrown> {
    let mut builder = calculation.manager.create_query_builder();
    builder
        .select(vec!["t".into(), "m".into()])?
        .from(TIMESHEET, "t", None)?
        .left_join("t.meta", "m", None, None, None)?
        .and_where(vec!["t.user = :user".into()])?
        .and_where(vec!["(t.end > :lower OR t.end IS NULL)".into()])?
        .and_where(vec!["t.begin < :end".into()])?
        .set_parameter("user", user, None)
        .set_parameter("lower", utc(lower), None)
        .set_parameter("end", utc(end), None);
    let query = builder.get_query()?;
    // A transaction that started before the lock does not see the newest
    // records without it.
    if calculation.connection.is_transaction_active() {
        query.set_hint(HINT_LOCK_MODE, Hint::LockMode(LockMode::PessimisticRead));
    }
    let records = run_now(query.get_result(HYDRATE_OBJECT))?;
    let records = records.as_array().into_iter().flat_map(PhpArray::values);
    Ok(records.filter_map(Timesheet::of).collect())
}

/// `metadata($record, $name, $value)`: stores a value in an own field.
fn set(
    calculation: &Calculation<'_>,
    record: &Timesheet,
    name: &str,
    value: &str,
) -> Result<(), Thrown> {
    let field = if let Some(field) = own_field::field(record.object(), name)? {
        field
    } else {
        let field = construct(TIMESHEET_META, &[])?;
        write(&field, "name", name.into())?;
        own_field::set_field(record.object(), &field)?;
        field
    };
    own_field::set_value(&field, value.into())?;
    write(&field, "visible", [ADDED, REVIEW].contains(&name).into())?;
    let manager = calculation.manager;
    manager.persist(&field)?;
    let metadata = manager.get_class_metadata(TIMESHEET_META)?;
    let unit_of_work = manager.get_unit_of_work();
    if unit_of_work.get_original_entity_data(&field).is_empty() {
        unit_of_work.compute_change_set_now(&metadata, &field)
    } else {
        unit_of_work.recompute_single_entity_change_set(&metadata, &field)
    }
}

/// The minutes as PHP writes them: `0.5`.
fn minutes(seconds: i64) -> String {
    let minutes = Value::Int(seconds / MINUTE);
    let minutes = if seconds % MINUTE == 0 {
        minutes
    } else {
        #[expect(clippy::cast_precision_loss, reason = "a record has few seconds")]
        Value::Float(seconds as f64 / MINUTE as f64)
    };
    text(&minutes).unwrap_or_default()
}

/// Gives a record its break and the notes about it.
fn apply(
    calculation: &Calculation<'_>,
    record: &Timesheet,
    outcome: Outcome,
) -> Result<(), Thrown> {
    let added = outcome.deduction.map_or(0, |deduction| deduction.seconds);
    let total = record.pause()? + added;
    record.set_pause(total)?;
    let needs_review = outcome.status != Status::Ok;
    let review = if needs_review { "1" } else { "0" };
    set(calculation, record, ORIGINAL, &total.to_string())?;
    set(calculation, record, ADDED, &minutes(added))?;
    set(calculation, record, STATUS, outcome.status.name())?;
    set(calculation, record, REVIEW, review)?;
    if let Some(deduction) = outcome.deduction {
        let notice = Notice::new(&deduction, outcome.status, total)?.json()?;
        set(calculation, record, NOTICE, &notice)?;
        notice::remember(record);
    } else if own_field::field(record.object(), NOTICE)?.is_some() {
        // A copy does not have the notice of its original.
        set(calculation, record, NOTICE, "")?;
    }
    recompute(calculation, record)
}

/// If a team of the user gets no breaks.
fn is_excluded(user: &Object, policy: &Policy) -> Result<bool, Thrown> {
    for team in teams_of(user)? {
        if policy.excluded_teams.contains(&id(&team)?) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The records of a flush come in any order, so those before this one are
/// first.
fn calculate_earlier(
    calculation: &Calculation<'_>,
    record: &Timesheet,
    policy: &Policy,
) -> Result<(), Thrown> {
    let begin = record.begin()?.map(|begin| begin.get_timestamp());
    let user = user_id(record)?;
    let mut earlier = Vec::new();
    for other in pending(calculation) {
        let end = other.end()?.map(|end| end.get_timestamp());
        let is_same = Arc::ptr_eq(other.object(), record.object());
        if !is_same && user_id(&other)? == user && end.is_some() && end <= begin {
            let start = other.begin()?.map(|begin| begin.get_timestamp());
            earlier.push((start, other));
        }
    }
    earlier.sort_by_key(|(start, _)| *start);
    let unit_of_work = calculation.manager.get_unit_of_work();
    earlier.into_iter().try_for_each(|(_, other)| {
        let changes = unit_of_work.get_entity_change_set(other.object());
        let is_new = other.id()?.is_none();
        let changes = if is_new { PhpArray::new() } else { changes };
        calculate(calculation, &other, &changes, policy)
    })
}

fn calculate(
    calculation: &Calculation<'_>,
    record: &Timesheet,
    changes: &PhpArray,
    policy: &Policy,
) -> Result<(), Thrown> {
    let (Some(user), Some(begin), Some(end)) = (record.user()?, record.begin()?, record.end()?)
    else {
        return Ok(());
    };
    if !is_eligible(record, changes)? || has_turn(record) || is_excluded(&user, policy)? {
        return Ok(());
    }
    let mut users = BTreeSet::from_iter(id_of(&user)?);
    for other in pending(calculation) {
        users.extend(user_id(&other)?);
    }
    lock(calculation, users)?;
    if is_completed_already(calculation, record)? || !is_first_turn(record) {
        return Ok(());
    }
    calculate_earlier(calculation, record, policy)?;
    let current = Block {
        begin: begin.get_timestamp(),
        end: end.get_timestamp(),
        pause: record.pause()?,
    };
    let history = history(calculation, record, policy)?;
    let outcome = engine::calculate(current, history, policy);
    apply(calculation, record, outcome)
}

pub(crate) struct BreakCalculator;

impl RecordCalculator for BreakCalculator {
    fn calculate(
        &self,
        calculation: &Calculation<'_>,
        record: &Timesheet,
        changes: &PhpArray,
    ) -> Result<(), Thrown> {
        let is_active = calculation.configuration.is_break_time_enabled();
        if !is_active || record.is_running()? || !is_eligible(record, changes)? {
            return Ok(());
        }
        let policy = Policy::of(calculation.configuration)?;
        if policy.enabled {
            calculate(calculation, record, changes, &policy)?;
        }
        Ok(())
    }

    /// Before the program calculates the duration and the amounts.
    fn priority(&self) -> i64 {
        150
    }
}

/// If the plugin calculated the break of a record, and if a person must look
/// at it.
pub(crate) fn review_of(record: &Timesheet) -> Result<Option<bool>, Thrown> {
    if own_field::field(record.object(), ORIGINAL)?.is_none() {
        return Ok(None);
    }
    let status = own_field::field(record.object(), STATUS)?;
    let status = status
        .map(|status| read_text(&status, "value"))
        .transpose()?;
    Ok(Some(status.as_deref() != Some(Status::Ok.name())))
}
