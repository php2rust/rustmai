//! `EventSubscriber/EmailSentFieldSubscriber.php` and
//! `Form/Type/MetaDateTimePickerType.php`: the time of the last mail.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::form::date_time::DATE_TIME_PICKER_TYPE;
use kimai_rs::own_field::{self, OwnField};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;

const NAME: &str = "email_sent_date";
/// `MetaDateTimePickerType::class`.
const META_DATE_TIME_PICKER_TYPE: &str =
    "KimaiPlugin\\InvoiceEmailerBundle\\Form\\Type\\MetaDateTimePickerType";

/// `prepareField($definition)`.
pub(crate) fn sent_date() -> OwnField {
    OwnField {
        label: Some("Email date".to_owned()),
        ..OwnField::new(NAME, META_DATE_TIME_PICKER_TYPE)
    }
}

/// The stored time of the last mail.
fn value(invoice: &Object) -> Result<Value, Thrown> {
    let field = own_field::field(invoice, NAME)?;
    field.map_or(Ok(Value::Null), |field| own_field::value(&field))
}

/// The customer got a mail.
pub(crate) fn is_sent(invoice: &Object) -> Result<bool, Thrown> {
    Ok(value(invoice)?.is_truthy())
}

/// `updateEmailSentDate($invoice)`.
pub(crate) fn set_sent(invoice: &Object, date: &DateTimeImmutable) -> Result<(), Thrown> {
    if own_field::field(invoice, NAME)?.is_none() {
        own_field::add(invoice, &sent_date())?;
    }
    let field = own_field::field(invoice, NAME)?;
    field.map_or(Ok(()), |field| {
        own_field::set_value(&field, date.format("c").into())
    })
}

/// `MetaDateTimePickerType`: the field keeps a text.
pub(crate) struct MetaDateTimePickerType;

impl FormTypeInterface for MetaDateTimePickerType {
    fn class(&self) -> &'static str {
        META_DATE_TIME_PICKER_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(DATE_TIME_PICKER_TYPE.to_owned())
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let transformer = CallbackTransformer::new(
            |value| {
                let Some(text) = value.to_php_string().filter(|_| value.is_truthy()) else {
                    return Ok(Value::Null);
                };
                let date = DateTimeImmutable::new(&text.to_string_lossy(), None);
                Ok(DateTime::object(date.map_err(|error| thrown(&error))?))
            },
            |value| Ok(date_of(value).map_or(Value::Null, |date| date.format("c").into())),
        );
        builder.add_model_transformer(Arc::new(transformer), false)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
