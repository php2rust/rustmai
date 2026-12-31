//! A port of [`DescriptionSuggestionsBundle`](https://github.com/cloudchristoph/kimai-plugin-description-suggestions).
//!
//! Shows the last descriptions for the project and the activity below the field
//! of the description.

use std::sync::Arc;

use kimai_rs::controller::entity_pages::signed_in;
use kimai_rs::controller::{action, deny_access_unless_granted};
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::plugin::{Metadata, PageView, Place, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::{Messages, RequestTranslator};
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_translation_contracts::TranslatorInterface as _;
use twig::Error;

kimai_rs::plugin_translations!();

const CLASS: &str = "KimaiPlugin\\DescriptionSuggestionsBundle\\Controller\\SuggestionsController";
const ROUTE: &str = "description_suggestions";
/// The place of the settings in the script.
const SETTINGS: &str = "{$config}";

/// `getInt($name)`; a text that is no number is 0.
fn number(request: &RequestHandle, name: &str) -> Result<i64, Throwable> {
    let value = request.with(|request| request.query().get(name, Value::Null));
    let value = text(&value.map_err(throwable)?);
    let number = value.and_then(|value| value.trim().parse().ok());
    Ok(number.unwrap_or_default())
}

/// The newest descriptions of a user (`MAX_SUGGESTIONS`).
fn descriptions(
    services: &Services,
    user: i64,
    project: i64,
    activity: i64,
) -> Result<Vec<Value>, Throwable> {
    let rows = services.database.rows(
        "SELECT t.description FROM kimai2_timesheet t WHERE t.user = ? AND t.project_id = ? \
         AND t.description IS NOT NULL AND t.description <> '' AND (? <= 0 OR t.activity_id = ?) \
         GROUP BY t.description ORDER BY MAX(t.start_time) DESC LIMIT 5",
        &php_array![user, project, activity, activity],
    );
    let rows = rows.map_err(throwable)?;
    let description = Key::from("description");
    Ok(rows
        .iter()
        .filter_map(|row| row.get(&description).cloned())
        .collect())
}

/// `suggestions($request)`.
fn suggestions(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_own_timesheet")?;
    let project = number(request, "project")?;
    let suggestions = if project > 0 {
        let user = signed_in(services)?.id();
        descriptions(services, user, project, number(request, "activity")?)?
    } else {
        Vec::new()
    };
    let answer = php_array!["suggestions" => PhpArray::list(suggestions)];
    JsonResponse::new(answer.into(), 200, Vec::<(&str, &str)>::new(), false)
        .map(Response::from)
        .map_err(throwable)
}

/// `renderJavascript($event)`.
fn script(page: &PageView<'_>) -> Result<String, Error> {
    let translator = RequestTranslator::new(page.locale.to_owned());
    let label = translator.trans(
        Some(b"description_suggestions.label"),
        &PhpArray::new(),
        None,
        None,
    )?;
    let settings = PageView::script_value(
        &php_array![
            "url" => page.path(ROUTE, PhpArray::new())?,
            "label" => label,
        ]
        .into(),
    )?;
    let script = include_str!("script.html");
    let (start, end) = script.split_once(SETTINGS).unwrap_or_default();
    Ok([start, &settings, end].concat())
}

/// The plugin.
pub struct DescriptionSuggestions;

impl Plugin for DescriptionSuggestions {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "DescriptionSuggestionsBundle",
            name: "Description suggestions",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        let action = action(services, CLASS, "suggestions", vec![], suggestions);
        vec![Class::new(CLASS).with_method(action)]
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        match place {
            Place::Javascript => script(page),
            Place::Stylesheet => Ok(include_str!("style.html").to_owned()),
            _ => Ok(String::new()),
        }
    }
}
