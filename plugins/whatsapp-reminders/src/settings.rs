//! `EventSubscriber/SettingsSubscriber.php`,
//! `DependencyInjection/WhatsappRemindersExtension.php` and
//! `Form/SecretType.php`.

use std::any::Any;

use kimai_rs::doctrine::entity::text;
use kimai_rs::form::setting::WEEK_DAYS_TYPE;
use kimai_rs::system_setting::{Section, Setting};
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, integer_type, password_type, text_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_event::listener;
use symfony_form::form_events;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_form::form_view::FormViewRef;
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::constraints::regex::{Regex, RegexOptions};
use symfony_validator::exception::Error as ValidatorError;

pub(crate) const PROVIDER: &str = "whatsapp_reminders.provider";
pub(crate) const TOKEN: &str = "whatsapp_reminders.token";
pub(crate) const PHONE_NUMBER_ID: &str = "whatsapp_reminders.phone_number_id";
pub(crate) const TEMPLATE: &str = "whatsapp_reminders.template";
pub(crate) const LANGUAGE: &str = "whatsapp_reminders.template_language";
pub(crate) const TIMER_HOURS: &str = "whatsapp_reminders.timer_hours";
pub(crate) const DAY_HOUR: &str = "whatsapp_reminders.day_hour";
pub(crate) const WEEKDAYS: &str = "whatsapp_reminders.weekdays";
pub(crate) const ARABYBOT: &str = "arabybot";
const META: &str = "meta";
/// `SecretType::class`.
const SECRET_TYPE: &str = "KimaiPlugin\\WhatsappRemindersBundle\\Form\\SecretType";

/// The settings before a user changes them.
pub(crate) fn defaults() -> Vec<(&'static str, Value)> {
    vec![
        (PROVIDER, META.into()),
        (TOKEN, "".into()),
        (PHONE_NUMBER_ID, "".into()),
        (TEMPLATE, "kimai_reminder".into()),
        (LANGUAGE, "en".into()),
        (TIMER_HOURS, 10.into()),
        (DAY_HOUR, 9.into()),
        (WEEKDAYS, "monday,tuesday,wednesday,thursday,friday".into()),
    ]
}

/// `field($name, $type)`.
fn field(name: &'static str, class: &'static str) -> Setting {
    Setting::new(name, class)
        .message(name)
        .option("help", format!("{name}_help"))
}

fn pattern(pattern: &str) -> Result<Regex, ValidatorError> {
    Regex::new(RegexOptions {
        pattern: Some(pattern.to_owned()),
        ..RegexOptions::default()
    })
}

fn range(minimum: i64, maximum: i64) -> Result<Range, ValidatorError> {
    Range::new(RangeOptions {
        min: minimum.into(),
        max: maximum.into(),
        ..RangeOptions::default()
    })
}

/// `onSettings($event)`.
pub(crate) fn section() -> Result<Section, ValidatorError> {
    let providers = php_array!["Meta (WhatsApp Cloud API)" => META, "ArabyBot" => ARABYBOT];
    let settings = vec![
        field(PROVIDER, choice_type::CLASS)
            .option("choices", providers)
            .option("choice_translation_domain", false)
            .option("search", false),
        field(TOKEN, SECRET_TYPE).optional(),
        field(PHONE_NUMBER_ID, text_type::CLASS)
            .optional()
            .rule(pattern("/^\\s*\\d*\\s*$/")?),
        field(TEMPLATE, text_type::CLASS)
            .optional()
            .rule(pattern("/^\\s*[a-z0-9_]*\\s*$/")?),
        field(LANGUAGE, text_type::CLASS)
            .optional()
            .rule(pattern("/^\\s*([a-z]{2,3}(_[A-Za-z]{2,4})?)?\\s*$/")?),
        field(TIMER_HOURS, integer_type::CLASS)
            .optional()
            .rule(range(1, 240)?),
        field(DAY_HOUR, integer_type::CLASS)
            .optional()
            .rule(range(7, 21)?),
        field(WEEKDAYS, WEEK_DAYS_TYPE).optional(),
    ];
    Ok(Section::new("whatsapp_reminders", settings).titled("whatsapp_reminders.title"))
}

/// `SecretType`: the page does not get the stored value, and an empty field
/// keeps it.
pub(crate) struct SecretType;

impl FormTypeInterface for SecretType {
    fn class(&self) -> &'static str {
        SECRET_TYPE
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let keep = listener(|event| {
            let is_empty = text(event.get_data()).is_none_or(|text| text.is_empty());
            if is_empty {
                let kept = event.get_form().get_data()?;
                event.set_data(kept)?;
            }
            Ok(())
        });
        builder.add_event_listener(form_events::PRE_SUBMIT, keep, 0)
    }

    fn finish_view(&self, view: &FormViewRef, form: &FormRef, _: &PhpArray) -> Result<(), Error> {
        let has_value = text(&form.get_data()?).is_some_and(|text| !text.is_empty());
        let mut attributes = php_array![
            "autocomplete" => "new-password",
            "placeholder" => if has_value { "••••••••" } else { "" },
        ];
        view.with_vars(|vars| {
            if let Some(Value::Array(own)) = vars.get(&Key::from("attr")) {
                for (name, value) in own.iter() {
                    if !attributes.contains_key(name) {
                        attributes.insert(name.clone(), value.clone());
                    }
                }
            }
            vars.insert(Key::from("value"), "".into());
            vars.insert(Key::from("attr"), attributes.into());
        });
        Ok(())
    }

    fn get_parent(&self) -> Option<String> {
        Some(password_type::CLASS.to_owned())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
