//! `src/WorkingTime/Mode/`: the kinds of contracts, which give the time that a
//! user has to work.

use std::sync::{Arc, LazyLock};

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Value, php_array};
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::abstract_comparison::ComparisonOptions;
use symfony_validator::constraints::callback::{Callback, CallbackTarget};
use symfony_validator::constraints::comparisons::GreaterThanOrEqual;
use symfony_validator::validator::ConstraintObject;

use crate::form::fields::DURATION_TYPE;
use crate::plugin::plugins;
use crate::timesheet::duration;
use crate::user::User;

/// `WorkingTimeModeNone::ID`.
pub const NONE: &str = "none";
/// The seconds of a day.
pub const LONGEST_DAY: i64 = 86400;

/// A field in the form of the contract.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub name: &'static str,
    pub label: &'static str,
    /// The preference of the user that has the seconds.
    pub preference: &'static str,
}

/// `WorkingTimeMode`: a kind of contract.
pub trait WorkingTimeMode: Send + Sync {
    /// `getId()`: the value that is stored for the user.
    fn id(&self) -> &'static str;

    /// `getOrder()`: the place in the list.
    fn order(&self) -> i64;

    /// `getName()`: the translation key.
    fn name(&self) -> &'static str;

    /// `getFormFields()`: what the user has to fill in.
    fn fields(&self) -> &'static [Field];

    /// `buildForm($builder, $options)`.
    ///
    /// # Errors
    ///
    /// A field has wrong options.
    fn build_form(&self, builder: &dyn FormBuilderInterface) -> Result<(), Error>;

    /// `getCalculator($user)`.
    fn calculator<'a>(&self, user: &'a User) -> Box<dyn WorkingTimeCalculator + 'a>;
}

/// `WorkingTimeCalculator`: the time that a user has to work.
pub trait WorkingTimeCalculator {
    /// `getWorkHoursForDay($dateTime)`: the seconds for a day.
    fn work_hours(&self, day: &DateTimeImmutable) -> i64;

    /// `isWorkDay($dateTime)`.
    fn is_work_day(&self, day: &DateTimeImmutable) -> bool;
}

/// `WorkingTimeCalculatorDay`.
struct DayCalculator<'a>(&'a User);

impl WorkingTimeCalculator for DayCalculator<'_> {
    fn work_hours(&self, day: &DateTimeImmutable) -> i64 {
        // Monday is the day 1.
        let number = day.format("N").parse::<usize>().unwrap_or(1);
        let field = DAYS.get(number - 1);
        let seconds = field.and_then(|field| self.0.preference(field.preference));
        seconds.map_or(0, |seconds| to_int(&seconds.into()))
    }

    fn is_work_day(&self, day: &DateTimeImmutable) -> bool {
        self.work_hours(day) > 0
    }
}

/// `WorkingTimeCalculatorNone`: each day can be a day of work.
struct NoCalculator;

impl WorkingTimeCalculator for NoCalculator {
    fn work_hours(&self, _: &DateTimeImmutable) -> i64 {
        0
    }

    fn is_work_day(&self, _: &DateTimeImmutable) -> bool {
        true
    }
}

/// `WorkingTimeModeDay`: hours for each day of the week.
struct Day;

/// `WorkingTimeModeNone`: no contract.
struct NoContract;

const DAYS: [Field; 7] = [
    day("workHoursMonday", "Monday", "work_monday"),
    day("workHoursTuesday", "Tuesday", "work_tuesday"),
    day("workHoursWednesday", "Wednesday", "work_wednesday"),
    day("workHoursThursday", "Thursday", "work_thursday"),
    day("workHoursFriday", "Friday", "work_friday"),
    day("workHoursSaturday", "Saturday", "work_saturday"),
    day("workHoursSunday", "Sunday", "work_sunday"),
];

const fn day(name: &'static str, label: &'static str, preference: &'static str) -> Field {
    Field {
        name,
        label,
        preference,
    }
}

/// `MaxDuration`: a duration that is not longer than `limit` seconds.
fn max_duration(limit: i64) -> Callback {
    let target = CallbackTarget::closure(move |value, context, _| {
        if matches!(value, Value::Int(seconds) if *seconds > limit) {
            context
                .build_violation("A maximum duration of {{ value }} is allowed.")?
                .set_parameter("{{ value }}", duration::format(limit))
                .add_violation()?;
        }
        Ok(())
    });
    Callback::new(target, Common::default())
}

impl WorkingTimeMode for Day {
    fn id(&self) -> &'static str {
        "day"
    }

    fn order(&self) -> i64 {
        10
    }

    fn name(&self) -> &'static str {
        "hours_per_day"
    }

    fn fields(&self) -> &'static [Field] {
        &DAYS
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface) -> Result<(), Error> {
        for field in self.fields() {
            let at_least_zero = GreaterThanOrEqual::new(ComparisonOptions {
                value: Value::Int(0),
                ..ComparisonOptions::default()
            });
            let at_least_zero = at_least_zero.map_err(|error| Error::php(error.to_thrown()))?;
            let constraints = ConstraintObject::list(&[
                Arc::new(at_least_zero) as Arc<dyn Constraint>,
                Arc::new(max_duration(LONGEST_DAY)),
            ]);
            let options = php_array![
                "label" => field.label,
                "required" => false,
                "translation_domain" => "system-configuration",
                "constraints" => constraints,
            ];
            builder.add(field.name.into(), Some(DURATION_TYPE), options)?;
        }
        Ok(())
    }

    fn calculator<'a>(&self, user: &'a User) -> Box<dyn WorkingTimeCalculator + 'a> {
        Box::new(DayCalculator(user))
    }
}

impl WorkingTimeMode for NoContract {
    fn id(&self) -> &'static str {
        NONE
    }

    fn order(&self) -> i64 {
        0
    }

    fn name(&self) -> &'static str {
        ""
    }

    fn fields(&self) -> &'static [Field] {
        &[]
    }

    fn build_form(&self, _: &dyn FormBuilderInterface) -> Result<(), Error> {
        Ok(())
    }

    fn calculator<'a>(&self, _: &'a User) -> Box<dyn WorkingTimeCalculator + 'a> {
        Box::new(NoCalculator)
    }
}

static MODES: LazyLock<Vec<Arc<dyn WorkingTimeMode>>> = LazyLock::new(|| {
    let mut modes: Vec<Arc<dyn WorkingTimeMode>> = vec![Arc::new(Day), Arc::new(NoContract)];
    modes.extend(plugins().iter().flat_map(|plugin| plugin.contract_modes()));
    modes
});

/// `WorkingTimeModeFactory::getAll()`, with those of the plugins.
pub fn modes() -> &'static [Arc<dyn WorkingTimeMode>] {
    &MODES
}

/// `getModeForUser($user)`, and its `getCalculator($user)`.
pub fn calculator_for(user: &User) -> Box<dyn WorkingTimeCalculator + '_> {
    let id = user.contract_mode();
    if let Some(mode) = modes().iter().find(|mode| mode.id() == id) {
        return mode.calculator(user);
    }
    let name = user.username();
    tracing::error!("Unknown mode \"{id}\" requested for user {name}");
    NoContract.calculator(user)
}
