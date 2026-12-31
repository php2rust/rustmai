//! A port of [`CustomFieldsBundle`](https://github.com/LibreCodeCoop/CustomFieldsBundle).
//!
//! A user has a tax number and a number of dependents, and the API gives the
//! mail address as a preference.

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::entity::read_text;
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::own_field::Location;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::user::entity::set_preference;
use kimai_rs::user::preference::Field;
use php2rs_compatibility_tools::value::{Object, Thrown, php_array};
use symfony_form::extension::core::types::{hidden_type, number_type, text_type};
use symfony_http_kernel::exception::Throwable;
use symfony_validator::exception::Error;

const EMAIL: &str = "email";

/// `addPreferences($event)`.
fn fields() -> Vec<Field> {
    let field = |name, label: &str, class| Field {
        name,
        section: "extra_fields",
        order: 900,
        class,
        options: php_array!["required" => false, "label" => label],
        constraints: Vec::new(),
        is_enabled: true,
    };
    vec![
        field("tax_number", "CPF", text_type::CLASS),
        field("dependents", "Dependentes", number_type::CLASS),
    ]
}

/// The plugin.
pub struct CustomFields;

impl Plugin for CustomFields {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "CustomFieldsBundle",
            name: "CustomFieldsBundle",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn preference_values(&self, _: &SystemConfiguration) -> Vec<(&'static str, Option<String>)> {
        ["tax_number", "dependents", EMAIL]
            .map(|name| (name, Some(String::new())))
            .into()
    }

    fn preferences(&self, _: &Services, _: &Object) -> Result<Vec<Field>, Throwable> {
        let mut fields = fields();
        fields.push(Field {
            name: EMAIL,
            section: "extra_fields",
            order: 900,
            class: hidden_type::CLASS,
            options: php_array!["required" => false],
            constraints: Vec::new(),
            is_enabled: true,
        });
        Ok(fields)
    }

    fn preference_columns(&self, _: Location) -> Result<Vec<Field>, Error> {
        Ok(fields())
    }

    /// `onPreSerialize($event)`: the API gives the address as a preference.
    fn before_api_answer(&self, entity: &Object) -> Result<(), Thrown> {
        if !entity.instance_of(USER) {
            return Ok(());
        }
        let email = read_text(entity, EMAIL)?;
        set_preference(entity, EMAIL, Some(&email))
    }
}
