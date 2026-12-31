//! The form types of the system settings: `TrackingModeType.php`,
//! `RoundingModeType.php`, `MinuteIncrementType.php`, `WeekDaysType.php`,
//! `DayTimeType.php`, `DateTimeTextType.php`, `ArrayToCommaStringType.php`,
//! `ChoiceOrderedType.php`, `*TypePatternType.php` and
//! `CalendarTitlePatternType.php` of `src/Form/Type`.

use std::any::Any;
use std::sync::{Arc, Mutex, PoisonError};

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::choice_list::values::choice_list_of;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, text_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_form::form_view::FormViewRef;
use symfony_form::{form_event, form_events};
use symfony_options_resolver::OptionsResolver;
use symfony_translation_contracts::TranslatorInterface as _;

use super::fields::SimpleType;
use super::{FormContext, merge_attributes, set_defaults};
use crate::doctrine::entity::text;
use crate::json;
use crate::plugin::plugins;
use crate::timesheet::rounding;
use crate::twig::translator::RequestTranslator;

/// `TrackingModeType::class`.
pub const TRACKING_MODE_TYPE: &str = "App\\Form\\Type\\TrackingModeType";
/// `RoundingModeType::class`.
pub const ROUNDING_MODE_TYPE: &str = "App\\Form\\Type\\RoundingModeType";
/// `MinuteIncrementType::class`.
pub const MINUTE_INCREMENT_TYPE: &str = "App\\Form\\Type\\MinuteIncrementType";
/// `WeekDaysType::class`.
pub const WEEK_DAYS_TYPE: &str = "App\\Form\\Type\\WeekDaysType";
/// `DayTimeType::class`.
pub const DAY_TIME_TYPE: &str = "App\\Form\\Type\\DayTimeType";
/// `DateTimeTextType::class`.
pub const DATE_TIME_TEXT_TYPE: &str = "App\\Form\\Type\\DateTimeTextType";
/// `ArrayToCommaStringType::class`.
pub const ARRAY_TO_COMMA_STRING_TYPE: &str = "App\\Form\\Type\\ArrayToCommaStringType";
/// `ChoiceOrderedType::class`.
pub(super) const CHOICE_ORDERED_TYPE: &str = "App\\Form\\Type\\ChoiceOrderedType";
/// `CustomerTypePatternType::class`.
pub const CUSTOMER_PATTERN_TYPE: &str = "App\\Form\\Type\\CustomerTypePatternType";
/// `ProjectTypePatternType::class`.
pub const PROJECT_PATTERN_TYPE: &str = "App\\Form\\Type\\ProjectTypePatternType";
/// `ActivityTypePatternType::class`.
pub const ACTIVITY_PATTERN_TYPE: &str = "App\\Form\\Type\\ActivityTypePatternType";
/// `CalendarTitlePatternType::class`.
pub const CALENDAR_TITLE_TYPE: &str = "App\\Form\\Type\\CalendarTitlePatternType";

/// The separator of the parts of a pattern.
const SPACER: &str = "{spacer}";
/// `CalendarTitlePatternType::SPACER`.
const TITLE_SPACER: &str = " - ";

/// The types of this file.
pub fn types(context: &FormContext) -> Vec<FormTypeRef> {
    let pattern = |class, parts| {
        Arc::new(PatternType {
            class,
            parts,
            translator: context.translator.clone(),
        })
    };
    vec![
        Arc::new(SimpleType {
            class: TRACKING_MODE_TYPE,
            parent: choice_type::CLASS,
            defaults: tracking_mode_defaults,
        }),
        Arc::new(SimpleType {
            class: ROUNDING_MODE_TYPE,
            parent: choice_type::CLASS,
            defaults: rounding_mode_defaults,
        }),
        Arc::new(SimpleType {
            class: MINUTE_INCREMENT_TYPE,
            parent: choice_type::CLASS,
            defaults: minute_increment_defaults,
        }),
        Arc::new(WeekDaysType),
        Arc::new(DayTimeType),
        Arc::new(SimpleType {
            class: DATE_TIME_TEXT_TYPE,
            parent: text_type::CLASS,
            defaults: PhpArray::new,
        }),
        // Its transformer in the original changes nothing.
        Arc::new(SimpleType {
            class: ARRAY_TO_COMMA_STRING_TYPE,
            parent: text_type::CLASS,
            defaults: PhpArray::new,
        }),
        Arc::new(ChoiceOrderedType),
        pattern(CUSTOMER_PATTERN_TYPE, &CUSTOMER_PARTS),
        pattern(PROJECT_PATTERN_TYPE, &PROJECT_PARTS),
        pattern(ACTIVITY_PATTERN_TYPE, &ACTIVITY_PARTS),
        Arc::new(CalendarTitleType(context.translator.clone())),
    ]
}

/// `TrackingModeType`: the modes in the order of their names.
fn tracking_mode_defaults() -> PhpArray {
    let mut choices = php_array![
        "timesheet.mode_default" => "default",
        "timesheet.mode_duration_fixed_begin" => "duration_fixed_begin",
        "timesheet.mode_punch" => "punch",
    ];
    for mode in plugins().iter().flat_map(|plugin| plugin.tracking_modes()) {
        choices.insert(
            format!("timesheet.mode_{}", mode.id()).as_str(),
            mode.id().into(),
        );
    }
    php_array!["label" => "timesheet.mode", "choices" => choices]
}

/// `RoundingModeType`: the modes in the order of their names.
fn rounding_mode_defaults() -> PhpArray {
    let choices = rounding::modes().map(|mode| {
        let (first, rest) = mode.id().split_at_checked(1).unwrap_or_default();
        (format!("{}{rest}", first.to_ascii_uppercase()), mode.id())
    });
    let mut names = PhpArray::new();
    for (name, id) in choices {
        names.insert(name.as_str(), id.into());
    }
    php_array!["choices" => names]
}

/// `MinuteIncrementType`.
fn minute_increment_defaults() -> PhpArray {
    let mut choices = php_array!["off" => 0];
    for minutes in [5, 6, 7, 8, 9, 10, 15, 20, 25, 30, 45, 60] {
        choices.insert(minutes, minutes.into());
    }
    php_array!["choices" => choices]
}

/// `WeekDaysType`: days, stored as one text with commas.
#[derive(Debug)]
struct WeekDaysType;

/// The texts of a list with a separator between them.
fn join(value: &Value, separator: &str) -> Value {
    let Value::Array(parts) = value else {
        return "".into();
    };
    let parts: Vec<_> = parts.values().filter_map(text).collect();
    parts.join(separator).into()
}

impl FormTypeInterface for WeekDaysType {
    fn class(&self) -> &'static str {
        WEEK_DAYS_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let days = |value: &Value| {
            let days = text(value);
            let days = days.iter().flat_map(|days| days.split(','));
            Ok(PhpArray::list(days.map(Value::from)).into())
        };
        let transformer = CallbackTransformer::new(days, |days: &Value| Ok(join(days, ",")));
        builder.add_model_transformer(Arc::new(transformer), false)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let choices = php_array![
            "Monday" => "monday",
            "Tuesday" => "tuesday",
            "Wednesday" => "wednesday",
            "Thursday" => "thursday",
            "Friday" => "friday",
            "Saturday" => "saturday",
            "Sunday" => "sunday",
        ];
        set_defaults(
            resolver,
            [("multiple", true.into()), ("choices", choices.into())],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `DayTimeType`: hours and minutes.
#[derive(Debug)]
struct DayTimeType;

impl FormTypeInterface for DayTimeType {
    fn class(&self) -> &'static str {
        DAY_TIME_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(text_type::CLASS.to_owned())
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, _: &PhpArray) -> Result<(), Error> {
        merge_attributes(view, [("placeholder", "hh:mm".into())]);
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ChoiceOrderedType`: a select box for many choices that keeps the order in
/// which the user selected them.
#[derive(Debug)]
struct ChoiceOrderedType;

/// The sent values, each of them one time.
fn sent_values(data: &Value) -> Vec<String> {
    let mut sent = Vec::new();
    if let Value::Array(data) = data {
        for value in data.values() {
            if let Value::String(_) | Value::Int(_) = value
                && let Some(value) = text(value)
                && !sent.contains(&value)
            {
                sent.push(value);
            }
        }
    }
    sent
}

impl FormTypeInterface for ChoiceOrderedType {
    fn class(&self) -> &'static str {
        CHOICE_ORDERED_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        // The parent type puts the sent choices into the existing data, which
        // keeps the old order.
        let ordered = Arc::new(Mutex::new(Vec::new()));
        let sent = Arc::clone(&ordered);
        let remember = form_event::listener(move |event| {
            *sent.lock().unwrap_or_else(PoisonError::into_inner) = sent_values(event.get_data());
            Ok(())
        });
        builder.add_event_listener(form_events::PRE_SUBMIT, remember, 0)?;
        let sort = form_event::listener(move |event| {
            let config = event.get_form().get_config();
            let choices = config.get_attribute("choice_list", Value::Null);
            let Some(choices) = choice_list_of(&choices) else {
                return Ok(());
            };
            let values = ordered.lock().unwrap_or_else(PoisonError::into_inner);
            let values = PhpArray::list(values.iter().map(|value| value.as_str().into()));
            let choices = choices.get_choices_for_values(&values)?;
            event.set_data(PhpArray::list(choices.values().cloned()).into())
        });
        builder.add_event_listener(form_events::SUBMIT, sort, 0)
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, _: &PhpArray) -> Result<(), Error> {
        // The script reads the order from here, because the options are in the
        // order of the choices.
        if let Value::Array(values) = view.var("value")
            && !values.is_empty()
        {
            let items = PhpArray::list(values.values().cloned());
            merge_attributes(view, [("data-items", json::encode(&items.into()).into())]);
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [("multiple", true.into()), ("order", true.into())],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The texts of a choice, with their separator, and the place for its value.
type Part = (&'static [&'static str], &'static str);

/// The parts of `CustomerTypePatternType`.
const CUSTOMER_PARTS: [Part; 4] = [
    (&["number"], "{number}"),
    (&["name"], "{name}"),
    (&["company"], "{company}"),
    (&["description"], "{comment}"),
];
/// The parts of `ProjectTypePatternType`.
const PROJECT_PARTS: [Part; 6] = [
    (&["project_number"], "{number}"),
    (&["orderNumber"], "{orderNumber}"),
    (&["name"], "{name}"),
    (&["description"], "{comment}"),
    (&["customer"], "{parentTitle}"),
    (&["project_start", "project_end"], "{daterange}"),
];
/// The parts of `ActivityTypePatternType`.
const ACTIVITY_PARTS: [Part; 3] = [
    (&["activity_number"], "{number}"),
    (&["name"], "{name}"),
    (&["description"], "{comment}"),
];

/// `$translator->trans($id)` for some texts, with a separator between them.
pub(super) fn translated(
    translator: &RequestTranslator,
    texts: &[&str],
    separator: &str,
) -> Result<String, Error> {
    let mut found = Vec::new();
    for text in texts {
        let text = translator.trans(Some(text.as_bytes()), &PhpArray::new(), None, None);
        let text = text.map_err(Error::php)?;
        found.push(text.to_string_lossy().into_owned());
    }
    Ok(found.join(separator))
}

/// `CustomerTypePatternType`, `ProjectTypePatternType` and
/// `ActivityTypePatternType`: the parts of the text of a record in a select
/// box.
struct PatternType {
    class: &'static str,
    parts: &'static [Part],
    translator: RequestTranslator,
}

/// `StringToArrayTransformer::reverseTransform($value)`.
fn parts(value: &Value) -> Value {
    let mut parts: Vec<Value> = Vec::new();
    let pattern = text(value).unwrap_or_default();
    for part in pattern.split(SPACER).map(str::trim) {
        let part = Value::from(part);
        if part.is_truthy() && !parts.contains(&part) {
            parts.push(part);
        }
    }
    PhpArray::list(parts).into()
}

impl FormTypeInterface for PatternType {
    fn class(&self) -> &'static str {
        self.class
    }

    fn get_parent(&self) -> Option<String> {
        Some(CHOICE_ORDERED_TYPE.to_owned())
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let transformer = CallbackTransformer::new(
            |pattern: &Value| Ok(parts(pattern)),
            |parts: &Value| Ok(join(parts, SPACER)),
        );
        builder.add_model_transformer(Arc::new(transformer), true)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let mut choices = PhpArray::new();
        for (texts, place) in self.parts {
            let label = translated(&self.translator, texts, "-")?;
            choices.insert(label.as_str(), (*place).into());
        }
        set_defaults(
            resolver,
            [
                ("label", "choice_pattern".into()),
                ("choices", choices.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `CalendarTitlePatternType`: the title of a record in the calendar.
struct CalendarTitleType(RequestTranslator);

/// The names of the parts of each title.
const TITLES: [&[&str]; 11] = [
    &["activity"],
    &["project"],
    &["customer"],
    &["description"],
    &["duration"],
    &["activity", "description"],
    &["project", "description"],
    &["customer", "description"],
    &["project", "customer"],
    &["customer", "project"],
    &["project", "activity"],
];

impl FormTypeInterface for CalendarTitleType {
    fn class(&self) -> &'static str {
        CALENDAR_TITLE_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let mut choices = PhpArray::new();
        for names in TITLES {
            let label = translated(&self.0, names, TITLE_SPACER)?;
            let places: Vec<_> = names.iter().map(|name| format!("{{{name}}}")).collect();
            choices.insert(label.as_str(), places.join(TITLE_SPACER).into());
        }
        set_defaults(
            resolver,
            [
                ("label", "choice_pattern".into()),
                ("choices", choices.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
