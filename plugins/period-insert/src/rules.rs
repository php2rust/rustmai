//! `Validator/Constraints/PeriodInsert.php` and `PeriodInsertValidator.php`:
//! the rules for a period.
//!
//! Without a range, a begin time or a duration, the original stops with an
//! error 500 before it reads these rules. Here, the form shows them.

use std::sync::Arc;

use kimai_rs::budget::{Owner, Statistic};
use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::entity::{id_of, read, read_text, related};
use kimai_rs::format;
use kimai_rs::timesheet::money::RateCalculator;
use kimai_rs::timesheet::{duration, rates};
use kimai_rs::user::User;
use kimai_rs::validator::timesheet::has_record_for_time;
use kimai_rs::validator::{RuleContext, violate};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use symfony_validator::constraint::{Constraint, ConstraintBase, Target, Targets};
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

use crate::period::Period;

/// The longest duration and the longest break.
const DAY: i64 = 86_400;
/// The format of the days in the messages.
const SHORT_DATE: &str = "n/j/Y";

/// `#[Constraints\PeriodInsert]`.
#[derive(Debug, Clone, PartialEq)]
struct PeriodRules {
    base: ConstraintBase,
}

impl PeriodRules {
    const CLASS: &str = "KimaiPlugin\\PeriodInsertBundle\\Validator\\Constraints\\PeriodInsert";

    fn php_properties(&self) -> PhpArray {
        let mut properties = PhpArray::new();
        self.base.properties(&mut properties);
        properties
    }
}

symfony_validator::constraint!(PeriodRules {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Class)
    }
});

pub(crate) fn add_constraints(metadata: &mut ClassMetadata) -> Result<(), Error> {
    let base = ConstraintBase::new(None, Value::Null);
    metadata.add_constraint(Arc::new(PeriodRules { base }))?;
    Ok(())
}

/// The validator with the name of its class.
pub(crate) fn validator(
    rules: &Arc<RuleContext>,
) -> (String, Arc<dyn ConstraintValidatorInterface>) {
    let validator = PeriodValidator(Arc::clone(rules));
    let name = format!("{}Validator", PeriodRules::CLASS);
    (name, Arc::new(validator))
}

struct PeriodValidator(Arc<RuleContext>);

impl ConstraintValidatorInterface for PeriodValidator {
    fn validate(
        &self,
        value: &Value,
        _: &dyn Constraint,
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let Some(period) = Period::of(value) else {
            let message = "The rules are only for a period.";
            return Err(Thrown::new("LogicException", message, 0).into());
        };
        let rules = &self.0;
        if period.range()?.is_null() {
            refuse(context, "daterange", "You must submit a time range.")?;
        }
        if period.begin_time()?.is_none() {
            refuse(context, "begin_time", "You must submit a begin time.")?;
        }
        check_duration(rules, &period, context)?;
        check_break(rules, &period, context)?;
        check_work(rules, &period, context)?;
        let dates = period.valid_dates()?;
        let (Some(first), Some(last)) = (dates.first(), dates.last()) else {
            let message = "Could not find a valid date in the selected time range. Check the time \
                           range for absences and working days.";
            return refuse(context, "daterange", message);
        };
        check_project_dates(&period, first, last, context)?;
        check_future(rules, &period, last, context)?;
        check_overlap(rules, &period, &dates, context)?;
        check_budgets(rules, &period, &dates, context)
    }
}

/// A violation without parameters.
fn refuse(context: &mut ExecutionContext, path: &str, message: &str) -> Result<(), Error> {
    violate(context, path, message, PhpArray::new())
}

fn is_on(rules: &RuleContext, name: &str) -> bool {
    let name = format!("timesheet.rules.{name}");
    rules.configuration.find(&name).is_truthy()
}

/// `validateDuration()`.
fn check_duration(
    rules: &RuleContext,
    period: &Period,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    let message = match period.duration()? {
        None => "You must submit a duration.",
        Some(..0) => "A negative duration is not allowed.",
        Some(duration) if duration > DAY => "Duration cannot be be longer than 24 hours.",
        Some(0) if !is_on(rules, "allow_zero_duration") => "An empty duration is not allowed.",
        Some(_) => return Ok(()),
    };
    refuse(context, "duration", message)
}

/// `validateBreak()`.
fn check_break(
    rules: &RuleContext,
    period: &Period,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    if !rules.configuration.is_break_time_enabled() {
        return Ok(());
    }
    let pause = period.pause()?;
    let is_too_long = period.duration()?.is_some_and(|duration| {
        pause > duration || (pause == duration && !is_on(rules, "allow_zero_duration"))
    });
    let message = if pause < 0 {
        "A negative break is not allowed."
    } else if pause > DAY {
        "Break cannot be be longer than 24 hours."
    } else if is_too_long {
        "Break must be shorter than the duration."
    } else {
        return Ok(());
    };
    refuse(context, "break", message)
}

/// `validateActivityAndProject()`.
fn check_work(
    rules: &RuleContext,
    period: &Period,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    let record = period.record()?;
    let is_hidden = |entity: &Object| read(entity, "visible").map(|value| !value.is_truthy());
    let activity = record.activity()?;
    match &activity {
        None if is_on(rules, "require_activity") => {
            refuse(context, "activity", "An activity needs to be selected.")?;
        }
        Some(activity) if is_hidden(activity)? => {
            refuse(context, "activity", "Cannot start a disabled activity.")?;
        }
        _ => {}
    }
    let Some(project) = record.project()? else {
        return refuse(context, "project", "A project needs to be selected.");
    };
    if is_hidden(&project)? {
        refuse(context, "project", "Cannot start a disabled project.")?;
    }
    if let Some(activity) = activity {
        match related(&activity, "project")? {
            Some(owner) if !Arc::ptr_eq(&owner, &project) => {
                let message = "Project mismatch, project specific activity and period insert \
                               project are different.";
                refuse(context, "project", message)?;
            }
            None if !read(&project, "globalActivities")?.is_truthy() => {
                let message = "Global activities are forbidden for the selected project.";
                refuse(context, "activity", message)?;
            }
            _ => {}
        }
    }
    if let Some(customer) = record.customer()?
        && is_hidden(&customer)?
    {
        refuse(context, "customer", "Cannot start a disabled customer.")?;
    }
    Ok(())
}

/// `validateProjectDates()`.
fn check_project_dates(
    period: &Period,
    first: &DateTimeImmutable,
    last: &DateTimeImmutable,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    let Some(project) = period.record()?.project()? else {
        return Ok(());
    };
    let duration = period.duration()?.unwrap_or_default();
    let last = modify(last, &format!("+{duration} seconds"))?;
    if let Some(start) = date_of(&read(&project, "start")?)
        && (first.get_timestamp() < start.get_timestamp() || last < start)
    {
        let start = start.format(SHORT_DATE);
        let message = format!(
            "The project has not started during the selected time range. It starts on {start}."
        );
        refuse(context, "daterange", &message)?;
    }
    if let Some(end) = date_of(&read(&project, "end")?)
        && (first.get_timestamp() > end.get_timestamp() || last > end)
    {
        let end = end.format(SHORT_DATE);
        let message =
            format!("The project is finished during the selected time range. It ends on {end}.");
        refuse(context, "daterange", &message)?;
    }
    Ok(())
}

/// `validateFutureTimes()`.
fn check_future(
    rules: &RuleContext,
    period: &Period,
    last: &DateTimeImmutable,
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    if is_on(rules, "allow_future_times") {
        return Ok(());
    }
    let now = DateTimeImmutable::now().set_timezone(&last.get_timezone());
    let (last_day, today) = (last.format("Y-m-d"), now.format("Y-m-d"));
    if last_day < today {
        return Ok(());
    }
    if last_day > today {
        let message = "The time range cannot be in the future.";
        return refuse(context, "daterange", message);
    }
    // The rounding can give a time that is a little later than now.
    let latest = |name: &str| {
        let name = format!("timesheet.rounding.default.{name}");
        now.get_timestamp() + to_int(&rules.configuration.find(&name)) * 60 + 60
    };
    let begin = last.get_timestamp();
    if latest("begin") < begin {
        let message = "The begin time cannot be in the future.";
        return refuse(context, "begin_time", message);
    }
    if latest("end") < begin + period.duration()?.unwrap_or_default() {
        return refuse(context, "duration", "The end time cannot be in the future.");
    }
    Ok(())
}

/// `validateOverlapping()`.
fn check_overlap(
    rules: &RuleContext,
    period: &Period,
    dates: &[DateTimeImmutable],
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    if is_on(rules, "allow_overlapping_records") {
        return Ok(());
    }
    let mut known = Vec::new();
    for date in dates {
        if has_record_for_time(rules, &period.record_at(date)?)? {
            known.push(date.format(SHORT_DATE));
        }
    }
    if known.is_empty() {
        return Ok(());
    }
    let message = format!("You already have an entry on {}.", known.join(", "));
    refuse(context, "daterange", &message)
}

/// The number of the new records in each month.
fn days_per_month(dates: &[DateTimeImmutable]) -> Vec<(String, i64)> {
    let mut months: Vec<(String, i64)> = Vec::new();
    for date in dates {
        let month = date.format("F Y");
        match months.iter_mut().find(|(name, _)| *name == month) {
            Some((_, days)) => *days += 1,
            None => months.push((month, 1)),
        }
    }
    months
}

/// `validateBudgetUsed()`.
fn check_budgets(
    rules: &RuleContext,
    period: &Period,
    dates: &[DateTimeImmutable],
    context: &mut ExecutionContext,
) -> Result<(), Error> {
    let record = period.record()?;
    let (Some(duration), Some(begin)) = (period.duration()?, period.begin()?) else {
        return Ok(());
    };
    let pause = period.pause()?;
    let duration = duration - pause;
    if is_on(rules, "allow_overbooking_budget")
        || !record.is_billable()?
        || !(0..=DAY).contains(&duration)
        || !(0..=DAY).contains(&pause)
        || record.project()?.is_none()
    {
        return Ok(());
    }
    let connection = rules.database.manager()?.get_connection();
    let calculator = RateCalculator::new(&rules.configuration);
    let rate = rates::calculate(connection, calculator, &period.record_at(&begin)?)?;
    let user = period.user()?.map(|user| User::from_entity(&user));
    let customer = record.customer()?;
    let currency = customer
        .as_ref()
        .map(|customer| read_text(customer, "currency"));
    let check = BudgetCheck {
        rules,
        rate: rate.total,
        duration,
        locale: user.transpose()?.map(|user| user.locale().to_owned()),
        currency: currency.transpose()?,
    };
    let count = i64::try_from(dates.len()).unwrap_or(i64::MAX);
    for (owner, entity) in [
        (Owner::Activity, record.activity()?),
        (Owner::Project, record.project()?),
        (Owner::Customer, customer),
    ] {
        let Some(entity) = entity else {
            continue;
        };
        if read_text(&entity, "budgetType")? == "month" {
            // The original compares each month with the first one.
            for (month, days) in days_per_month(dates) {
                check.check(owner, &entity, Some(&begin), (&month, days), context)?;
            }
        } else {
            check.check(owner, &entity, None, ("", count), context)?;
        }
    }
    Ok(())
}

/// What each new record uses.
struct BudgetCheck<'a> {
    rules: &'a RuleContext,
    rate: f64,
    duration: i64,
    /// The locale of the user who gets the records.
    locale: Option<String>,
    currency: Option<String>,
}

impl BudgetCheck<'_> {
    /// `checkBudgets()`.
    fn check(
        &self,
        owner: Owner,
        entity: &Object,
        date: Option<&DateTimeImmutable>,
        (month, days): (&str, i64),
        context: &mut ExecutionContext,
    ) -> Result<(), Error> {
        let Some(id) = id_of(entity)? else {
            return Ok(());
        };
        let budget = to_float(&read(entity, "budget")?);
        let time_budget = to_int(&read(entity, "timeBudget")?);
        if budget <= 0.0 && time_budget <= 0 {
            return Ok(());
        }
        let spent = Statistic::load(&self.rules.database, owner, id, date)?;
        let field = owner.name();
        let shows_numbers = self
            .rules
            .is_granted(&format!("budget_{field}"), &Value::Null)?;
        let mut refuse_with = |numbers: [String; 4]| {
            let [budget, used, free, new] = numbers;
            let text = if shows_numbers {
                format!(
                    "The budget is used up. Of the available {budget}, {used} has been booked so \
                     far, {free} can still be used. The selected period insert would use {new}"
                )
            } else {
                "Sorry, the budget is used up".to_owned()
            };
            let month = if month.is_empty() {
                String::new()
            } else {
                format!(" in {month}")
            };
            refuse(context, field, &format!("{text}{month}."))
        };

        #[expect(clippy::cast_precision_loss, reason = "a number of days is small")]
        let rate = self.rate * days as f64;
        let used = spent.rate_billable;
        if budget > 0.0 && used + rate > budget {
            let money = |amount| {
                let locale = self.locale.as_deref().unwrap_or("en");
                format::money(locale, amount, self.currency.as_deref(), true)
            };
            let numbers = [
                money(budget)?,
                money(used)?,
                money((budget - used).max(0.0))?,
                money(rate)?,
            ];
            refuse_with(numbers.map(Option::unwrap_or_default))?;
            if !shows_numbers {
                return Ok(());
            }
        }
        let time = self.duration * days;
        let used = spent.duration_billable;
        if time_budget > 0 && used + time > time_budget {
            let free = (time_budget - used).max(0);
            refuse_with([time_budget, used, free, time].map(duration::format))?;
        }
        Ok(())
    }
}
