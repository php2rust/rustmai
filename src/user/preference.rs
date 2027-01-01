//! `src/Entity/UserPreference.php`, `src/EventSubscriber/UserPreferenceSubscriber.php`
//! and `WorkContractPreferenceSubscriber.php`: the settings of a user, and how
//! a form shows each of them.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::{construct, method, register_method, void_method};
use symfony_form::extension::core::types::{checkbox_type, integer_type, money_type, number_type};
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::choice::{Choice, ChoiceOptions};
use symfony_validator::constraints::date::Date;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::constraints::timezone::{Timezone, TimezoneOptions};
use symfony_validator::exception::Error;
use symfony_validator::validator::ConstraintObject;

use super::entity::{WORK_CONTRACT_TYPE, preference};
use super::service::{WORK_CONTRACT, add_default_preferences, add_missing_preference};
use crate::configuration::SystemConfiguration;
use crate::doctrine::entity::{read, read_text, text, write};
use crate::doctrine::mapping::USER_PREFERENCE;
use crate::doctrine::methods::getter;
use crate::form::entity::{TIMEZONE_TYPE, USER_LANGUAGE_TYPE, USER_LOCALE_TYPE};
use crate::form::fields::YES_NO_TYPE;
use crate::form::preferences::{
    FAVORITE_MENU_TYPE, FIRST_WEEKDAY_TYPE, FIRST_WEEKDAYS, INITIAL_VIEW_TYPE, SKIN_TYPE, SKINS,
};
use crate::form::toolbar::calendar::{CALENDAR_VIEW_TYPE, CALENDAR_VIEWS};
use crate::locales;
use crate::own_field::Location;
use crate::plugin::plugins;
use crate::working_time::mode::{LONGEST_DAY, modes};

/// The longest name of a page, and of a list of pages.
const LONGEST_VIEW: i64 = 150;

/// `getValue()`: the type of the field gives the type of the value.
///
/// # Errors
///
/// The object is no preference.
pub fn value(preference: &Object) -> Result<Value, Thrown> {
    let value = read(preference, "value")?;
    Ok(match field_type(preference)?.as_deref() {
        Some(YES_NO_TYPE | checkbox_type::CLASS) => value.is_truthy().into(),
        Some(integer_type::CLASS) => to_int(&value).into(),
        Some(number_type::CLASS) => to_float(&value).into(),
        _ => value,
    })
}

/// `setValue($value)`: an unchecked box is `0`, because the database cannot
/// find an empty text.
///
/// # Errors
///
/// What the database reports.
pub fn set_value(preference: &Object, value: &Value) -> Result<(), Thrown> {
    let is_scalar = !matches!(value, Value::Null | Value::Array(_) | Value::Object(_));
    let is_box = matches!(
        field_type(preference)?.as_deref(),
        Some(YES_NO_TYPE | checkbox_type::CLASS)
    );
    let text = value.to_php_string();
    if is_box {
        let is_checked = is_scalar && text.is_some_and(|text| !text.is_empty());
        return write(
            preference,
            "value",
            if is_checked { "1" } else { "0" }.into(),
        );
    }
    if value.is_null() {
        return write(preference, "value", Value::Null);
    }
    if is_scalar {
        return write(preference, "value", text.map_or(Value::Null, Value::String));
    }
    Ok(())
}

/// `getType()`.
fn field_type(preference: &Object) -> Result<Option<String>, Thrown> {
    let name = read(preference, "type")?.to_php_string();
    Ok(name
        .filter(|name| !name.is_empty())
        .map(|name| name.to_string_lossy().into_owned()))
}

/// Declares the methods, one time for the process.
pub(super) fn register() {
    for (name, property) in [
        ("getName", "name"),
        ("getUser", "user"),
        ("getType", "type"),
        ("isEnabled", "enabled"),
        ("getConstraints", "constraints"),
        ("getOptions", "options"),
        ("getOrder", "order"),
        ("getSection", "section"),
    ] {
        getter(USER_PREFERENCE, name, property);
    }
    let get_label = method(|this, _| label(this).map(Value::from));
    register_method(USER_PREFERENCE, "getLabel", get_label);
    register_method(USER_PREFERENCE, "getValue", method(|this, _| value(this)));
    let set = void_method(|this, call| set_value(this, &call.argument(0)));
    register_method(USER_PREFERENCE, "setValue", set);
}

/// `getLabel()`.
///
/// # Errors
///
/// The object is no preference.
pub fn label(preference: &Object) -> Result<String, Thrown> {
    let options = read(preference, "options")?;
    let options = options.as_array();
    let label = options.and_then(|options| options.get(&Key::from("label")).and_then(text));
    label.map_or_else(|| read_text(preference, "name"), Ok)
}

/// `UserPreferenceDisplayEvent`: the preferences that plugins show in a list
/// or in a file.
///
/// # Errors
///
/// What a plugin reports.
pub fn columns(location: Location) -> Result<Vec<Object>, Thrown> {
    let mut columns = Vec::new();
    for plugin in plugins() {
        let fields = plugin.preference_columns(location);
        for field in fields.map_err(|error| error.to_thrown())? {
            let column = construct(USER_PREFERENCE, &[field.name.into(), Value::Null])?;
            write(&column, "type", field.class.into())?;
            write(&column, "options", field.options.into())?;
            columns.push(column);
        }
    }
    Ok(columns)
}

/// Gives the preferences of a user the types of the columns. The type of a
/// number, for example, makes a zero from an empty value.
///
/// # Errors
///
/// What the database reports.
pub(crate) fn add_types(user: &Object, columns: &[Object]) -> Result<(), Thrown> {
    for column in columns {
        if let Some(preference) = preference(user, &read_text(column, "name")?)? {
            write(&preference, "type", read(column, "type")?)?;
        }
    }
    Ok(())
}

/// `setPreferences($preferences)`: takes the values, and never removes a
/// preference.
pub(super) fn merge(user: &Object, preferences: &[Object]) -> Result<(), Thrown> {
    for changed in preferences {
        let name = read(changed, "name")?.to_php_string().unwrap_or_default();
        if let Some(stored) = preference(user, &name.to_string_lossy())? {
            set_value(&stored, &value(changed)?)?;
        }
    }
    Ok(())
}

/// How the form shows a preference.
pub struct Field {
    pub name: &'static str,
    /// The part of the page, such as `behaviour`.
    pub section: &'static str,
    pub order: i64,
    /// The form type.
    pub class: &'static str,
    pub options: PhpArray,
    pub constraints: Vec<Arc<dyn Constraint>>,
    /// If the form shows the field.
    pub is_enabled: bool,
}

/// If the signed-in user can change a part of the preferences.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Right {
    Granted,
    Denied,
}

impl From<bool> for Right {
    fn from(is_granted: bool) -> Self {
        if is_granted {
            Self::Granted
        } else {
            Self::Denied
        }
    }
}

/// `new NotBlank()` and one more constraint.
fn required_value(constraint: Arc<dyn Constraint>) -> Vec<Arc<dyn Constraint>> {
    let not_blank = NotBlank::new(NotBlankOptions::default());
    vec![Arc::new(not_blank), constraint]
}

/// `new Choice(choices: $values)`.
fn one_of(values: impl IntoIterator<Item = &'static str>) -> Arc<dyn Constraint> {
    let values = values.into_iter().map(Value::from);
    Arc::new(Choice::new(ChoiceOptions {
        choices: Some(PhpArray::list(values)),
        ..ChoiceOptions::default()
    }))
}

/// The two rates.
fn rate_fields(currency: Option<&str>) -> Result<[Field; 2], Error> {
    let field = |name, order, label: &str| {
        let mut options = php_array!["label" => label];
        if let Some(currency) = currency {
            options.insert("currency", currency.into());
        }
        let range = Range::new(RangeOptions {
            min: Value::Int(0),
            ..RangeOptions::default()
        })?;
        Ok::<_, Error>(Field {
            name,
            section: "rate",
            order,
            class: money_type::CLASS,
            options,
            constraints: vec![Arc::new(range)],
            is_enabled: true,
        })
    };
    let mut internal = field("internal_rate", 101, "internalRate")?;
    internal.options.insert("required", false.into());
    Ok([field("hourly_rate", 100, "hourlyRate")?, internal])
}

/// The fields for the language, the time zone and the look.
fn look_fields() -> Result<Vec<Field>, Error> {
    let timezone = Timezone::new(TimezoneOptions::default())?;
    let fields: [(_, _, _, _, Arc<dyn Constraint>); 5] = [
        ("timezone", "locale", 200, TIMEZONE_TYPE, Arc::new(timezone)),
        (
            "language",
            "locale",
            250,
            USER_LANGUAGE_TYPE,
            one_of(locales::translated().iter().copied()),
        ),
        (
            "locale",
            "locale",
            250,
            USER_LOCALE_TYPE,
            one_of(locales::all()),
        ),
        (
            "first_weekday",
            "locale",
            300,
            FIRST_WEEKDAY_TYPE,
            one_of(FIRST_WEEKDAYS.map(|(_, value)| value)),
        ),
        (
            "skin",
            "theme",
            400,
            SKIN_TYPE,
            one_of(SKINS.map(|(_, value)| value)),
        ),
    ];
    let fields = fields.into_iter();
    let fields = fields.map(|(name, section, order, class, constraint)| Field {
        name,
        section,
        order,
        class,
        options: PhpArray::new(),
        constraints: required_value(constraint),
        is_enabled: true,
    });
    Ok(fields.collect())
}

/// The fields for the pages, and those that are on or off.
fn behaviour_fields(menu: impl Fn(&[&str]) -> PhpArray) -> Result<Vec<Field>, Error> {
    let length = || {
        Length::new(LengthOptions {
            max: Some(LONGEST_VIEW),
            ..LengthOptions::default()
        })
        .map(|length| Arc::new(length) as Arc<dyn Constraint>)
    };
    let switch = |name, section, order| Field {
        name,
        section,
        order,
        class: YES_NO_TYPE,
        options: PhpArray::new(),
        constraints: Vec::new(),
        is_enabled: true,
    };
    let favorites = php_array![
        "required" => false,
        "choices" => menu(&["favorites", "dashboard"]),
    ];
    Ok(vec![
        switch("update_browser_title", "theme", 550),
        Field {
            name: "calendar_initial_view",
            section: "behaviour",
            order: 600,
            class: CALENDAR_VIEW_TYPE,
            options: PhpArray::new(),
            constraints: required_value(one_of(CALENDAR_VIEWS.map(|(_, value)| value))),
            is_enabled: true,
        },
        Field {
            name: "login_initial_view",
            section: "behaviour",
            order: 700,
            class: INITIAL_VIEW_TYPE,
            options: php_array!["choices" => menu(&[])],
            constraints: required_value(length()?),
            is_enabled: true,
        },
        Field {
            name: "favorite_routes",
            section: "behaviour",
            order: 710,
            class: FAVORITE_MENU_TYPE,
            options: favorites,
            constraints: vec![length()?],
            is_enabled: true,
        },
        switch("daily_stats", "behaviour", 800),
        switch("export_decimal", "behaviour", 900),
    ])
}

/// `registerUserPreferences($user)` of `WorkContractPreferenceSubscriber`: the
/// user gets the preferences for the contract. `right` is the permission
/// `contract`.
///
/// # Errors
///
/// What the database reports.
pub fn prepare_contract(user: &Object, right: Right) -> Result<(), Error> {
    let range = |max| {
        Range::new(RangeOptions {
            min: Value::Int(0),
            max,
            ..RangeOptions::default()
        })
    };
    let hours: Arc<dyn Constraint> = Arc::new(range(Value::Int(LONGEST_DAY))?);
    let holidays: Arc<dyn Constraint> = Arc::new(range(Value::Null)?);
    let group = Length::new(LengthOptions {
        max: Some(250),
        ..LengthOptions::default()
    })?;
    let group: Arc<dyn Constraint> = Arc::new(group);
    let day: Arc<dyn Constraint> = Arc::new(Date::new(None, Common::default()));
    for (name, value) in WORK_CONTRACT {
        let constraints = match name {
            WORK_CONTRACT_TYPE => required_value(one_of(modes().iter().map(|mode| mode.id()))),
            "holidays" => vec![Arc::clone(&holidays)],
            "public_holiday_group" => vec![Arc::clone(&group)],
            "work_start_day" | "work_last_day" => vec![Arc::clone(&day)],
            _ => vec![Arc::clone(&hours)],
        };
        add_missing_preference(user, name, value)?;
        if let Some(preference) = preference(user, name)? {
            write(&preference, "enabled", (right == Right::Granted).into())?;
            let constraints = ConstraintObject::list(&constraints);
            write(&preference, "constraints", constraints)?;
        }
    }
    Ok(())
}

/// `PrepareUserEvent($user)`: the user gets all preferences but those for the
/// contract, and each one gets its field. `rates` is the permission
/// `hourly-rate`, and `menu` gives the pages of the main menu without some
/// items. `added` has the fields of the plugins.
///
/// # Errors
///
/// What the database reports.
pub fn prepare(
    configuration: &SystemConfiguration,
    user: &Object,
    rates: Right,
    menu: impl Fn(&[&str]) -> PhpArray,
    added: Vec<Field>,
) -> Result<(), Error> {
    add_default_preferences(configuration, user)?;
    for field in &added {
        add_missing_preference(user, field.name, None)?;
    }

    let can_edit_rates = rates == Right::Granted;
    let currency = can_edit_rates.then(|| configuration.default_currency());
    let rates = rate_fields(currency.as_deref())?;
    let others = look_fields()?.into_iter().chain(behaviour_fields(menu)?);
    for field in rates.into_iter().chain(others).chain(added) {
        let Some(preference) = preference(user, field.name)? else {
            continue;
        };
        let is_enabled = field.is_enabled && (field.section != "rate" || can_edit_rates);
        let constraints = ConstraintObject::list(&field.constraints);
        for (property, value) in [
            ("type", field.class.into()),
            ("enabled", is_enabled.into()),
            ("constraints", constraints),
            ("options", field.options.into()),
            ("order", field.order.into()),
            ("section", field.section.into()),
        ] {
            write(&preference, property, value)?;
        }
    }
    Ok(())
}
