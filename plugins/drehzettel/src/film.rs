//! `Service/DayInputBuilder.php`, `Service/FilmWeekService.php`,
//! `Service/AzvDays.php`, `Service/AzvService.php`,
//! `Service/TimeAccountService.php`, `Service/EngagementTotals.php`,
//! `Service/Holiday/`: the days and weeks of an engagement from the stored
//! records.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::plugin::plugins;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::Thrown;

use crate::domain::account::{applies_to, value_cents, week_minutes};
use crate::domain::azv::{self, AzvBalance};
use crate::domain::day::{DayInput, DayResult};
use crate::domain::fields::{DayFields, Draft};
use crate::domain::names::{DayCategory, DayType};
use crate::domain::night::{Span, by_working_day};
use crate::domain::period::{Period, monday_of, today};
use crate::domain::sums::PeriodSums;
use crate::domain::units::{DAY, key, midnight, number};
use crate::domain::week::WeekResult;
use crate::model::{Engagement, Entry};
use crate::store::{Entries, Store};

const HOLIDAY_PLUGIN: &str = "HolidayBundle";
/// How far a day before a week can be from it.
const LOOK_BACK: &str = "-7 days";
const SATURDAY: i64 = 6;
const SUNDAY: i64 = 7;

/// The days of a form that are not stored yet, by their dates.
pub(crate) type Drafts = BTreeMap<String, Draft>;

/// The first day and the day after the last one.
pub(crate) type Range<'a> = (&'a DateTimeImmutable, &'a DateTimeImmutable);

/// `AccountBalance`: the time account until the end of a day.
#[derive(Debug, Clone)]
pub(crate) struct Account {
    pub(crate) until: DateTimeImmutable,
    pub(crate) minutes: i64,
    pub(crate) cents: Option<i64>,
}

/// `EngagementTotal`.
#[derive(Debug, Clone)]
pub(crate) struct Total {
    pub(crate) sums: PeriodSums,
    pub(crate) account: Option<Account>,
}

/// The stored days of the engagements.
pub(crate) struct Film<'a> {
    pub(crate) store: Store<'a>,
    has_holidays: bool,
    /// What the days of the users are, because each page asks several times.
    holidays: RefCell<HashMap<(i64, String), bool>>,
}

/// The ISO year and week of a day.
pub(crate) fn week_of(date: &DateTimeImmutable) -> [i64; 2] {
    [number(date, "o"), number(date, "W")]
}

impl<'a> Film<'a> {
    pub(crate) fn new(database: &'a RequestDatabase) -> Self {
        let mut plugins = plugins().iter();
        Self {
            store: Store(database),
            has_holidays: plugins.any(|plugin| plugin.metadata().id == HOLIDAY_PLUGIN),
            holidays: RefCell::default(),
        }
    }

    fn is_holiday(&self, user: &User, day: &str) -> Result<bool, Thrown> {
        if !self.has_holidays {
            return Ok(false);
        }
        let key = (user.id(), day.to_owned());
        if let Some(is_holiday) = self.holidays.borrow().get(&key) {
            return Ok(*is_holiday);
        }
        let is_holiday = holiday::is_holiday(self.store.0, user, day)?;
        self.holidays.borrow_mut().insert(key, is_holiday);
        Ok(is_holiday)
    }

    /// `categoryFor($engagement, $date)`.
    pub(crate) fn category(
        &self,
        engagement: &Engagement,
        date: &DateTimeImmutable,
    ) -> Result<DayCategory, Thrown> {
        if self.is_holiday(&engagement.user, &key(date))? {
            return Ok(DayCategory::Holiday);
        }
        Ok(match number(date, "N") {
            SATURDAY => DayCategory::Saturday,
            SUNDAY => DayCategory::Sunday,
            _ => DayCategory::Workday,
        })
    }

    /// `nextCategory()`: what the next day is, if the work goes on after
    /// midnight.
    fn next_category(
        &self,
        engagement: &Engagement,
        (begin, end): &Span,
    ) -> Result<Option<DayCategory>, Thrown> {
        let next = modify(&midnight(begin)?, "+1 day")?;
        (*end > next)
            .then(|| self.category(engagement, &next))
            .transpose()
    }

    /// The closed records of a period and of the days next to it.
    fn closed(&self, engagement: &Engagement, range: Range<'_>) -> Result<Vec<Entry>, Thrown> {
        let (from, to) = (modify(range.0, "-1 day")?, modify(range.1, "+1 day")?);
        self.store.entries(engagement, &from, &to, Entries::Closed)
    }

    /// `spans($engagement, $from, $to)`.
    fn spans(
        &self,
        engagement: &Engagement,
        range: Range<'_>,
    ) -> Result<BTreeMap<String, Span>, Thrown> {
        let mut valid = Vec::new();
        for entry in self.closed(engagement, range)? {
            if entry.counts(engagement)
                && engagement.is_valid_on(&entry.day())
                && let Some(end) = entry.end
            {
                valid.push((entry.begin, end));
            }
        }
        let (from, to) = (key(range.0), key(range.1));
        let mut spans = by_working_day(valid)?;
        spans.retain(|day, _| *day >= from && *day < to);
        Ok(spans)
    }

    /// `workedDates($engagement, $from, $to)`.
    pub(crate) fn worked(
        &self,
        engagement: &Engagement,
        range: Range<'_>,
    ) -> Result<BTreeSet<String>, Thrown> {
        Ok(self.spans(engagement, range)?.into_keys().collect())
    }

    /// `leftOutDates($engagement, $from, $to)`.
    pub(crate) fn left_out(
        &self,
        engagement: &Engagement,
        range: Range<'_>,
    ) -> Result<BTreeSet<String>, Thrown> {
        let entries = self.closed(engagement, range)?.into_iter();
        let entries = entries.filter(|entry| entry.is_left_out);
        Ok(entries.map(|entry| entry.day()).collect())
    }

    /// `shootingDates($engagement, $from, $to, $drafts)`.
    pub(crate) fn shooting_days(
        &self,
        engagement: &Engagement,
        range: Range<'_>,
        drafts: &Drafts,
    ) -> Result<Vec<String>, Thrown> {
        let (from, to) = (key(range.0), key(range.1));
        let film = self.store.film_days(engagement.id, &from, &to)?;
        let mut days = Vec::new();
        for day in self.worked(engagement, range)? {
            let draft = drafts.get(&day).map(|draft| &draft.fields);
            let fields = draft.or_else(|| film.get(&day).map(|film| &film.fields));
            if fields.is_none_or(|fields| fields.kind == DayType::Workday) {
                days.push(day);
            }
        }
        Ok(days)
    }

    /// `build($engagement, $from, $to, $drafts)`.
    fn inputs(
        &self,
        engagement: &Engagement,
        range: Range<'_>,
        drafts: &Drafts,
    ) -> Result<Vec<DayInput>, Thrown> {
        let (from, to) = (key(range.0), key(range.1));
        let film = self.store.film_days(engagement.id, &from, &to)?;
        let notes = self.notes(engagement, range)?;
        let mut inputs = Vec::new();
        for (day, span) in self.spans(engagement, range)? {
            let draft = drafts.get(&day);
            let stored = film.get(&day).map(|film| &film.fields);
            let fields = draft.map(|draft| &draft.fields).or(stored).cloned();
            let fields = fields.unwrap_or_else(|| DayFields::new(engagement.has_default_catering));
            let (category, next_category) = match fields.category {
                Some(category) => (category, None),
                None => (
                    self.category(engagement, &span.0)?,
                    self.next_category(engagement, &span)?,
                ),
            };
            let note = match draft {
                Some(draft) => draft.note.clone(),
                None => notes.get(&day).cloned(),
            };
            let (begin, end) = span;
            inputs.push(DayInput {
                begin,
                end,
                category,
                next_category,
                kind: fields.kind,
                has_catering: fields.has_catering,
                break_minutes: fields.break_minutes,
                production_day: fields.production_day,
                note,
                extra_pay_cents: fields.extra_pay_cents,
                shooting_day: fields.shooting_day,
            });
        }
        Ok(inputs)
    }

    /// `dates($engagement, $from, $to)` of `AzvDays`.
    pub(crate) fn free_days(
        &self,
        engagement: &Engagement,
        range: Range<'_>,
    ) -> Result<Vec<DateTimeImmutable>, Thrown> {
        let (from, to) = (key(range.0), key(range.1));
        let stored = self.store.free_days(engagement.id, &from, &to)?;
        if stored.is_empty() {
            return Ok(Vec::new());
        }
        let worked = self.worked(engagement, range)?;
        let mut days = Vec::new();
        for day in stored {
            let date = engagement.day(&day)?;
            if azv::allows(engagement, &date) && !worked.contains(&day) {
                days.push(date);
            }
        }
        Ok(days)
    }

    /// `take($engagement, $date)`.
    pub(crate) fn take(
        &self,
        engagement: &Engagement,
        date: &DateTimeImmutable,
    ) -> Result<bool, Thrown> {
        let date = engagement.local(date)?;
        let next = modify(&date, "+1 day")?;
        if !azv::allows(engagement, &date) || !self.worked(engagement, (&date, &next))?.is_empty() {
            return Ok(false);
        }
        self.store.save_free_day(engagement.id, &key(&date))?;
        Ok(true)
    }

    /// `balance($engagement, $to, $drafts)` of `AzvService`.
    pub(crate) fn azv(
        &self,
        engagement: &Engagement,
        to: &DateTimeImmutable,
        drafts: &Drafts,
    ) -> Result<AzvBalance, Thrown> {
        let to = engagement.local(to)?;
        let until = modify(&to, "-1 day")?;
        if !azv::is_eligible(engagement) {
            return Ok(AzvBalance::none(until));
        }
        let first_day = azv::counts_from(engagement);
        let from = engagement.day(first_day)?;
        let mut balance = AzvBalance {
            is_eligible: true,
            counts_from: Some(first_day.to_owned()),
            until,
            shooting_days: 0,
            taken_days: 0,
        };
        if from < to {
            let range = (&from, &to);
            let count = |days: usize| i64::try_from(days).unwrap_or(i64::MAX);
            balance.shooting_days = count(self.shooting_days(engagement, range, drafts)?.len());
            balance.taken_days = count(self.free_days(engagement, range)?.len());
        }
        Ok(balance)
    }

    /// `current($engagement)` of `AzvService`.
    pub(crate) fn current_azv(&self, engagement: &Engagement) -> Result<AzvBalance, Thrown> {
        let mut to = modify(&today(&engagement.zone)?, "+1 day")?;
        if let Some(last) = &engagement.valid_to {
            let after_end = modify(&engagement.day(last)?, "+1 day")?;
            if after_end < to {
                to = after_end;
            }
        }
        self.azv(engagement, &to, &Drafts::new())
    }

    fn calculate(
        engagement: &Engagement,
        inputs: Vec<DayInput>,
        free_days: Vec<DateTimeImmutable>,
    ) -> Result<WeekResult, Thrown> {
        WeekResult::new(inputs, &engagement.ruleset()?, &engagement.terms, free_days)
    }

    /// `week($engagement, $isoYear, $isoWeek, $drafts)`.
    pub(crate) fn week(
        &self,
        engagement: &Engagement,
        week: [i64; 2],
        drafts: &Drafts,
    ) -> Result<WeekResult, Thrown> {
        let monday = monday_of(week, &engagement.zone)?;
        let end = modify(&monday, "+7 days")?;
        let range = (&monday, &end);
        let inputs = self.inputs(engagement, range, drafts)?;
        Self::calculate(engagement, inputs, self.free_days(engagement, range)?)
    }

    /// `period($engagement, $from, $to)`: the whole weeks with a day of the
    /// period.
    pub(crate) fn weeks(
        &self,
        engagement: &Engagement,
        (from, to): Range<'_>,
    ) -> Result<Vec<WeekResult>, Thrown> {
        let start = modify(from, "monday this week")?;
        let end = modify(&modify(to, "-1 day")?, "monday this week")?;
        let end = modify(&end, "+7 days")?;
        let range = (&start, &end);
        let mut weeks: BTreeMap<[i64; 2], (Vec<_>, Vec<_>)> = BTreeMap::new();
        for input in self.inputs(engagement, range, &Drafts::new())? {
            let week = weeks.entry(week_of(&input.begin)).or_default();
            week.0.push(input);
        }
        for date in self.free_days(engagement, range)? {
            weeks.entry(week_of(&date)).or_default().1.push(date);
        }
        let weeks = weeks.into_values();
        weeks
            .map(|(inputs, free_days)| Self::calculate(engagement, inputs, free_days))
            .collect()
    }

    /// `lastDayBefore($engagement, $date)`.
    pub(crate) fn last_day_before(
        &self,
        engagement: &Engagement,
        date: &DateTimeImmutable,
    ) -> Result<Option<DayResult>, Thrown> {
        let from = modify(date, LOOK_BACK)?;
        let mut inputs = self.inputs(engagement, (&from, date), &Drafts::new())?;
        let last = inputs.pop();
        last.map(|input| DayResult::new(input, &engagement.ruleset()?, None, 1))
            .transpose()
    }

    /// `ofWeeks($engagement, $weeks, $to)` of `TimeAccountService`.
    fn account_of(
        engagement: &Engagement,
        weeks: &[WeekResult],
        to: &DateTimeImmutable,
    ) -> Result<Option<Account>, Thrown> {
        if !applies_to(&engagement.ruleset_name, engagement.terms.kind) {
            return Ok(None);
        }
        let rules = engagement.ruleset()?;
        let until = modify(to, "-1 day")?;
        let is_over = |week: &&WeekResult| {
            let last = week.days.last();
            last.is_some_and(|last| key(&last.input.begin) <= key(&until))
        };
        let weeks = weeks.iter().filter(is_over);
        let minutes = weeks.map(|week| week_minutes(week, &rules)).sum();
        Ok(Some(Account {
            cents: value_cents(minutes, &engagement.terms, &rules)?,
            until,
            minutes,
        }))
    }

    /// `balance($engagement, $to, $last)`: with a last week, that week ends at
    /// `to` and comes from the caller.
    pub(crate) fn account(
        &self,
        engagement: &Engagement,
        to: &DateTimeImmutable,
        last: Option<&WeekResult>,
    ) -> Result<Option<Account>, Thrown> {
        if !applies_to(&engagement.ruleset_name, engagement.terms.kind) {
            return Ok(None);
        }
        let from = engagement.day(&engagement.valid_from)?;
        let end = match last {
            Some(_) => modify(to, "-7 days")?,
            None => to.clone(),
        };
        let mut weeks = if from < end {
            self.weeks(engagement, (&from, &end))?
        } else {
            Vec::new()
        };
        weeks.extend(last.cloned());
        Self::account_of(engagement, &weeks, to)
    }

    /// `current($engagement)` of `EngagementTotals`.
    pub(crate) fn total(&self, engagement: &Engagement) -> Result<Total, Thrown> {
        let rules = engagement.ruleset()?;
        let from = engagement.day(&engagement.valid_from)?;
        let mut to = modify(&today(&engagement.zone)?, "sunday this week")?;
        if let Some(last) = &engagement.valid_to
            && *last < to.format(DAY)
        {
            to = engagement.day(last)?;
        }
        if to < from {
            return Ok(Total {
                sums: PeriodSums::none(&rules),
                account: Self::account_of(engagement, &[], &from)?,
            });
        }
        let period = Period::range(&from, &to)?;
        let end = period.end()?;
        let weeks = self.weeks(engagement, (&period.from, &end))?;
        Ok(Total {
            sums: PeriodSums::of_weeks(&weeks, &period, &rules),
            account: Self::account_of(engagement, &weeks, &end)?,
        })
    }
}
