//! `src/API/TagController.php`: the tags in the API.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_doctrine_orm::object::construct;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::api_form::{Missing, refusal, submitted};
use super::api_list::render_all;
use super::timesheet_form::find;
use super::{Body, action, deny_access_unless_granted};
use crate::api::details::one_tag;
use crate::api::parameters::{Parameters, Rule};
use crate::api::{no_content, response};
use crate::doctrine::entity::read;
use crate::doctrine::mapping::TAG;
use crate::error::throwable;
use crate::form::api::TAG_API_EDIT_FORM;
use crate::repository::tag;
use crate::services::Services;

const CLASS: &str = "App\\API\\TagController";

pub(super) fn class(services: &Arc<Services>) -> Class {
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let id = vec![Parameter::new("id").typed("int")];
    Class::new(CLASS)
        .with_method(action("cgetAction", vec![], list_names))
        .with_method(action("findTags", vec![], list))
        .with_method(action("postAction", vec![], create))
        .with_method(action("deleteAction", id, delete))
}

/// The parameter with a part of the name.
fn filter(request: &RequestHandle) -> Result<Option<String>, Throwable> {
    Parameters::of_query(request).text("name", Rule::Any)
}

/// `cgetAction()`: only the names.
fn list_names(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    let filter = filter(request)?;
    let manager = services.database.manager().map_err(throwable)?;
    let tags = tag::visible(manager, filter.as_deref()).map_err(throwable)?;
    render_all(&tags, |tag| read(tag, "name").map_err(throwable))
}

/// `findTags()`: without a part of the name, there is no tag in the answer.
fn list(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    let Some(filter) = filter(request)? else {
        return response(&Value::Array(PhpArray::new()));
    };
    let manager = services.database.manager().map_err(throwable)?;
    let tags = tag::visible(manager, Some(&filter)).map_err(throwable)?;
    render_all(&tags, |tag| one_tag(tag).map_err(throwable))
}

/// `postAction()`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    if !services.is_granted("manage_tag")? {
        deny_access_unless_granted(services, "create_tag")?;
    }
    let tag = construct(TAG, &[]).map_err(throwable)?;
    let options = PhpArray::new();
    let form = submitted(
        services,
        request,
        TAG_API_EDIT_FORM,
        &tag,
        options,
        Missing::Clear,
    )?;
    if let Some(refusal) = refusal(&form, request)? {
        return Ok(refusal);
    }
    services.database.store(&tag).map_err(throwable)?;
    response(&one_tag(&tag).map_err(throwable)?)
}

/// `deleteAction($tag)`.
fn delete(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let tag = find(services, TAG, arguments.get(1).map_or(0, to_int))?;
    deny_access_unless_granted(services, "API")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, "delete_tag")?;
    services.database.remove(&tag).map_err(throwable)?;
    no_content()
}
