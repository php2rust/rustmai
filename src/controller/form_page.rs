//! What the pages with a form share (`AbstractController`).

use php2rs_compatibility_tools::value::{PhpArray, php_array};
use symfony_form::form_error::FormError;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request_object::RequestObject;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use symfony_translation_contracts::TranslatorInterface as _;
use symfony_validator::constraint_violation_list::ConstraintViolationList;

use super::{flash, locale};
use crate::error::throwable;
use crate::twig::translator::RequestTranslator;
use crate::validator::SaveError;

/// The message when a record is saved.
pub const UPDATE_SUCCESS: &str = "action.update.success";
/// The message when a record is not saved.
pub const UPDATE_ERROR: &str = "action.update.error";

/// `handleRequest()`; the result tells if the user sent valid data.
///
/// # Errors
///
/// What the form reports.
pub fn is_sent(request: &RequestHandle, form: &FormRef) -> Result<bool, Throwable> {
    form.handle_request(&RequestObject::value(request.clone()))
        .map_err(throwable)?;
    Ok(form.is_submitted() && form.is_valid().map_err(throwable)?)
}

/// `new Response()`: the user cannot see the page of the stored entity.
///
/// # Errors
///
/// The response is not valid.
pub fn empty_response() -> Result<Response, Throwable> {
    let headers = ResponseHeaderBag::new(Vec::<(&str, &str)>::new()).map_err(throwable)?;
    Response::new(None::<&str>, 200, headers).map_err(throwable)
}

/// `flashException($exception, $translationKey)`.
///
/// # Errors
///
/// The text cannot be translated, or there is no session.
pub fn flash_error(request: &RequestHandle, reason: &str, key: &str) -> Result<(), Throwable> {
    const DOMAIN: Option<&str> = Some("flashmessages");
    let translator = RequestTranslator::new(locale(request));
    let translate = |text: &str, parameters: &PhpArray| {
        let text = translator.trans(Some(text.as_bytes()), parameters, DOMAIN, None);
        text.map(|text| text.to_string_lossy().into_owned())
            .map_err(throwable)
    };
    let reason = translate(reason, &PhpArray::new())?;
    let text = translate(key, &php_array!["%reason%" => reason])?;
    flash(request, "error", &text)
}

/// Shows a rule that the value of a field breaks. The page checks the rule. A field whose value the form cannot read
/// has its own error, and it shows no rule.
pub(super) fn add_rule(
    request: &RequestHandle,
    field: &FormRef,
    rule: &str,
) -> Result<(), Throwable> {
    if !field.is_synchronized() {
        return Ok(());
    }
    let translator = RequestTranslator::new(locale(request));
    let text = translator.trans(
        Some(rule.as_bytes()),
        &PhpArray::new(),
        Some("validators"),
        None,
    );
    let error = FormError::message(text.map_err(throwable)?.to_string_lossy());
    field.add_error(error).map_err(throwable)
}

/// Shows the rules that a record breaks in the form.
///
/// # Errors
///
/// The form is not complete.
pub fn add_violations(
    form: &FormRef,
    violations: &ConstraintViolationList,
) -> Result<(), Throwable> {
    for violation in violations.iter() {
        let text = violation.get_message().to_php_string();
        let error = FormError::message(text.to_string_lossy());
        form.add_error(error).map_err(throwable)?;
    }
    Ok(())
}

/// `handleFormUpdateException($exception, $form)`.
///
/// # Errors
///
/// What the form or the session reports.
pub fn show_save_error(
    request: &RequestHandle,
    error: &SaveError,
    form: &FormRef,
) -> Result<(), Throwable> {
    match error {
        SaveError::Invalid(violations) => add_violations(form, violations),
        SaveError::Other(thrown) => {
            flash_error(request, &thrown.message.to_string_lossy(), UPDATE_ERROR)
        }
    }
}
