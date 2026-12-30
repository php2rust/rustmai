//! `src/Controller/ProfileController.php`, `twoFactorAction()` and
//! `deactivateTwoFactorAction()`: the authenticator app of a user.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::extension::core::types::form_type;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

use super::form_page::{UPDATE_SUCCESS, is_sent};
use super::profile::Profile;
use super::{flash, redirect_to, render};
use crate::doctrine::entity::{read, read_text, text, write};
use crate::error::throwable;
use crate::form::two_factor::{SECRET, USER_TWO_FACTOR_TYPE, USERNAME, activation};
use crate::qr_code::{Correction, Picture};
use crate::security::two_factor::totp::{generate_secret, provisioning_uri};
use crate::services::Services;
use crate::twig::object::view_object as object;

/// The permission for the pages.
const ATTRIBUTE: &str = "2fa";
/// The route of the page.
const ROUTE: &str = "user_profile_2fa";
/// `ProfileController::SESSION_TOTP_SECRET`: the secret in the session, until
/// the user sent the first code.
const PENDING_SECRET: &str = "_totp_pending_secret";

/// The secret for the user, which stays the same until the form is complete.
fn pending_secret(request: &RequestHandle) -> Result<String, Throwable> {
    let session = request.with_mut(Request::get_session).map_err(throwable)?;
    let pending = session
        .get(PENDING_SECRET, Value::Null)
        .map_err(throwable)?;
    if let Some(secret) = text(&pending).filter(|secret| !secret.is_empty()) {
        return Ok(secret);
    }
    let secret = generate_secret().map_err(throwable)?;
    session
        .set(PENDING_SECRET, secret.as_str().into())
        .map_err(throwable)?;
    Ok(secret)
}

/// Tells the user that the change is stored, and shows the page again.
fn saved(request: &RequestHandle, profile: &Profile<'_>) -> Result<(), Throwable> {
    profile.save()?;
    profile.update_viewer()?;
    flash(request, "success", UPDATE_SUCCESS)
}

fn back(profile: &Profile<'_>) -> Result<Response, Throwable> {
    let address = profile.url(ROUTE, None)?;
    redirect_to(address.to_php_string().unwrap_or_default(), 302)
}

/// `getTwoFactorDeactivationForm($user)`.
fn deactivation_form(
    services: &Services,
    request: &RequestHandle,
    profile: &Profile<'_>,
) -> Result<FormRef, Throwable> {
    let options = php_array![
        "action" => profile.url("user_profile_2fa_deactivate", None)?,
        "method" => "POST",
    ];
    services
        .form_factory(request, &profile.viewer)?
        .create(form_type::CLASS, PhpArray::new().into(), options)
        .map_err(throwable)
}

/// `twoFactorAction($profile)`. Only the owner of the account sees the secret,
/// and only until the first code.
pub(super) fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let profile = Profile::for_form(services, request, arguments, ATTRIBUTE)?;
    let is_active = read(&profile.user, "totpEnabled").map_err(throwable)?;
    let (mut view, mut picture, mut shown) = (Value::Null, Value::Null, Value::Null);
    if profile.is_own && !is_active.is_truthy() {
        let secret = pending_secret(request)?;
        let name = read_text(&profile.user, "username").map_err(throwable)?;
        let options = php_array![
            "action" => profile.url(ROUTE, None)?,
            "method" => "POST",
            USERNAME => name.as_str(),
            SECRET => secret.as_str(),
        ];
        let form = services
            .form_factory(request, &profile.viewer)?
            .create(USER_TWO_FACTOR_TYPE, activation(), options)
            .map_err(throwable)?;
        if is_sent(request, &form)? {
            let set = |property, value| write(&profile.user, property, value).map_err(throwable);
            set("totpSecret", secret.into())?;
            set("totpEnabled", true.into())?;
            saved(request, &profile)?;
            let session = request.with_mut(Request::get_session).map_err(throwable)?;
            session.remove(PENDING_SECRET).map_err(throwable)?;
            return back(&profile);
        }
        let address = provisioning_uri(&name, &secret);
        let code = Picture::new(&address, Correction::High, 200, 0).map_err(throwable)?;
        let code = code.data_uri().map_err(throwable)?;
        picture = object(
            "Endroid\\QrCode\\Writer\\Result\\PngResult",
            [("getDataUri", code.into())],
        );
        view = view_object(&form.create_view(None).map_err(throwable)?);
        shown = secret.into();
    }
    let deactivate = deactivation_form(services, request, &profile)?;
    let deactivate = deactivate.create_view(None).map_err(throwable)?;
    let mut parameters = profile.parameters(ATTRIBUTE);
    for (name, value) in [
        ("form", view),
        ("deactivate", view_object(&deactivate)),
        ("qr_code", picture),
        ("secret", shown),
    ] {
        parameters.insert(name, value);
    }
    render(services, request, "user/2fa.html.twig", parameters)
}

/// `deactivateTwoFactorAction($profile)`.
pub(super) fn deactivate(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let profile = Profile::for_form(services, request, arguments, ATTRIBUTE)?;
    let secret = read(&profile.user, "totpSecret").map_err(throwable)?;
    if !secret.is_null() {
        let form = deactivation_form(services, request, &profile)?;
        if is_sent(request, &form)? {
            let set = |property, value| write(&profile.user, property, value).map_err(throwable);
            set("totpEnabled", false.into())?;
            set("totpSecret", Value::Null)?;
            saved(request, &profile)?;
        }
    }
    back(&profile)
}
