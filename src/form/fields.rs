//! `src/Form/Type/*.php`: the fields of the forms that change records.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::regex::Pcre;
use php2rs_compatibility_tools::value::numeric::is_numeric;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::collection_object;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_doctrine_bridge::form::data_transformer::CollectionToArrayTransformer;
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{
    checkbox_type, choice_type, collection_type, date_time_type, date_type, money_type, text_type,
    textarea_type,
};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_event::listener;
use symfony_form::form_events;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_form::form_view::FormViewRef;
use symfony_options_resolver::{DefaultValue, OptionsResolver};
use symfony_routing::url_generator::ReferenceType;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::constraints::regex::{Regex, RegexOptions};
use symfony_validator::validator::ConstraintObject;

use super::select::tag_names;
use super::{FormContext, define, is_on, merge_attributes, option, set_defaults, text_option};
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{collection_items, read, read_text, text, write};
use crate::doctrine::mapping::TAG;
use crate::doctrine::mapping::meta::META_FIELD;
use crate::repository::tag;
use crate::timesheet::duration;
use crate::timesheet::record::BillableMode;
use crate::{format, locales, own_field};

/// `DurationType::class`.
pub const DURATION_TYPE: &str = "App\\Form\\Type\\DurationType";
/// `DatePickerType::class`.
pub const DATE_PICKER_TYPE: &str = "App\\Form\\Type\\DatePickerType";
/// `DayPickerType::class`.
pub const DAY_PICKER_TYPE: &str = "App\\Form\\Type\\DayPickerType";
/// `TimePickerType::class`.
pub const TIME_PICKER_TYPE: &str = "App\\Form\\Type\\TimePickerType";
/// `TimesheetBillableType::class`.
pub const TIMESHEET_BILLABLE_TYPE: &str = "App\\Form\\Type\\TimesheetBillableType";
/// `YesNoType::class`.
pub const YES_NO_TYPE: &str = "App\\Form\\Type\\YesNoType";
/// `DescriptionType::class`.
pub const DESCRIPTION_TYPE: &str = "App\\Form\\Type\\DescriptionType";
/// `FixedRateType::class`.
pub const FIXED_RATE_TYPE: &str = "App\\Form\\Type\\FixedRateType";
/// `HourlyRateType::class`.
pub const HOURLY_RATE_TYPE: &str = "App\\Form\\Type\\HourlyRateType";
/// `TagsInputType::class`.
pub const TAGS_INPUT_TYPE: &str = "App\\Form\\Type\\TagsInputType";
/// `BillableType::class`.
pub const BILLABLE_TYPE: &str = "App\\Form\\Type\\BillableType";
/// `DateTimeApiType::class`.
pub const DATE_TIME_API_TYPE: &str = "App\\Form\\Type\\DateTimeApiType";
/// `MetaFieldsCollectionType::class`.
pub const META_FIELDS_TYPE: &str = "App\\Form\\Type\\MetaFieldsCollectionType";
/// `EntityMetaDefinitionType::class`.
const META_FIELD_TYPE: &str = "App\\Form\\Type\\EntityMetaDefinitionType";

/// The hours of the longest duration that the menu of a field offers.
const LONGEST_PRESET: i64 = 24;

/// The types of this file.
pub fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    vec![
        Arc::new(DurationType),
        Arc::new(DatePickerType(Arc::clone(context))),
        Arc::new(TimePickerType(Arc::clone(context))),
        Arc::new(SimpleType {
            class: TIMESHEET_BILLABLE_TYPE,
            parent: choice_type::CLASS,
            defaults: billable_defaults,
        }),
        Arc::new(SimpleType {
            class: YES_NO_TYPE,
            parent: checkbox_type::CLASS,
            defaults: yes_no_defaults,
        }),
        Arc::new(SimpleType {
            class: DESCRIPTION_TYPE,
            parent: textarea_type::CLASS,
            defaults: || php_array!["label" => "description"],
        }),
        Arc::new(SimpleType {
            class: FIXED_RATE_TYPE,
            parent: money_type::CLASS,
            defaults: || php_array!["required" => false, "label" => "fixedRate"],
        }),
        Arc::new(SimpleType {
            class: HOURLY_RATE_TYPE,
            parent: money_type::CLASS,
            defaults: || php_array!["required" => false, "label" => "hourlyRate"],
        }),
        Arc::new(MetaFieldsType),
        Arc::new(MetaFieldType),
        Arc::new(DayPickerType(Arc::clone(context))),
        Arc::new(SimpleType {
            class: BILLABLE_TYPE,
            parent: YES_NO_TYPE,
            defaults: || php_array!["label" => "billable", "help" => "help.billable"],
        }),
        Arc::new(SimpleType {
            class: DATE_TIME_API_TYPE,
            parent: date_time_type::CLASS,
            defaults: || php_array!["widget" => "single_text", "html5" => true, "with_seconds" => false],
        }),
        Arc::new(TagsInputType(Arc::clone(context))),
    ]
}

/// `MetaFieldsCollectionType`: the fields that plugins add. The option
/// `fields_required` tells for all fields if the user must fill them.
#[derive(Debug)]
struct MetaFieldsType;

/// The fields that a plugin defined, by their names. The database can have
/// values of a plugin that is not there: the form does not show them, but they
/// stay stored.
fn defined_fields(
    fields: Vec<Object>,
    is_required: Option<bool>,
) -> Result<Vec<(String, Object)>, Thrown> {
    let mut defined = Vec::new();
    for field in fields {
        if read(&field, "type")?.is_null() {
            continue;
        }
        if let Some(is_required) = is_required {
            write(&field, "required", is_required.into())?;
        }
        defined.push((own_field::name(&field)?, field));
    }
    Ok(defined)
}

impl FormTypeInterface for MetaFieldsType {
    fn class(&self) -> &'static str {
        META_FIELDS_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(collection_type::CLASS.to_owned())
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let is_required = option(options, "fields_required");
        let is_required = (!is_required.is_null()).then(|| is_required.is_truthy());
        let prepare = listener(move |event| {
            let fields = event.get_data();
            if let Value::Array(list) = fields {
                let list = list.values().filter_map(Value::as_object).cloned();
                let defined = defined_fields(list.collect(), is_required)?;
                let defined = defined
                    .into_iter()
                    .map(|(name, field)| (Key::from(name.as_str()), Value::Object(field)));
                let defined: PhpArray = defined.collect();
                return event.set_data(defined.into());
            }
            if !matches!(fields, Value::Object(_)) {
                return Ok(());
            }
            let all = collection_items(fields)?;
            for field in &all {
                let field = Value::Object(field.clone());
                run_now(collection_object::remove_element(fields, &field))?;
            }
            for (name, field) in defined_fields(all, is_required)? {
                run_now(collection_object::set(
                    fields,
                    Key::from(name.as_str()),
                    Value::Object(field),
                ))?;
            }
            Ok(())
        });
        // Before the listener that adds the fields.
        builder.add_event_listener(form_events::PRE_SET_DATA, prepare, 100)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, "fields_required", &["null", "bool"], Value::Null)?;
        set_defaults(
            resolver,
            [
                ("entry_type", META_FIELD_TYPE.into()),
                ("entry_options", php_array!["label" => false].into()),
                ("allow_add", false.into()),
                ("allow_delete", false.into()),
                ("label", false.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `EntityMetaDefinitionType`: one field. The definition of the field gives
/// the type of its value.
#[derive(Debug)]
struct MetaFieldType;

/// Adds the value of a field to its form.
fn add_field_value(form: &FormRef, field: &Object) -> Result<(), Error> {
    let property = |name| read(field, name);
    let mut attributes = php_array!["data-name" => own_field::name(field)?, "class" => ""];
    let mut own_options = match property("options")? {
        Value::Array(options) => options,
        _ => PhpArray::new(),
    };
    if let Some(Value::Array(own)) = own_options.get(&Key::from("attr")).cloned() {
        for (name, value) in &own {
            attributes.insert(name.clone(), value.clone());
        }
        own_options.remove(&Key::from("attr"));
    }
    let is_required = property("required")?.is_truthy();
    let mut constraints = match property("constraints")? {
        Value::Array(constraints) => constraints,
        _ => PhpArray::new(),
    };
    if is_required {
        // Else a user can remove the field from the page and send the form.
        let rule = Arc::new(NotNull::new(None, Common::default()));
        let Value::Array(rule) = ConstraintObject::list(&[rule]) else {
            return Ok(());
        };
        constraints = PhpArray::list(constraints.values().chain(rule.values()).cloned());
    }
    let mut options = php_array![
        "label" => own_field::label(field)?,
        "constraints" => constraints,
        "required" => is_required,
        "attr" => attributes,
        "row_attr" => php_array!["class" => "p-0"],
    ];
    for (name, value) in &own_options {
        options.insert(name.clone(), value.clone());
    }
    let class = text(&property("type")?);
    form.add("value".into(), class.as_deref(), &options)
}

impl FormTypeInterface for MetaFieldType {
    fn class(&self) -> &'static str {
        META_FIELD_TYPE
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let add = listener(|event| match event.get_data() {
            Value::Object(field) => add_field_value(event.get_form(), field),
            _ => Ok(()),
        });
        builder.add_event_listener(form_events::PRE_SET_DATA, add, 0)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(resolver, [("data_class", META_FIELD.into())])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A type that only has other default values than its parent.
#[derive(Debug)]
pub(super) struct SimpleType {
    pub(super) class: &'static str,
    pub(super) parent: &'static str,
    pub(super) defaults: fn() -> PhpArray,
}

/// `TimesheetBillableType`.
fn billable_defaults() -> PhpArray {
    let choices = php_array![
        "automatic" => BillableMode::Automatic.name(),
        "yes" => BillableMode::Yes.name(),
        "no" => BillableMode::No.name(),
    ];
    php_array!["label" => "billable", "choices" => choices]
}

/// `YesNoType`.
fn yes_no_defaults() -> PhpArray {
    let false_values = PhpArray::list([
        Value::Null,
        Value::Int(0),
        Value::Bool(false),
        Value::from("false"),
        Value::from(""),
        Value::from("0"),
    ]);
    php_array![
        "value" => true,
        "false_values" => false_values,
        "required" => false,
        "label_attr" => php_array!["class" => "checkbox-switch"],
    ]
}

impl FormTypeInterface for SimpleType {
    fn class(&self) -> &'static str {
        self.class
    }

    fn get_parent(&self) -> Option<String> {
        Some(self.parent.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        for (name, value) in &(self.defaults)() {
            let name = String::from_utf8_lossy(&name.bytes()).into_owned();
            set_defaults(resolver, [(&name, value.clone().into())])?;
        }
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `DurationType`: the parse mode `integer_minutes` tells the script of the
/// page that a whole number from 10 has minutes.
#[derive(Debug)]
struct DurationType;

/// `Constraints\Duration`.
fn duration_constraint() -> Result<Regex, Error> {
    let options = RegexOptions {
        pattern: Some(duration::regular_expression()),
        ..RegexOptions::default()
    };
    Regex::new(options).map_err(|error| Error::php(error.to_thrown()))
}

/// The seconds in the text of a field (`DurationStringToSecondsTransformer`).
fn read_duration(value: &Value) -> Result<Value, Error> {
    let Some(text) = text(value) else {
        return Ok(Value::Null);
    };
    if text.is_empty() {
        return Ok(Value::Int(0));
    }
    let error = |message| Thrown::new("LogicException", message, 0);
    let expression = Pcre::new(duration::regular_expression().as_bytes());
    let expression = expression.map_err(|cause| error(cause.to_string()))?;
    let is_match = expression.is_match(text.as_bytes());
    let is_match = is_match.map_err(|cause| error(cause.to_string()))?;
    if !is_match {
        let message = "Invalid duration format given";
        return Err(Error::transformation_failed(message));
    }
    let seconds = duration::parse(&text);
    let error = || Error::transformation_failed("Maximum duration exceeded.");
    seconds.map(Value::Int).ok_or_else(error)
}

/// The text of a number of seconds.
fn write_duration(value: &Value) -> Value {
    match value {
        Value::Int(seconds) => Value::from(duration::format(*seconds)),
        Value::Float(_) => Value::from(duration::format(to_int(value))),
        Value::String(number) if is_numeric(number) => Value::from(duration::format(to_int(value))),
        _ => Value::Null,
    }
}

/// The durations in the menu of a field.
fn duration_presets(options: &PhpArray) -> Option<PhpArray> {
    let number = |name| Some(option(options, name)).filter(|value| !value.is_null());
    let (step, hours) = (number("preset_minutes")?, number("preset_hours")?);
    let (step, hours) = (to_int(&step), to_int(&hours).min(LONGEST_PRESET));
    if step < 1 || hours < 1 {
        return None;
    }
    let presets = (1..=hours * 60 / step).map(|index| duration::format(index * step * 60));
    Some(PhpArray::list(presets.map(Value::from)))
}

impl FormTypeInterface for DurationType {
    fn class(&self) -> &'static str {
        DURATION_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(text_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let constraints = ConstraintObject::list(&[Arc::new(duration_constraint()?)]);
        set_defaults(
            resolver,
            [
                ("label", "duration".into()),
                ("constraints", constraints.into()),
                ("preset_hours", Value::Null.into()),
                ("preset_minutes", Value::Null.into()),
                ("icon", "duration".into()),
                ("parse_mode", "default".into()),
            ],
        )
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let transformer =
            CallbackTransformer::new(|value| Ok(write_duration(value)), read_duration);
        builder.add_model_transformer(Arc::new(transformer), false)
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, options: &PhpArray) -> Result<(), Error> {
        let mut class = "duration-input".to_owned();
        // An empty class of the field also adds its space.
        if let Value::Array(attributes) = view.var("attr")
            && attributes
                .get(&"class".into())
                .is_some_and(|own| !own.is_null())
        {
            let own = text_option(&attributes, "class");
            class = format!("{class} {own}");
        }
        let pattern = duration_constraint()?.get_html_pattern();
        merge_attributes(
            view,
            [
                ("class", Value::from(class)),
                ("autocomplete", Value::from("off")),
                ("data-duration-mode", option(options, "parse_mode")),
                ("pattern", pattern.map_or(Value::Null, Value::from)),
            ],
        );
        view.set_var("toggle", Value::Bool(false));
        if let Some(presets) = duration_presets(options) {
            view.set_var("duration_presets", Value::Array(presets));
        }
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The option `force_time`: "start" and "end" are the first and the last second
/// of the day, and another text changes the date as `modify()` does.
fn with_time(value: &Value, time: &str) -> Result<Value, Thrown> {
    let Some(date) = date_of(value) else {
        return Ok(value.clone());
    };
    let date = match time {
        "start" => date.set_time(0, 0, 0, 0),
        "end" => date.set_time(23, 59, 59, 0),
        change => date.modify(change),
    };
    date.map(DateTime::object).map_err(|error| thrown(&error))
}

/// `DatePickerType`: a day in the format of the user.
struct DatePickerType(Arc<FormContext>);

impl FormTypeInterface for DatePickerType {
    fn class(&self) -> &'static str {
        DATE_PICKER_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(date_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let format = format::for_form(locales::date_format(&self.0.locale));
        let timezone = self.0.timezone.as_str();
        set_defaults(
            resolver,
            [
                ("label", "date".into()),
                ("widget", "single_text".into()),
                ("html5", false.into()),
                ("format", format.into()),
                ("model_timezone", timezone.into()),
                ("view_timezone", timezone.into()),
            ],
        )?;
        define(resolver, "force_time", &["null", "string"], Value::Null)?;
        let types = ["null", "string", "DateTimeInterface"];
        define(resolver, "min_day", &types, Value::Null)?;
        define(resolver, "max_day", &types, Value::Null)
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        // A project keeps the time zone of its dates, which can be another one
        // than that of the user. Symfony 6 only gives a deprecation for this,
        // and later versions refuse the date.
        let timezone = text_option(options, "model_timezone");
        let zone = DateTimeZone::new(&timezone).map_err(|error| thrown(&error))?;
        let convert = listener(move |event| match date_of(event.get_data()) {
            Some(date) if date.get_timezone().get_name() != zone.get_name() => {
                event.set_data(DateTime::object(date.set_timezone(&zone)))
            }
            _ => Ok(()),
        });
        builder.add_event_listener(form_events::PRE_SET_DATA, convert, 0)?;

        let time = text_option(options, "force_time");
        if time.is_empty() {
            return Ok(());
        }
        let transformer = CallbackTransformer::new(
            |value| Ok(value.clone()),
            move |value| Ok(with_time(value, &time)?),
        );
        builder.add_model_transformer(Arc::new(transformer), false)
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, options: &PhpArray) -> Result<(), Error> {
        for (attribute, name) in [("min", "min_day"), ("max", "max_day")] {
            let day = option(options, name);
            if !day.is_null() {
                let date = date_of(&day);
                let day = date.map_or(day, |date| date.format("Y-m-d").into());
                merge_attributes(view, [(attribute, day)]);
            }
        }
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `DayPickerType`: a day in the format of HTML 5, for a browser or a script.
struct DayPickerType(Arc<FormContext>);

impl FormTypeInterface for DayPickerType {
    fn class(&self) -> &'static str {
        DAY_PICKER_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(date_type::CLASS.to_owned())
    }

    fn get_block_prefix(&self) -> String {
        "day".to_owned()
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let timezone = self.0.timezone.as_str();
        set_defaults(
            resolver,
            [
                ("label", "date".into()),
                ("widget", "single_text".into()),
                ("html5", true.into()),
                ("format", date_type::HTML5_FORMAT.into()),
                ("model_timezone", timezone.into()),
                ("view_timezone", timezone.into()),
                ("datepicker", false.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `TimePickerType`: a time of a day. Its data is a date with this time.
struct TimePickerType(Arc<FormContext>);

impl TimePickerType {
    /// The format for the page. A locale only selects one of two.
    fn time_format(&self) -> &'static str {
        if locales::is_24_hour(&self.0.locale) {
            "HH:mm"
        } else {
            "h:mm a"
        }
    }
}

/// The date of a text.
fn read_time(format: &str, zone: &DateTimeZone, value: &Value) -> Result<Value, Error> {
    let Some(text) = text(value) else {
        return Ok(Value::Null);
    };
    let date = DateTimeImmutable::create_from_format(format, &text, Some(zone));
    date.map(DateTime::object)
        .map_err(|_| Error::transformation_failed("Invalid time format"))
}

/// The time of the two parts of a `DateTimePickerType`.
fn time_of_parts(parts: &PhpArray, zone: &DateTimeZone) -> Option<DateTimeImmutable> {
    let part = |name: &str| {
        let part = parts.get(&Key::from(name));
        let part = part.filter(|part| !part.is_null() && !part.identical(&"".into()))?;
        let is_number = part.to_php_string();
        let is_number = is_number.is_some_and(|text| is_numeric(text.as_bytes()));
        Some(if is_number { to_int(part) } else { 0 })
    };
    let (hour, minute) = (part("hour")?, part("minute")?);
    let now = DateTimeImmutable::now().set_timezone(zone);
    now.set_time(hour, minute, 0, 0).ok()
}

/// The two parts of a time.
fn parts_of_time(time: &Value) -> Value {
    date_of(time).map_or(Value::Null, |time| {
        php_array!["hour" => time.format("H"), "minute" => time.format("i")].into()
    })
}

impl FormTypeInterface for TimePickerType {
    fn class(&self) -> &'static str {
        TIME_PICKER_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(text_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let timezone = self.0.timezone.as_str();
        set_defaults(
            resolver,
            [
                ("model_timezone", timezone.into()),
                ("view_timezone", timezone.into()),
                ("block_prefix", "time".into()),
                ("input", "string".into()),
            ],
        )
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let format = format::for_form(self.time_format());
        let zone = DateTimeZone::new(&text_option(options, "model_timezone"));
        let zone = zone.map_err(|error| thrown(&error))?;
        let write_format = format.clone();
        let write_zone = zone.clone();
        let has_parts = text_option(options, "input") == "array";
        let transformer = CallbackTransformer::new(
            move |value| {
                let time = match value {
                    Value::Array(parts) if has_parts => time_of_parts(parts, &write_zone),
                    value => date_of(value),
                };
                let time = time.map(|date| date.format(&write_format));
                Ok(time.map_or(Value::Null, Value::from))
            },
            move |value| {
                let time = read_time(&format, &zone, value)?;
                Ok(if has_parts {
                    parts_of_time(&time)
                } else {
                    time
                })
            },
        );
        builder.add_model_transformer(Arc::new(transformer), false)
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, _: &PhpArray) -> Result<(), Error> {
        let format = self.time_format();
        view.set_var("format", Value::from(format::for_form(format)));
        view.set_var("time_format", Value::from(format));
        view.set_var("js_format", Value::from(format::for_javascript(format)));
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `TagsInputType`: the names of tags with commas. An unknown name is left
/// out.
struct TagsInputType(Arc<FormContext>);

/// The most characters of the name of a new tag.
const LONGEST_TAG: usize = 100;

/// `TagArrayToStringTransformer::transform()`.
fn write_tags(tags: &Value) -> Result<Value, Error> {
    let Value::Array(tags) = tags else {
        return Ok(Value::from(""));
    };
    let mut names = Vec::new();
    for tag in tags.values() {
        names.push(match tag {
            Value::Object(tag) => read_text(tag, "name")?,
            tag => text(tag).unwrap_or_default(),
        });
    }
    Ok(Value::from(names.join(",")))
}

/// `TagArrayToStringTransformer::reverseTransform()`.
fn read_tags(
    database: &RequestDatabase,
    allow_create: bool,
    value: &Value,
) -> Result<Value, Error> {
    let names = match value {
        Value::Array(names) => names.values().cloned().collect(),
        value => tag_names(&value.to_php_string().unwrap_or_default()),
    };
    let manager = database.manager()?;
    let mut tags = Vec::new();
    for name in &names {
        let name = text(name).unwrap_or_default();
        let name = name.trim();
        if let Some(id) = tag::id_by_name(database, &Value::from(name))? {
            let known = run_now(manager.find(TAG, id))?;
            tags.extend(known.map(Value::Object));
        } else if allow_create && !name.is_empty() {
            let name: String = name.chars().take(LONGEST_TAG).collect();
            tags.push(Value::Object(tag::create(database, &name)?));
        }
    }
    Ok(Value::Array(PhpArray::list(tags)))
}

impl FormTypeInterface for TagsInputType {
    fn class(&self) -> &'static str {
        TAGS_INPUT_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(text_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, "allow_create", &["bool"], false)?;
        set_defaults(resolver, [("label", DefaultValue::from("tag"))])
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let database = Arc::clone(&self.0.database);
        let allow_create = is_on(options, "allow_create");
        let names = CallbackTransformer::new(write_tags, move |value| {
            read_tags(&database, allow_create, value)
        });
        builder.add_model_transformer(Arc::new(CollectionToArrayTransformer), true)?;
        builder.add_model_transformer(Arc::new(names), true)
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, options: &PhpArray) -> Result<(), Error> {
        let url = self
            .0
            .router
            .generate(
                b"get_tags_full",
                PhpArray::new(),
                ReferenceType::AbsolutePath,
            )
            .map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))?;
        merge_attributes(
            view,
            [
                ("data-autocomplete-url", Value::from(url)),
                ("data-minimum-character", Value::Int(3)),
                ("class", Value::from("form-select")),
                ("autocomplete", Value::from("off")),
                ("data-form-widget", Value::from("tags")),
                ("data-renderer", Value::from("color")),
            ],
        );
        if is_on(options, "allow_create") {
            merge_attributes(view, [("data-create", Value::from("post_tag"))]);
        }
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
