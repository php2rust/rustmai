//! `src/Form/UserContractType.php` and `src/Form/Model/UserContractModel.php`:
//! the time that a user has to work.

use std::any::Any;

use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::choice_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_form::form_view::FormViewRef;
use symfony_options_resolver::OptionsResolver;

use super::multi_update::values;
use super::set_defaults;
use crate::doctrine::entity::text;
use crate::twig::object::view_object;
use crate::user::entity::{WORK_CONTRACT_TYPE, contract_mode, set_preference};
use crate::user::{User, half_days, preference_of};
use crate::working_time::mode::{Field, WorkingTimeMode, modes};

/// `UserContractType::class`.
pub const USER_CONTRACT_TYPE: &str = "App\\Form\\UserContractType";
/// The field with the kind of contract.
const MODE: &str = "workContractMode";
/// The field with the vacation days of a year.
const HOLIDAYS: &str = "holidaysPerYear";
/// The fields and the preferences of the public holidays and of the first and
/// the last day of the contract.
const HOLIDAY_GROUP: (&str, &str) = ("publicHolidayGroup", "public_holiday_group");
const DAYS: [(&str, &str); 2] = [
    ("workStartingDay", "work_start_day"),
    ("lastWorkingDay", "work_last_day"),
];

/// `UserContractType`.
pub(super) struct UserContractType;

fn fields() -> impl Iterator<Item = &'static Field> {
    modes().iter().flat_map(|mode| mode.fields())
}

/// `new UserContractModel($user)`: the preferences that the form changes.
///
/// # Errors
///
/// What the database reports.
pub fn model(user: &Object) -> Result<Value, Thrown> {
    let mut values = php_array![MODE => contract_mode(user)?];
    for field in fields() {
        let seconds = preference_of(user, field.preference)?;
        let seconds = to_int(&seconds.map_or(Value::Null, Value::from));
        values.insert(field.name, seconds.into());
    }
    // The form of Kimai does not show these, but a plugin can add their fields.
    let account = User::from_entity(user)?;
    values.insert(HOLIDAYS, account.holidays_per_year().into());
    let group = preference_of(user, HOLIDAY_GROUP.1)?;
    values.insert(HOLIDAY_GROUP.0, group.map_or(Value::Null, Value::from));
    for (name, preference) in DAYS {
        let day = account.preference_date(preference)?;
        values.insert(name, day.map_or(Value::Null, DateTime::object));
    }
    Ok(StdClass::object(values))
}

/// Gives the values that the user changed in the form to the user. A
/// preference that is not stored stays so if its value is the same.
///
/// # Errors
///
/// The kind of contract is missing, or what the database reports.
pub fn update(user: &Object, sent: &Value) -> Result<(), Thrown> {
    let (before, sent) = (values(&model(user)?), values(sent));
    let changed = |name: &str| {
        let [before, sent] = [&before, &sent].map(|values| values.get(&Key::from(name)));
        let sent = sent.and_then(text);
        (sent != before.and_then(text)).then_some(sent)
    };
    if let Some(mode) = changed(MODE) {
        let mode = mode.ok_or_else(|| {
            let message = "Expected argument of type \"string\", \"null\" given";
            Thrown::new("TypeError", message, 0)
        })?;
        set_preference(user, WORK_CONTRACT_TYPE, Some(&mode))?;
    }
    for field in fields() {
        if let Some(value) = changed(field.name) {
            set_preference(
                user,
                field.preference,
                Some(value.as_deref().unwrap_or("0")),
            )?;
        }
    }
    if let Some(days) = changed(HOLIDAYS) {
        let days = days.map_or(0.0, |days| half_days(&days));
        set_preference(user, "holidays", Some(&days.to_string()))?;
    }
    let (name, preference) = HOLIDAY_GROUP;
    if let Some(group) = changed(name) {
        set_preference(user, preference, group.as_deref())?;
    }
    for (name, preference) in DAYS {
        let day = |values: &PhpArray| {
            let day = values.get(&Key::from(name)).and_then(date_of);
            day.map(|day| day.format("Y-m-d"))
        };
        let new = day(&sent);
        if new != day(&before) {
            set_preference(user, preference, new.as_deref())?;
        }
    }
    Ok(())
}

/// A kind of contract for the template.
fn mode_object(mode: &dyn WorkingTimeMode) -> Value {
    let fields = mode.fields().iter().map(|field| field.name.into());
    view_object(
        "App\\WorkingTime\\Mode\\WorkingTimeMode",
        [
            ("getId", mode.id().into()),
            ("getFormFields", PhpArray::list(fields).into()),
        ],
    )
}

impl FormTypeInterface for UserContractType {
    fn class(&self) -> &'static str {
        USER_CONTRACT_TYPE
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, _: &PhpArray) -> Result<(), Error> {
        let modes = modes().iter().map(|mode| mode_object(&**mode));
        view.set_var("workContractModes", PhpArray::list(modes).into());
        Ok(())
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let mut sorted: Vec<_> = modes().iter().collect();
        sorted.sort_by_key(|mode| mode.order());
        if sorted.len() > 1 {
            let choices = sorted
                .iter()
                .map(|mode| (mode.name(), Value::from(mode.id())));
            let options = php_array![
                "label" => "work_hours_mode",
                "choices" => PhpArray::from_iter(choices),
            ];
            builder.add(MODE.into(), Some(choice_type::CLASS), options)?;
        }
        for mode in sorted {
            mode.build_form(builder)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("data_class", StdClass::CLASS.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "edit_user_contract".into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
