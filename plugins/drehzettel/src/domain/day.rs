//! `Domain/DayInput.php`, `Domain/DayResult.php`, `Service/DayCalculator.php`,
//! `Service/PayCalculator.php`: one day, its surcharges and its pay.

use kimai_rs::date_time_factory::modify;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::Thrown;

use super::names::{BreakRule, DayCategory, DayType, PayKind, SurchargeBasis};
use super::rounding::{Share, split};
use super::rules::{CategorySurcharge, Ruleset};
use super::staggered::waives;
use super::units::{
    BASIS_POINTS, MINUTES_PER_HOUR, SECONDS_PER_MINUTE, WEEK_WORKDAYS, half_up, midnight,
};

/// A part of a night shoot that is longer makes the surcharge of a whole day.
const WHOLE_DAY: i64 = 4 * MINUTES_PER_HOUR;
const SIXTH_DAY: i64 = 6;

/// `PayTerms`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PayTerms {
    pub(crate) kind: PayKind,
    pub(crate) gage_cents: i64,
    pub(crate) catering_deduction_cents: i64,
}

impl PayTerms {
    /// `dayCents()`: the pay of a day.
    fn day_cents(&self, day: &DayResult, rules: &Ruleset) -> Result<i64, Thrown> {
        let mut hourly = day.daily_shares.clone();
        hourly.push(Share {
            basis_points: rules.night.basis_points,
            minutes: day.night,
        });
        hourly.extend(day.day_count_share);
        let mut day_rate = 0;
        match day.category_surcharge {
            Some(surcharge) if surcharge.basis == SurchargeBasis::Hourly => hourly.push(Share {
                basis_points: surcharge.basis_points,
                minutes: day.work,
            }),
            Some(surcharge) => day_rate = surcharge.basis_points,
            None => {}
        }
        hourly.extend_from_slice(&day.category_shares);
        let paid = match self.kind {
            PayKind::Weekly => day.paid,
            PayKind::Daily => day.paid.max(rules.daily_gage_hours * MINUTES_PER_HOUR),
        };
        let deduction = if day.input.has_catering {
            self.catering_deduction_cents
        } else {
            0
        };
        Ok(
            self.weighted(paid, &hourly, rules)? + self.day_rate_cents(day_rate) - deduction
                + day.input.extra_pay_cents,
        )
    }

    /// `sharesCents($shares)`.
    pub(crate) fn shares_cents(&self, shares: &[Share], rules: &Ruleset) -> Result<i64, Thrown> {
        self.weighted(0, shares, rules)
    }

    /// `timeCents($minutes)`.
    pub(crate) fn time_cents(&self, minutes: i64, rules: &Ruleset) -> Result<i64, Thrown> {
        self.weighted(minutes, &[], rules)
    }

    /// `freeDayCents()`.
    pub(crate) fn free_day_cents(&self) -> i64 {
        self.day_rate_cents(BASIS_POINTS)
    }

    fn weighted(&self, base: i64, shares: &[Share], rules: &Ruleset) -> Result<i64, Thrown> {
        let shares = shares.iter();
        let weighted: i64 = shares.map(|share| share.minutes * share.basis_points).sum();
        let numerator = self.gage_cents * (base * BASIS_POINTS + weighted);
        let hours = rules.gage_hours(self.kind)?;
        Ok(half_up(numerator, hours * MINUTES_PER_HOUR * BASIS_POINTS))
    }

    const fn day_rate_cents(&self, basis_points: i64) -> i64 {
        if basis_points == 0 {
            return 0;
        }
        let days = match self.kind {
            PayKind::Weekly => WEEK_WORKDAYS,
            PayKind::Daily => 1,
        };
        half_up(self.gage_cents * basis_points, days * BASIS_POINTS)
    }
}

/// `DayInput`: the times of a day and what the user wrote about it.
#[derive(Debug, Clone)]
pub(crate) struct DayInput {
    pub(crate) begin: DateTimeImmutable,
    pub(crate) end: DateTimeImmutable,
    pub(crate) category: DayCategory,
    /// The category of the day after midnight.
    pub(crate) next_category: Option<DayCategory>,
    pub(crate) kind: DayType,
    pub(crate) has_catering: bool,
    pub(crate) break_minutes: Option<i64>,
    pub(crate) production_day: Option<i64>,
    pub(crate) note: Option<String>,
    pub(crate) extra_pay_cents: i64,
    pub(crate) shooting_day: Option<i64>,
}

/// `DayResult`. Its input has the rounded times.
#[derive(Debug, Clone)]
pub(crate) struct DayResult {
    pub(crate) input: DayInput,
    pub(crate) gross: i64,
    pub(crate) break_minutes: i64,
    pub(crate) work: i64,
    pub(crate) daily_shares: Vec<Share>,
    pub(crate) night: i64,
    pub(crate) category_surcharge: Option<CategorySurcharge>,
    pub(crate) category_shares: Vec<Share>,
    pub(crate) waived_category: Option<DayCategory>,
    pub(crate) day_count_share: Option<Share>,
    /// The minutes that count for the overtime of the week.
    pub(crate) counted: i64,
    /// The number of the day in its week.
    pub(crate) number: i64,
    pub(crate) amount_cents: Option<i64>,
    pub(crate) under: i64,
    pub(crate) paid: i64,
}

impl DayResult {
    /// `calc($day, $rules, $terms, $dayNumber)`.
    pub(crate) fn new(
        input: DayInput,
        rules: &Ruleset,
        terms: Option<&PayTerms>,
        number: i64,
    ) -> Result<Self, Thrown> {
        let has_begun = gross_minutes(&input) > 0;
        let input = DayInput {
            begin: rules.work_rounding.clock(&input.begin, true)?,
            end: rules.work_rounding.clock(&input.end, false)?,
            ..input
        };
        let gross = gross_minutes(&input);
        let break_minutes = deducted_break(&input, rules, gross);
        let work = rules.work_rounding.apply(gross - break_minutes);
        let paid = if has_begun {
            rules.paid_minutes(input.kind, work)
        } else {
            work
        };
        let is_work = input.kind == DayType::Workday;
        let categories = if is_work && has_begun {
            Categories::new(&input, rules, [gross, work], number)?
        } else {
            Categories::default()
        };
        let limit = rules
            .daily_tiers
            .first()
            .map_or(i64::MAX, |tier| tier.after);
        let mut day = Self {
            gross,
            break_minutes,
            work,
            daily_shares: if is_work {
                split(&rules.daily_tiers, 0, work, rules.surcharge_rounding)
            } else {
                Vec::new()
            },
            night: if is_work {
                night_minutes(&input, gross, rules)?
            } else {
                0
            },
            category_surcharge: categories.whole,
            category_shares: categories.shares,
            waived_category: categories.waived,
            day_count_share: rules
                .counts_as_day(input.kind)
                .then_some(number)
                .and_then(|number| day_count_share(number, paid, rules)),
            counted: if is_work { paid.min(limit) } else { paid },
            number,
            amount_cents: None,
            under: if is_work && has_begun {
                (rules.min_day - work).max(0)
            } else {
                0
            },
            paid,
            input,
        };
        if let Some(terms) = terms {
            day.amount_cents = Some(terms.day_cents(&day, rules)?);
        }
        Ok(day)
    }

    /// `showsDayNumber()`.
    pub(crate) fn shows_number(&self) -> bool {
        self.input.kind == DayType::Workday
            && (self.input.production_day.is_some() || self.number > WEEK_WORKDAYS)
    }
}

/// The minutes from the begin to the end.
fn gross_minutes(day: &DayInput) -> i64 {
    let seconds = day.end.get_timestamp() - day.begin.get_timestamp();
    (seconds / SECONDS_PER_MINUTE).max(0)
}

fn deducted_break(day: &DayInput, rules: &Ruleset, gross: i64) -> i64 {
    let minutes = day.break_minutes.unwrap_or(rules.default_break);
    let minutes = match rules.break_rule {
        BreakRule::ExcessCountsAsWork => minutes.min(rules.free_break),
        BreakRule::DeductAll => minutes,
    };
    minutes.min(gross).max(0)
}

/// The minutes in the nights before, in and after the day.
fn night_minutes(day: &DayInput, gross: i64, rules: &Ruleset) -> Result<i64, Thrown> {
    let midnight = midnight(&day.begin)?;
    let (begin, night) = (day.begin.get_timestamp(), rules.night);
    let end = begin + gross * SECONDS_PER_MINUTE;
    let mut seconds = 0;
    for offset in ["-1 day", "0 day", "1 day"] {
        let first = modify(&midnight, offset)?;
        let from = wall_clock(&first, night.from)?;
        let to = if night.to <= night.from {
            wall_clock(&modify(&first, "+1 day")?, night.to)?
        } else {
            wall_clock(&first, night.to)?
        };
        seconds += (end.min(to) - begin.max(from)).max(0);
    }
    Ok(rules.surcharge_rounding.apply(seconds / SECONDS_PER_MINUTE))
}

/// The timestamp of a minute of the day.
fn wall_clock(date: &DateTimeImmutable, minute: i64) -> Result<i64, Thrown> {
    let time = date.set_time(minute / 60, minute % 60, 0, 0);
    Ok(time.map_err(|error| thrown(&error))?.get_timestamp())
}

fn day_count_share(number: i64, minutes: i64, rules: &Ruleset) -> Option<Share> {
    let basis_points = match number {
        ..SIXTH_DAY => None,
        SIXTH_DAY => rules.sixth_day,
        _ => rules.seventh_day,
    }?;
    Some(Share {
        basis_points,
        minutes,
    })
}

/// The surcharges for a Saturday, a Sunday or a holiday.
#[derive(Default)]
struct Categories {
    /// The one for the whole day.
    whole: Option<CategorySurcharge>,
    shares: Vec<Share>,
    waived: Option<DayCategory>,
}

impl Categories {
    fn new(
        day: &DayInput,
        rules: &Ruleset,
        [gross, work]: [i64; 2],
        number: i64,
    ) -> Result<Self, Thrown> {
        let is_split = day.next_category.is_some();
        let mut found = Self::default();
        for (category, date, minutes) in calendar_parts(day, gross, work)? {
            if is_split && minutes == 0 {
                continue;
            }
            if waives(category, &date, number)? {
                found.waived = Some(category);
                continue;
            }
            let Some(surcharge) = rules.surcharge_for(category) else {
                continue;
            };
            let is_rest_day = matches!(category, DayCategory::Sunday | DayCategory::Holiday);
            if !is_split || (is_rest_day && minutes > WHOLE_DAY) {
                let known = found.whole.map(|known| known.basis_points);
                if known.is_none_or(|known| surcharge.basis_points > known) {
                    found.whole = Some(surcharge);
                }
                continue;
            }
            found.shares.push(Share {
                basis_points: surcharge.basis_points,
                minutes: rules.surcharge_rounding.apply(minutes),
            });
        }
        Ok(found)
    }
}

/// The work of each calendar day.
fn calendar_parts(
    day: &DayInput,
    gross: i64,
    work: i64,
) -> Result<Vec<(DayCategory, DateTimeImmutable, i64)>, Thrown> {
    let date = midnight(&day.begin)?;
    let Some(next_category) = day.next_category.filter(|_| gross != 0) else {
        return Ok(vec![(day.category, date, work)]);
    };
    let next = modify(&date, "+1 day")?;
    let seconds = (day.end.get_timestamp() - next.get_timestamp()).max(0);
    let after = gross.min(seconds / SECONDS_PER_MINUTE);
    let after = (2 * work * after + gross) / (2 * gross);
    Ok(vec![
        (day.category, date, work - after),
        (next_category, next, after),
    ])
}
