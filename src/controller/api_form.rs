//! What the routes of `src/API/*.php` that change an entity have in common.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, Value};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_core::exception::Error as SecurityError;

use super::entity_pages::signed_in;
use super::locale;
use crate::api::error::ValidationFailed;
use crate::api::form_errors;
use crate::api::parameters::Parameters;
use crate::doctrine::entity::read;
use crate::error::throwable;
use crate::own_field;
use crate::services::Services;
use crate::twig::translator::RequestTranslator;
use crate::validator::SaveError;

/// How a form reads the fields that the request does not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    /// They keep their values (`submit($data, false)`).
    Keep,
    /// They become empty (`submit($data)`).
    Clear,
}

/// A form for an entity, with the data of the request.
///
/// # Errors
///
/// What the form reports.
pub fn submitted(
    services: &Arc<Services>,
    request: &RequestHandle,
    class: &str,
    entity: &Object,
    options: PhpArray,
    missing: Missing,
) -> Result<FormRef, Throwable> {
    let factory = services.form_factory(request, &signed_in(services)?)?;
    let form = factory.create(class, Value::Object(entity.clone()), options);
    let form = form.map_err(throwable)?;
    let data = request.with(|request| request.request().all().clone());
    form.submit(Value::Array(data), missing == Missing::Clear)
        .map_err(throwable)?;
    Ok(form)
}

/// The answer for a form with errors, or `None` if the form has none.
///
/// # Errors
///
/// What the form reports, or a text cannot be translated.
pub fn refusal(form: &FormRef, request: &RequestHandle) -> Result<Option<Response>, Throwable> {
    if form.is_valid().map_err(throwable)? {
        return Ok(None);
    }
    let translator = RequestTranslator::new(locale(request));
    form_errors(form, &translator).map(Some)
}

/// An error of a service as the exception that PHP throws.
pub(super) fn save_error(error: SaveError) -> Throwable {
    match error {
        SaveError::Invalid(violations) => throwable(ValidationFailed {
            message: "Validation Failed".to_owned(),
            violations,
        }),
        SaveError::Other(thrown) => throwable(thrown),
    }
}

/// `metaAction()`: gives an own field of an entity a new value. The entity is
/// not stored.
pub(super) fn change_field(
    services: &Services,
    request: &RequestHandle,
    entity: &Object,
) -> Result<(), Throwable> {
    services.load_own_fields(entity)?;
    let (name, value) = Parameters::of_body(request).field()?;
    if name.starts_with('_') {
        let message = format!("Cannot modify internal field: {name}");
        return Err(throwable(SecurityError::access_denied(message)));
    }
    let field = own_field::field(entity, &name).map_err(throwable)?;
    let Some(field) = field else {
        let arguments = HttpArgs::message("Unknown meta-field requested");
        return Err(HttpException::not_found(arguments).throwable());
    };
    set_checked(services, request, entity, &field, value)
}

/// Gives a field a value that obeys the rules of the field.
pub(super) fn set_checked(
    services: &Services,
    request: &RequestHandle,
    entity: &Object,
    field: &Object,
    value: Value,
) -> Result<(), Throwable> {
    let name = own_field::name(field).map_err(throwable)?;
    let constraints = read(field, "constraints").map_err(throwable)?;
    let validator = services.meta_field_validator(request, &signed_in(services)?)?;
    let result = validator.check(entity, &name, &constraints, &value);
    result.map_err(save_error)?;
    own_field::set_value(field, value).map_err(throwable)
}
