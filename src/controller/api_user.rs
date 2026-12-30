//! `src/API/UserController.php`: the users in the API.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_core::exception::Error as SecurityError;

use super::api_form::{Missing, refusal, save_error, submitted};
use super::api_list::{Listed, base_query, visibility};
use super::entity_pages::signed_in;
use super::profile::prepare_preferences;
use super::timesheet_form::find;
use super::{
    Body, access_token, action, deny_access_unless_granted, deny_access_unless_granted_on,
    permission,
};
use crate::api::details::{one_user, user_of_list};
use crate::api::parameters::{Parameters, Rule};
use crate::api::response;
use crate::doctrine::entity::{id, read, read_text};
use crate::doctrine::mapping::USER;
use crate::error::throwable;
use crate::form::api::{USER_API_CREATE_FORM, USER_API_EDIT_FORM};
use crate::repository::query::UserQuery;
use crate::repository::user;
use crate::services::Services;
use crate::user::entity::preference;
use crate::user::preference::{prepare_contract, set_value};

const CLASS: &str = "App\\API\\UserController";

pub(super) fn class(services: &Arc<Services>) -> Class {
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let id = || vec![Parameter::new("id").typed("int")];
    Class::new(CLASS)
        .with_method(action("cgetAction", vec![], list))
        .with_method(action("getAction", id(), get))
        .with_method(action("meAction", vec![], me))
        .with_method(action("postAction", vec![], create))
        .with_method(action("patchAction", id(), change))
        .with_method(action("updateUserPreference", id(), change_preferences))
        .with_method(action("deleteRole", id(), permission::delete))
        .with_method(action("deleteApiToken", id(), access_token::delete))
}

/// The user of the first argument, if the signed-in user has the permission
/// for that user.
fn granted(services: &Services, arguments: &[Value], attribute: &str) -> Result<Object, Throwable> {
    let user = find(services, USER, arguments.get(1).map_or(0, to_int))?;
    deny_access_unless_granted(services, "API")?;
    deny_access_unless_granted_on(services, attribute, &Value::Object(user.clone()))?;
    Ok(user)
}

fn render(user: &Object) -> Result<Response, Throwable> {
    response(&one_user(user).map_err(throwable)?)
}

/// `cgetAction()`.
fn list(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, "view_user")?;
    let parameters = Parameters::of_query(request);
    let mut query = UserQuery::new(services.viewer(&signed_in(services)?)?);
    let columns = &["id", "username", "alias", "email"];
    base_query(&parameters, &mut query.base, columns)?;
    query.visibility = visibility(&parameters)?;
    let full = Rule::OneOf(&["0", "1", "true", "false"]);
    let full = parameters.text("full", full)?;
    let listed = Listed::find(
        services,
        &parameters,
        query.base.page,
        |manager| user::find_all(manager, &query),
        |manager| user::find(manager, &query),
    )?;
    if !matches!(full.as_deref(), Some("1" | "true")) {
        return listed.render(|user| user_of_list(user).map_err(throwable));
    }
    listed.render(|user| {
        prepare_preferences(services, user)?;
        one_user(user).map_err(throwable)
    })
}

/// `getAction($profile)`.
fn get(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let user = granted(services, arguments, "view")?;
    prepare_preferences(services, &user)?;
    render(&user)
}

/// `meAction()`.
fn me(services: &Arc<Services>, _: &RequestHandle, _: &[Value]) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    let user = find(services, USER, signed_in(services)?.id())?;
    prepare_preferences(services, &user)?;
    render(&user)
}

/// `postAction()`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, "create_user")?;
    let service = services.user_service(request, &signed_in(services)?)?;
    let user = service.create().map_err(throwable)?;
    let value = Value::Object(user.clone());
    let has_contract = services.is_granted_on("contract", &value)?;
    prepare_contract(&user, has_contract.into()).map_err(throwable)?;
    let options = php_array![
        "include_roles" => services.is_granted_on("roles", &value)?,
        "include_active_flag" => true,
        "include_preferences" => true,
    ];
    let form = submitted(
        services,
        request,
        USER_API_CREATE_FORM,
        &user,
        options,
        Missing::Clear,
    )?;
    if let Some(refusal) = refusal(&form, request)? {
        return Ok(refusal);
    }
    service.save(&user).map_err(save_error)?;
    prepare_preferences(services, &user)?;
    render(&user)
}

/// The signed-in user is a copy of the entity.
fn update_viewer(services: &Services, user: &Object) -> Result<(), Throwable> {
    if id(user).map_err(throwable)? == signed_in(services)?.id() {
        services.update_user(user)?;
    }
    Ok(())
}

/// `patchAction($profile)`.
fn change(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let user = granted(services, arguments, "edit")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    prepare_preferences(services, &user)?;
    let is_other = id(&user).map_err(throwable)? != signed_in(services)?.id();
    let value = Value::Object(user.clone());
    let is_granted = |attribute| services.is_granted_on(attribute, &value);
    let options = php_array![
        // Who has a stolen token cannot take the account with a new address
        // and a login link.
        "include_email" => is_other || !services.uses_access_token()?,
        "include_roles" => is_granted("roles")?,
        "include_active_flag" => is_other,
        "include_preferences" => is_granted("preferences")?,
        "include_supervisor" => is_granted("supervisor")?,
        "include_password_reset" => is_granted("roles")?,
    ];
    let form = submitted(
        services,
        request,
        USER_API_EDIT_FORM,
        &user,
        options,
        Missing::Keep,
    )?;
    if let Some(refusal) = refusal(&form, request)? {
        return Ok(refusal);
    }
    services.database.store(&user).map_err(throwable)?;
    update_viewer(services, &user)?;
    render(&user)
}

fn bad_request(message: &str) -> Throwable {
    HttpException::bad_request(HttpArgs::message(message)).throwable()
}

fn denied(message: String) -> Throwable {
    throwable(SecurityError::access_denied(message))
}

/// The name and the value of one preference in the request.
fn name_and_value(preference: &Value) -> Result<(String, Value), Throwable> {
    let Value::Array(preference) = preference else {
        return Err(bad_request("Invalid request, array expected"));
    };
    let field = |name| {
        let field = preference.get(&Key::from(name));
        field.ok_or_else(|| bad_request("Missing required parameter \"name\" or \"value\""))
    };
    let (name, value) = (field("name")?, field("value")?);
    let Value::String(name) = name else {
        return Err(bad_request("Invalid parameter \"name\", string expected"));
    };
    Ok((name.to_string_lossy().into_owned(), value.clone()))
}

/// `updateUserPreference($profile)`.
fn change_preferences(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let user = granted(services, arguments, "preferences")?;
    let subject = Value::Object(user.clone());
    let has_contract = services.is_granted_on("contract", &subject)?;
    prepare_contract(&user, has_contract.into()).map_err(throwable)?;
    prepare_preferences(services, &user)?;

    let viewer = signed_in(services)?;
    let validator = services.meta_field_validator(request, &viewer)?;
    let changes = request.with(|request| request.request().all().clone());
    for change in changes.values() {
        let (asked, value) = name_and_value(change)?;
        // A stored name has no dots.
        let name = asked.replace(['.', '-'], "_");
        let Some(preference) = preference(&user, &name).map_err(throwable)? else {
            let message = format!("Unknown custom-field \"{asked}\" requested");
            return Err(HttpException::not_found(HttpArgs::message(message)).throwable());
        };
        let name = read_text(&preference, "name").map_err(throwable)?;
        if name.starts_with('_') {
            let message = format!("Cannot modify internal preference: {asked}");
            return Err(denied(message));
        }
        let property = |name| read(&preference, name).map_err(throwable);
        if !property("enabled")?.is_truthy() {
            let message = format!("User tried to update preference: {asked}");
            return Err(denied(message));
        }
        validator
            .check(&user, &name, &property("constraints")?, &value)
            .map_err(save_error)?;
        // As in a form, an empty text is no value.
        let is_empty = matches!(&value, Value::String(text) if text.is_empty());
        let value = if is_empty { Value::Null } else { value };
        set_value(&preference, &value).map_err(throwable)?;
    }
    if !changes.is_empty() {
        let service = services.user_service(request, &viewer)?;
        service.save(&user).map_err(save_error)?;
        update_viewer(services, &user)?;
    }
    render(&user)
}
