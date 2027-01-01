//! `Service/WeekPageBuilder.php` and `Service/MonthPageBuilder.php`: the
//! values of the pages.

use std::collections::{BTreeMap, BTreeSet};

use kimai_rs::date_time_factory::modify;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_http_kernel::exception::Throwable;

use crate::domain::account::week_minutes;
use crate::domain::azv::allows;
use crate::domain::compliance::{Warning, check};
use crate::domain::day::DayResult;
use crate::domain::fields::DayFields;
use crate::domain::names::DayCategory;
use crate::domain::period::{Period, today};
use crate::domain::rounding::Tier;
use crate::domain::rules::Ruleset;
use crate::domain::sums::PeriodSums;
use crate::domain::units::{amount, key, midnight, number, percent, seconds};
use crate::domain::week::{FreeDay, WeekResult};
use crate::film::{Drafts, Film, Range, week_of};
use crate::model::{Engagement, local_date};

/// A date object.
fn date(date: &DateTimeImmutable) -> Value {
    Value::new_object(date.clone())
}

/// `Format::calendarDate($date)`: the day at midnight for the user who reads
/// the page.
pub(crate) fn calendar_date(date: &DateTimeImmutable) -> Result<Value, Thrown> {
    local_date(&key(date)).map(Value::new_object)
}

fn week_value(date: &DateTimeImmutable) -> PhpArray {
    let [year, week] = week_of(date);
    php_array!["year" => year, "week" => week]
}

fn month_value(date: &DateTimeImmutable) -> PhpArray {
    php_array!["year" => number(date, "Y"), "month" => number(date, "n")]
}

fn or_null<T: Into<Value>>(value: Option<T>) -> Value {
    value.map_or(Value::Null, Into::into)
}

fn percentages(tiers: &[Tier]) -> PhpArray {
    let tiers = tiers.iter();
    PhpArray::list(tiers.map(|tier| percent(tier.basis_points).into()))
}

fn all_seconds(minutes: &[i64]) -> PhpArray {
    PhpArray::list(minutes.iter().map(|minutes| seconds(*minutes).into()))
}

/// The values that the weeks and the months have in common.
fn sums_value(sums: &PeriodSums) -> PhpArray {
    php_array![
        "days" => sums.days,
        "work" => seconds(sums.work),
        "tiers" => all_seconds(&sums.tiers),
        "surcharges" => seconds(sums.surcharges()),
        "night" => seconds(sums.night),
        "under" => seconds(sums.under),
    ]
}

/// What a user told about a day, for the fields of the page.
fn fields_value(fields: &DayFields, note: &str) -> PhpArray {
    php_array![
        "break" => or_null(fields.break_minutes),
        "catering" => fields.has_catering,
        "category" => or_null(fields.category.map(DayCategory::name)),
        "type" => fields.kind.name(),
        "production_day" => or_null(fields.production_day),
        "note" => note,
        "extra_pay" => amount(fields.extra_pay_cents),
        "shooting_day" => or_null(fields.shooting_day),
    ]
}

fn warnings_value(warnings: &[Warning]) -> PhpArray {
    let warnings = warnings.iter().map(|warning| {
        php_array![
            "issue" => php_array!["value" => warning.issue.name()],
            "date" => date(&warning.date),
            "minutes" => warning.minutes,
            "limitMinutes" => warning.limit,
        ]
    });
    PhpArray::list(warnings.map(Value::from))
}

/// `row($day, $key, $date, $tierCount, $hasPay)`.
fn day_row(
    day: &DayResult,
    shown: &DateTimeImmutable,
    tiers: usize,
    has_pay: bool,
) -> Result<PhpArray, Thrown> {
    let shares = day.daily_shares.iter().map(|share| share.minutes);
    let mut shares: Vec<i64> = shares.collect();
    shares.resize(shares.len().max(tiers), 0);
    let pay = day.amount_cents.filter(|_| has_pay).map(amount);
    Ok(php_array![
        "empty" => false,
        "key" => key(shown),
        "date" => calendar_date(shown)?,
        "begin" => date(&day.input.begin),
        "end" => date(&day.input.end),
        "work" => seconds(day.work),
        "tiers" => all_seconds(&shares),
        "night" => seconds(day.night),
        "under" => seconds(day.under),
        "pay" => or_null(pay),
        "day_number" => day.number,
        "day_number_shown" => day.shows_number(),
    ])
}

/// A day without work.
fn empty_row(
    engagement: &Engagement,
    shown: &DateTimeImmutable,
    free_day: Option<&FreeDay>,
    is_left_out: bool,
) -> Result<PhpArray, Thrown> {
    let pay = free_day.filter(|_| engagement.has_pay());
    Ok(php_array![
        "empty" => true,
        "key" => key(shown),
        "date" => calendar_date(shown)?,
        "left_out" => is_left_out,
        "azv_day" => free_day.is_some(),
        "azv_allowed" => allows(engagement, shown),
        "pay" => or_null(pay.map(|day| amount(day.cents))),
    ])
}

fn rows(
    engagement: &Engagement,
    week: &WeekResult,
    monday: &DateTimeImmutable,
    left_out: &BTreeSet<String>,
) -> Result<PhpArray, Thrown> {
    let tiers = engagement.ruleset()?.daily_tiers.len();
    let mut rows = Vec::new();
    for offset in 0..7 {
        let shown = modify(monday, &format!("+{offset} days"))?;
        let day = key(&shown);
        let mut days = week.days.iter().rev();
        let row = match days.find(|worked| key(&worked.input.begin) == day) {
            Some(worked) => day_row(worked, &shown, tiers, engagement.has_pay())?,
            None => {
                let mut free_days = week.free_days.iter();
                let free_day = free_days.find(|free| key(&free.date) == day);
                empty_row(engagement, &shown, free_day, left_out.contains(&day))?
            }
        };
        rows.push(Value::from(row));
    }
    Ok(PhpArray::list(rows))
}

/// The overtime of the week for each level.
fn weekly(week: &WeekResult, rules: &Ruleset) -> Value {
    if rules.weekly_tiers.is_empty() {
        return Value::Null;
    }
    let parts = rules.weekly_tiers.iter().enumerate().map(|(slot, tier)| {
        let share = week.weekly_shares.get(slot);
        php_array![
            "seconds" => seconds(share.map_or(0, |share| share.minutes)),
            "percent" => percent(tier.basis_points),
        ]
    });
    PhpArray::list(parts.map(Value::from)).into()
}

/// What is missing for the gage of a full week.
fn filled(engagement: &Engagement, week: &WeekResult) -> Value {
    if !engagement.has_pay() || week.fill <= 0 {
        return Value::Null;
    }
    php_array!["seconds" => seconds(week.fill), "pay" => amount(week.fill_cents)].into()
}

impl Film<'_> {
    /// `filmValues($engagement, $period, $drafts)`.
    fn told(
        &self,
        engagement: &Engagement,
        range: Range<'_>,
        drafts: &Drafts,
    ) -> Result<PhpArray, Thrown> {
        let (from, to) = (key(range.0), key(range.1));
        let mut values: BTreeMap<String, PhpArray> = BTreeMap::new();
        if engagement.has_default_catering {
            for offset in 0..7 {
                let day = key(&modify(range.0, &format!("+{offset} days"))?);
                values.insert(day, php_array!["catering" => true]);
            }
        }
        let notes = self.notes(engagement, range)?;
        for (day, note) in &notes {
            let value = values.entry(day.clone()).or_default();
            value.insert("note", note.as_str().into());
        }
        for (day, stored) in self.store.film_days(engagement.id, &from, &to)? {
            let note = notes.get(&day).map_or("", String::as_str);
            let value = fields_value(&stored.fields, note);
            values.insert(day, value);
        }
        for (day, draft) in drafts {
            let note = draft.note.as_deref().unwrap_or_default();
            values.insert(day.clone(), fields_value(&draft.fields, note));
        }
        let values = values.into_iter();
        Ok(PhpArray::from_iter(
            values.map(|(day, value)| (day, Value::from(value))),
        ))
    }

    fn azv_value(
        &self,
        engagement: &Engagement,
        end: &DateTimeImmutable,
        drafts: &Drafts,
    ) -> Result<Value, Thrown> {
        let balance = self.azv(engagement, end, drafts)?;
        if !balance.is_eligible {
            return Ok(Value::Null);
        }
        let days = balance.remaining_days();
        Ok(php_array!["seconds" => seconds(balance.remaining()), "days" => days].into())
    }

    fn account_value(
        &self,
        engagement: &Engagement,
        end: &DateTimeImmutable,
        week: &WeekResult,
    ) -> Result<Value, Thrown> {
        let Some(account) = self.account(engagement, end, Some(week))? else {
            return Ok(Value::Null);
        };
        let of_week = week_minutes(week, &engagement.ruleset()?);
        let value = php_array![
            "seconds" => seconds(account.minutes),
            "value" => or_null(account.cents.map(amount)),
            "week" => seconds(of_week),
        ];
        Ok(value.into())
    }

    /// `build($engagement, $isoYear, $isoWeek, $drafts)` of `WeekPageBuilder`.
    pub(crate) fn week_page(
        &self,
        services: &Services,
        engagement: &Engagement,
        [year, week]: [i64; 2],
        drafts: &Drafts,
    ) -> Result<PhpArray, Throwable> {
        let period = Period::week([year, week], &engagement.zone).map_err(throwable)?;
        let end = period.end().map_err(throwable)?;
        let locked = self.locked_days(services, engagement, (&period.from, &end))?;
        let mut values = self
            .week_values(engagement, &period, drafts)
            .map_err(throwable)?;
        let locked = locked.into_iter().map(Value::from);
        values.insert("year", year.into());
        values.insert("week", week.into());
        values.insert("locked_notes", PhpArray::list(locked).into());
        Ok(values)
    }

    fn week_values(
        &self,
        engagement: &Engagement,
        period: &Period,
        drafts: &Drafts,
    ) -> Result<PhpArray, Thrown> {
        let (monday, end) = (&period.from, period.end()?);
        let range = (monday, &end);
        let rules = engagement.ruleset()?;
        let week = self.week(engagement, week_of(monday), drafts)?;
        let left_out = self.left_out(engagement, range)?;
        let previous = self.last_day_before(engagement, monday)?;
        let sums = PeriodSums::of_week(&week, period, &rules);
        let mut sums_value = sums_value(&sums);
        let pay = engagement.has_pay().then(|| amount(sums.cents));
        sums_value.insert("short", seconds(sums.short).into());
        sums_value.insert("catering", sums.catering.into());
        sums_value.insert("pay", or_null(pay));
        Ok(php_array![
            "engagement" => engagement.value()?,
            "monday" => calendar_date(monday)?,
            "sunday" => calendar_date(&period.to)?,
            "month" => number(monday, "n"),
            "month_year" => number(monday, "Y"),
            "previous" => week_value(&modify(monday, "-7 days")?),
            "next" => week_value(&modify(monday, "+7 days")?),
            "is_current" => period.contains(&today(&engagement.zone)?),
            "currency" => engagement.project.currency.as_str(),
            "tiers" => percentages(&rules.daily_tiers),
            "night_percent" => percent(rules.night.basis_points),
            "rows" => rows(engagement, &week, monday, &left_out)?,
            "film" => self.told(engagement, range, drafts)?,
            "sums" => sums_value,
            "weekly" => weekly(&week, &rules),
            "filled" => filled(engagement, &week),
            "default_break" => rules.default_break,
            "has_pay" => engagement.has_pay(),
            "warnings" => warnings_value(&check(&week, previous.as_ref())?),
            "mail_to" => self.store.mail_settings(engagement.id)?.email,
            "azv" => self.azv_value(engagement, &end, drafts)?,
            "account" => self.account_value(engagement, &end, &week)?,
        ])
    }

    /// `build($engagement, $year, $month)` of `MonthPageBuilder`.
    pub(crate) fn month_page(
        &self,
        engagement: &Engagement,
        month: [i64; 2],
    ) -> Result<PhpArray, Thrown> {
        let period = Period::month(month, &engagement.zone)?;
        let (first, end) = (&period.from, period.end()?);
        let rules = engagement.ruleset()?;
        let weeks = self.weeks(engagement, (first, &end))?;
        let mut is_split = false;
        let mut rows = Vec::new();
        for week in &weeks {
            if let Some((row, splits)) = month_row(week, &period, &rules)? {
                is_split |= splits;
                rows.push(Value::from(row));
            }
        }
        let first_monday = modify(&modify(first, "-1 day")?, "next monday")?;
        let sums = PeriodSums::of_weeks(&weeks, &period, &rules);
        Ok(php_array![
            "engagement" => engagement.value()?,
            "year" => number(first, "Y"),
            "month" => number(first, "n"),
            "first" => calendar_date(first)?,
            "last" => calendar_date(&period.to)?,
            "previous" => month_value(&modify(first, "-1 month")?),
            "next" => month_value(&modify(first, "+1 month")?),
            "is_current" => period.contains(&today(&engagement.zone)?),
            "week" => week_value(&first_monday),
            "currency" => engagement.project.currency.as_str(),
            "has_pay" => engagement.has_pay(),
            "has_weekly" => !rules.weekly_tiers.is_empty(),
            "tiers" => percentages(&rules.daily_tiers),
            "night_percent" => percent(rules.night.basis_points),
            "rows" => PhpArray::list(rows),
            "split" => is_split,
            "sums" => month_sums(&sums),
        ])
    }
}

fn month_sums(sums: &PeriodSums) -> PhpArray {
    let mut value = sums_value(sums);
    value.insert("weekly", seconds(sums.weekly.iter().sum()).into());
    value.insert("pay", amount(sums.cents).into());
    value
}

/// The days of a period with work or a free day, in their order.
pub(crate) fn shown_days(
    week: &WeekResult,
    period: &Period,
) -> Result<Vec<DateTimeImmutable>, Thrown> {
    let days = week.days_in(period).into_iter();
    let days = days.map(|day| midnight(&day.input.begin));
    let mut days = days.collect::<Result<Vec<_>, _>>()?;
    let free_days = week.free_days_in(period).into_iter();
    days.extend(free_days.map(|day| day.date.clone()));
    days.sort_by_key(DateTimeImmutable::get_timestamp);
    Ok(days)
}

/// A week in the table of a month, and if a part of it is in another month.
fn month_row(
    week: &WeekResult,
    period: &Period,
    rules: &Ruleset,
) -> Result<Option<(PhpArray, bool)>, Thrown> {
    let days = shown_days(week, period)?;
    let [first, ..] = days.as_slice() else {
        return Ok(None);
    };
    let last = days.last().unwrap_or(first);
    let is_split = days.len() < week.days.len() + week.free_days.len();
    let free_days = i64::try_from(week.free_days_in(period).len()).unwrap_or(i64::MAX);
    let mut row = month_sums(&PeriodSums::of_week(week, period, rules));
    row.insert("week", week_value(first).into());
    row.insert("date", calendar_date(first)?);
    row.insert("last", calendar_date(last)?);
    row.insert("split", is_split.into());
    row.insert("azv_days", free_days.into());
    Ok(Some((row, is_split)))
}
