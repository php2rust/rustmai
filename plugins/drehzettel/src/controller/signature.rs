//! `Controller/SignatureController.php`.

use std::sync::Arc;

use kimai_rs::controller::form_page::is_sent;
use kimai_rs::error::{message, throwable};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_foundation::uploaded_file::UploadedFile;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::numbers;
use crate::form::{SIGNATURE_FORM, SIGNATURE_TOKEN};
use crate::page::{After, OWN, Page, Target, form_view};

const CLASS: &str = "KimaiPlugin\\DrehzettelBundle\\Controller\\SignatureController";
const PAGE: &str = "drehzettel_signature";
const DELETE: &str = "drehzettel_signature_delete";
const FIELD: &str = "signature";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(numbers(services, CLASS, "edit", &[], edit))
        .with_method(numbers(services, CLASS, "delete", &[], delete))
}

/// The content of the file that the user sent.
fn sent(form: &FormRef) -> Result<Vec<u8>, Throwable> {
    let file = form.get(FIELD).and_then(|field| field.get_data());
    let file = file.map_err(throwable)?;
    let file = file.as_object();
    let file = file.and_then(|file| file.downcast_ref::<UploadedFile>());
    let file = file.ok_or_else(|| message("The form has no file."))?;
    let path = String::from_utf8_lossy(file.get_pathname()).into_owned();
    std::fs::read(path).map_err(|error| message(error.to_string()))
}

/// `edit()`.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, OWN)?;
    let (store, user) = (page.store(), page.user.id());
    let form = page.form(SIGNATURE_FORM, Value::Null, PhpArray::new())?;
    if is_sent(request, &form)? {
        match store.save_picture(user, &sent(&form)?) {
            Ok(()) => {
                page.flash_success("action.update.success")?;
                return page.redirect(Target::plain(PAGE));
            }
            Err(error) if error.class.as_bytes() == b"InvalidArgumentException" => {
                page.add_error(&form, Some(FIELD), "drehzettel.signature.invalid_content")?;
            }
            Err(error) => return Err(throwable(error)),
        }
    }
    let stored = store.signature(user).map_err(throwable)?;
    let delete = match &stored {
        Some(_) => page.url(Target::plain(DELETE))?,
        None => Value::Null,
    };
    let payload = php_array![
        "back" => page.url(Target::plain("drehzettel_overview"))?,
        "delete" => delete,
    ];
    let title = page.text("drehzettel.signature")?;
    let stored = stored.map_or(Value::Null, |stored| stored.data_uri().into());
    let parameters = php_array![
        "page_setup" => page.setup("drehzettel_form", Some(&title), payload)?,
        "form" => form_view(&form)?,
        "signature" => stored,
    ];
    page.render("signature", parameters)
}

/// `delete()`.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, OWN)?;
    let form = page.plain_form(SIGNATURE_TOKEN, Target::plain(DELETE))?;
    if is_sent(request, &form)? {
        let deleted = page.store().delete_signature(page.user.id());
        deleted.map_err(throwable)?;
        page.flash_success("action.delete.success")?;
        return page.done(Target::plain(PAGE), After::Open);
    }
    let title = page.text("drehzettel.signature")?;
    let parameters = php_array![
        "page_setup" => page.setup("drehzettel_form", Some(&title), PhpArray::new())?,
        "form" => form_view(&form)?,
        "item" => title,
        "message" => page.text("drehzettel.signature.delete_warning")?,
        "back" => page.url(Target::plain(PAGE))?,
    ];
    page.render("delete", parameters)
}
