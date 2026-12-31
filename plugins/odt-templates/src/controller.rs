//! `Controller/TemplateController.php`: the page with the templates.

use std::fs;
use std::sync::Arc;

use kimai_rs::controller::form_page::{UPDATE_SUCCESS, flash_error, is_sent};
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    action, deny_access_unless_granted, flash, locale, redirect_to_route, render, send_file,
    signed_in, url,
};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_error::FormError;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_foundation::uploaded_file::UploadedFile;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_csrf::csrf_token::CsrfToken;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::PERMISSION;
use crate::form::{DOMAIN, UPLOAD_FORM};
use crate::library::{Library, OdtTemplate, TemplateKind, file_name_for};

const CLASS: &str = "KimaiPlugin\\OdtTemplatesBundle\\Controller\\TemplateController";
/// The routes. The first is also the name of the buttons of the page.
pub(crate) const ROUTE: &str = "odt_templates";
pub(crate) const DOWNLOAD: &str = "odt_template_download";
pub(crate) const DELETE: &str = "odt_template_delete";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let names = || ["kind", "name"].map(|name| Parameter::new(name).typed("string"));
    Class::new(CLASS)
        .with_method(action(services, CLASS, "index", vec![], index))
        .with_method(action(
            services,
            CLASS,
            "download",
            names().into(),
            download,
        ))
        .with_method(action(services, CLASS, "delete", names().into(), delete))
}

fn library(services: &Services) -> Result<Library<'_>, Throwable> {
    let sql = "SELECT name, renderer FROM kimai2_invoice_templates ORDER BY id";
    let rows = services.database.rows(sql, &PhpArray::new());
    let rows = rows.map_err(throwable)?;
    let uses = rows.iter().map(|row| {
        let text = |name: &str| {
            let text = row.get(&name.into()).and_then(Value::to_php_string);
            text.unwrap_or_default().to_string_lossy().into_owned()
        };
        (text("name"), text("renderer"))
    });
    let token = services.csrf_tokens.get_token(DELETE).map_err(throwable)?;
    Ok(Library {
        invoices: &services.config().invoice_document_dir,
        uses: uses.collect(),
        token: token.get_value().to_owned(),
    })
}

/// `index($request)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let options = php_array![
        "action" => url(services, ROUTE, PhpArray::new())?,
        "method" => "POST",
    ];
    let form = services
        .form_factory(request, &signed_in(services)?)?
        .create(UPLOAD_FORM, Value::Null, options)
        .map_err(throwable)?;
    let library = library(services)?;
    if is_sent(request, &form)? && upload(request, &library, &form)? {
        flash(request, "success", UPDATE_SUCCESS)?;
        return redirect_to_route(services, request, ROUTE);
    }
    let view = form.create_view(None).map_err(throwable)?;
    let templates = library.templates().into_iter().map(Value::new_object);
    let page = PageSetup::new("odt.title").with_domain(DOMAIN);
    let parameters = php_array![
        "page_setup" => page.with_actions(ROUTE).value(),
        "form" => view_object(&view),
        "templates" => PhpArray::list(templates),
    ];
    render(
        services,
        request,
        "@OdtTemplates/templates.html.twig",
        parameters,
    )
}

/// `upload($form)`: stores the file, or adds the problem to the form.
fn upload(
    request: &RequestHandle,
    library: &Library<'_>,
    form: &FormRef,
) -> Result<bool, Throwable> {
    let data = |name: &str| {
        let field = form.get(name).and_then(|field| field.get_data());
        field.map_err(throwable)
    };
    let kind = data("kind")?.to_php_string().unwrap_or_default();
    let document = data("document")?;
    let document = document.as_object();
    let file = document.and_then(|file| file.downcast_ref::<UploadedFile>());
    let (Some(file), Some(kind)) = (file, TemplateKind::from_name(&kind.to_string_lossy())) else {
        return Ok(false);
    };
    let original = file.get_client_original_name().to_string_lossy();
    let name = file_name_for(&original).map_err(throwable)?;
    let content = file.get_content().map_err(throwable)?;
    let replaces = data("replace")?.is_truthy();
    let problem = library.problem((&original, &content), kind, name.as_deref(), replaces);
    if let Some(problem) = problem {
        let name = php_array!["%name%" => name.unwrap_or_default()];
        let translator = RequestTranslator::new(locale(request));
        let text = translator.trans(Some(problem.as_bytes()), &name, Some(DOMAIN), None);
        let error = FormError::message(text.map_err(throwable)?.to_string_lossy());
        let field = form.get("document").map_err(throwable)?;
        field.add_error(error).map_err(throwable)?;
        return Ok(false);
    }
    let directory = library.directory(kind);
    // The next step reports a directory that cannot be made.
    let _ = fs::create_dir_all(&directory);
    let directory = directory.as_os_str().as_encoded_bytes();
    let name = name.unwrap_or_default();
    if let Err(error) = file.move_to(directory, Some(name.as_bytes())) {
        flash_error(request, &error.to_string(), "action.upload.error")?;
        return Ok(false);
    }
    Ok(true)
}

/// The template that the arguments of a route name.
fn template(services: &Services, arguments: &[Value]) -> Result<OdtTemplate, Throwable> {
    let text = |index| {
        let text = arguments.get(index).and_then(Value::to_php_string);
        text.unwrap_or_default().to_string_lossy().into_owned()
    };
    let name = text(2);
    let kind = TemplateKind::from_name(&text(1));
    let library = library(services)?;
    let template = kind.and_then(|kind| library.find(kind, &name));
    template.ok_or_else(|| {
        let message = format!("Unknown ODT template: {name}");
        HttpException::not_found(HttpArgs::message(message)).throwable()
    })
}

/// `download($kind, $name)`.
fn download(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let template = template(services, arguments)?;
    send_file(&template.path, &template.file_name())
}

/// `delete($kind, $name, $request)`: the link has a token.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let token = request.with(|request| request.query().get_string("token", ""));
    let token = token.map_err(throwable)?;
    let token = CsrfToken::new(DELETE, Some(&token.to_string_lossy()));
    let is_valid = services.csrf_tokens.is_token_valid(&token);
    if !is_valid.map_err(throwable)? {
        let message = "Invalid security token for deleting a template.";
        return Err(HttpException::access_denied(HttpArgs::message(message)).throwable());
    }
    let template = template(services, arguments)?;
    let result = if template.used_by.is_empty() {
        let name = template.file_name();
        let failed = |_| format!("The file {name} could not be deleted.");
        fs::remove_file(&template.path).map_err(failed)
    } else {
        let user = &template.used_by;
        Err(format!("The invoice template {user} uses this document."))
    };
    match result {
        Ok(()) => flash(request, "success", "action.delete.success")?,
        Err(message) => flash_error(request, &message, "action.delete.error")?,
    }
    redirect_to_route(services, request, ROUTE)
}
