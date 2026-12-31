//! A port of [`CustomFieldsBundle`](https://github.com/backoffice-plus/kimai-customfieldsbundle).
//!
//! An activity can have the name of an icon.

use std::sync::Arc;

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::own_field::{Location, OwnField, Owner};
use kimai_rs::plugin::{Metadata, Plugin};
use php2rs_compatibility_tools::value::{Object, Thrown, php_array};
use symfony_form::extension::core::types::text_type;
use symfony_validator::constraints::length::{Length, LengthOptions};

const HELP: &str = "Enter a icon name from icones.js.org, Format: \"mdi:play-circle\"";

/// The field, as a list shows it.
fn icon() -> OwnField {
    OwnField {
        label: Some("Icon".to_owned()),
        ..OwnField::new("icon", text_type::CLASS)
    }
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

    fn own_fields(
        &self,
        _: &SystemConfiguration,
        owner: Owner,
        _: &Object,
    ) -> Result<Vec<OwnField>, Thrown> {
        if owner != Owner::Activity {
            return Ok(Vec::new());
        }
        let length = Length::new(LengthOptions {
            max: Some(255),
            ..LengthOptions::default()
        });
        Ok(vec![OwnField {
            options: php_array!["help" => HELP],
            constraints: vec![Arc::new(length.map_err(|error| error.to_thrown())?)],
            ..icon()
        }])
    }

    fn own_columns(&self, owner: Owner, _: Location) -> Result<Vec<OwnField>, Thrown> {
        Ok(if owner == Owner::Activity {
            vec![icon()]
        } else {
            Vec::new()
        })
    }
}
