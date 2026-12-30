//! `src/WorkingTime/Mode/`: the kinds of contracts, which give the time that a
//! user has to work.

use std::sync::{Arc, LazyLock};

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
use crate::timesheet::duration;

/// `WorkingTimeModeNone::ID`.
pub const NONE: &str = "none";
/// The seconds of a day.
const LONGEST_DAY: i64 = 86400;

/// A field in the form of the contract.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub name: &'static str,
    pub label: &'static str,
    /// The preference of the user that has the seconds.
    pub preference: &'static str,
}

/// `WorkingTimeMode`: a kind of contract. An extension adds its own to
/// [`modes`].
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
}

static MODES: LazyLock<Vec<Arc<dyn WorkingTimeMode>>> =
    LazyLock::new(|| vec![Arc::new(Day), Arc::new(NoContract)]);

/// `WorkingTimeModeFactory::getAll()`.
pub fn modes() -> &'static [Arc<dyn WorkingTimeMode>] {
    &MODES
}
