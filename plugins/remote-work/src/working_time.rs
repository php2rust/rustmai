//! `EventSubscriber/WorkingTimeYearSubscriber.php`: shows the approved days in
//! the working times. They do not change the hours.

use std::collections::BTreeMap;

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{read, read_text};
use kimai_rs::user::User;
use kimai_rs::working_time::year::{Day, DayAddon, Year};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::Thrown;

use crate::entity::{APPROVED, date, is_home_office};
use crate::service::{DAY, of_year, with_status};

/// `onWorkingTimeYear($event)`.
pub(crate) fn add(
    database: &RequestDatabase,
    user: &User,
    year: &mut Year,
    until: &DateTimeImmutable,
) -> Result<(), Thrown> {
    let works = of_year(database, user.id(), &year.date.format("Y"))?;
    let works = with_status(works, APPROVED)?;
    let first = user.preference_date("work_start_day")?;
    let last = user.preference_date("work_last_day")?;
    let days = year.months.iter_mut().flat_map(|month| &mut month.days);
    let mut days: BTreeMap<String, &mut Day> =
        days.map(|day| (day.date.format(DAY), day)).collect();
    for work in works {
        let Some(date) = date(&work)? else {
            continue;
        };
        let is_outside = date > *until
            || first.as_ref().is_some_and(|first| date < *first)
            || last.as_ref().is_some_and(|last| date > *last);
        if is_outside {
            continue;
        }
        let Some(day) = days.get_mut(&date.format(DAY)) else {
            continue;
        };
        let mut title = read_text(&work, "type")?;
        if read(&work, "halfDay")?.is_truthy() {
            title.push_str(".half_day");
        }
        let kind = if is_home_office(&work)? {
            "homeoffice"
        } else {
            "business-trip"
        };
        day.add_addon(DayAddon {
            title,
            duration: 0,
            visible_duration: 0,
            kind: Some(kind.to_owned()),
            billable: true,
        });
    }
    Ok(())
}
