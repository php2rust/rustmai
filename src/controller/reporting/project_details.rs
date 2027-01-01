//! `src/Controller/Reporting/ProjectDetailsController.php`: all work in a
//! project.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::super::entity_pages::signed_in;
use super::super::page_setup::PageSetup;
use super::super::{action, deny_access_unless_granted, deny_access_unless_granted_on, render};
use super::{Values, sent_form};
use crate::budget::{Budget, Owner};
use crate::date_time_factory::DateTimeFactory;
use crate::error::throwable;
use crate::form::project_reporting::PROJECT_DETAILS_FORM;
use crate::plugin::plugins;
use crate::reporting::project::ProjectView;
use crate::reporting::project_details;
use crate::repository::project_report::Period;
use crate::services::Services;
use crate::user::User;

const CLASS: &str = "App\\Controller\\Reporting\\ProjectDetailsController";

pub(super) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "__invoke", vec![], show))
}

/// The totals and the details of a project, for the template.
fn details(
    services: &Services,
    user: &User,
    dates: &DateTimeFactory,
    project: &Object,
    period: Option<&Period>,
) -> Result<[Value; 2], Throwable> {
    let database = &services.database;
    let projects = std::slice::from_ref(project);
    let all = Period::default();
    let views = ProjectView::load_days(database, dates, projects, period.unwrap_or(&all));
    let views = views.map_err(throwable)?;
    let Some(view) = views.first() else {
        return Ok([Value::Null, Value::Null]);
    };
    // Teams can share a project, but do not show the members of the others.
    let can_see = |member: &Object| {
        let member = User::from_entity(member)?;
        services.permissions.can_access(&member, user, false)
    };
    let today = dates.date("now").map_err(throwable)?;
    // All records count for the budget.
    let budget = if period.is_some() {
        let budgets = Budget::load_all(database, Owner::Project, projects, &today);
        budgets.map_err(throwable)?.pop().map(|(_, budget)| budget)
    } else {
        None
    };
    let query = project_details::Query {
        project,
        viewer: &services.viewer(user)?,
        today: &today,
        budget: budget.as_ref().unwrap_or(&view.budget),
        period: period.unwrap_or(&all),
    };
    let details = project_details::load(database, &query, can_see).map_err(throwable)?;
    Ok([view.value().map_err(throwable)?, details])
}

/// `__invoke($request, $service)`.
fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "report:project")?;
    deny_access_unless_granted_on(services, "details", &"project".into())?;
    let user = signed_in(services)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let values = Values::of(php_array!["project" => Value::Null]);
    let form = sent_form(
        services,
        request,
        PROJECT_DETAILS_FORM,
        &values,
        PhpArray::new(),
    )?;
    let project = values.get("project");
    let mut period = None;
    for plugin in plugins() {
        period = period.or(plugin.project_period(services, &form, &project)?);
    }
    let [view, details] = match project.as_object() {
        Some(entity) if services.is_granted_on("details", &project)? => {
            details(services, &user, &dates, entity, period.as_ref())?
        }
        _ => [Value::Null, Value::Null],
    };
    let mut page = PageSetup::new("projects").with_help("project.html");
    if !project.is_null() {
        let payload = php_array!["project" => project.clone()];
        page = page.with_entity_actions("project", "project_details_report", payload);
    }
    let form = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => page.value(),
        "report_title" => "report_project_details",
        "project" => project,
        "project_view" => view,
        "project_details" => details,
        "form" => view_object(&form),
        "now" => DateTime::object(dates.date("now").map_err(throwable)?),
    ];
    render(
        services,
        request,
        "reporting/project_details.html.twig",
        parameters,
    )
}
