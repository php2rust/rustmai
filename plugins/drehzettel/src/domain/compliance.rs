//! `Service/ComplianceChecker.php`: the days that break a rule for work times.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::Thrown;

use super::day::DayResult;
use super::names::{ComplianceIssue, DayType};
use super::night::{CUTOFF, minutes_past_cutoff};
use super::units::MINUTES_PER_HOUR;
use super::week::WeekResult;

const DAILY_MAX: i64 = 12 * MINUTES_PER_HOUR;
const WEEKLY_MAX: i64 = 60 * MINUTES_PER_HOUR;
const REST: i64 = 11 * MINUTES_PER_HOUR;
/// The rest after a day that is longer than [`LONG_DAY`].
const LONG_REST: i64 = REST + 30;
const LONG_DAY: i64 = 11 * MINUTES_PER_HOUR;

/// `ComplianceWarning`.
#[derive(Debug, Clone)]
pub(crate) struct Warning {
    pub(crate) issue: ComplianceIssue,
    pub(crate) date: DateTimeImmutable,
    pub(crate) minutes: i64,
    pub(crate) limit: i64,
}

/// `check($week, $previousDay)`.
pub(crate) fn check(
    week: &WeekResult,
    previous: Option<&DayResult>,
) -> Result<Vec<Warning>, Thrown> {
    let warning = |issue, day: &DayResult, minutes, limit| Warning {
        issue,
        date: day.input.begin.clone(),
        minutes,
        limit,
    };
    let days = &week.days;
    let mut warnings = Vec::new();
    for day in days.iter().filter(|day| working(day) > DAILY_MAX) {
        let minutes = working(day);
        warnings.push(warning(ComplianceIssue::DailyMax, day, minutes, DAILY_MAX));
    }
    let weekly = days.iter().map(working).sum();
    if let Some(first) = days.first().filter(|_| weekly > WEEKLY_MAX) {
        warnings.push(warning(
            ComplianceIssue::WeeklyMax,
            first,
            weekly,
            WEEKLY_MAX,
        ));
    }

    let all: Vec<_> = previous.into_iter().chain(days).collect();
    for pair in all.windows(2) {
        let [before, day] = pair else { continue };
        let rest = (day.input.begin.get_timestamp() - before.input.end.get_timestamp()) / 60;
        let required = if working(before) > LONG_DAY {
            LONG_REST
        } else {
            REST
        };
        if rest < required {
            let issue = ComplianceIssue::RestTime;
            warnings.push(warning(issue, day, rest.max(0), required));
        }
    }

    for day in days {
        if day.waived_category.is_some() {
            warnings.push(warning(ComplianceIssue::StaggeredShoot, day, 0, 0));
        }
        if day.input.kind == DayType::Workday {
            let late = minutes_past_cutoff(&day.input.begin, &day.input.end)?;
            if late > 0 {
                warnings.push(warning(ComplianceIssue::NightCutoff, day, late, CUTOFF));
            }
        }
    }
    Ok(warnings)
}

fn working(day: &DayResult) -> i64 {
    match day.input.kind {
        DayType::Workday => day.gross - day.break_minutes,
        DayType::Travel => 0,
    }
}
