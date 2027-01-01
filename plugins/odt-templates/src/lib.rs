//! A port of [`OdtTemplatesBundle`](https://github.com/FaliseDotCom/kimai-odt-templates-bundle).
//!
//! Exports and invoices from text documents of `LibreOffice`. The templates for
//! exports are in `EXPORT_DOCUMENT_DIR`, or else in `var/export`, and in the
//! directories of the setting `kimai.export.documents`. The original repository
//! has two examples in `Resources/examples`.

mod controller;
mod document;
mod export;
mod form;
mod invoice;
mod library;
mod xml;

use std::sync::Arc;

use kimai_rs::export::OwnExporter;
use kimai_rs::form::FormContext;
use kimai_rs::invoice::document::OwnRenderer;
use kimai_rs::page_actions::{Actions, Buttons};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::controller::{DELETE, DOWNLOAD, ROUTE};
use crate::library::OdtTemplate;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The permission for the documents of invoices.
const PERMISSION: &str = "upload_invoice_template";

/// The plugin.
pub struct OdtTemplates;

impl Plugin for OdtTemplates {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "OdtTemplatesBundle",
            name: "ODT templates",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        vec![controller::class(services)]
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn form_types(&self, _: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(form::UploadForm)]
    }

    fn timesheet_exporters(&self) -> Vec<Arc<dyn OwnExporter>> {
        export::formats()
    }

    fn exporters(&self) -> Vec<Arc<dyn OwnExporter>> {
        export::formats()
    }

    fn invoice_renderers(&self) -> &'static [&'static dyn OwnRenderer] {
        &[&invoice::OdtInvoice]
    }

    /// `ActionsSubscriber`.
    fn change_actions(&self, buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
        let context = buttons.context;
        match buttons.name {
            "invoice_templates" if (context.is_granted)(PERMISSION, &Value::Null)? => {
                let link = php_array![
                    "url" => context.path(ROUTE, PhpArray::new())?,
                    "icon" => "upload",
                    "title" => "odt.title",
                    "translation_domain" => form::DOMAIN,
                ];
                actions.add(ROUTE, link);
            }
            ROUTE => {
                let url = context.path("admin_invoice_template", PhpArray::new())?;
                actions.add("back", php_array!["url" => url, "title" => "back"]);
            }
            "odt_template" => {
                let template = buttons.payload.get(&Key::from("template"));
                let template = template.and_then(Value::as_object);
                let template = template.and_then(|object| object.downcast_ref::<OdtTemplate>());
                if let Some(template) = template {
                    let mut names = php_array![
                        "kind" => template.kind.name(),
                        "name" => template.file_name(),
                    ];
                    let url = context.path(DOWNLOAD, names.clone())?;
                    actions.add("download", php_array!["url" => url]);
                    if template.used_by.is_empty() {
                        names.insert("token", template.token.as_str().into());
                        actions.add_confirmed_link(context.path(DELETE, names)?);
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}
