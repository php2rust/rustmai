//! `Domain/PeriodSums.php`: the sums of a period.

use super::day::DayResult;
use super::period::Period;
use super::rounding::Share;
use super::rules::Ruleset;
use super::week::WeekResult;

/// `PeriodSums`, in minutes.
#[derive(Debug, Clone)]
pub(crate) struct PeriodSums {
    pub(crate) days: i64,
    pub(crate) work: i64,
    pub(crate) tiers: Vec<i64>,
    pub(crate) night: i64,
    pub(crate) under: i64,
    /// The days with catering.
    pub(crate) catering: i64,
    pub(crate) weekly: Vec<i64>,
    pub(crate) cents: i64,
    /// What is paid in addition to short days.
    pub(crate) short: i64,
}

fn add(sums: &mut [i64], shares: &[Share]) {
    for (sum, share) in sums.iter_mut().zip(shares) {
        *sum += share.minutes;
    }
}

impl PeriodSums {
    /// `none($rules)`.
    pub(crate) fn none(rules: &Ruleset) -> Self {
        Self {
            days: 0,
            work: 0,
            tiers: vec![0; rules.daily_tiers.len()],
            night: 0,
            under: 0,
            catering: 0,
            weekly: vec![0; rules.weekly_tiers.len()],
            cents: 0,
            short: 0,
        }
    }

    /// `ofWeek($week, $period, $rules)`.
    pub(crate) fn of_week(week: &WeekResult, period: &Period, rules: &Ruleset) -> Self {
        let mut sums = Self::none(rules);
        sums.add_week(week, period);
        sums
    }

    /// `ofWeeks($weeks, $period, $rules)`.
    pub(crate) fn of_weeks(weeks: &[WeekResult], period: &Period, rules: &Ruleset) -> Self {
        let mut sums = Self::none(rules);
        for week in weeks {
            sums.add_week(week, period);
        }
        sums
    }

    fn add_week(&mut self, week: &WeekResult, period: &Period) {
        for day in week.days_in(period) {
            self.add_day(day);
        }
        let free_days = week.free_days_in(period);
        self.cents += free_days.iter().map(|day| day.cents).sum::<i64>();
        if owns_weekly(week, period) {
            add(&mut self.weekly, &week.weekly_shares);
            self.cents += week.weekly_cents + week.fill_cents;
        }
    }

    fn add_day(&mut self, day: &DayResult) {
        self.days += 1;
        self.work += day.work;
        add(&mut self.tiers, &day.daily_shares);
        self.night += day.night;
        self.under += day.under;
        self.catering += i64::from(day.input.has_catering);
        self.cents += day.amount_cents.unwrap_or_default();
        self.short += day.paid - day.work;
    }

    /// `surcharges()`.
    pub(crate) fn surcharges(&self) -> i64 {
        self.tiers.iter().sum()
    }
}

/// `ownsWeekly($week, $period)`: the overtime of a week belongs to the period
/// with its last day.
pub(crate) fn owns_weekly(week: &WeekResult, period: &Period) -> bool {
    let last = week.days.last();
    last.is_some_and(|day| period.contains(&day.input.begin))
}
