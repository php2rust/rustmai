//! `src/Entity/InvoiceTemplate.php`: who sends an invoice, and how it is
//! made.

use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::collection_object::{self, ArrayCollectionObject};
use php2rs_doctrine_orm::object::{clone_object, method, register_method, void_method};

use super::Getter;
use crate::customer::formatted_address;
use crate::doctrine::entity::{read, read_text, related, text, write};
use crate::doctrine::getters::visible_meta_fields;
use crate::doctrine::mapping::INVOICE_TEMPLATE;
use crate::doctrine::methods::{getter, setter, text_setter};
use crate::timesheet::record::elements;

/// Gives a value the type of a property.
type Convert = fn(&Value) -> Value;

/// `Tax`: one kind of tax on an invoice.
#[derive(Debug, Clone, PartialEq)]
pub struct Tax {
    /// `TaxType`.
    pub kind: &'static str,
    /// The percentage.
    pub rate: f64,
    /// The message with the name.
    pub name: String,
    /// If an invoice shows the tax also when its rate is zero.
    pub is_shown: bool,
    pub note: Option<String>,
}

/// `getCompany()`: the customer who sends the invoice, or else the text.
///
/// # Errors
///
/// The object is no template.
pub fn company(template: &Object) -> Result<Option<String>, Thrown> {
    if let Some(sender) = related(template, "customer")? {
        for name in ["company", "name"] {
            if let Some(company) = text(&read(&sender, name)?) {
                return Ok(Some(company));
            }
        }
    }
    read(template, "company").map(|company| text(&company))
}

/// `getAddress()`.
///
/// # Errors
///
/// The object is no template.
pub fn address(template: &Object) -> Result<Option<String>, Thrown> {
    if let Some(sender) = related(template, "customer")?
        && let Some(address) = formatted_address(&sender)?
    {
        return Ok(Some(address));
    }
    read(template, "address").map(|address| text(&address))
}

/// `getVatId()`.
///
/// # Errors
///
/// The object is no template.
pub fn vat_id(template: &Object) -> Result<Option<String>, Thrown> {
    if let Some(sender) = related(template, "customer")?
        && let Some(number) = text(&read(&sender, "vatId")?)
    {
        return Ok(Some(number));
    }
    read(template, "vatId").map(|number| text(&number))
}

/// `getTaxRates()`: a template has one tax. A plugin of the original can give
/// others.
///
/// # Errors
///
/// The object is no template.
pub fn taxes(template: &Object) -> Result<Vec<Tax>, Thrown> {
    Ok(vec![Tax {
        kind: "standard",
        rate: to_float(&read(template, "vat")?),
        name: "vat".to_owned(),
        is_shown: true,
        note: None,
    }])
}

/// A copy with another name. The original keeps the custom fields at the
/// first template; here, the copy has its own ones.
///
/// # Errors
///
/// The object is no template.
pub fn duplicate(template: &Object) -> Result<Object, Thrown> {
    let copy = clone_object(template)?;
    let name = format!("{} (1)", read_text(template, "name")?);
    write(&copy, "name", name.into())?;
    Ok(copy)
}

/// `__clone()`.
fn separate(template: &Object) -> Result<(), Thrown> {
    let fields = elements(&read(template, "meta")?)?;
    write(template, "id", Value::Null)?;
    let copies = Value::Object(ArrayCollectionObject::new(PhpArray::new()));
    write(template, "meta", copies.clone())?;
    for field in fields {
        let copy = clone_object(&field)?;
        write(&copy, "template", Value::Object(template.clone()))?;
        collection_object::add(&copies, Value::Object(copy))?;
    }
    Ok(())
}

/// Declares the methods of the entity.
pub fn register() {
    let constructor = void_method(|this, _| {
        let empty = ArrayCollectionObject::new(PhpArray::new());
        write(this, "meta", Value::Object(empty))
    });
    register_method(INVOICE_TEMPLATE, "__construct", constructor);
    register_method(
        INVOICE_TEMPLATE,
        "__clone",
        void_method(|this, _| separate(this)),
    );
    for (name, property) in [
        ("getId", "id"),
        ("getName", "name"),
        ("getCustomer", "customer"),
        ("getTitle", "title"),
        ("getNumberGenerator", "numberGenerator"),
        ("getDueDays", "dueDays"),
        ("getVat", "vat"),
        ("getRenderer", "renderer"),
        ("getCalculator", "calculator"),
        ("getPaymentTerms", "paymentTerms"),
        ("getContact", "contact"),
        ("getPaymentDetails", "paymentDetails"),
        ("getLanguage", "language"),
        ("getMetaFields", "meta"),
    ] {
        getter(INVOICE_TEMPLATE, name, property);
    }
    let texts: [(_, Getter<String>); 3] = [
        ("getCompany", company),
        ("getAddress", address),
        ("getVatId", vat_id),
    ];
    for (name, read) in texts {
        let body = method(move |this, _| Ok(read(this)?.map_or(Value::Null, Value::from)));
        register_method(INVOICE_TEMPLATE, name, body);
    }
    let fields = method(|this, _| visible_meta_fields(this));
    register_method(INVOICE_TEMPLATE, "getVisibleMetaFields", fields);
    // Older templates ask for it. An invoice always has decimal hours.
    let is_decimal = method(|_, _| Ok(true.into()));
    register_method(INVOICE_TEMPLATE, "isDecimalDuration", is_decimal);
    for (name, property) in [
        ("setCustomer", "customer"),
        ("setTitle", "title"),
        ("setAddress", "address"),
        ("setCompany", "company"),
        ("setPaymentTerms", "paymentTerms"),
        ("setVatId", "vatId"),
        ("setContact", "contact"),
        ("setPaymentDetails", "paymentDetails"),
        ("setLanguage", "language"),
    ] {
        setter(INVOICE_TEMPLATE, name, property);
    }
    for (name, property) in [
        ("setName", "name"),
        ("setNumberGenerator", "numberGenerator"),
        ("setRenderer", "renderer"),
        ("setCalculator", "calculator"),
    ] {
        text_setter(INVOICE_TEMPLATE, name, property);
    }
    let numbers: [(_, _, Convert); 2] = [
        ("setDueDays", "dueDays", |days| to_int(days).into()),
        ("setVat", "vat", |rate| to_float(rate).into()),
    ];
    for (name, property, convert) in numbers {
        let body = void_method(move |this, call| {
            let value = call.argument(0);
            let is_missing = value.is_null();
            write(
                this,
                property,
                if is_missing { value } else { convert(&value) },
            )
        });
        register_method(INVOICE_TEMPLATE, name, body);
    }
}
