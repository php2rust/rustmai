//! `Domain/WeekResult.php`, `Domain/WeekPool.php`,
//! `Service/WeekCalculator.php`: a week with its overtime.

use std::collections::BTreeSet;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::Thrown;

use super::day::{DayInput, DayResult, PayTerms};
use super::names::{DayType, PayKind};
use super::period::Period;
use super::rounding::{Share, split};
use super::rules::Ruleset;
use super::units::{MINUTES_PER_HOUR, WEEK_WORKDAYS, invalid_argument, key};

/// What a day can add to the gage of a week.
const OFFSET_LIMIT: i64 = 11 * MINUTES_PER_HOUR;
const REGULAR_WEEK_HOURS: i64 = 40;
const REGULAR_DAY: i64 = 8 * MINUTES_PER_HOUR;

/// `AzvDayPay`: a free day for the time of the AZV account.
#[derive(Debug, Clone)]
pub(crate) struct FreeDay {
    pub(crate) date: DateTimeImmutable,
    pub(crate) cents: i64,
}

/// `WeekResult`.
#[derive(Debug, Clone)]
pub(crate) struct WeekResult {
    pub(crate) days: Vec<DayResult>,
    pub(crate) weekly_shares: Vec<Share>,
    /// The minutes of the week that are overtime.
    pub(crate) pool: i64,
    pub(crate) weekly_cents: i64,
    /// What is missing for the gage of a full week.
    pub(crate) fill: i64,
    pub(crate) fill_cents: i64,
    pub(crate) free_days: Vec<FreeDay>,
}

impl WeekResult {
    /// `calc($inputs, $rules, $terms, $azvDays)`.
    pub(crate) fn new(
        mut inputs: Vec<DayInput>,
        rules: &Ruleset,
        terms: &PayTerms,
        free_days: Vec<DateTimeImmutable>,
    ) -> Result<Self, Thrown> {
        inputs.sort_by_key(|day| day.begin.get_timestamp());
        validate(&inputs)?;
        let mut days = Vec::with_capacity(inputs.len());
        let mut worked = 0;
        for input in inputs {
            let mut number = worked + 1;
            if rules.counts_as_day(input.kind) {
                worked = number;
            }
            number = input.production_day.unwrap_or(number);
            days.push(DayResult::new(input, rules, Some(terms), number)?);
        }
        let pool = pool_minutes(&days, rules);
        let weekly_shares = pool_shares(pool, rules);
        let fill = fill_minutes(&days, free_days.len(), terms, rules);
        let free_days = free_days.into_iter().map(|date| FreeDay {
            date,
            cents: terms.free_day_cents(),
        });
        Ok(Self {
            weekly_cents: terms.shares_cents(&weekly_shares, rules)?,
            fill_cents: if fill == 0 {
                0
            } else {
                terms.time_cents(fill, rules)?
            },
            free_days: free_days.collect(),
            days,
            weekly_shares,
            pool,
            fill,
        })
    }

    /// `$totalCents`: the pay of the week.
    pub(crate) fn total_cents(&self) -> i64 {
        let days = self.days.iter().filter_map(|day| day.amount_cents);
        let free_days = self.free_days.iter().map(|day| day.cents);
        self.weekly_cents + self.fill_cents + days.sum::<i64>() + free_days.sum::<i64>()
    }

    /// `azvDaysIn($period)`.
    pub(crate) fn free_days_in(&self, period: &Period) -> Vec<&FreeDay> {
        let days = self.free_days.iter();
        days.filter(|day| period.contains(&day.date)).collect()
    }

    /// The days of the week in a period.
    pub(crate) fn days_in(&self, period: &Period) -> Vec<&DayResult> {
        let days = self.days.iter();
        days.filter(|day| period.contains(&day.input.begin))
            .collect()
    }
}

fn validate(inputs: &[DayInput]) -> Result<(), Thrown> {
    let days: BTreeSet<_> = inputs.iter().map(|day| key(&day.begin)).collect();
    if days.len() != inputs.len() {
        return Err(invalid_argument(
            "Two entries on one day. One shooting day is one entry.",
        ));
    }
    let weeks: BTreeSet<_> = inputs.iter().map(|day| day.begin.format("o-W")).collect();
    if weeks.len() > 1 {
        return Err(invalid_argument(
            "Entries span more than one calendar week.",
        ));
    }
    Ok(())
}

fn fill_minutes(days: &[DayResult], free_days: usize, terms: &PayTerms, rules: &Ruleset) -> i64 {
    let (working, travel): (Vec<_>, Vec<_>) = days
        .iter()
        .partition(|day| rules.counts_as_day(day.input.kind));
    let five: Vec<_> = working.iter().chain(&travel).take(5).collect();
    let missing = 5 - five.len();
    if terms.kind != PayKind::Weekly || missing > free_days {
        return 0;
    }
    let limit = if rules.weekly_gage_hours > REGULAR_WEEK_HOURS {
        OFFSET_LIMIT
    } else {
        REGULAR_DAY
    };
    let offset: i64 = five
        .iter()
        .map(|day| match day.input.kind {
            DayType::Workday => day.paid.min(limit),
            DayType::Travel => day.paid,
        })
        .sum();
    let gage = rules.weekly_gage_hours * MINUTES_PER_HOUR;
    let missing = i64::try_from(missing).unwrap_or_default();
    (gage - offset - missing * gage / WEEK_WORKDAYS).max(0)
}

/// `WeekPool::minutes($days, $rules)`.
pub(super) fn pool_minutes(days: &[DayResult], rules: &Ruleset) -> i64 {
    let Some(first) = rules.weekly_tiers.first() else {
        return 0;
    };
    let (mut regular, mut pooled) = (0, 0);
    for day in days {
        if !rules.counts_as_day(day.input.kind) {
            continue;
        }
        if day.number <= WEEK_WORKDAYS {
            regular += day.counted;
        } else if day.day_count_share.is_none() {
            pooled += day.counted;
        }
    }
    (regular - first.after).max(0) + pooled
}

/// `WeekPool::shares($pool, $rules)`.
pub(super) fn pool_shares(pool: i64, rules: &Ruleset) -> Vec<Share> {
    let base = rules.weekly_tiers.first().map_or(0, |tier| tier.after);
    let rounding = rules.surcharge_rounding;
    split(&rules.weekly_tiers, base, base + pool, rounding)
}
