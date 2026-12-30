//! `src/Form/MultiUpdate/MultiUpdateTable.php`: the form for an action on the
//! rows that the user selected in a list.

use std::any::Any;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{button_type, hidden_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;

use super::{define, option, set_defaults};

/// `MultiUpdateTable::class`.
pub const MULTI_UPDATE_TABLE: &str = "App\\Form\\MultiUpdate\\MultiUpdateTable";
/// The name that Symfony makes from the class.
pub const MULTI_UPDATE_NAME: &str = "multi_update_table";

/// `MultiUpdateTable`. The option `actions` has the URL for each label. The
/// field `entities` has the ids of the rows, which the browser adds.
#[derive(Debug)]
pub struct MultiUpdateTable;

impl FormTypeInterface for MultiUpdateTable {
    fn class(&self) -> &'static str {
        MULTI_UPDATE_TABLE
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let ids = php_array![
            "required" => false,
            "attr" => php_array!["class" => "multi_update_ids"],
        ];
        builder.add("entities".into(), Some(hidden_type::CLASS), ids)?;

        let Value::Array(actions) = option(options, "actions") else {
            return Ok(());
        };
        for (index, (label, url)) in actions.iter().enumerate() {
            let label = String::from_utf8_lossy(&label.bytes()).into_owned();
            let color = if label.to_ascii_lowercase().contains("delete") {
                "btn-danger"
            } else {
                "btn-primary"
            };
            let button = php_array![
                "label" => label,
                "attr" => php_array![
                    "data-href" => url.clone(),
                    "class" => format!("multi_update_table_action {color}"),
                ],
            ];
            let name = format!("action_{index}");
            builder.add(name.as_str().into(), Some(button_type::CLASS), button)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(
            resolver,
            "actions",
            &["array"],
            Value::from(PhpArray::new()),
        )?;
        set_defaults(
            resolver,
            [
                ("csrf_protection", Value::Bool(true).into()),
                ("csrf_field_name", Value::from("_token").into()),
                ("csrf_token_id", Value::from("entities_multiupdate").into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
