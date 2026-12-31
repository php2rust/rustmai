//! `Recurrence/OccurrenceCalculator.php`, `Recurrence/DescriptionRenderer.php`
//! and `Recurrence/NextOccurrenceFactory.php`: the next record of a series.

use kimai_rs::format::date_formatter;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::user::language_of;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::intl_format::IntlDateFormatter;
use php2rs_compatibility_tools::value::Thrown;

use crate::settings::{Interval, Settings, Unit};

fn modify(date: &DateTimeImmutable, change: &str) -> Result<DateTimeImmutable, Thrown> {
    date.modify(change).map_err(|error| thrown(&error))
}

/// A part of a date.
fn part(date: &DateTimeImmutable, format: &str) -> i64 {
    date.format(format).parse().unwrap_or_default()
}

/// Another day of the same month.
fn day_of_month(date: &DateTimeImmutable, day: i64) -> Result<DateTimeImmutable, Thrown> {
    let date = date.set_date(part(date, "Y"), part(date, "n"), day);
    date.map_err(|error| thrown(&error))
}

/// `addMonths($date, $months)`: one month after the 31st of January is the last
/// day of February.
fn add_months(date: &DateTimeImmutable, months: i64) -> Result<DateTimeImmutable, Thrown> {
    let first = day_of_month(date, 1)?;
    let first = modify(&first, &format!("+{months} month"))?;
    let day = part(date, "j").min(part(&first, "t"));
    day_of_month(&first, day)
}

/// `nextBegin($begin, $interval, $unit)`: the clock shows the same time.
fn next_begin(begin: &DateTimeImmutable, interval: Interval) -> Result<DateTimeImmutable, Thrown> {
    let Interval { amount, unit } = interval;
    if amount < 1 {
        let message = "Interval must be at least 1";
        return Err(Thrown::new("InvalidArgumentException", message, 0));
    }
    match unit {
        Unit::Day | Unit::Week => modify(begin, &format!("+{amount} {}", unit.name())),
        Unit::Month => add_months(begin, amount),
        Unit::Year => add_months(begin, amount * 12),
    }
}

/// `render($template, $periodStart, $periodEnd, $locale)`.
fn describe(
    template: &str,
    [start, end]: [&DateTimeImmutable; 2],
    locale: &str,
) -> Result<String, Thrown> {
    let zone = start.get_timezone().get_name();
    let error = |text: String| Thrown::new("IntlException", text, 0);
    let with_pattern = |date, pattern| {
        let formatter = date_formatter(locale, &zone, pattern)?;
        let text = formatter.format_datetime(date);
        text.map_err(|failure| error(failure.to_string()))
    };
    let days = IntlDateFormatter::new(
        Some(locale),
        IntlDateFormatter::MEDIUM,
        IntlDateFormatter::NONE,
        Some(&zone),
        None,
        None,
    );
    let days = days.map_err(|failure| error(failure.to_string()))?;
    let day = |date| {
        let text = days.format_datetime(date);
        text.map_err(|failure| error(failure.to_string()))
    };
    let mut text = template.to_owned();
    for (placeholder, value) in [
        ("{start}", with_pattern(start, "MMMM y")?),
        ("{end}", with_pattern(end, "MMMM y")?),
        ("{start_date}", day(start)?),
        ("{end_date}", day(end)?),
        ("{month}", with_pattern(start, "MMMM")?),
        ("{year}", start.format("Y")),
    ] {
        text = text.replace(placeholder, &value);
    }
    Ok(text)
}

/// `create($template, $settings, $userNow)`: the record after this one, or
/// nothing if its day has not come. The time zone is that of `now`.
pub(crate) fn next(
    template: &Timesheet,
    settings: &Settings,
    now: &DateTimeImmutable,
) -> Result<Option<Timesheet>, Thrown> {
    let (Some(begin), Some(end)) = (template.begin()?, template.end()?) else {
        return Ok(None);
    };
    let Some(interval) = settings.interval else {
        return Ok(None);
    };
    let next_start = next_begin(&begin.set_timezone(&now.get_timezone()), interval)?;
    let end_of_today = now.set_time(23, 59, 59, 0);
    let end_of_today = end_of_today.map_err(|error| thrown(&error))?;
    if next_start.get_timestamp() > end_of_today.get_timestamp() {
        return Ok(None);
    }
    let duration = end.get_timestamp() - begin.get_timestamp();
    let next_end = next_start.set_timestamp(next_start.get_timestamp() + duration);

    let next = template.duplicate()?;
    next.set_rate(0.0)?;
    next.set_internal_rate(None)?;
    next.set_begin(&next_start)?;
    next.set_end(Some(&next_end))?;
    next.set_duration(Some(duration))?;
    if let Some(text) = &settings.description {
        let locale = match template.user()? {
            Some(user) => language_of(&user)?,
            None => "en".to_owned(),
        };
        let last = modify(&next_begin(&next_start, interval)?, "-1 day")?;
        let text = describe(text, [&next_start, &last], &locale)?;
        next.set_description(Some(&text))?;
    }
    Ok(Some(next))
}
