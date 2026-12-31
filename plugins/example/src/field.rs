//! The own fields that the plugin adds to records.

use std::sync::Arc;

use kimai_rs::form::fields::{DATE_PICKER_TYPE, DURATION_TYPE, YES_NO_TYPE};
use kimai_rs::own_field::{Location, OwnField, Owner};
use php2rs_compatibility_tools::value::{Thrown, php_array};
use symfony_form::extension::core::types::{
    choice_type, country_type, integer_type, money_type, number_type, text_type, textarea_type,
};
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::abstract_comparison::ComparisonOptions;
use symfony_validator::constraints::comparisons::GreaterThan;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::exception::Error;

fn thrown(error: Error) -> Thrown {
    error.to_thrown()
}

/// A field with the label `example.…`.
fn field(name: &'static str, class: &'static str, order: i64) -> OwnField {
    OwnField {
        label: Some(name.replacen('_', ".", 1)),
        order,
        ..OwnField::new(name, class)
    }
}

/// The rule for a text.
fn at_most(max: i64) -> Result<Arc<dyn Constraint>, Error> {
    Ok(Arc::new(Length::new(LengthOptions {
        max: Some(max),
        ..LengthOptions::default()
    })?))
}

fn activity() -> Result<Vec<OwnField>, Error> {
    let positive = GreaterThan::new(ComparisonOptions {
        value: 0.into(),
        ..ComparisonOptions::default()
    })?;
    Ok(vec![OwnField {
        constraints: vec![Arc::new(positive)],
        ..field("example_level", number_type::CLASS, 0)
    }])
}

fn customer() -> Vec<OwnField> {
    let kinds = php_array![
        "choices" => php_array!["example.small" => "small", "example.large" => "large"],
        "placeholder" => "",
        "attr" => php_array!["data-size" => "yes"],
    ];
    vec![
        OwnField {
            options: kinds,
            ..field("example_kind", choice_type::CLASS, 20)
        },
        OwnField {
            options: php_array!["input" => "string"],
            ..field("example_since", DATE_PICKER_TYPE, 10)
        },
        OwnField {
            options: php_array!["placeholder" => ""],
            ..field("example_origin", country_type::CLASS, 30)
        },
        OwnField {
            is_visible: false,
            ..field("example_secret", text_type::CLASS, 5)
        },
    ]
}

fn project() -> Result<Vec<OwnField>, Error> {
    Ok(vec![
        OwnField {
            is_required: true,
            constraints: vec![at_most(5)?],
            value: "P-1".into(),
            ..field("example_code", text_type::CLASS, 10)
        },
        field("example_costs", money_type::CLASS, 20),
    ])
}

fn timesheet() -> Result<Vec<OwnField>, Error> {
    Ok(vec![
        OwnField {
            constraints: vec![at_most(20)?],
            ..field("example_place", text_type::CLASS, 20)
        },
        field("example_urgent", YES_NO_TYPE, 10),
        field("example_visitors", integer_type::CLASS, 30),
        field("example_way", DURATION_TYPE, 40),
    ])
}

/// The fields of an entity.
pub fn all(owner: Owner) -> Result<Vec<OwnField>, Thrown> {
    match owner {
        Owner::Activity => activity().map_err(thrown),
        Owner::Customer => Ok(customer()),
        Owner::Invoice => Ok(vec![field("example_paper", YES_NO_TYPE, 0)]),
        Owner::InvoiceTemplate => Ok(vec![field("example_greeting", textarea_type::CLASS, 0)]),
        Owner::Project => project().map_err(thrown),
        Owner::Timesheet => timesheet().map_err(thrown),
    }
}

/// The fields that a list shows.
pub fn shown(owner: Owner, location: Location) -> Result<Vec<OwnField>, Thrown> {
    let mut fields = all(owner)?;
    match location {
        Location::QuickEntry => fields.truncate(2),
        Location::Export => {}
        Location::List | Location::TeamList => fields.retain(|field| field.is_visible),
    }
    Ok(fields)
}
