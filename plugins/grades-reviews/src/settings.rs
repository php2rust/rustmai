//! `Configuration/GradesReviewsSettings.php`,
//! `EventSubscriber/SystemConfigurationSubscriber.php` and
//! `Form/ApiKeyType.php`.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::entity::text;
use kimai_rs::form::FormContext;
use kimai_rs::system_setting::{Section, Setting};
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{checkbox_type, choice_type, password_type, text_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_validator::constraints::regex::{Regex, RegexOptions};
use symfony_validator::exception::Error as ValidatorError;

pub(crate) const ENABLED: &str = "grades_reviews.enabled";
pub(crate) const API_KEY: &str = "grades_reviews.api_key";
pub(crate) const BUSINESS: &str = "grades_reviews.business";
pub(crate) const TRIGGER: &str = "grades_reviews.trigger";
pub(crate) const PAID: &str = "paid";
pub(crate) const CREATED: &str = "created";
/// `ApiKeyType::class`.
const API_KEY_TYPE: &str = "KimaiPlugin\\GradesReviewsBundle\\Form\\ApiKeyType";
/// The user types this word to remove the key.
const REMOVE_WORD: &str = "none";

/// `GradesReviewsSettings`.
pub(crate) struct Settings {
    pub(crate) is_enabled: bool,
    pub(crate) key: String,
    pub(crate) business: String,
    /// [`CREATED`] or [`PAID`].
    pub(crate) trigger: &'static str,
}

impl Settings {
    pub(crate) fn of(configuration: &SystemConfiguration) -> Self {
        let value = |name| text(&configuration.find(name)).unwrap_or_default();
        Self {
            is_enabled: matches!(&*value(ENABLED), "1" | "true" | "on" | "yes"),
            key: value(API_KEY).trim().to_owned(),
            business: value(BUSINESS).trim().to_lowercase(),
            trigger: if value(TRIGGER) == CREATED {
                CREATED
            } else {
                PAID
            },
        }
    }
}

/// `onSystemConfiguration($event)`.
pub(crate) fn section() -> Result<Section, ValidatorError> {
    let pattern = "/^\\s*([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-\
                   [0-9a-fA-F]{12})?\\s*$/";
    let message = "Enter a Grades.com business ID, for example \
                   0a1b2c3d-4e5f-6789-abcd-ef0123456789.";
    let id = Regex::new(RegexOptions {
        pattern: Some(pattern.to_owned()),
        message: Some(message.to_owned()),
        ..RegexOptions::default()
    })?;
    let triggers = php_array![
        "grades_reviews.trigger.paid" => PAID,
        "grades_reviews.trigger.created" => CREATED,
    ];
    let settings = vec![
        Setting::new(ENABLED, checkbox_type::CLASS),
        Setting::new(API_KEY, API_KEY_TYPE)
            .optional()
            .option("help", "grades_reviews.api_key.help"),
        Setting::new(BUSINESS, text_type::CLASS)
            .optional()
            .rule(id)
            .option("help", "grades_reviews.business.help"),
        Setting::new(TRIGGER, choice_type::CLASS).option("choices", triggers),
    ];
    Ok(Section::new("grades_reviews", settings))
}

/// `ApiKeyType`: the page does not get the stored key.
pub(crate) struct ApiKeyType(pub(crate) Arc<FormContext>);

impl FormTypeInterface for ApiKeyType {
    fn class(&self) -> &'static str {
        API_KEY_TYPE
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let context = Arc::clone(&self.0);
        let transformer = CallbackTransformer::new(
            |_| Ok("".into()),
            move |sent| {
                let sent = text(sent).unwrap_or_default();
                Ok(match sent.trim() {
                    "" => {
                        let known = text(&context.configuration.find(API_KEY));
                        let known = known.filter(|known| !known.is_empty());
                        known.map_or(Value::Null, Value::from)
                    }
                    word if word.eq_ignore_ascii_case(REMOVE_WORD) => Value::Null,
                    key => key.into(),
                })
            },
        );
        builder.add_model_transformer(Arc::new(transformer), false)
    }

    fn get_parent(&self) -> Option<String> {
        Some(password_type::CLASS.to_owned())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
