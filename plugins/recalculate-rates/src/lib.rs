//! A port of [`RecalculateRatesBundle`](https://www.kimai.org/store/keleo-recalculate-rates-bundle.html).
//!
//! A changed record gets the rates of its new customer, project, activity or
//! user.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::form::{FormContext, set_defaults};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::system_setting::{Section, Setting};
use kimai_rs::timesheet::calculators::{Calculation, RecordCalculator};
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::choice_type;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;
use symfony_validator::exception::Error as ValidatorError;

kimai_rs::plugin_translations!();

const MODE: &str = "timesheet.recalculate.mode";
const MODE_TYPE: &str = "KimaiPlugin\\RecalculateRatesBundle\\Form\\RecalculateModeType";

/// `RecalculateRateCalculator`: the calculation of the rates comes later and
/// finds a record without rates.
struct Reset;

impl RecordCalculator for Reset {
    fn calculate(
        &self,
        calculation: &Calculation<'_>,
        record: &Timesheet,
        changes: &PhpArray,
    ) -> Result<(), Thrown> {
        let has_changed = |names: &[&str]| {
            names
                .iter()
                .any(|name| changes.get(&Key::from(*name)).is_some())
        };
        let mode = calculation.configuration.find(MODE);
        let is_new = match &mode {
            Value::String(mode) if mode.as_bytes() == b"always" => true,
            Value::String(mode) if mode.as_bytes() == b"default" => {
                !has_changed(&["hourlyRate", "fixedRate", "internalRate", "rate"])
                    && has_changed(&["project", "activity", "user"])
            }
            _ => false,
        };
        if is_new { record.reset_rates() } else { Ok(()) }
    }

    fn priority(&self) -> i64 {
        250
    }
}

/// `RecalculateModeType`.
struct RecalculateModeType;

impl FormTypeInterface for RecalculateModeType {
    fn class(&self) -> &'static str {
        MODE_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let choices = php_array![
            "recalculate.mode.off" => Value::Null,
            "recalculate.mode.default" => "default",
            "recalculate.mode.always" => "always",
        ];
        set_defaults(
            resolver,
            [
                ("required", true.into()),
                ("multiple", false.into()),
                ("label", "kiosk.login_type".into()),
                ("choices", choices.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The plugin.
pub struct RecalculateRates;

impl Plugin for RecalculateRates {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "RecalculateRatesBundle",
            name: "RecalculateRatesBundle",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: "1.0",
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn form_types(&self, _: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(RecalculateModeType)]
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        let setting = Setting::new(MODE, MODE_TYPE)
            .label("recalculate.mode")
            .option("required", true);
        let section = sections
            .iter_mut()
            .find(|section| section.name == "timesheet");
        match section {
            Some(section) => section.settings.push(setting),
            None => sections.push(Section::new("recalculate", vec![setting])),
        }
        Ok(())
    }

    fn record_calculators(&self) -> &'static [&'static dyn RecordCalculator] {
        &[&Reset]
    }
}
