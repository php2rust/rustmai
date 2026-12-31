//! A port of [`DeductionTimeBundle`](https://www.kimai.org/store/keleo-deduction-time-bundle.html).
//!
//! An activity can be a deduction: the time of its records is negative.

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::own_field::{self, OwnField, Owner};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::timesheet::calculators::{Calculation, RecordCalculator};
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::extension::core::types::checkbox_type;

kimai_rs::plugin_translations!();

/// `META_FIELD_DEDUCTION`.
const FIELD: &str = "is_deduction";

/// `DeductionTimeCalculator`.
struct Deduction;

impl RecordCalculator for Deduction {
    fn calculate(
        &self,
        _: &Calculation<'_>,
        record: &Timesheet,
        _: &PhpArray,
    ) -> Result<(), Thrown> {
        let Some(activity) = record.activity()? else {
            return Ok(());
        };
        let Some(field) = own_field::field(&activity, FIELD)? else {
            return Ok(());
        };
        let is_deduction = match own_field::value(&field)? {
            Value::Bool(value) => value,
            Value::String(value) => value.as_bytes() == b"1",
            _ => false,
        };
        match record.stored_duration()? {
            Some(duration) if is_deduction && duration > 0 => record.set_duration(Some(-duration)),
            _ => Ok(()),
        }
    }

    fn priority(&self) -> i64 {
        9999
    }
}

/// The plugin.
pub struct DeductionTime;

impl Plugin for DeductionTime {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "DeductionTimeBundle",
            name: "Deduction times",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn own_fields(
        &self,
        _: &SystemConfiguration,
        owner: Owner,
        _: &Object,
    ) -> Result<Vec<OwnField>, Thrown> {
        if owner != Owner::Activity {
            return Ok(Vec::new());
        }
        Ok(vec![OwnField {
            label: Some("deduction.label".to_owned()),
            options: php_array!["help" => "deduction.help"],
            ..OwnField::new(FIELD, checkbox_type::CLASS)
        }])
    }

    fn record_calculators(&self) -> &'static [&'static dyn RecordCalculator] {
        &[&Deduction]
    }
}
