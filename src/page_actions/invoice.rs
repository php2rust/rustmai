//! `src/EventSubscriber/Actions/Invoice*Subscriber.php`: the buttons for
//! invoices, their templates and their documents.

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Value, php_array};
use twig::Error;

use super::{Actions, Context};
use crate::doctrine::entity::{id_of, read_text};
use crate::invoice::entity::{CANCELED, PENDING};

/// `InvoiceSubscriber`: the buttons of an invoice.
pub(super) fn entity(context: &Context<'_>, invoice: &Object) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    let Some(id) = id_of(invoice)? else {
        return Ok(actions);
    };
    let path = |route: &str| context.path(route, php_array!["id" => id]);
    // The script of the list sends the token.
    let change = |status: &str| {
        let parameters = php_array!["id" => id, "status" => status];
        let url = context.path("admin_invoice_status", parameters)?;
        Ok::<_, Error>(php_array![
            "url" => "#",
            "onclick" => "return kimaiInvoiceStatus(this)",
            "attr" => php_array!["data-href" => url],
        ])
    };
    let status = read_text(invoice, "status")?;
    let can_edit = context.can("create_invoice")?;
    if can_edit {
        actions.add("edit", context.edit(path("admin_invoice_edit")?));
    }
    if context.can("view_invoice")? {
        let url = path("admin_invoice_download")?;
        actions.add("download", php_array!["url" => url, "target" => "_blank"]);
    }
    let mut changes = Vec::new();
    if can_edit && status == PENDING {
        let url = path("admin_invoice_paid")?;
        let paid = php_array!["url" => url, "class" => "modal-ajax-form"];
        changes.push(("invoice.paid", paid));
    } else if can_edit && context.is_index() {
        changes.push(("invoice.pending", change(PENDING)?));
    }
    if context.is_index() && status != CANCELED {
        changes.push(("invoice.cancel", change(CANCELED)?));
    }
    if !actions.items.is_empty() && !changes.is_empty() {
        actions.add_divider();
    }
    for (name, action) in changes {
        actions.add(name, action);
    }
    if context.can("delete_invoice")? {
        actions.add_divider();
        let url = path("delete_invoice")?;
        actions.add_confirmed_delete(url, "kimai.invoiceUpdate");
    }
    Ok(actions)
}

/// `InvoiceArchiveSubscriber`: the button of the list.
pub(super) fn list(context: &Context<'_>) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    actions.add_quick_export(context.path("invoice_export", PhpArray::new())?);
    Ok(actions)
}

/// `InvoiceDocumentSubscriber`: the buttons of an uploaded document.
pub(super) fn document(context: &Context<'_>, payload: &PhpArray) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    let value = |name: &str| payload.get(&Key::from(name)).cloned().unwrap_or_default();
    let id = match value("document") {
        Value::Object(document) => document.call_method("getId", &[]),
        _ => None,
    };
    let Some(id) = id.transpose()? else {
        return Ok(actions);
    };
    if !context.can("manage_invoice_template")? {
        return Ok(actions);
    }
    let parameters = php_array!["document" => id.clone()];
    let url = context.path("admin_invoice_document_download", parameters)?;
    actions.add("download", php_array!["url" => url]);
    if !value("in_use").is_truthy() {
        let url = context.path("delete_invoice_document", php_array!["id" => id])?;
        actions.add_confirmed_delete(url, "kimai.invoiceDocumentUpdate");
    }
    Ok(actions)
}

/// `InvoiceTemplateSubscriber`: the buttons of a template.
pub(super) fn template(context: &Context<'_>, template: &Object) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    let Some(id) = id_of(template)? else {
        return Ok(actions);
    };
    if !context.can("manage_invoice_template")? {
        return Ok(actions);
    }
    let path = |route: &str| context.path(route, php_array!["id" => id]);
    actions.add("edit", context.edit(path("admin_invoice_template_edit")?));
    let url = path("admin_invoice_template_copy")?;
    let copy = php_array!["url" => url, "class" => "modal-ajax-form"];
    actions.add("copy", copy);
    let url = path("delete_invoice_template")?;
    actions.add_confirmed_delete(url, "kimai.invoiceTemplateUpdate");
    Ok(actions)
}

/// `InvoiceTemplatesSubscriber`: the buttons of the list with the templates.
pub(super) fn templates(context: &Context<'_>) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    let path = |route: &str| context.path(route, PhpArray::new());
    if context.can("manage_invoice_template")? {
        let create = php_array![
            "url" => path("admin_invoice_template_create")?,
            "class" => "modal-ajax-form",
            "title" => "create",
        ];
        actions.add("create", create);
    }
    if context.can("upload_invoice_template")? {
        let upload = php_array![
            "url" => path("admin_invoice_document_upload")?,
            "title" => "invoice_renderer",
            "translation_domain" => "invoice-renderer",
        ];
        actions.add("upload", upload);
    }
    Ok(actions)
}
