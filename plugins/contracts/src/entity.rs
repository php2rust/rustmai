//! `Entity/Contract.php` and `Entity/License.php`.

use std::sync::Arc;

use kimai_rs::doctrine::entity::{read, read_text, related, text, write};
use kimai_rs::doctrine::mapping::CUSTOMER;
use kimai_rs::doctrine::mapping::property::{
    Property, class_attributes, column, declare, join_column,
};
use kimai_rs::doctrine::methods::{getter, setter};
use kimai_rs::plugin::EntityClass;
use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::date::{DateTimeImmutable, date_default_timezone_get};
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::mapping::attributes::Column;
use php2rs_doctrine_orm::object::{construct, method, register_method, void_method};
use symfony_doctrine_bridge::validator::constraints::unique_entity::UniqueEntity;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::abstract_comparison::ZeroComparisonOptions;
use symfony_validator::constraints::callback::{Callback, CallbackTarget};
use symfony_validator::constraints::comparisons::Positive;
use symfony_validator::constraints::currency::Currency;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

/// `Contract::class`.
pub(crate) const CONTRACT: &str = "KimaiPlugin\\ContractsBundle\\Entity\\Contract";
/// `License::class`.
pub(crate) const LICENSE: &str = "KimaiPlugin\\ContractsBundle\\Entity\\License";

const MONTHS_PER_YEAR: i64 = 12;

pub(crate) static ENTITIES: [EntityClass; 2] = [
    EntityClass {
        class: LICENSE,
        mapping: map_license,
        methods: license_methods,
        rules: license_rules,
    },
    EntityClass {
        class: CONTRACT,
        mapping: map_contract,
        methods: contract_methods,
        rules: contract_rules,
    },
];

/// An amount of money, which is a text in PHP.
fn price(name: &str, column_name: &str) -> Property {
    let column = Column {
        precision: Some(10),
        scale: Some(2),
        nullable: true,
        ..column(column_name, "decimal")
    };
    Property::nullable(name, "string", vec![column.into()])
}

fn day(name: &str, column_name: &str) -> Property {
    Property::optional(name, "DateTime", column_name, "date")
}

fn map_license() {
    let properties = vec![
        Property::id(),
        Property::text("name", "name", 150, false),
        Property::text("vendor", "vendor", 150, true),
        price("purchasePrice", "purchase_price"),
        Property::text("currency", "currency", 3, false).starts_with("EUR".into()),
        Property::optional("termMonths", "int", "term_months", "integer"),
        day("renewalDate", "renewal_date"),
        day("cancelledDate", "cancelled_date"),
    ];
    let attributes = class_attributes(LICENSE, "kimai2_contracts_licenses");
    declare(LICENSE, attributes, properties);
}

fn map_contract() {
    let optional =
        |name, class| Property::many_to_one(name, class, None, join_column(true, "SET NULL"));
    let properties = vec![
        Property::id(),
        optional("customer", CUSTOMER),
        Property::text("customerName", "customer_name", 150, true),
        Property::text("name", "name", 150, false),
        Property::long_text("comment", "comment"),
        day("start", "start"),
        day("end", "end"),
        Property::flag("visible", "visible", true),
        price("price", "price"),
        Property::optional("termMonths", "int", "term_months", "integer"),
        day("lastInvoiceDate", "last_invoice_date"),
        Property::flag("invoiceByEmail", "invoice_by_email", false),
        optional("license", LICENSE),
        Property::optional("createdAt", "DateTime", "created_at", "datetime"),
        Property::text("externalId", "external_id", 64, true),
    ];
    let attributes = class_attributes(CONTRACT, "kimai2_contracts");
    declare(CONTRACT, attributes, properties);
}

/// The value of an amount as a number.
pub(crate) fn amount(entity: &Object, property: &str) -> Result<Value, Thrown> {
    let amount = read(entity, property)?;
    Ok(if amount.is_null() {
        amount
    } else {
        Value::Float(to_float(&amount))
    })
}

/// Declares the methods that read and change an amount.
fn amount_methods(class: &str, [get, set]: [&str; 2], property: &'static str) {
    let get_amount = method(move |this, _| amount(this, property));
    register_method(class, get, get_amount);
    let set_amount = void_method(move |this, call| {
        let amount = call.argument(0);
        let amount = if amount.is_null() {
            amount
        } else {
            // PHP writes no sign for a zero.
            let amount = round(to_float(&amount), 2) + 0.0;
            format!("{amount:.2}").into()
        };
        write(this, property, amount)
    });
    register_method(class, set, set_amount);
}

/// `trim($text)` of a text that can be `null`.
fn trimmed(value: &Value) -> Option<String> {
    let text = text(value)?;
    let text = text.trim_matches([' ', '\t', '\n', '\r', '\0', '\u{b}']);
    Some(text.to_owned())
}

/// Declares a method that removes the spaces around a text. `keeps_empty` tells
/// if an empty text is not the same as no text.
fn trimmed_setter(class: &str, name: &str, property: &'static str, keeps_empty: bool) {
    let body = void_method(move |this, call| {
        let text = trimmed(&call.argument(0)).filter(|text| keeps_empty || !text.is_empty());
        write(this, property, text.map_or(Value::Null, Value::from))
    });
    register_method(class, name, body);
}

fn license_methods() {
    for (name, property) in [
        ("getId", "id"),
        ("getName", "name"),
        ("getVendor", "vendor"),
        ("getCurrency", "currency"),
        ("getTermMonths", "termMonths"),
        ("getRenewalDate", "renewalDate"),
        ("getCancelledDate", "cancelledDate"),
    ] {
        getter(LICENSE, name, property);
    }
    for (name, property) in [
        ("setVendor", "vendor"),
        ("setCurrency", "currency"),
        ("setTermMonths", "termMonths"),
        ("setRenewalDate", "renewalDate"),
        ("setCancelledDate", "cancelledDate"),
    ] {
        setter(LICENSE, name, property);
    }
    trimmed_setter(LICENSE, "setName", "name", true);
    let names = ["getPurchasePrice", "setPurchasePrice"];
    amount_methods(LICENSE, names, "purchasePrice");
    let name = method(|this, _| Ok(read_text(this, "name")?.into()));
    register_method(LICENSE, "__toString", name);
}

/// `getCustomerLabel()`: the name in the contract, or that of the customer.
pub(crate) fn customer_label(contract: &Object) -> Result<Value, Thrown> {
    let name = read(contract, "customerName")?;
    if !name.is_null() {
        return Ok(name);
    }
    match related(contract, "customer")? {
        Some(customer) => read(&customer, "name"),
        None => Ok(Value::Null),
    }
}

/// `getDueDate()`: the day of the next invoice. A month that is shorter gives
/// its last day.
pub(crate) fn due_date(contract: &Object) -> Result<Option<DateTimeImmutable>, Thrown> {
    let last = date_of(&read(contract, "lastInvoiceDate")?);
    let term = read(contract, "termMonths")?;
    let Some(last) = last.filter(|_| !term.is_null()) else {
        return Ok(None);
    };
    let part = |date: &DateTimeImmutable, format: &str| to_int(&date.format(format).into());
    let months = part(&last, "Y") * MONTHS_PER_YEAR + part(&last, "n") - 1 + to_int(&term);
    let (year, month) = (months / MONTHS_PER_YEAR, months % MONTHS_PER_YEAR + 1);
    let first = format!("{year:04}-{month:02}-01");
    let first = DateTimeImmutable::new(&first, Some(&last.get_timezone()));
    let first = first.map_err(|error| thrown(&error))?;
    let day = part(&last, "j").min(part(&first, "t"));
    let due = first.set_date(year, month, day);
    Ok(Some(due.map_err(|error| thrown(&error))?))
}

/// `getCreatedAt()` in the time zone of the user.
pub(crate) fn created_at(contract: &Object) -> Result<Option<DateTimeImmutable>, Thrown> {
    let created = date_of(&read(contract, "createdAt")?);
    Ok(created.map(|created| created.set_timezone(&date_default_timezone_get())))
}

fn date_value(date: Option<DateTimeImmutable>) -> Value {
    date.map_or(Value::Null, DateTime::object)
}

fn contract_methods() {
    for (name, property) in [
        ("getId", "id"),
        ("getCustomer", "customer"),
        ("getCustomerName", "customerName"),
        ("getName", "name"),
        ("getComment", "comment"),
        ("getStart", "start"),
        ("getEnd", "end"),
        ("isVisible", "visible"),
        ("getTermMonths", "termMonths"),
        ("getLastInvoiceDate", "lastInvoiceDate"),
        ("isInvoiceByEmail", "invoiceByEmail"),
        ("getLicense", "license"),
        ("getExternalId", "externalId"),
    ] {
        getter(CONTRACT, name, property);
    }
    for (name, property) in [
        ("setCustomer", "customer"),
        ("setComment", "comment"),
        ("setStart", "start"),
        ("setEnd", "end"),
        ("setVisible", "visible"),
        ("setTermMonths", "termMonths"),
        ("setLastInvoiceDate", "lastInvoiceDate"),
        ("setInvoiceByEmail", "invoiceByEmail"),
        ("setLicense", "license"),
        ("setCreatedAt", "createdAt"),
    ] {
        setter(CONTRACT, name, property);
    }
    trimmed_setter(CONTRACT, "setName", "name", true);
    trimmed_setter(CONTRACT, "setCustomerName", "customerName", false);
    trimmed_setter(CONTRACT, "setExternalId", "externalId", false);
    amount_methods(CONTRACT, ["getPrice", "setPrice"], "price");
    let label = method(|this, _| customer_label(this));
    register_method(CONTRACT, "getCustomerLabel", label);
    let due = method(|this, _| Ok(date_value(due_date(this)?)));
    register_method(CONTRACT, "getDueDate", due);
    let created = method(|this, _| Ok(date_value(created_at(this)?)));
    register_method(CONTRACT, "getCreatedAt", created);
}

/// `new Contract()`.
pub(crate) fn new_contract() -> Result<Object, Thrown> {
    let contract = construct(CONTRACT, &[])?;
    write(
        &contract,
        "createdAt",
        DateTime::object(DateTimeImmutable::now()),
    )?;
    Ok(contract)
}

/// The rules for the texts and the term.
fn common_rules(metadata: &mut ClassMetadata, lengths: &[(&str, i64)]) -> Result<(), Error> {
    let filled = NotBlank::new(NotBlankOptions::default());
    metadata.add_property_constraint("name", Arc::new(filled))?;
    for &(property, max) in lengths {
        let length = Length::new(LengthOptions {
            max: Some(max),
            ..LengthOptions::default()
        })?;
        metadata.add_property_constraint(property, Arc::new(length))?;
    }
    let positive = Positive::new(ZeroComparisonOptions::default());
    metadata.add_property_constraint("termMonths", Arc::new(positive))?;
    Ok(())
}

fn license_rules(metadata: &mut ClassMetadata) -> Result<(), Error> {
    common_rules(metadata, &[("name", 150), ("vendor", 150)])?;
    let filled = NotBlank::new(NotBlankOptions::default());
    metadata.add_property_constraint("currency", Arc::new(filled))?;
    let currency = Currency::default_constraint();
    metadata.add_property_constraint("currency", Arc::new(currency))?;
    Ok(())
}

/// `validateCustomer($context)`: a contract needs a customer or a name.
fn needs_customer() -> Callback {
    let target = CallbackTarget::closure(|value, context, _| {
        let Some(contract) = value.as_object() else {
            return Ok(());
        };
        let name = read(contract, "customerName")?;
        let has_name = trimmed(&name).is_some_and(|name| !name.is_empty());
        if !has_name && related(contract, "customer")?.is_none() {
            context
                .build_violation("contracts.customer_required")?
                .at_path("customerName")
                .add_violation()?;
        }
        Ok(())
    });
    Callback::new(target, Common::default())
}

fn contract_rules(metadata: &mut ClassMetadata) -> Result<(), Error> {
    metadata.add_constraint(Arc::new(UniqueEntity::new("externalId")))?;
    metadata.add_constraint(Arc::new(needs_customer()))?;
    let lengths = [("name", 150), ("customerName", 150), ("externalId", 64)];
    common_rules(metadata, &lengths)?;
    let is_set = Arc::new(NotNull::default_constraint());
    metadata.add_property_constraint("visible", is_set)?;
    Ok(())
}
