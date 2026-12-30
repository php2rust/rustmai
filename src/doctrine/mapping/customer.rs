//! `src/Entity/Customer.php`, `src/Entity/Project.php`,
//! `src/Entity/Activity.php`, their custom fields, comments and rates.

use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::mapping::attributes::Column;

use super::details::{declare_comment, declare_rate};
use super::meta::declare_meta;
use super::property::{self, Property, class_attributes, column, join_column};
use super::{
    ACTIVITY, ACTIVITY_META, ACTIVITY_RATE, CUSTOMER, CUSTOMER_COMMENT, CUSTOMER_META,
    CUSTOMER_RATE, INVOICE_TEMPLATE, PROJECT, PROJECT_COMMENT, PROJECT_META, PROJECT_RATE, TEAM,
};

/// The properties of `Customer`.
fn customer_properties() -> Vec<Property> {
    let visible = column("visible", "boolean");
    let mut properties = vec![
        Property::id(),
        Property::text("name", "name", 150, false),
        Property::text("number", "number", 50, true),
        Property::long_text("comment", "comment"),
        Property::with_default("visible", "bool", Value::Bool(true), visible),
        Property::flag("billable", "billable", true),
        Property::text("company", "company", 100, true),
        Property::text("vatId", "vat_id", 50, true),
        Property::text("contact", "contact", 100, true),
        Property::long_text("address", "address"),
        Property::text("country", "country", 2, false),
        Property::text("language", "language", 35, false).starts_with(Value::from("en")),
        Property::text("currency", "currency", 3, false).starts_with(Value::from("EUR")),
        Property::text("phone", "phone", 30, true),
        Property::text("fax", "fax", 30, true),
        Property::text("mobile", "mobile", 30, true),
        Property::text("email", "email", 75, true),
        Property::text("homepage", "homepage", 100, true),
        Property::text("timezone", "timezone", 64, false),
        Property::one_to_many("meta", CUSTOMER_META, "customer"),
        Property::many_to_many(
            "teams",
            TEAM,
            Some("customers"),
            "kimai2_customers_teams",
            ["customer_id", "team_id"],
        ),
        Property::many_to_one(
            "invoiceTemplate",
            INVOICE_TEMPLATE,
            None,
            join_column(true, "SET NULL"),
        ),
        Property::long_text("invoiceText", "invoice_text"),
        Property::text("addressLine1", "address_line1", 150, true),
        Property::text("addressLine2", "address_line2", 150, true),
        Property::text("addressLine3", "address_line3", 150, true),
        Property::text("postCode", "postcode", 20, true),
        Property::text("city", "city", 50, true),
        Property::text("invoiceEmail", "invoice_email", 75, true),
        Property::text("buyerReference", "buyer_reference", 50, true),
    ];
    properties.extend(common_properties());
    properties
}

/// The properties of `BudgetTrait`, `ColorTrait` and `CreatedTrait`.
fn common_properties() -> impl Iterator<Item = Property> {
    let created_at = Property::changed_at("createdAt", "created_at");
    Property::budget()
        .into_iter()
        .chain([Property::color(), created_at])
}

/// The properties of `Project`.
fn project_properties() -> Vec<Property> {
    let order_number = Column {
        length: Some(50),
        nullable: true,
        ..column("order_number", "text")
    };
    let visible = column("visible", "boolean");
    let mut properties = vec![
        Property::id(),
        Property::many_to_one("customer", CUSTOMER, None, join_column(false, "CASCADE")),
        Property::text("name", "name", 150, false),
        Property::nullable("orderNumber", "string", vec![order_number.into()]),
        Property::optional("orderDate", "DateTime", "order_date", "datetime"),
        Property::optional("start", "DateTime", "start", "datetime"),
        Property::optional("end", "DateTime", "end", "datetime"),
        Property::optional(
            "lockedUntil",
            "DateTimeImmutable",
            "locked_until",
            "date_immutable",
        ),
        Property::text("timezone", "timezone", 64, true),
        Property::long_text("comment", "comment"),
        Property::with_default("visible", "bool", Value::Bool(true), visible),
        Property::flag("billable", "billable", true),
        Property::one_to_many("meta", PROJECT_META, "project"),
        Property::many_to_many(
            "teams",
            TEAM,
            Some("projects"),
            "kimai2_projects_teams",
            ["project_id", "team_id"],
        ),
        Property::long_text("invoiceText", "invoice_text"),
        Property::flag("globalActivities", "global_activities", true),
        Property::text("number", "number", 10, true),
        // This one is not stored.
        Property::nullable("localized", "bool", vec![]).starts_with(Value::Bool(false)),
    ];
    properties.extend(common_properties());
    properties
}

/// The properties of `Activity` that have a column.
fn activity_properties() -> Vec<Property> {
    let mut properties = vec![
        Property::id(),
        Property::many_to_one("project", PROJECT, None, join_column(true, "CASCADE")),
        Property::text("name", "name", 150, false),
        Property::long_text("comment", "comment"),
        Property::flag("visible", "visible", true),
        Property::flag("billable", "billable", true),
        Property::one_to_many("meta", ACTIVITY_META, "activity"),
        Property::many_to_many(
            "teams",
            TEAM,
            Some("activities"),
            "kimai2_activities_teams",
            ["activity_id", "team_id"],
        ),
        Property::long_text("invoiceText", "invoice_text"),
        Property::text("number", "number", 10, true),
    ];
    properties.extend(common_properties());
    properties
}

/// Declares `Customer`, `Project`, `Activity` and what belongs to them.
pub fn declare() {
    let entities = [
        (CUSTOMER, "kimai2_customers", customer_properties()),
        (PROJECT, "kimai2_projects", project_properties()),
        (ACTIVITY, "kimai2_activities", activity_properties()),
    ];
    for (class, table, properties) in entities {
        property::declare(class, class_attributes(class, table), properties);
    }
    declare_meta(CUSTOMER_META, "kimai2_customers_meta", CUSTOMER, "customer");
    declare_comment(
        CUSTOMER_COMMENT,
        "kimai2_customers_comments",
        "customer",
        CUSTOMER,
    );
    declare_rate(
        CUSTOMER_RATE,
        "kimai2_customers_rates",
        "customer",
        CUSTOMER,
    );
    declare_meta(PROJECT_META, "kimai2_projects_meta", PROJECT, "project");
    declare_comment(
        PROJECT_COMMENT,
        "kimai2_projects_comments",
        "project",
        PROJECT,
    );
    declare_rate(PROJECT_RATE, "kimai2_projects_rates", "project", PROJECT);
    declare_meta(
        ACTIVITY_META,
        "kimai2_activities_meta",
        ACTIVITY,
        "activity",
    );
    declare_rate(
        ACTIVITY_RATE,
        "kimai2_activities_rates",
        "activity",
        ACTIVITY,
    );
}
