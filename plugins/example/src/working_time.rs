//! `WorkingTime/` and `EventSubscriber/WorkingTimeSubscriber.php`: a contract
//! with eight hours from Monday to Friday, and holidays.

use kimai_rs::user::User;
use kimai_rs::working_time::mode::{Field, WorkingTimeCalculator, WorkingTimeMode};
use kimai_rs::working_time::summary::{MonthSummary, YearSummary};
use kimai_rs::working_time::year::{DayAddon, Year};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;

const HOUR: i64 = 3600;

pub(crate) struct Week;

impl WorkingTimeMode for Week {
    fn id(&self) -> &'static str {
        "example"
    }

    fn order(&self) -> i64 {
        5
    }

    fn name(&self) -> &'static str {
        "example.week"
    }

    fn fields(&self) -> &'static [Field] {
        &[]
    }

    fn build_form(&self, _: &dyn FormBuilderInterface) -> Result<(), Error> {
        Ok(())
    }

    fn calculator<'a>(&self, _: &'a User) -> Box<dyn WorkingTimeCalculator + 'a> {
        Box::new(Self)
    }
}

impl WorkingTimeCalculator for Week {
    fn work_hours(&self, day: &DateTimeImmutable) -> i64 {
        if self.is_work_day(day) { 8 * HOUR } else { 0 }
    }

    fn is_work_day(&self, day: &DateTimeImmutable) -> bool {
        !matches!(day.format("N").as_str(), "6" | "7")
    }
}

/// The first day of each month is a holiday of one hour.
pub(crate) fn add_holidays(year: &mut Year, until: &DateTimeImmutable) {
    for (index, month) in year.months.iter_mut().enumerate() {
        let Some(day) = month.days.first_mut() else {
            continue;
        };
        day.add_addon(DayAddon {
            title: "example.holiday".to_owned(),
            duration: if day.date <= *until { HOUR } else { 0 },
            visible_duration: HOUR,
            kind: Some("holiday".to_owned()),
            billable: true,
        });
        if index == 2 {
            day.add_addon(DayAddon {
                title: "Rest <1>".to_owned(),
                duration: 0,
                visible_duration: 0,
                kind: None,
                billable: true,
            });
        }
    }
}

/// The rows for the table above the working times.
pub(crate) fn summaries(user: &User, year: &Year, until: &DateTimeImmutable) -> Vec<YearSummary> {
    if user.username() == "worker" {
        return Vec::new();
    }
    let mut times = [MonthSummary::default(); 12];
    for (sum, month) in times.iter_mut().zip(&year.months) {
        *sum = MonthSummary {
            expected: month.expected_time(until),
            actual: month.actual_time(),
        };
    }
    let holiday = MonthSummary {
        expected: 0,
        actual: HOUR,
    };
    vec![
        YearSummary {
            title: "example.title".to_owned(),
            months: times,
        },
        YearSummary {
            title: "example.holiday".to_owned(),
            months: [holiday; 12],
        },
    ]
}
