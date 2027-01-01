//! `Domain/NightShoot.php`: the entries after midnight that belong to the day
//! before.

use std::collections::BTreeMap;

use kimai_rs::date_time_factory::modify;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::Thrown;

use super::units::{MINUTES_PER_HOUR, SECONDS_PER_MINUTE, key, midnight};

/// The minute of the night until which a night shoot can go on.
pub(crate) const CUTOFF: i64 = 4 * MINUTES_PER_HOUR;

/// The begin and the end of a shooting day.
pub(crate) type Span = (DateTimeImmutable, DateTimeImmutable);

/// `byWorkingDay($entries)`: the spans by the days to which they belong.
pub(crate) fn by_working_day(mut entries: Vec<Span>) -> Result<BTreeMap<String, Span>, Thrown> {
    entries.sort_by_key(|(begin, _)| begin.get_timestamp());
    let mut spans: BTreeMap<String, Span> = BTreeMap::new();
    for (begin, end) in entries {
        let mut day = key(&begin);
        let previous_day = key(&modify(&begin, "-1 day")?);
        if let Some((_, previous_end)) = spans.get(&previous_day)
            && continues(previous_end, &begin, &end)?
        {
            day = previous_day;
        }
        if let Some(known) = spans.get_mut(&day) {
            if begin < known.0 {
                known.0 = begin;
            }
            if end > known.1 {
                known.1 = end;
            }
        } else {
            spans.insert(day, (begin, end));
        }
    }
    Ok(spans)
}

/// `minutesPastCutoff($begin, $end)`.
pub(crate) fn minutes_past_cutoff(
    begin: &DateTimeImmutable,
    end: &DateTimeImmutable,
) -> Result<i64, Thrown> {
    let midnight = modify(&midnight(begin)?, "+1 day")?;
    let after = (end.get_timestamp() - midnight.get_timestamp()) / SECONDS_PER_MINUTE;
    Ok(if after > CUTOFF { after } else { 0 })
}

/// The entry goes on with the night shoot of the day before.
fn continues(
    previous_end: &DateTimeImmutable,
    begin: &DateTimeImmutable,
    end: &DateTimeImmutable,
) -> Result<bool, Thrown> {
    let midnight = midnight(begin)?;
    let cutoff = modify(&midnight, "+240 minutes")?;
    let night_from = modify(&midnight, "-120 minutes")?;
    Ok(*end <= cutoff && *previous_end >= night_from)
}
