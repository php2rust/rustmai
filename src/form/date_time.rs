//! `src/Form/Type/DateTimePickerType.php`: a day and a time in two fields.
//!
//! No form of the program has it. It is there for the plugins.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::exception::Error;
use symfony_form::extension::core::data_transformer::{
    ArrayToPartsTransformer, DataTransformerChain, DateTimeToArrayTransformer,
};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_options_resolver::{DefaultValue, OptionsResolver};

use super::fields::{DATE_PICKER_TYPE, TIME_PICKER_TYPE};
use super::{FormContext, option, set_defaults, text_option};

/// `DateTimePickerType::class`.
pub const DATE_TIME_PICKER_TYPE: &str = "App\\Form\\Type\\DateTimePickerType";

const DATE_PARTS: [&str; 3] = ["year", "month", "day"];
const TIME_PARTS: [&str; 2] = ["hour", "minute"];
/// The options that both fields get.
const SHARED_OPTIONS: [&str; 7] = [
    "choice_translation_domain",
    "required",
    "translation_domain",
    "invalid_message",
    "invalid_message_parameters",
    "model_timezone",
    "view_timezone",
];

/// The types of this file.
pub fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    vec![Arc::new(DateTimePickerType(Arc::clone(context)))]
}

struct DateTimePickerType(Arc<FormContext>);

/// `parseTime($time)`: the time of a day for which the user gave no time.
fn parse_time(time: &str) -> PhpArray {
    let mut parts = time.split(':');
    let (hour, minute) = (parts.next().unwrap_or_default(), parts.next());
    let hour = if minute.is_some() { hour } else { "" };
    php_array!["hour" => hour, "minute" => minute.unwrap_or_default()]
}

/// The options of one of the two fields.
fn part_options(options: &PhpArray, names: &[&str], label: &str) -> PhpArray {
    let names = SHARED_OPTIONS.iter().chain(names);
    let mut part = PhpArray::new();
    for name in names {
        if let Some(value) = options.get(&Key::from(*name)) {
            part.insert(*name, value.clone());
        }
    }
    let label = option(options, label);
    if !label.is_null() {
        part.insert("label", label);
    } else if option(options, "label").identical(&false.into()) {
        part.insert("label", false.into());
    }
    part.insert("input", "array".into());
    part.insert("error_bubbling", true.into());
    part
}

/// What the two fields give, with the time that is absent.
fn complete(value: &Value, time: &PhpArray) -> Value {
    let Value::Array(parts) = value else {
        return value.clone();
    };
    let is_empty = |name: &str| parts.get(&Key::from(name)).is_some_and(Value::is_null);
    let mut complete = parts.clone();
    if is_empty("date") {
        let nothing = php_array!["year" => "", "month" => "", "day" => ""];
        complete.insert("time", nothing.into());
    } else if is_empty("time") {
        complete.insert("time", time.clone().into());
    }
    complete.into()
}

impl FormTypeInterface for DateTimePickerType {
    fn class(&self) -> &'static str {
        DATE_TIME_PICKER_TYPE
    }

    fn get_block_prefix(&self) -> String {
        "date_time".to_owned()
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let timezone = self.0.timezone.as_str();
        set_defaults(
            resolver,
            [
                ("input", "datetime".into()),
                ("model_timezone", timezone.into()),
                ("view_timezone", timezone.into()),
                ("by_reference", false.into()),
                ("error_bubbling", false.into()),
                ("data_class", DefaultValue::Value(Value::Null)),
                ("compound", true.into()),
                ("label", "begin".into()),
                ("date_label", DefaultValue::Value(Value::Null)),
                ("time_label", DefaultValue::Value(Value::Null)),
                (
                    "invalid_message",
                    "Please enter a valid date and time.".into(),
                ),
                ("force_time", DefaultValue::Value(Value::Null)),
            ],
        )?;
        let empty = DefaultValue::lazy(|options| {
            let is_compound = options.offset_get("compound")?.is_truthy();
            Ok(if is_compound {
                PhpArray::new().into()
            } else {
                "".into()
            })
        });
        resolver.set_default("empty_data", empty)?;
        resolver.set_defined(["placeholder", "choice_translation_domain"])?;
        Ok(())
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let date_options = part_options(options, &["placeholder"], "date_label");
        let mut time_options = part_options(options, &[], "time_label");
        let time = parse_time(&text_option(options, "force_time"));
        if matches!(option(options, "force_time"), Value::String(_)) {
            time_options.insert("required", false.into());
        }
        let zones = ["model_timezone", "view_timezone"].map(|name| text_option(options, name));
        let parts = DATE_PARTS.iter().chain(&TIME_PARTS);
        let parts = parts.map(|part| (*part).to_owned()).collect();
        let to_array = DateTimeToArrayTransformer::new(
            Some(&zones[0]),
            Some(&zones[1]),
            Some(parts),
            false,
            None,
        );
        let to_parts = ArrayToPartsTransformer::new(vec![
            ("date".into(), DATE_PARTS.map(Key::from).to_vec()),
            ("time".into(), TIME_PARTS.map(Key::from).to_vec()),
        ]);
        let with_time = CallbackTransformer::new(
            |value| Ok(value.clone()),
            move |value| Ok(complete(value, &time)),
        );
        let chain = DataTransformerChain::new(vec![
            Arc::new(to_array?),
            Arc::new(to_parts),
            Arc::new(with_time),
        ]);
        builder.add_view_transformer(Arc::new(chain), false)?;
        builder.add("date".into(), Some(DATE_PICKER_TYPE), date_options)?;
        builder.add("time".into(), Some(TIME_PICKER_TYPE), time_options)?;
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use php2rs_compatibility_tools::value::php_array;
    use rstest::rstest;

    use super::parse_time;

    #[rstest]
    #[case::nothing("", "", "")]
    #[case::a_word("start", "", "")]
    #[case::a_time("09:30", "09", "30")]
    #[case::with_seconds("23:59:59", "23", "59")]
    fn reads_the_usual_time(#[case] time: &str, #[case] hour: &str, #[case] minute: &str) {
        assert_eq!(
            parse_time(time),
            php_array!["hour" => hour, "minute" => minute]
        );
    }
}
