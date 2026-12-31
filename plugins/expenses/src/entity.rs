//! `Entity/Expense.php` and `Entity/ExpenseCategory.php`.

use std::sync::Arc;

use kimai_rs::doctrine::entity::{read, read_text, write};
use kimai_rs::doctrine::mapping::property::{
    Property, class_attributes, column, declare, join_column,
};
use kimai_rs::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, USER};
use kimai_rs::doctrine::methods::{argument_error, getter, required_text, setter};
use kimai_rs::plugin::EntityClass;
use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::mapping::attributes::Column;
use php2rs_doctrine_orm::object::{construct, method, register_method, void_method};
use symfony_validator::constraints::abstract_comparison::ComparisonOptions;
use symfony_validator::constraints::comparisons::GreaterThanOrEqual;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::exception::Error;
use symfony_validator::mapping::class_metadata::ClassMetadata;

/// `Expense::class`.
pub(crate) const EXPENSE: &str = "KimaiPlugin\\KimaiExpensesCommunityBundle\\Entity\\Expense";
/// `ExpenseCategory::class`.
pub(crate) const CATEGORY: &str =
    "KimaiPlugin\\KimaiExpensesCommunityBundle\\Entity\\ExpenseCategory";

/// The first cost and the first quantity.
const ONE: &str = "1.0000";
/// The digits after the point of a cost and of a quantity.
const DIGITS: usize = 4;

pub(crate) static ENTITIES: [EntityClass; 2] = [
    EntityClass {
        class: CATEGORY,
        mapping: map_category,
        methods: category_methods,
        rules: category_rules,
    },
    EntityClass {
        class: EXPENSE,
        mapping: map_expense,
        methods: expense_methods,
        rules: expense_rules,
    },
];

/// A cost or a quantity, which is a text in PHP.
fn decimal(name: &str, column_name: &str) -> Property {
    let column = Column {
        precision: Some(12),
        scale: Some(4),
        ..column(column_name, "decimal")
    };
    Property::with_default(name, "string", ONE.into(), column)
}

fn map_category() {
    let attributes = class_attributes(CATEGORY, "kimai2_kimai_expenses_community_category");
    let properties = vec![
        Property::id(),
        Property::text("name", "name", 100, false).starts_with("".into()),
        Property::text("unit", "unit", 30, false).starts_with("item".into()),
        decimal("defaultCost", "default_cost"),
        Property::flag("visible", "visible", true),
        Property::long_text("helpText", "help_text"),
        Property::long_text("description", "description"),
    ];
    declare(CATEGORY, attributes, properties);
}

fn map_expense() {
    let owned =
        |name, class| Property::many_to_one(name, class, None, join_column(false, "RESTRICT"));
    let optional =
        |name, class| Property::many_to_one(name, class, None, join_column(true, "SET NULL"));
    let date = column("date", "datetime");
    let properties = vec![
        Property::id(),
        Property::nullable("date", "DateTimeInterface", vec![date.into()]),
        owned("category", CATEGORY),
        owned("user", USER),
        optional("customer", CUSTOMER),
        optional("project", PROJECT),
        optional("activity", ACTIVITY),
        decimal("quantity", "quantity"),
        decimal("cost", "cost"),
        Property::long_text("description", "description"),
        Property::flag("billable", "billable", true),
        Property::flag("exported", "exported", false),
    ];
    let attributes = class_attributes(EXPENSE, "kimai2_kimai_expenses_community");
    declare(EXPENSE, attributes, properties);
}

/// `number_format((float) $number, 4, '.', '')`.
fn four_digits(number: &Value) -> String {
    // PHP writes no sign for a zero.
    let number = round(to_float(number), 4) + 0.0;
    format!("{number:.DIGITS$}")
}

/// Declares a method that changes a cost or a quantity.
fn decimal_setter(
    class: &'static str,
    name: &'static str,
    parameter: &'static str,
    property: &'static str,
) {
    let body = void_method(move |this, call| {
        let number = call.argument(0);
        if number.is_null() {
            let expected = "string|int|float";
            return Err(argument_error(class, name, parameter, expected, "null"));
        }
        write(this, property, four_digits(&number).into())
    });
    register_method(class, name, body);
}

fn category_methods() {
    for (name, property) in [
        ("getId", "id"),
        ("getName", "name"),
        ("getUnit", "unit"),
        ("getDefaultCost", "defaultCost"),
        ("isVisible", "visible"),
        ("getHelpText", "helpText"),
        ("getDescription", "description"),
        ("__toString", "name"),
    ] {
        getter(CATEGORY, name, property);
    }
    for (name, property) in [
        ("setVisible", "visible"),
        ("setHelpText", "helpText"),
        ("setDescription", "description"),
    ] {
        setter(CATEGORY, name, property);
    }
    for (name, property) in [("setName", "name"), ("setUnit", "unit")] {
        let body = void_method(move |this, call| {
            let text = required_text(&call.argument(0), CATEGORY, name, property)?;
            let blanks = [' ', '\n', '\r', '\t', '\u{b}', '\0'];
            write(this, property, text.trim_matches(blanks).into())
        });
        register_method(CATEGORY, name, body);
    }
    decimal_setter(CATEGORY, "setDefaultCost", "cost", "defaultCost");
}

fn in_utc(date: &DateTimeImmutable) -> Result<Value, Thrown> {
    let utc = DateTimeZone::new("UTC").map_err(|error| thrown(&error))?;
    Ok(DateTime::object(date.set_timezone(&utc)))
}

/// `getDate()`.
pub(crate) fn date(expense: &Object) -> Result<Option<DateTimeImmutable>, Thrown> {
    Ok(date_of(&read(expense, "date")?))
}

/// `getTotal()`: the quantity multiplied by the cost.
pub(crate) fn total(expense: &Object) -> Result<f64, Thrown> {
    Ok(number(expense, "quantity")? * number(expense, "cost")?)
}

/// `(float) $expense->$property`.
pub(crate) fn number(expense: &Object, property: &str) -> Result<f64, Thrown> {
    Ok(to_float(&read(expense, property)?))
}

fn set_category(expense: &Object, category: Value) -> Result<(), Thrown> {
    let Value::Object(entity) = &category else {
        let method = "setCategory";
        return Err(argument_error(
            EXPENSE, method, "category", CATEGORY, "null",
        ));
    };
    let cost = read(entity, "defaultCost")?;
    write(expense, "category", category)?;
    write(expense, "cost", cost)
}

fn set_date(expense: &Object, date: &Value) -> Result<(), Thrown> {
    let Some(date) = date_of(date) else {
        let expected = "DateTimeInterface";
        return Err(argument_error(EXPENSE, "setDate", "date", expected, "null"));
    };
    write(expense, "date", in_utc(&date)?)
}

fn expense_methods() {
    for (name, property) in [
        ("getId", "id"),
        ("getCategory", "category"),
        ("getUser", "user"),
        ("getCustomer", "customer"),
        ("getProject", "project"),
        ("getActivity", "activity"),
        ("getQuantity", "quantity"),
        ("getCost", "cost"),
        ("getDescription", "description"),
        ("isBillable", "billable"),
        ("isExported", "exported"),
    ] {
        getter(EXPENSE, name, property);
    }
    for (name, property) in [
        ("setCustomer", "customer"),
        ("setProject", "project"),
        ("setActivity", "activity"),
        ("setDescription", "description"),
        ("setBillable", "billable"),
        ("setExported", "exported"),
    ] {
        setter(EXPENSE, name, property);
    }
    decimal_setter(EXPENSE, "setQuantity", "quantity", "quantity");
    decimal_setter(EXPENSE, "setCost", "cost", "cost");
    let get_date = method(|this, _| match date(this)? {
        Some(date) => in_utc(&date),
        None => Ok(Value::Null),
    });
    register_method(EXPENSE, "getDate", get_date);
    let new_date = void_method(|this, call| set_date(this, &call.argument(0)));
    register_method(EXPENSE, "setDate", new_date);
    let new_category = void_method(|this, call| set_category(this, call.argument(0)));
    register_method(EXPENSE, "setCategory", new_category);
    let get_total = method(|this, _| Ok(total(this)?.into()));
    register_method(EXPENSE, "getTotal", get_total);
}

/// `#[Assert\GreaterThanOrEqual(0)]`.
fn at_least_zero() -> Result<GreaterThanOrEqual, Error> {
    GreaterThanOrEqual::new(ComparisonOptions {
        value: Value::Int(0),
        ..ComparisonOptions::default()
    })
}

fn category_rules(metadata: &mut ClassMetadata) -> Result<(), Error> {
    for (property, max) in [("name", 100), ("unit", 30)] {
        let filled = NotBlank::new(NotBlankOptions::default());
        metadata.add_property_constraint(property, Arc::new(filled))?;
        let length = Length::new(LengthOptions {
            max: Some(max),
            ..LengthOptions::default()
        })?;
        metadata.add_property_constraint(property, Arc::new(length))?;
    }
    metadata.add_property_constraint("defaultCost", Arc::new(at_least_zero()?))?;
    Ok(())
}

fn expense_rules(metadata: &mut ClassMetadata) -> Result<(), Error> {
    for property in ["date", "category"] {
        let is_set = Arc::new(NotNull::default_constraint());
        metadata.add_property_constraint(property, is_set)?;
    }
    let filled = NotBlank::new(NotBlankOptions::default());
    metadata.add_property_constraint("quantity", Arc::new(filled))?;
    metadata.add_property_constraint("cost", Arc::new(at_least_zero()?))?;
    Ok(())
}

/// `new Expense()` with the user.
pub(crate) fn new_expense(user: Object) -> Result<Object, Thrown> {
    let expense = construct(EXPENSE, &[])?;
    write(&expense, "date", in_utc(&DateTimeImmutable::now())?)?;
    write(&expense, "user", Value::Object(user))?;
    Ok(expense)
}

/// `$expense->setCost($expense->getCategory()->getDefaultCost())`.
pub(crate) fn reset_cost(expense: &Object) -> Result<(), Thrown> {
    if let Value::Object(category) = read(expense, "category")? {
        let cost = read_text(&category, "defaultCost")?;
        write(expense, "cost", cost.into())?;
    }
    Ok(())
}
