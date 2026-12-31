//! `Form/Type/RecurrenceIntervalType.php` and
//! `Form/DataTransformer/RecurrenceIntervalTransformer.php`: a number and a
//! unit.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::doctrine::entity;
use kimai_rs::form::{option, set_defaults};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, integer_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::validator::ConstraintObject;

use crate::settings::{Interval, MAX_INTERVAL, MIN_INTERVAL, Unit};

/// `RecurrenceIntervalType::class`.
pub(crate) const INTERVAL_TYPE: &str =
    "KimaiPlugin\\RecurringTimesheetBundle\\Form\\Type\\RecurrenceIntervalType";

fn failure(message: &str) -> Error {
    Error::transformation_failed(message)
}

/// `transform($value)`.
fn parts(value: &Value) -> Value {
    let interval = entity::text(value).and_then(|text| Interval::parse(&text));
    let (amount, unit) = interval.map_or((Value::Null, Value::Null), |interval| {
        (interval.amount.into(), interval.unit.name().into())
    });
    php_array!["amount" => amount, "unit" => unit].into()
}

/// `reverseTransform($value)`.
fn text(value: &Value) -> Result<Value, Error> {
    let parts = value
        .as_array()
        .ok_or_else(|| failure("Expected an array"))?;
    let amount = match option(parts, "amount") {
        Value::Null => return Ok(Value::Null),
        Value::Int(amount) => amount,
        _ => return Err(failure("Invalid interval")),
    };
    let unit = entity::text(&option(parts, "unit"));
    let unit = unit.and_then(|unit| Unit::named(&unit));
    let unit = unit.ok_or_else(|| failure("Invalid unit"))?;
    Ok(Interval { amount, unit }.text().into())
}

pub(crate) struct RecurrenceIntervalType;

impl FormTypeInterface for RecurrenceIntervalType {
    fn class(&self) -> &'static str {
        INTERVAL_TYPE
    }

    fn get_block_prefix(&self) -> String {
        "recurrence_interval".to_owned()
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("compound", true.into()),
                ("label", "recurring_timesheet.interval".into()),
                ("error_bubbling", false.into()),
            ],
        )
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let range = Range::new(RangeOptions {
            min: MIN_INTERVAL.into(),
            max: MAX_INTERVAL.into(),
            ..RangeOptions::default()
        });
        let range = range.map_err(|error| Thrown::new("LogicException", error.to_string(), 0))?;
        let amount = php_array![
            "label" => false,
            "required" => false,
            "attr" => php_array!["min" => MIN_INTERVAL, "max" => MAX_INTERVAL, "step" => 1],
            "constraints" => ConstraintObject::list(&[Arc::new(range)]),
        ];
        let mut choices = PhpArray::new();
        for unit in Unit::ALL {
            let label = format!("recurring_timesheet.unit.{}", unit.name());
            choices.insert(label, unit.name().into());
        }
        let unit = php_array![
            "label" => false,
            "required" => false,
            "placeholder" => false,
            "choices" => choices,
        ];
        builder.add("amount".into(), Some(integer_type::CLASS), amount)?;
        builder.add("unit".into(), Some(choice_type::CLASS), unit)?;
        let transformer = CallbackTransformer::new(|value| Ok(parts(value)), text);
        builder.add_model_transformer(Arc::new(transformer), false)?;
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
