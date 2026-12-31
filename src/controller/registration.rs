//! `src/Controller/Security/SelfRegistrationController.php`: a guest makes an
//! account, and a link in a mail enables it.

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_routing::url_generator::ReferenceType;
use symfony_security_core::exception::Error as SecurityError;

use super::form_page::is_sent;
use super::{Body, action, locale, redirect_to_route, render};
use crate::doctrine::entity::{read_text, text, write};
use crate::doctrine::mapping::USER;
use crate::error::throwable;
use crate::form::registration::SELF_REGISTRATION_FORM;
use crate::plugin::{Kind, Moment, Subject};
use crate::security::login_manager;
use crate::services::Services;
use crate::user::User;
use crate::user::entity::set_preference;
use crate::user::service::UserService;

const CLASS: &str = "App\\Controller\\Security\\SelfRegistrationController";
/// The value in the session for the page after the form.
const SESSION_ADDRESS: &str = "confirmation_email_address";
/// The number of random bytes in the link.
const TOKEN_LENGTH: i64 = 32;

pub(super) fn class(services: &Arc<Services>) -> Class {
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let token = Parameter::new("token").typed("string");
    Class::new(CLASS)
        .with_method(action("registerAction", vec![], register))
        .with_method(action("checkEmailAction", vec![], check_email))
        .with_method(action("confirmAction", vec![token], confirm))
        .with_method(action("confirmedAction", vec![], confirmed))
}

fn check_is_active(services: &Services) -> Result<(), Throwable> {
    if services.configuration.is_self_registration_active() {
        return Ok(());
    }
    let arguments = HttpArgs::message("Not Found");
    Err(HttpException::not_found(arguments).throwable())
}

/// `UserService` for a request without a user.
fn user_service(services: &Services, request: &RequestHandle) -> Result<UserService, Throwable> {
    services.user_service(request, &User::guest(&locale(request)))
}

/// The user with this value in a property.
fn find_by(services: &Services, property: &str, value: &str) -> Result<Option<Object>, Thrown> {
    let repository = services.database.manager()?.get_repository(USER)?;
    run_now(repository.find_one_by(&php_array![property => value], None))
}

/// `createSelfRegistrationForm()`, for the new user.
fn form(services: &Services, request: &RequestHandle, user: &Object) -> Result<FormRef, Throwable> {
    let groups = php_array![0 => "Registration", 1 => "Default"];
    let options = php_array!["validation_groups" => groups];
    services
        .form_factory(request, &User::guest(&locale(request)))?
        .create_named(
            "user_registration_form",
            SELF_REGISTRATION_FORM,
            Value::Object(Object::clone(user)),
            options,
        )
        .map_err(throwable)
}

/// `generateSecurityToken()`: random bytes as text for an address.
fn security_token() -> Result<String, Thrown> {
    Ok(URL_SAFE_NO_PAD.encode(random_bytes(TOKEN_LENGTH)?))
}

/// `registerAction()`.
fn register(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check_is_active(services)?;
    let service = user_service(services, request)?;
    let user = service.create().map_err(throwable)?;
    set_preference(&user, "language", Some(&locale(request))).map_err(throwable)?;
    let form = form(services, request, &user)?;
    if is_sent(request, &form)? {
        let token = security_token().map_err(throwable)?;
        write(&user, "enabled", Value::Bool(false)).map_err(throwable)?;
        write(&user, "confirmationToken", token.as_str().into()).map_err(throwable)?;
        let parameters = php_array!["token" => token];
        let url = services
            .router
            .generate(
                b"registration_confirm",
                parameters,
                ReferenceType::AbsoluteUrl,
            )
            .map_err(throwable)?;
        services
            .notifications
            .send_confirmation(&user, &url.to_string_lossy(), &locale(request))
            .map_err(throwable)?;
        let address = read_text(&user, "email").map_err(throwable)?;
        let session = request.with_mut(Request::get_session).map_err(throwable)?;
        session
            .set(SESSION_ADDRESS, address.into())
            .map_err(throwable)?;
        let saved = service.save(&user);
        saved.map_err(|error| throwable(error.into_thrown()))?;
        return redirect_to_route(services, request, "user_registration_check_email");
    }
    let view = form.create_view(None).map_err(throwable)?;
    let template = "security/self-registration/register.html.twig";
    let parameters = php_array!["form" => view_object(&view)];
    render(services, request, template, parameters)
}

/// `checkEmailAction()`: tells the user to read the mail, one time.
fn check_email(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check_is_active(services)?;
    let session = request.with_mut(Request::get_session).map_err(throwable)?;
    let address = session
        .get(SESSION_ADDRESS, Value::Null)
        .map_err(throwable)?;
    let Some(address) = text(&address).filter(|address| !matches!(&**address, "" | "0")) else {
        return redirect_to_route(services, request, "registration_register");
    };
    session.remove(SESSION_ADDRESS).map_err(throwable)?;
    let Some(user) = find_by(services, "email", &address).map_err(throwable)? else {
        return redirect_to_route(services, request, "login");
    };
    let template = "security/self-registration/check_email.html.twig";
    let parameters = php_array!["user" => Value::Object(user)];
    render(services, request, template, parameters)
}

/// `confirmAction()`: enables the user of the link and signs the user in.
fn confirm(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    check_is_active(services)?;
    let token = arguments.get(1).and_then(text).unwrap_or_default();
    let Some(user) = find_by(services, "confirmationToken", &token).map_err(throwable)? else {
        return redirect_to_route(services, request, "login");
    };
    write(&user, "confirmationToken", Value::Null).map_err(throwable)?;
    write(&user, "enabled", Value::Bool(true)).map_err(throwable)?;
    let saved = user_service(services, request)?.save(&user);
    saved.map_err(|error| throwable(error.into_thrown()))?;
    let entity = user;
    let user = User::from_entity(&entity).map_err(throwable)?;
    let user = user.with_default_preferences(&services.configuration);
    login_manager::log_in(services, request, user)?;
    Subject::new(&services.database, Kind::User, &entity)
        .notify(Moment::InteractiveLogin)
        .map_err(throwable)?;
    redirect_to_route(services, request, "registration_confirmed")
}

/// `confirmedAction()`. The token has no `getProviderKey()`, so the original
/// never finds an address to go to.
fn confirmed(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check_is_active(services)?;
    // `getUser()` of the base controller refuses a visitor.
    let user = services
        .user()?
        .ok_or_else(|| throwable(SecurityError::access_denied("Missing user")))?;
    let template = "security/self-registration/confirmed.html.twig";
    let parameters = php_array![
        "user" => Value::Object(user),
        "targetUrl" => Value::Null,
    ];
    render(services, request, template, parameters)
}
