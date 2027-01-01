//! `EventSubscriber/WorkingTimeSubscriber.php`: the working times with the
//! holidays and the absences.

use kimai_rs::controller::locale;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::user::User;
use kimai_rs::working_time::year::{Day, DayAddon, Year};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Thrown, php_array};

use crate::model::{HOLIDAY_STYLE, label, style};
use crate::page::{Texts, days_of, to_thrown};
use crate::store::{Absence, DAY, Holiday, absences_between, holidays_between};

const HOUR: f64 = 3600.0;

fn add_holiday(day: &mut Day, holiday: &Holiday, texts: &Texts) -> Result<(), Thrown> {
    if !day.is_locked() {
        day.time.expected = if holiday.is_half_day {
            day.time.expected - day.time.expected / 2
        } else {
            0
        };
    }
    let values = php_array!["%name%" => holiday.name.as_str()];
    let title = texts.text_with(holiday.title(), &values);
    day.add_addon(DayAddon {
        title: title.map_err(|error| to_thrown(&error))?,
        duration: 0,
        visible_duration: 0,
        kind: Some(HOLIDAY_STYLE.to_owned()),
        billable: true,
    });
    Ok(())
}

/// The seconds of an absence for some hours.
#[expect(
    clippy::cast_possible_truncation,
    reason = "The column has at most 999.99 hours"
)]
fn seconds(hours: f64) -> i64 {
    (hours * HOUR).round() as i64
}

/// An absence counts as work until the hours of the contract are complete. The
/// absences for some hours are first, and a full day takes the rest.
fn add_absences(day: &mut Day, absences: &[&Absence]) {
    let mut remaining = if day.is_locked() {
        0
    } else {
        day.time.expected.max(0)
    };
    let of_hours = absences.iter().filter(|absence| absence.hours.is_some());
    let full = absences.iter().filter(|absence| absence.hours.is_none());
    for absence in of_hours.chain(full) {
        let wanted = absence.hours.map(seconds);
        let credit = wanted.unwrap_or(remaining).min(remaining);
        remaining -= credit;
        day.add_addon(DayAddon {
            title: label(&absence.kind).to_owned(),
            duration: credit,
            visible_duration: wanted.unwrap_or(credit),
            kind: Some(style(&absence.kind).to_owned()),
            billable: true,
        });
    }
}

/// `onYear($event)`.
pub(crate) fn add(database: &RequestDatabase, user: &User, year: &mut Year) -> Result<(), Thrown> {
    let days = days_of(to_int(&year.date.format("Y").into()));
    let holidays = holidays_between(database, &days)?;
    let absences = absences_between(database, &days, &[user.id()], &[])?;
    if holidays.is_empty() && absences.is_empty() {
        return Ok(());
    }
    let request = database
        .services()
        .and_then(|services| services.request_stack.get_current_request());
    let locale = request.map_or_else(|| user.locale().to_owned(), |request| locale(&request));
    let texts = Texts::new(locale);
    for day in year.months.iter_mut().flat_map(|month| &mut month.days) {
        let key = day.date.format(DAY);
        if let Some(holiday) = holidays.iter().find(|holiday| holiday.date == key) {
            add_holiday(day, holiday, &texts)?;
        }
        let own: Vec<_> = absences
            .iter()
            .filter(|absence| absence.date == key)
            .collect();
        add_absences(day, &own);
    }
    Ok(())
}
