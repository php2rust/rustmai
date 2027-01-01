//! The page of `nelmio/api-doc-bundle` with the documentation of the API.
//!
//! The PHP program finds the document in its classes. Here it is a file, which
//! is the document of Kimai 2.78.0 with another name and another address. Only
//! the examples of users and days change with the user. The addresses of
//! plugins are not in it.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Value, php_array};
use serde_json::Value as Json;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::entity_pages::{now, signed_in};
use super::{action, render};
use crate::error::message;
use crate::json;
use crate::services::Services;

const CLASS: &str = "App\\Controller\\ApiDocumentationController";
const DOCUMENT: &str = include_str!("api_documentation/openapi.json");
/// The fields of the forms that have a user.
const USER_FIELDS: [&str; 2] = ["supervisor", "user"];

pub(super) fn class(services: &Arc<Services>) -> Class {
    let method = action(services, CLASS, "stoplight", Vec::new(), stoplight);
    Class::new(CLASS).with_method(method)
}

/// The page that shows the document with Stoplight Elements.
fn stoplight(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let user = signed_in(services)?;
    let today = now(&user)?.format("Y-m-d");
    let document = document(user.id(), &today).map_err(|error| message(&error))?;
    let parameters = php_array![
        "swagger_data" => php_array!["spec" => document],
        "stoplight_config" => php_array![
            "basePath" => "/api/doc",
            "router" => "memory",
            "logo" => "/logo.svg",
            "hideInternal" => true,
        ],
    ];
    render(services, request, "api/documentation.html.twig", parameters)
}

/// The document with the examples for a user.
fn document(user: i64, today: &str) -> Result<Value, String> {
    let mut document = json::object(DOCUMENT)?;
    let schemas = document
        .get_mut("components")
        .and_then(|components| components.get_mut("schemas"))
        .and_then(Json::as_object_mut)
        .ok_or("the document of the API has no schemas")?;
    let fields = schemas
        .values_mut()
        .filter_map(|schema| schema.get_mut("properties")?.as_object_mut())
        .flatten();
    for (name, field) in fields {
        let Some(example) = field.get_mut("example") else {
            continue;
        };
        if USER_FIELDS.contains(&name.as_str()) {
            *example = Json::from(user);
        } else if name == "paymentDate" {
            *example = Json::from(today);
        }
    }
    Ok(json::php_value(&Json::Object(document)))
}

#[cfg(test)]
mod tests {
    use php2rs_compatibility_tools::value::{Key, Value};
    use rstest::rstest;

    use super::document;

    #[rstest]
    #[case::user("TimesheetEditForm", "user", Value::from(7))]
    #[case::supervisor("UserEditForm", "supervisor", Value::from(7))]
    #[case::day("InvoiceEditForm", "paymentDate", Value::from("2026-02-03"))]
    #[case::other("CustomerEditForm", "timeBudget", Value::from("01:30 or 1.5"))]
    fn has_examples_for_the_user(#[case] form: &str, #[case] field: &str, #[case] expected: Value) {
        let path = [
            "components",
            "schemas",
            form,
            "properties",
            field,
            "example",
        ];
        let mut value = document(7, "2026-02-03").unwrap_or(Value::Null);
        for name in path {
            let Value::Array(values) = value else {
                panic!("nothing has the name {name}");
            };
            value = values.get(&Key::from(name)).cloned().unwrap_or(Value::Null);
        }
        assert_eq!(value, expected);
    }
}
