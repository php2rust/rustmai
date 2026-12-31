//! A port of [`CustomerGroupsBundle`](https://github.com/6801318d8d/CustomerGroupsBundle).
//!
//! The customers in a list of projects open and close, and the form of a
//! record selects the last project and activity. A record needs a customer.

mod form;

use std::sync::Arc;

use kimai_rs::form::FormContext;
use kimai_rs::plugin::{Metadata, PageView, Place, Plugin};
use php2rs_compatibility_tools::value::PhpArray;
use symfony_form::form_type_extension_interface::FormTypeExtensionRef;
use twig::Error;

/// Where the script has the address of the records.
const ADDRESS: &str = "__CUSTOMER_GROUPS_TIMESHEETS_URL__";

/// The script with the address of the records.
fn script(page: &PageView<'_>) -> Result<String, Error> {
    let address = page.path("get_timesheets", PhpArray::new())?;
    let address = serde_json::Value::from(address);
    let script = include_str!("script.js");
    let (start, end) = script.split_once(ADDRESS).unwrap_or((script, ""));
    Ok(format!("<script>\n{start}{address}{end}</script>"))
}

/// The plugin.
pub struct CustomerGroups;

impl Plugin for CustomerGroups {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "CustomerGroupsBundle",
            name: "Customer groups",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn form_extensions(&self, context: &Arc<FormContext>) -> Vec<FormTypeExtensionRef> {
        vec![Arc::new(form::RequiredCustomer(Arc::clone(context)))]
    }

    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        if page.user.is_none() {
            return Ok(String::new());
        }
        Ok(match place {
            Place::Stylesheet => {
                format!("<style>\n{}</style>", include_str!("style.css"))
            }
            Place::Javascript => script(page)?,
            _ => String::new(),
        })
    }
}
