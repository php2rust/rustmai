//! `EventSubscriber/PreferencesSubscriber.php`: the number of a user and the
//! two kinds of reminders.

use std::sync::Arc;

use kimai_rs::doctrine::entity::text;
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::user::preference::Field;
use php2rs_compatibility_tools::value::{Value, php_array};
use symfony_form::extension::core::types::text_type;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::callback::{Callback, CallbackTarget};

use crate::number;

pub(crate) const NUMBER: &str = "whatsapp_number";
pub(crate) const TIMER: &str = "whatsapp_timer";
pub(crate) const DAY: &str = "whatsapp_day";
pub(crate) const NAMES: [&str; 3] = [NUMBER, TIMER, DAY];

/// The rule for the number.
fn full_number() -> Callback {
    let target = CallbackTarget::closure(|value, context, _| {
        let is_wrong = !matches!(value, Value::Array(_) | Value::Object(_))
            && text(value)
                .is_some_and(|text| !text.trim().is_empty() && number::read(&text).is_none());
        if is_wrong {
            context
                .build_violation("whatsapp_reminders.number_wrong")?
                .set_translation_domain("messages")
                .add_violation()?;
        }
        Ok(())
    });
    Callback::new(target, Common::default())
}

fn field(name: &'static str, order: i64, class: &'static str) -> Field {
    let label = name.replacen("whatsapp_", "whatsapp_reminders.", 1);
    Field {
        name,
        section: "whatsapp_reminders",
        order: 2000 + order,
        class,
        options: php_array![
            "help" => format!("{label}_help"),
            "label" => label,
            "required" => false,
        ],
        constraints: Vec::new(),
        is_enabled: true,
    }
}

/// `onPreferences($event)`.
pub(crate) fn fields() -> Vec<Field> {
    let mut number = field(NUMBER, 1, text_type::CLASS);
    number.constraints.push(Arc::new(full_number()));
    // Each language writes a number from left to right.
    let attributes = php_array!["dir" => "ltr", "inputmode" => "tel", "autocomplete" => "tel"];
    number.options.insert("attr", attributes.into());
    vec![
        number,
        field(TIMER, 2, YES_NO_TYPE),
        field(DAY, 3, YES_NO_TYPE),
    ]
}
