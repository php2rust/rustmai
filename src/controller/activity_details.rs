//! `detailsAction()` of `src/Controller/ActivityController.php`: the page of
//! one activity.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

use super::activity::{PAGES, page_setup};
use super::entity_pages::{NOT_EXPORTED, can_see_teams, links, list, now, signed_in};
use super::render;
use crate::doctrine::entity::{id, related};
use crate::error::throwable;
use crate::own_field;
use crate::plugin::{self, DetailsPage};
use crate::repository::activity as repository;
use crate::services::Services;

/// The search for the open records of the activity.
fn open_records(activity: &Object) -> Result<PhpArray, Thrown> {
    let project = related(activity, "project")?;
    let customer = match &project {
        Some(project) => related(project, "customer")?,
        None => None,
    };
    let id_of = |entity: Option<Object>| match entity {
        Some(entity) => id(&entity).map(Value::from),
        None => Ok(Value::from("")),
    };
    Ok(php_array![
        "customers[]" => id_of(customer)?,
        "projects[]" => id_of(project)?,
        "activities[]" => id(activity)?,
        "daterange" => "",
        "exported" => NOT_EXPORTED,
        "billable" => true,
    ])
}

/// `detailsAction($activity)`.
pub(super) fn details(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let activity = PAGES.granted(services, arguments, "view")?;
    own_field::load(&services.configuration, &activity).map_err(throwable)?;
    let value = Value::Object(activity.clone());
    let user = signed_in(services)?;
    let manager = services.database.manager().map_err(throwable)?;
    let now = now(&user)?;
    let invoice = open_records(&activity).map_err(throwable)?;
    let mut export = invoice.clone();
    export.insert("preview", true.into());
    let [export_url, invoice_url] = links(services, export, invoice)?;
    let rates = if services.is_granted_on("edit", &value)? {
        repository::rates(manager, &activity).map_err(throwable)?
    } else {
        Vec::new()
    };
    let stats = PAGES.statistic(services, &activity, &now)?;
    let teams = if can_see_teams(services, &activity)? {
        list(repository::teams(manager, &activity).map_err(throwable)?)
    } else {
        Value::Null
    };

    let payload = php_array!["activity" => value.clone()];
    let page = page_setup().with_entity_actions("activity", "activity_details", payload);
    let parameters = php_array![
        "page_setup" => page.value(),
        "activity" => value,
        "stats" => stats,
        "rates" => list(rates),
        "teams" => teams,
        "now" => DateTime::object(now),
        "boxes" => plugin::boxes(&DetailsPage::Activity(&activity)),
        "export_url" => export_url,
        "invoice_url" => invoice_url,
    ];
    render(services, request, "activity/details.html.twig", parameters)
}
