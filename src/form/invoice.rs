//! `src/Form/InvoiceTemplateForm.php`, `src/Form/InvoiceEditForm.php`,
//! `src/Form/InvoiceDocumentUploadForm.php` and their field types.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{
    choice_type, file_type, form_type, integer_type, number_type, text_type, textarea_type,
};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_options_resolver::OptionsResolver;
use symfony_validator::validator::ConstraintObject;

use super::entity::{INVOICE_TEMPLATE_TYPE, LANGUAGE_TYPE};
use super::fields::{DATE_PICKER_TYPE, META_FIELDS_TYPE, SimpleType};
use super::select::CUSTOMER_TYPE;
use super::{FormContext, set_defaults};
use crate::doctrine::mapping::{INVOICE, INVOICE_TEMPLATE};
use crate::invoice::calculator::{self, Calculator};
use crate::invoice::document::{self, Document, Renderer};
use crate::invoice::number;
use crate::validator::invoice::document_constraints;

/// `InvoiceTemplateForm::class`.
pub const INVOICE_TEMPLATE_FORM: &str = "App\\Form\\InvoiceTemplateForm";
/// `InvoiceEditForm::class`.
pub const INVOICE_EDIT_FORM: &str = "App\\Form\\InvoiceEditForm";
/// `InvoiceDocumentUploadForm::class`.
pub const INVOICE_DOCUMENT_UPLOAD_FORM: &str = "App\\Form\\InvoiceDocumentUploadForm";
/// The form with the template and the date for one customer, which
/// `InvoiceController::indexAction()` builds without a class.
pub const INVOICE_CUSTOMER_FORM: &str = "App\\Form\\InvoiceCustomerForm";
/// `InvoiceStatusType::class`.
pub(super) const INVOICE_STATUS_TYPE: &str = "App\\Form\\Type\\InvoiceStatusType";
/// `InvoiceCalculatorType::class`.
const INVOICE_CALCULATOR_TYPE: &str = "App\\Form\\Type\\InvoiceCalculatorType";
/// `InvoiceNumberGeneratorType::class`.
const INVOICE_NUMBER_GENERATOR_TYPE: &str = "App\\Form\\Type\\InvoiceNumberGeneratorType";
/// `InvoiceRendererType::class`.
const INVOICE_RENDERER_TYPE: &str = "App\\Form\\Type\\InvoiceRendererType";

/// The types of this file.
pub(super) fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    vec![
        Arc::new(TemplateForm),
        Arc::new(EditForm),
        Arc::new(CustomerForm),
        Arc::new(UploadForm),
        Arc::new(RendererType(Arc::clone(context))),
        Arc::new(SimpleType {
            class: INVOICE_CALCULATOR_TYPE,
            parent: choice_type::CLASS,
            defaults: || {
                let names = calculator::calculators().map(Calculator::id);
                let choices: PhpArray = names.map(|name| (name, Value::from(name))).collect();
                php_array![
                    "label" => "invoice_calculator",
                    "choices" => choices,
                    "help" => "invoice_calculator.help",
                    "translation_domain" => "invoice-calculator",
                ]
            },
        }),
        Arc::new(SimpleType {
            class: INVOICE_NUMBER_GENERATOR_TYPE,
            parent: choice_type::CLASS,
            defaults: || {
                let mut choices = PhpArray::new();
                for generator in number::generators() {
                    let label = format!("invoice_number_generator.{}", generator.id());
                    choices.insert(label.as_str(), generator.id().into());
                }
                php_array![
                    "label" => "invoice_number_generator",
                    "choices" => choices,
                    "search" => false,
                ]
            },
        }),
        Arc::new(SimpleType {
            class: INVOICE_STATUS_TYPE,
            parent: choice_type::CLASS,
            defaults: || php_array!["label" => "status", "multiple" => true, "choices" => statuses()],
        }),
    ]
}

/// The states of an invoice with their labels.
fn statuses() -> PhpArray {
    let states = crate::invoice::entity::STATES.into_iter();
    states
        .map(|status| (format!("status.{status}"), Value::from(status)))
        .map(|(label, status)| (Key::from(label.as_str()), status))
        .collect()
}

/// `getGroupBy($value, $label, $index)`: the group of a document.
fn group_of(renderer: Renderer) -> &'static str {
    match renderer {
        Renderer::Html => "HTML",
        Renderer::Pdf => "PDF",
        Renderer::Word => "Word",
        Renderer::Workbook => "Excel",
        Renderer::OpenWorkbook => "LibreOffice",
        Renderer::Own(own) => own.0.group(),
    }
}

/// The documents that have a renderer, in groups.
fn documents(documents: &[Document]) -> PhpArray {
    let mut groups = PhpArray::new();
    for document in documents {
        let Some(renderer) = document.renderer() else {
            continue;
        };
        let group = Key::from(group_of(renderer));
        let mut choices = match groups.get(&group) {
            Some(Value::Array(choices)) => choices.clone(),
            _ => PhpArray::new(),
        };
        choices.insert(document.id(), Value::from(document.id()));
        groups.insert(group, Value::from(choices));
    }
    groups
}

/// `InvoiceRendererType`: the documents from which an invoice is made.
struct RendererType(Arc<FormContext>);

impl FormTypeInterface for RendererType {
    fn class(&self) -> &'static str {
        INVOICE_RENDERER_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let choices = documents(&document::all(&self.0.invoice_documents));
        set_defaults(
            resolver,
            [
                ("label", "invoice_renderer".into()),
                ("choices", choices.into()),
                ("translation_domain", "invoice-renderer".into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Adds fields that have a type and options.
fn add_all<const N: usize>(
    builder: &dyn FormBuilderInterface,
    fields: [(&str, &str, PhpArray); N],
) -> Result<(), Error> {
    for (name, class, options) in fields {
        builder.add(name.into(), Some(class), options)?;
    }
    Ok(())
}

/// The attributes of a form that a script sends.
fn attributes(event: &str) -> PhpArray {
    php_array![
        "data-form-event" => event,
        "data-msg-success" => "action.update.success",
        "data-msg-error" => "action.update.error",
    ]
}

/// `InvoiceTemplateForm`.
struct TemplateForm;

impl FormTypeInterface for TemplateForm {
    fn class(&self) -> &'static str {
        INVOICE_TEMPLATE_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let labelled = |label: &str| php_array!["label" => label];
        let optional = |label: &str| php_array!["label" => label, "required" => false];
        let customer = php_array![
            "required" => true,
            "label" => "sending_company",
            "placeholder" => "",
            "help" => "sending_company.help",
        ];
        let tax = php_array!["label" => "tax_rate", "scale" => 3];
        let empty = PhpArray::new;
        add_all(
            builder,
            [
                ("name", text_type::CLASS, labelled("name")),
                ("title", text_type::CLASS, labelled("title")),
                ("contact", textarea_type::CLASS, optional("contact")),
                (
                    "paymentTerms",
                    textarea_type::CLASS,
                    optional("payment_terms"),
                ),
                (
                    "paymentDetails",
                    textarea_type::CLASS,
                    optional("invoice_bank_account"),
                ),
                ("dueDays", integer_type::CLASS, labelled("due_days")),
                ("vat", number_type::CLASS, tax),
                ("renderer", INVOICE_RENDERER_TYPE, empty()),
                ("calculator", INVOICE_CALCULATOR_TYPE, empty()),
                ("numberGenerator", INVOICE_NUMBER_GENERATOR_TYPE, empty()),
                ("language", LANGUAGE_TYPE, empty()),
                ("customer", CUSTOMER_TYPE, customer),
                ("metaFields", META_FIELDS_TYPE, empty()),
            ],
        )
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("data_class", INVOICE_TEMPLATE.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "admin_invoice_template".into()),
                ("attr", attributes("kimai.invoiceTemplateUpdate").into()),
                ("docu_chapter", "invoices.html".into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `InvoiceEditForm`. The date picker already has the time zone of the user.
struct EditForm;

impl FormTypeInterface for EditForm {
    fn class(&self) -> &'static str {
        INVOICE_EDIT_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let comment = php_array!["label" => "description", "required" => false];
        let status = php_array![
            "choices" => statuses(),
            "label" => "status",
            "required" => true,
        ];
        let payment = php_array!["label" => "invoice.payment_date", "required" => false];
        add_all(
            builder,
            [
                ("comment", textarea_type::CLASS, comment),
                ("status", choice_type::CLASS, status),
                ("paymentDate", DATE_PICKER_TYPE, payment),
                ("metaFields", META_FIELDS_TYPE, PhpArray::new()),
            ],
        )
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let attributes = php_array!["data-form-event" => "kimai.invoiceUpdate"];
        set_defaults(
            resolver,
            [("data_class", INVOICE.into()), ("attr", attributes.into())],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The form with the template and the date for one customer.
struct CustomerForm;

impl FormTypeInterface for CustomerForm {
    fn class(&self) -> &'static str {
        INVOICE_CUSTOMER_FORM
    }

    fn get_parent(&self) -> Option<String> {
        Some(form_type::CLASS.to_owned())
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let date = php_array![
            "required" => true,
            "label" => "invoice_date",
            "help" => "invoice_date.help",
        ];
        add_all(
            builder,
            [
                ("template", INVOICE_TEMPLATE_TYPE, PhpArray::new()),
                ("invoiceDate", DATE_PICKER_TYPE, date),
            ],
        )
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(resolver, [("csrf_protection", false.into())])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `InvoiceDocumentUploadForm`, without the documents that no renderer of
/// this program can use.
struct UploadForm;

impl FormTypeInterface for UploadForm {
    fn class(&self) -> &'static str {
        INVOICE_DOCUMENT_UPLOAD_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let constraints = document_constraints().map_err(|error| Error::php(error.to_thrown()))?;
        let document = php_array![
            "label" => "invoice_renderer",
            "translation_domain" => "invoice-renderer",
            "help" => "help.upload",
            "help_translation_parameters" => php_array!["%extensions%" => "DOCX, ODS, XLSX"],
            "mapped" => false,
            "required" => true,
            "constraints" => ConstraintObject::list(&constraints),
        ];
        add_all(builder, [("document", file_type::CLASS, document)])
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "admin_invoice_document_upload".into()),
                ("attr", attributes("kimai.invoiceTemplateUpdate").into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
