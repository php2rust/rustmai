//! The constraints of `src/Entity/Invoice.php` and
//! `src/Entity/InvoiceTemplate.php`, and those of the documents that a user
//! uploads (`src/Form/InvoiceDocumentUploadForm.php`).

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_doctrine_bridge::validator::constraints::unique_entity::UniqueEntity;
use symfony_http_foundation::uploaded_file::UploadedFile;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::callback::{Callback, CallbackTarget};
use symfony_validator::constraints::file::{File, FileOptions};
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

use super::DOMAIN;
use super::details::add_not_null;
use crate::invoice::document::{DocumentName, built_in};

/// The largest size of an uploaded document.
const MAX_SIZE: &str = "1024k";
const MIME_TYPES: [&str; 3] = [
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "application/vnd.oasis.opendocument.spreadsheet",
];

fn add_length(
    metadata: &mut ClassMetadata,
    property: &str,
    (min, max): (Option<i64>, i64),
) -> Result<(), Error> {
    let length = Length::new(LengthOptions {
        min,
        max: Some(max),
        ..LengthOptions::default()
    })?;
    metadata.add_property_constraint(property, Arc::new(length))?;
    Ok(())
}

fn add_not_blank(metadata: &mut ClassMetadata, property: &str) -> Result<(), Error> {
    let constraint = NotBlank::new(NotBlankOptions::default());
    metadata.add_property_constraint(property, Arc::new(constraint))?;
    Ok(())
}

/// The limits of the days to pay and of the tax, which both entities have.
fn add_limits(metadata: &mut ClassMetadata) -> Result<(), Error> {
    let limits = [
        ("dueDays", Value::Int(0), Value::Int(999)),
        ("vat", Value::Float(0.0), Value::Float(99.99)),
    ];
    for (property, min, max) in limits {
        add_not_null(metadata, &[property])?;
        let range = Range::new(RangeOptions {
            min,
            max,
            ..RangeOptions::default()
        })?;
        metadata.add_property_constraint(property, Arc::new(range))?;
    }
    Ok(())
}

/// Adds the constraints of an invoice.
pub(super) fn add_constraints(metadata: &mut ClassMetadata) -> Result<(), Error> {
    for property in ["invoiceNumber", "invoiceFilename"] {
        metadata.add_constraint(Arc::new(UniqueEntity::new(property)))?;
    }
    add_limits(metadata)?;
    let properties = [
        "invoiceNumber",
        "customer",
        "user",
        "createdAt",
        "total",
        "tax",
        "currency",
        "status",
        "invoiceFilename",
    ];
    add_not_null(metadata, &properties)?;
    add_length(metadata, "currency", (None, 3))?;
    add_length(metadata, "invoiceFilename", (Some(1), 150))
}

/// Adds the constraints of a template.
pub(super) fn add_template_constraints(metadata: &mut ClassMetadata) -> Result<(), Error> {
    metadata.add_constraint(Arc::new(UniqueEntity::new("name")))?;
    add_not_blank(metadata, "name")?;
    add_length(metadata, "name", (Some(1), 60))?;
    add_length(metadata, "title", (None, 255))?;
    add_not_blank(metadata, "title")?;
    add_length(metadata, "company", (None, 255))?;
    add_length(metadata, "vatId", (None, 50))?;
    add_limits(metadata)?;
    for property in ["calculator", "numberGenerator", "renderer"] {
        add_not_blank(metadata, property)?;
        add_length(metadata, property, (None, 20))?;
    }
    add_length(metadata, "language", (Some(2), 35))?;
    add_not_blank(metadata, "language")?;
    add_not_null(metadata, &["customer"])
}

/// `validateDocument($value, $context)`: the rules for the name of a file.
fn check_document(file: &UploadedFile, context: &mut ExecutionContext) -> Result<(), Error> {
    let name = file.get_client_original_name().to_string_lossy();
    let mut refuse = |code: u8, message: &str, parameter: Option<(&str, &str)>| {
        let mut violation = context.build_violation(message)?;
        if let Some((parameter, value)) = parameter {
            violation = violation.set_parameter(parameter, value);
        }
        violation
            .set_translation_domain(DOMAIN)
            .set_code(&format!("kimai-invoice-document-upload-0{code}"))
            .add_violation()
    };
    if built_in().any(|document| document.name == name) {
        let message = "This invoice document cannot be used, please rename the file and upload \
                       it again.";
        return refuse(1, message, None);
    }
    let Some(name) = DocumentName::parse(&name) else {
        let message =
            "This invoice document cannot be used, allowed file extensions are: %extensions%";
        let extensions = DocumentName::EXTENSIONS.join(", ");
        return refuse(2, message, Some(("%extensions%", &extensions)));
    };
    if !name.has_permitted_characters() {
        let message = "This invoice document cannot be used, filename may only contain the \
                       following ascii character: %character%";
        refuse(3, message, Some(("%character%", "A-Z a-z 0-9 _ -")))?;
    }
    if name.is_too_long() {
        let message = "This invoice document cannot be used, allowed filename length without \
                       extension is %character% character.";
        let length = DocumentName::MAX_LENGTH.to_string();
        refuse(4, message, Some(("%character%", &length)))?;
    }
    Ok(())
}

/// The constraints of an uploaded document.
///
/// # Errors
///
/// An option is not valid.
pub fn document_constraints() -> Result<[Arc<dyn Constraint>; 2], Error> {
    let file = File::new(FileOptions {
        max_size: Some(MAX_SIZE.into()),
        mime_types: Some(PhpArray::list(MIME_TYPES.map(Value::from)).into()),
        mime_types_message: Some("This file type is not allowed".to_owned()),
        ..FileOptions::default()
    })?;
    let name = CallbackTarget::closure(|value, context, _| {
        value
            .as_object()
            .and_then(|file| file.downcast_ref::<UploadedFile>())
            .map_or(Ok(()), |file| check_document(file, context))
    });
    let name = Callback::new(name, Common::default());
    Ok([Arc::new(file), Arc::new(name)])
}
