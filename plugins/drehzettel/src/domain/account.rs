//! `Domain/TimeAccount.php`: the time account of the collective agreement.

use php2rs_compatibility_tools::value::Thrown;

use super::day::PayTerms;
use super::names::PayKind;
use super::rules::{Ruleset, is_tv_ffs};
use super::units::{BASIS_POINTS, MINUTES_PER_HOUR, half_up};
use super::week::{WeekResult, pool_minutes, pool_shares};

const FULL_GAGE_HOURS: i64 = 50;
const REDUCED_BASIS_POINTS: i64 = 2500;

/// `appliesTo($rulesetName, $kind)`.
pub(crate) fn applies_to(ruleset: &str, kind: PayKind) -> bool {
    kind == PayKind::Weekly && is_tv_ffs(ruleset)
}

/// `weekMinutes($week, $rules)`.
pub(crate) fn week_minutes(week: &WeekResult, rules: &Ruleset) -> i64 {
    over_minutes(week, rules) + surcharge_minutes(week, rules)
}

/// `valueCents($minutes, $terms, $rules)`.
pub(crate) fn value_cents(
    minutes: i64,
    terms: &PayTerms,
    rules: &Ruleset,
) -> Result<Option<i64>, Thrown> {
    if terms.gage_cents == 0 {
        return Ok(None);
    }
    let hours = rules.gage_hours(terms.kind)?;
    Ok(Some(half_up(
        minutes * terms.gage_cents,
        hours * MINUTES_PER_HOUR,
    )))
}

fn over_minutes(week: &WeekResult, rules: &Ruleset) -> i64 {
    let days = week.days.iter();
    let working = days.filter(|day| rules.counts_as_day(day.input.kind));
    let counted: i64 = working.map(|day| day.paid).sum();
    (counted - rules.weekly_gage_hours * MINUTES_PER_HOUR).max(0)
}

fn surcharge_minutes(week: &WeekResult, rules: &Ruleset) -> i64 {
    let mut shares = pool_shares(pool_minutes(&week.days, rules), rules);
    for day in &week.days {
        shares.extend_from_slice(&day.daily_shares);
        shares.extend(day.day_count_share);
    }
    let is_reduced = rules.weekly_gage_hours < FULL_GAGE_HOURS;
    let shares = shares.iter().map(|share| {
        let basis_points = if is_reduced {
            REDUCED_BASIS_POINTS
        } else {
            share.basis_points
        };
        share.minutes * basis_points
    });
    half_up(shares.sum(), BASIS_POINTS)
}
