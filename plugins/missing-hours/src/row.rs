//! `Service/MissingHoursCalculator.php`, `Service/UserScope.php` and
//! `Model/MissingHoursRow.php`: compares the working times of users with their
//! contracts.

use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{read, text};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::security::permissions::RolePermissionManager;
use kimai_rs::twig::object::view_object;
use kimai_rs::user::{User, display_name_of};
use kimai_rs::working_time::year::Year;
use php2rs_compatibility_tools::value::{Object, Thrown, Value, numeric};
use php2rs_doctrine_orm::run_now::run_now;

use crate::period::Period;

const HOUR: i64 = 3600;
const MINUTE: i64 = 60;

/// `formatDuration($seconds)`.
pub(crate) fn duration(seconds: i64) -> String {
    let sign = if seconds < 0 { "-" } else { "" };
    let seconds = seconds.abs();
    let minutes = seconds % HOUR / MINUTE;
    format!("{sign}{}:{minutes:02}", seconds / HOUR)
}

/// `toHours($seconds)`: with two places.
#[expect(
    clippy::cast_precision_loss,
    reason = "PHP also divides the seconds as a float"
)]
pub(crate) fn hours(seconds: i64) -> f64 {
    numeric::round(seconds as f64 / HOUR as f64, 2)
}

/// `MissingHoursRow`: the times of a user in a period, in seconds.
pub(crate) struct Row {
    pub(crate) user: Object,
    pub(crate) name: String,
    pub(crate) email: Option<String>,
    pub(crate) expected: i64,
    pub(crate) actual: i64,
}

impl Row {
    /// Less than zero when hours are missing.
    pub(crate) const fn difference(&self) -> i64 {
        self.actual - self.expected
    }

    pub(crate) const fn is_missing(&self) -> bool {
        self.difference() < 0
    }

    /// The row as the templates read it.
    pub(crate) fn value(&self) -> Value {
        let fields = [
            ("user", Value::Object(self.user.clone())),
            ("hasContract", (self.expected > 0).into()),
            ("missing", self.is_missing().into()),
            ("expectedFormatted", duration(self.expected).into()),
            ("actualFormatted", duration(self.actual).into()),
            ("differenceFormatted", duration(self.difference()).into()),
        ];
        view_object(
            "KimaiPlugin\\MissingHoursBundle\\Model\\MissingHoursRow",
            fields,
        )
    }
}

/// `calculateMany($user, $periods)`: the rows of a user, one for each period.
/// It reads each year only one time.
pub(crate) fn rows(
    database: &RequestDatabase,
    entity: &Object,
    periods: &[&Period],
) -> Result<Vec<Row>, Thrown> {
    let user = User::from_entity(entity)?;
    let mut sums = vec![(0, 0); periods.len()];
    let spans: Vec<_> = periods.iter().map(|period| period.days()).collect();
    let years = periods.iter().map(|period| period.years());
    let years = years.reduce(|[a, b], [first, last]| [a.min(first), b.max(last)]);
    let last = spans.iter().map(|[_, last]| last).max();
    if let (Some([first, last_year]), Some(last)) = (years, last) {
        let dates = DateTimeFactory::for_user(&user)?;
        let until = dates.date(&format!("{last} 23:59:59"))?;
        for year in first..=last_year {
            let start = dates.date(&format!("{year:04}-01-01 00:00:00"))?;
            let year = Year::load(database, &user, &start, &until)?;
            for day in year.months.iter().flat_map(|month| &month.days) {
                let date = day.date.format("Y-m-d");
                for ([from, to], (expected, actual)) in spans.iter().zip(&mut sums) {
                    if (from..=to).contains(&&date) {
                        *expected += day.time.expected;
                        *actual += day.time.actual;
                    }
                }
            }
        }
    }
    let name = display_name_of(entity)?;
    let email = text(&read(entity, "email")?);
    let row = |(expected, actual)| Row {
        user: entity.clone(),
        name: name.clone(),
        email: email.clone(),
        expected,
        actual,
    };
    Ok(sums.into_iter().map(row).collect())
}

/// `calculateAll($users, $period, $onlyMissing)`: the largest shortfall is
/// first.
pub(crate) fn all_rows(
    database: &RequestDatabase,
    users: &[Object],
    period: &Period,
    only_missing: bool,
) -> Result<Vec<Row>, Thrown> {
    let mut all = Vec::new();
    for user in users {
        all.extend(rows(database, user, &[period])?);
    }
    all.retain(|row| !only_missing || row.is_missing());
    all.sort_by_key(Row::difference);
    Ok(all)
}

/// `listTracked($viewer)`: the users by name. Administrators manage the
/// system, so nobody expects hours of them.
pub(crate) fn tracked(
    database: &RequestDatabase,
    viewer: Option<(&RolePermissionManager, &User)>,
) -> Result<Vec<Object>, Thrown> {
    let users = run_now(database.manager()?.get_repository(USER)?.find_all())?;
    let mut named = Vec::new();
    for entity in users {
        let user = User::from_entity(&entity)?;
        let has_hours = user.is_enabled()
            && !user.is_system_account()
            && !user.is_admin()
            && !user.is_super_admin();
        if !has_hours {
            continue;
        }
        if let Some((permissions, viewer)) = viewer
            && !permissions.can_access(&user, viewer, true)?
        {
            continue;
        }
        named.push((display_name_of(&entity)?.to_ascii_lowercase(), entity));
    }
    named.sort_by(|(name, _), (other, _)| name.cmp(other));
    Ok(named.into_iter().map(|(_, entity)| entity).collect())
}
