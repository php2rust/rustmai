//! `src/Validator/Constraints/TimesheetBudgetUsedValidator.php`: the budgets
//! of the activity, the project and the customer.

use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;

use super::{RuleContext, violate};
use crate::date_time_factory::{end_of_month, start_of_month};
use crate::doctrine::entity::{id_of, read, read_text};
use crate::format;
use crate::timesheet::duration;
use crate::timesheet::money::RateCalculator;
use crate::timesheet::rates;
use crate::timesheet::record::Timesheet;

/// Some time and the amount for it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Usage {
    seconds: i64,
    amount: f64,
}

/// What a record used before the change (`getRawData($id)`).
struct Stored {
    usage: Usage,
    is_billable: bool,
    begin: DateTimeImmutable,
    activity: i64,
    project: i64,
    customer: i64,
}

/// An entity that can have a budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    Activity,
    Project,
    Customer,
}

impl Owner {
    /// The field of the form.
    const fn name(self) -> &'static str {
        match self {
            Self::Activity => "activity",
            Self::Project => "project",
            Self::Customer => "customer",
        }
    }

    /// The records of an entity.
    const fn condition(self) -> &'static str {
        match self {
            Self::Activity => "t.activity_id = ?",
            Self::Project => "t.project_id = ?",
            Self::Customer => "p.customer_id = ?",
        }
    }
}

/// A date as the database has it.
fn in_utc(date: &DateTimeImmutable) -> Result<Value, Thrown> {
    let utc = DateTimeZone::new("UTC");
    let utc = utc.map_err(|error| php2rs_compatibility_tools::date::object::thrown(&error))?;
    Ok(Value::from(date.set_timezone(&utc).format("Y-m-d H:i:s")))
}

fn field(row: &PhpArray, name: &str) -> Value {
    row.get(&Key::from(name)).cloned().unwrap_or_default()
}

/// The stored values of a record, with its begin in the time zone of `now`.
fn stored(
    rules: &RuleContext,
    id: i64,
    zone: &DateTimeZone,
) -> Result<Option<Stored>, Thrown> {
    let rows = rules.database.rows(
        "SELECT t.rate, t.start_time, t.duration, t.billable, t.activity_id, t.project_id, \
         p.customer_id FROM kimai2_timesheet t \
         LEFT JOIN kimai2_projects p ON p.id = t.project_id WHERE t.id = ?",
        &php_array![id],
    )?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    let begin = field(row, "start_time").to_php_string().unwrap_or_default();
    let date_error = php2rs_compatibility_tools::date::object::thrown;
    let utc = DateTimeZone::new("UTC").map_err(|error| date_error(&error))?;
    let begin = DateTimeImmutable::new(&begin.to_string_lossy(), Some(&utc))
        .map_err(|error| date_error(&error))?;
    let number = |name| to_int(&field(row, name));
    Ok(Some(Stored {
        usage: Usage {
            seconds: number("duration"),
            amount: to_float(&field(row, "rate")),
        },
        is_billable: number("billable") != 0,
        begin: begin.set_timezone(zone),
        activity: number("activity_id"),
        project: number("project_id"),
        customer: number("customer_id"),
    }))
}

/// `getBudgetStatisticModel()`: what the records of an entity use, in all
/// time or in the month of a date.
fn used(
    rules: &RuleContext,
    owner: Owner,
    id: i64,
    month: Option<&DateTimeImmutable>,
) -> Result<Usage, Thrown> {
    let mut sql = format!(
        "SELECT COALESCE(SUM(t.duration), 0) AS duration, COALESCE(SUM(t.rate), 0) AS rate \
         FROM kimai2_timesheet t INNER JOIN kimai2_projects p ON p.id = t.project_id \
         WHERE {} AND t.end_time IS NOT NULL AND t.billable = 1",
        owner.condition()
    );
    let mut parameters = vec![Value::Int(id)];
    if let Some(date) = month {
        sql.push_str(" AND t.start_time >= ? AND t.start_time <= ?");
        parameters.push(in_utc(&start_of_month(date)?)?);
        parameters.push(in_utc(&end_of_month(date)?)?);
    }
    let rows = rules.database.rows(&sql, &PhpArray::list(parameters))?;
    Ok(rows.first().map_or_else(Usage::default, |row| Usage {
        seconds: to_int(&field(row, "duration")),
        amount: to_float(&field(row, "rate")),
    }))
}

/// `TimesheetBudgetUsedValidator`.
pub(super) fn check(
    rules: &RuleContext,
    record: &Timesheet,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    if rules
        .configuration
        .find("timesheet.rules.allow_overbooking_budget")
        .is_truthy()
        || record.user()?.is_none()
        || !record.is_billable()?
    {
        return Ok(());
    }
    let (Some(begin), Some(seconds)) = (record.begin()?, record.calculated_duration()?) else {
        return Ok(());
    };
    let Some(project) = record.project()? else {
        return Ok(());
    };
    let connection = rules.database.manager()?.get_connection();
    let calculator = RateCalculator::new(&rules.configuration);
    let usage = Usage {
        seconds,
        amount: rates::calculate(connection, calculator, record)?.total,
    };
    let entities = [
        (Owner::Activity, record.activity()?),
        (Owner::Project, Some(project)),
        (Owner::Customer, record.customer()?),
    ];
    let ids = entities
        .iter()
        .map(|(_, entity)| entity.as_ref().map_or(Ok(None), id_of))
        .collect::<Result<Vec<_>, _>>()?;

    let zone = begin.get_timezone();
    let before = record
        .id()?
        .map_or(Ok(None), |id| stored(rules, id, &zone))?;
    if let Some(before) = &before
        && usage == before.usage
        && before.is_billable
        && begin.format("Y.m.d") == before.begin.format("Y.m.d")
        && ids[1] == Some(before.project)
        && ids[0].is_none_or(|activity| activity == before.activity)
    {
        // Nothing changed that a budget depends on.
        return Ok(());
    }

    let has_new_month = before
        .as_ref()
        .is_some_and(|before| begin.format("Y.m") != before.begin.format("Y.m"));
    for ((owner, entity), id) in entities.iter().zip(ids) {
        let (Some(entity), Some(id)) = (entity, id) else {
            continue;
        };
        let is_monthly = read_text(entity, "budgetType")? == "month";
        // Only the difference counts for a record that is already in the sum.
        let known = before.as_ref().filter(|before| {
            let same = match owner {
                Owner::Activity => before.activity,
                Owner::Project => before.project,
                Owner::Customer => before.customer,
            };
            before.is_billable && same == id && !(is_monthly && has_new_month)
        });
        let known = known.map_or_else(Usage::default, |before| before.usage);
        let budget = Budget {
            rules,
            record,
            owner: *owner,
            usage,
            added: Usage {
                seconds: usage.seconds - known.seconds,
                amount: usage.amount - known.amount,
            },
        };
        budget.check(entity, id, is_monthly.then_some(&begin), context)?;
    }
    Ok(())
}

/// The check of one entity.
struct Budget<'a> {
    rules: &'a RuleContext,
    record: &'a Timesheet,
    owner: Owner,
    /// What the record uses.
    usage: Usage,
    /// What the record uses more than before.
    added: Usage,
}

impl Budget<'_> {
    /// `checkBudgets()`.
    fn check(
        &self,
        entity: &Object,
        id: i64,
        month: Option<&DateTimeImmutable>,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let limit = Usage {
            seconds: to_int(&read(entity, "timeBudget")?),
            amount: to_float(&read(entity, "budget")?),
        };
        if limit.seconds <= 0 && limit.amount <= 0.0 {
            return Ok(());
        }
        let spent = used(self.rules, self.owner, id, month)?;
        // A record that uses nothing is possible with an empty budget.
        if self.usage.amount > 0.0
            && limit.amount > 0.0
            && spent.amount + self.added.amount > limit.amount
        {
            let owner = self.rules.owner(self.record)?;
            let customer = self.record.customer()?;
            let currency =
                customer.map_or(Ok(String::new()), |customer| read_text(&customer, "currency"))?;
            let money = |amount| format::money(owner.locale(), amount, Some(&currency), true);
            let free = (limit.amount - spent.amount).max(0.0);
            let texts = [money(spent.amount)?, money(limit.amount)?, money(free)?];
            return self.refuse(
                "budget_money",
                texts.map(Option::unwrap_or_default),
                context,
            );
        }
        if self.usage.seconds > 0
            && limit.seconds > 0
            && spent.seconds + self.added.seconds > limit.seconds
        {
            let free = (limit.seconds - spent.seconds).max(0);
            let texts = [spent.seconds, limit.seconds, free].map(duration::format);
            return self.refuse("budget_time", texts, context);
        }
        Ok(())
    }

    /// `addBudgetViolation()` and `addTimeBudgetViolation()`: only a user with
    /// a permission sees the numbers.
    fn refuse(
        &self,
        permission: &str,
        [used, limit, free]: [String; 3],
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let field = self.owner.name();
        let message = if self.rules.is_granted(permission, &Value::from(field))? {
            "The budget is completely used."
        } else {
            "Sorry, the budget is used up."
        };
        let parameters = php_array!["%used%" => used, "%budget%" => limit, "%free%" => free];
        violate(context, field, message, parameters)
    }
}
