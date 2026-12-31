//! `Service/`, `Model/MonthState.php` and `Exception/`: approves completed
//! months of a user, or removes the approval.

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::date_time_factory::{DateTimeFactory, end_of_month, modify, start_of_month};
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, read, text};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::twig::object::view_object;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::{User, display_name_of};
use kimai_rs::working_time::approval::{approve_month, unlock_month};
use kimai_rs::working_time::latest_approval;
use kimai_rs::working_time::year::{Month, Year};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_translation_contracts::TranslatorInterface as _;

const MONTH: &str = "Y-m";
const HOUR: i64 = 3600;
const MINUTE: i64 = 60;
/// The months of one hundred years. A server of PHP stops after 30 seconds,
/// long before the end of a longer range.
const MAX_MONTHS: usize = 1200;

const INVALID_RANGE: &str = "working_time_lock.error.invalid_range";
const RANGE_ORDER: &str = "working_time_lock.error.range_order";
const INVALID_MONTH: &str = "working_time_lock.error.invalid_month";
const NOT_COMPLETED: &str = "working_time_lock.error.not_completed";
const RUNNING: &str = "working_time_lock.error.running_timesheets";
const NOT_VERIFIED: &str = "working_time_lock.error.verification_failed";
const NOT_ADMIN: &str = "working_time_lock.error.not_admin";

/// Why there is no change.
pub(crate) enum Failure {
    /// `WorkingTimeLockException`: the name of a text and its values.
    Refused(&'static str, PhpArray),
    Thrown(Thrown),
}

impl From<Thrown> for Failure {
    fn from(error: Thrown) -> Self {
        Self::Thrown(error)
    }
}

impl Failure {
    fn refused(key: &'static str) -> Self {
        Self::Refused(key, PhpArray::new())
    }

    /// The text for the user, or the error of the program.
    pub(crate) fn text(self, locale: &str) -> Result<String, Thrown> {
        match self {
            Self::Refused(key, values) => {
                let translator = RequestTranslator::new(locale.to_owned());
                let text = translator.trans(Some(key.as_bytes()), &values, None, None)?;
                Ok(text.to_string_lossy().into_owned())
            }
            Self::Thrown(error) => Err(error),
        }
    }
}

type Result<T, E = Failure> = std::result::Result<T, E>;

/// `formatDuration($seconds)`.
fn duration(seconds: i64) -> String {
    let sign = if seconds < 0 { "-" } else { "" };
    let seconds = seconds.abs();
    let minutes = seconds % HOUR / MINUTE;
    format!("{sign}{}:{minutes:02}", seconds / HOUR)
}

/// `MonthState`.
pub(crate) struct MonthState {
    month: Month,
    pub(crate) label: String,
    pub(crate) is_locked: bool,
    expected: i64,
    actual: i64,
}

impl MonthState {
    pub(crate) fn expected(&self) -> String {
        duration(self.expected)
    }

    pub(crate) fn actual(&self) -> String {
        duration(self.actual)
    }

    /// The month as the template reads it.
    pub(crate) fn value(&self) -> Value {
        let delta = self.actual - self.expected;
        let fields = [
            ("getLabel", self.label.as_str().into()),
            ("isLocked", self.is_locked.into()),
            ("getDelta", delta.into()),
            ("getExpectedFormatted", self.expected().into()),
            ("getActualFormatted", self.actual().into()),
            ("getDeltaFormatted", duration(delta).into()),
        ];
        view_object(
            "KimaiPlugin\\WorkingTimeLockBundle\\Model\\MonthState",
            fields,
        )
    }
}

/// `parse($value, $timezone)`: the first day of a month.
fn month_of(text: &str, zone: &DateTimeZone) -> Option<DateTimeImmutable> {
    // PHP makes January of the next year of month 13, and reads a year with
    // three digits.
    let month = DateTimeImmutable::create_from_format("!Y-m", text, Some(zone));
    month.ok().filter(|month| month.format(MONTH) == text)
}

/// `ascending($from, $through)`.
fn months(from: &DateTimeImmutable, through: &DateTimeImmutable) -> Result<Vec<DateTimeImmutable>> {
    let mut months = Vec::new();
    let mut month = from.clone();
    while month <= *through {
        if months.len() == MAX_MONTHS {
            return Err(Failure::refused(INVALID_RANGE));
        }
        let next = modify(&month, "first day of next month 00:00:00")?;
        months.push(month);
        month = next;
    }
    Ok(months)
}

/// `listSelectable()`: the enabled users by name.
pub(crate) fn selectable(database: &RequestDatabase) -> Result<Vec<Object>, Thrown> {
    let users = run_now(database.manager()?.get_repository(USER)?.find_all())?;
    let mut named = Vec::new();
    for user in users {
        if read(&user, "enabled")?.is_truthy() {
            named.push((display_name_of(&user)?.to_ascii_lowercase(), user));
        }
    }
    named.sort_by(|(name, _), (other, _)| name.cmp(other));
    Ok(named.into_iter().map(|(_, user)| user).collect())
}

/// The user with this id in the list of the page.
pub(crate) fn select(users: &[Object], wanted: &str) -> Result<Option<Object>, Thrown> {
    for user in users {
        if id(user)?.to_string() == wanted {
            return Ok(Some(user.clone()));
        }
    }
    Ok(None)
}

/// `assertApprover($user)`.
pub(crate) fn check_approver(approver: &User) -> Result<()> {
    if approver.is_admin() || approver.is_super_admin() {
        return Ok(());
    }
    Err(Failure::refused(NOT_ADMIN))
}

/// `WorkingTimeLockService` for one user.
pub(crate) struct Lock<'a> {
    database: &'a RequestDatabase,
    pub(crate) target: User,
    /// The settings, if the user is the signed-in one.
    configuration: Option<&'a SystemConfiguration>,
    today: DateTimeImmutable,
}

impl<'a> Lock<'a> {
    pub(crate) fn new(
        database: &'a RequestDatabase,
        target: &Object,
        configuration: Option<&'a SystemConfiguration>,
    ) -> Result<Self, Thrown> {
        let target = User::from_entity(target)?;
        let today = DateTimeFactory::for_user(&target)?.date("today")?;
        Ok(Self {
            database,
            target,
            configuration,
            today,
        })
    }

    /// `parseRange($user, $from, $through)`.
    pub(crate) fn range(&self, from: &str, through: &str) -> Result<[DateTimeImmutable; 2]> {
        let zone = self.today.get_timezone();
        let (Some(from), Some(through)) = (month_of(from, &zone), month_of(through, &zone)) else {
            return Err(Failure::refused(INVALID_RANGE));
        };
        if from > through {
            return Err(Failure::refused(RANGE_ORDER));
        }
        Ok([from, through])
    }

    /// `parseMonth($user, $month)`.
    pub(crate) fn month(&self, text: &str) -> Result<DateTimeImmutable> {
        let month = month_of(text, &self.today.get_timezone());
        month.ok_or_else(|| Failure::refused(INVALID_MONTH))
    }

    /// `assertLockable($target, $from, $through)`: a month must be over, and a
    /// record that still runs has no final time.
    pub(crate) fn check_range(&self, [from, through]: &[DateTimeImmutable; 2]) -> Result<()> {
        if through.format(MONTH) >= self.today.format(MONTH) {
            return Err(Failure::refused(NOT_COMPLETED));
        }
        let end = end_of_month(through)?;
        let day = |date: &DateTimeImmutable| date.format("Y-m-d");
        let rows = self.database.rows(
            "SELECT COUNT(id) AS count FROM kimai2_timesheet \
             WHERE `user` = ? AND end_time IS NULL AND date_tz BETWEEN ? AND ?",
            &php_array![self.target.id(), day(from), day(&end)],
        )?;
        let count = rows.first().and_then(|row| row.get(&Key::from("count")));
        let count = count.and_then(text).unwrap_or_default();
        if count == "0" {
            return Ok(());
        }
        Err(Failure::Refused(RUNNING, php_array!["%count%" => count]))
    }

    fn state(&self, date: &DateTimeImmutable) -> Result<MonthState, Thrown> {
        let until = end_of_month(date)?;
        let label = date.format(MONTH);
        let mut year = Year::load(self.database, &self.target, date, &until)?;
        let position = year.months.iter().position(|month| {
            let first = month.days.first();
            first.is_some_and(|day| day.date.format(MONTH) == label)
        });
        let missing = || Thrown::new("LogicException", "The month does not exist.", 0);
        let month = year.months.swap_remove(position.ok_or_else(missing)?);
        Ok(MonthState {
            label,
            is_locked: month.is_locked(),
            expected: month.days.iter().map(|day| day.time.expected).sum(),
            actual: month.actual_time(),
            month,
        })
    }

    /// `previewLock($target, $from, $through)`.
    pub(crate) fn preview(
        &self,
        [from, through]: &[DateTimeImmutable; 2],
    ) -> Result<Vec<MonthState>> {
        let months = months(from, through)?;
        let states = months.iter().map(|month| self.state(month));
        Ok(states.collect::<Result<_, _>>()?)
    }

    /// `previewUnlock($target, $from)`: Kimai has one last approved day, so
    /// the approval of a month goes with that of all later months.
    pub(crate) fn preview_unlock(&self, from: &DateTimeImmutable) -> Result<Vec<MonthState>> {
        let latest = latest_approval(self.database, &self.target, self.configuration)?;
        let Some(latest) = latest.filter(|latest| from <= latest) else {
            return Ok(Vec::new());
        };
        let through = start_of_month(&latest)?;
        let mut states = self.preview(&[from.clone(), through])?;
        states.retain(|state| state.is_locked);
        states.reverse();
        Ok(states)
    }

    /// `lock($target, $approver, $from, $through)`: the number of months that
    /// were not approved yet.
    pub(crate) fn lock(&self, approver: &User, range: &[DateTimeImmutable; 2]) -> Result<i64> {
        check_approver(approver)?;
        self.check_range(range)?;
        let now = DateTimeImmutable::now().set_timezone(&self.today.get_timezone());
        let mut locked = 0;
        for state in self.preview(range)?.iter().filter(|state| !state.is_locked) {
            let (user, by) = (self.target.id(), approver.id());
            approve_month(self.database, user, &state.month, &now, by)?;
            locked += 1;
        }
        let states = self.preview(range)?;
        if let Some(state) = states.iter().find(|state| !state.is_locked) {
            let month = php_array!["%month%" => state.label.as_str()];
            return Err(Failure::Refused(NOT_VERIFIED, month));
        }
        Ok(locked)
    }

    /// `unlock($target, $actor, $from)`: the number of months.
    pub(crate) fn unlock(&self, actor: &User, from: &DateTimeImmutable) -> Result<i64> {
        check_approver(actor)?;
        let mut unlocked = 0;
        for state in self.preview_unlock(from)? {
            unlock_month(self.database, self.target.id(), &state.month)?;
            unlocked += 1;
        }
        Ok(unlocked)
    }
}
