//! `detailsAction()` and `activitiesAction()` of
//! `src/Controller/ProjectController.php`: the page of one project.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

use super::entity_pages::{EntityPages, can_see_teams, export_links, list, now, signed_in};
use super::project::{COMMENTS, PAGES, page_setup};
use super::timesheet_form::find;
use super::{deny_access_unless_granted_on, render};
use crate::doctrine::entity::{id, related};
use crate::doctrine::mapping::PROJECT;
use crate::error::throwable;
use crate::own_field;
use crate::plugin::{self, DetailsPage};
use crate::repository::{activity, project as repository};
use crate::services::Services;

/// The number of activities on the page of a project.
const ACTIVITIES: i64 = 5;

/// The addresses of the export and of the invoices with the open records of
/// the project.
fn links(services: &Services, project: &Object) -> Result<[Value; 2], Throwable> {
    match related(project, "customer").map_err(throwable)? {
        Some(customer) => {
            let project = id(project).map_err(throwable)?;
            export_links(services, &customer, &project.into())
        }
        None => Ok([Value::Null, Value::Null]),
    }
}

/// `detailsAction($project)`.
pub(super) fn details(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let project = PAGES.granted(services, arguments, "view")?;
    own_field::load(&services.configuration, &project).map_err(throwable)?;
    let value = Value::Object(project.clone());
    let user = signed_in(services)?;
    let manager = services.database.manager().map_err(throwable)?;
    let now = now(&user)?;
    let [export_url, invoice_url] = links(services, &project)?;
    let rates = if services.is_granted_on("edit", &value)? {
        repository::rates(manager, &project).map_err(throwable)?
    } else {
        Vec::new()
    };
    let stats = PAGES.statistic(services, &project, &now)?;
    let (comments, comment_form) = if services.is_granted_on("comments", &value)? {
        let comments = repository::comments(manager, &project).map_err(throwable)?;
        let (_, form) = EntityPages::comment_form(&COMMENTS, services, request, &user, &project)?;
        let view = form.create_view(None).map_err(throwable)?;
        (list(comments), view_object(&view))
    } else {
        (Value::Null, Value::Null)
    };
    let teams = if can_see_teams(services, &project)? {
        list(repository::teams(manager, &project).map_err(throwable)?)
    } else {
        Value::Null
    };

    let payload = php_array!["project" => value.clone()];
    let page = page_setup().with_entity_actions("project", "project_details", payload);
    let parameters = php_array![
        "page_setup" => page.value(),
        "project" => value,
        "comments" => comments,
        "commentForm" => comment_form,
        "attachments" => PhpArray::new(),
        "stats" => stats,
        "teams" => teams,
        "rates" => list(rates),
        "now" => DateTime::object(now),
        "boxes" => plugin::boxes(&DetailsPage::Project(&project)),
        "export_url" => export_url,
        "invoice_url" => invoice_url,
    ];
    render(services, request, "project/details.html.twig", parameters)
}

/// `activitiesAction($project, $page)`: the box with the activities. The page of
/// the project has it, and a script loads the other pages of the box.
pub(super) fn activities(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    // The address has the name `id`, and the page has the name `project`.
    let mut ids = arguments.iter().skip(1).take(2);
    let id = ids.find(|id| !id.is_null()).map_or(0, to_int);
    let project = find(services, PROJECT, id)?;
    let value = Value::Object(project.clone());
    deny_access_unless_granted_on(services, "view", &value)?;
    let user = signed_in(services)?;
    let page = arguments.get(3).map_or(1, to_int);
    let manager = services.database.manager().map_err(throwable)?;
    let viewer = services.viewer(&user)?;
    let activities = activity::page_of_project(manager, &viewer, &project, ACTIVITIES, page);
    let parameters = php_array![
        "project" => value,
        "activities" => Value::new_object(activities.map_err(throwable)?),
        "page" => page,
        "now" => DateTime::object(now(&user)?),
    ];
    let template = "project/embed_activities.html.twig";
    render(services, request, template, parameters)
}
