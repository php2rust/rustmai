//! `cgetAction()` of `src/API/CustomerController.php`,
//! `ProjectController.php` and `ActivityController.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, Value};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::exception::Error as SecurityError;

use super::api_entity::budget_of;
use super::api_list::{Listed, base_query, visibility};
use super::deny_access_unless_granted;
use super::entity_pages::signed_in;
use crate::api::details::{self, CustomerDetails};
use crate::api::parameters::{Parameters, Rule};
use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::mapping::{CUSTOMER, PROJECT, USER};
use crate::error::throwable;
use crate::repository::query::{ActivityQuery, CustomerQuery, ProjectQuery};
use crate::repository::{activity, customer, project};
use crate::services::Services;
use crate::user::User;

/// The entities with these ids, if the user has access to them. Kimai ignores
/// an id that does not exist.
pub(super) fn accessible(
    services: &Services,
    class: &str,
    ids: &[i64],
) -> Result<Vec<i64>, Throwable> {
    let manager = services.database.manager().map_err(throwable)?;
    let mut known = Vec::new();
    for id in ids {
        let entity = run_now(manager.find(class, Value::Int(*id))).map_err(throwable)?;
        let Some(entity) = entity else {
            continue;
        };
        let is_granted = if class == USER {
            let user = User::from_entity(&entity).map_err(throwable)?;
            services.is_granted_on("access_user", &Value::new_object(user))?
        } else {
            services.is_granted_on("access", &Value::Object(entity))?
        };
        if !is_granted {
            let name = class.rsplit('\\').next().unwrap_or(class);
            let message = format!("Cannot access {name}: {id}");
            return Err(throwable(SecurityError::access_denied(message)));
        }
        known.push(*id);
    }
    Ok(known)
}

/// The customers.
pub(super) fn list_customers(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    let parameters = Parameters::of_query(request);
    let mut query = CustomerQuery::new(services.viewer(&signed_in(services)?)?);
    base_query(&parameters, &mut query.base, &["id", "name"])?;
    query.visibility = visibility(&parameters)?;
    let full = parameters.text("full", Rule::OneOf(&["0", "1"]))?;
    let details = if full.as_deref() == Some("1") && services.is_granted("details_customer")? {
        CustomerDetails::Address
    } else {
        CustomerDetails::Basic
    };
    let listed = Listed::find(
        services,
        &parameters,
        query.base.page,
        |manager| customer::find_all(manager, &query),
        |manager| customer::find(manager, &query),
    )?;
    listed.render(|customer| {
        let budget = budget_of(services, customer)?;
        details::one_customer(customer, details, budget).map_err(throwable)
    })
}

/// The projects that a client wants.
fn project_query(services: &Services, parameters: &Parameters) -> Result<ProjectQuery, Throwable> {
    let user = signed_in(services)?;
    let mut query = ProjectQuery::new(services.viewer(&user)?);
    base_query(parameters, &mut query.base, &["id", "name", "customer"])?;
    // All parameters must be valid before the access to the entities matters.
    let customers = parameters.ids("customer", "customers")?;
    query.visibility = visibility(parameters)?;
    let has_globals = parameters.text("globalActivities", Rule::OneOf(&["0", "1"]))?;
    query.global_activities = has_globals.map(|text| !matches!(text.as_str(), "" | "0"));
    let ignores_dates = parameters.text("ignoreDates", Rule::OneOf(&["1"]))?;
    let start = parameters.filled("start", Rule::DateOrDateTime)?;
    let end = parameters.filled("end", Rule::DateOrDateTime)?;

    query.customers = accessible(services, CUSTOMER, &customers)?;
    if ignores_dates.as_deref() == Some("1") {
        return Ok(query);
    }
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let date = |text: Option<String>| {
        let date = text.map(|text| dates.date(&text));
        date.transpose().map_err(throwable)
    };
    query.start = date(start)?;
    query.end = date(end)?;
    if query.start.is_none() && query.end.is_none() {
        let now = dates.date("now").map_err(throwable)?;
        query.end = Some(now.clone());
        query.start = Some(now);
    }
    Ok(query)
}

/// The projects.
pub(super) fn list_projects(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    let parameters = Parameters::of_query(request);
    let query = project_query(services, &parameters)?;
    let listed = Listed::find(
        services,
        &parameters,
        query.base.page,
        |manager| project::find_all(manager, &query),
        |manager| project::find(manager, &query),
    )?;
    listed.render(|project: &Object| {
        let budget = budget_of(services, project)?;
        details::one_project(project, budget).map_err(throwable)
    })
}

/// The activities.
pub(super) fn list_activities(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    let parameters = Parameters::of_query(request);
    let mut query = ActivityQuery::new(services.viewer(&signed_in(services)?)?);
    base_query(&parameters, &mut query.base, &["id", "name", "project"])?;
    let projects = parameters.ids("project", "projects")?;
    query.visibility = visibility(&parameters)?;
    let globals = Rule::OneOf(&["0", "1", "true", "false"]);
    let globals = parameters.text("globals", globals)?;
    query.globals_only = matches!(globals.as_deref(), Some("1" | "true"));
    query.projects = accessible(services, PROJECT, &projects)?;
    let listed = Listed::find(
        services,
        &parameters,
        query.base.page,
        |manager| activity::find_all(manager, &query),
        |manager| activity::find(manager, &query),
    )?;
    listed.render(|activity| {
        let budget = budget_of(services, activity)?;
        details::one_activity(activity, budget).map_err(throwable)
    })
}
