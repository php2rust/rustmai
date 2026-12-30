//! The fields of the search forms: `SearchTermType`, `BillableSearchType`,
//! `VisibilityType` and `PageSizeType`.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, text_type};
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::validator::ConstraintObject;

use super::date_range::DateRangeType;
use super::{FormContext, set_defaults};
use crate::repository::query::Visibility;

/// `SearchTermType::class`.
pub const SEARCH_TERM_TYPE: &str = "App\\Form\\Type\\SearchTermType";
/// `BillableSearchType::class`.
pub const BILLABLE_SEARCH_TYPE: &str = "App\\Form\\Type\\BillableSearchType";
/// `VisibilityType::class`.
pub const VISIBILITY_TYPE: &str = "App\\Form\\Type\\VisibilityType";
/// `PageSizeType::class`.
pub const PAGE_SIZE_TYPE: &str = "App\\Form\\Type\\PageSizeType";

/// The numbers of rows on a page.
const PAGE_SIZES: [i64; 24] = [
    10, 15, 20, 25, 30, 35, 40, 45, 50, 60, 70, 80, 90, 100, 125, 150, 175, 200, 250, 300, 350,
    400, 450, 500,
];

/// The types of this file, and the date range.
pub fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    vec![
        Arc::new(SearchTermType),
        Arc::new(BillableSearchType),
        Arc::new(VisibilityType),
        Arc::new(PageSizeType),
        Arc::new(DateRangeType::new(context)),
    ]
}

/// `SearchTermType`. Its data is the text; `TimesheetQuery` has the
/// `SearchTerm`.
#[derive(Debug)]
struct SearchTermType;

impl FormTypeInterface for SearchTermType {
    fn class(&self) -> &'static str {
        SEARCH_TERM_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(text_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let length = Length::new(LengthOptions {
            min: Some(2),
            ..LengthOptions::default()
        })
        .map_err(|error| Error::php(error.to_thrown()))?;
        set_defaults(
            resolver,
            [
                ("label", "searchTerm".into()),
                ("required", false.into()),
                ("attr", php_array!["placeholder" => "search"].into()),
                (
                    "constraints",
                    ConstraintObject::list(&[Arc::new(length)]).into(),
                ),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `BillableSearchType`.
#[derive(Debug)]
struct BillableSearchType;

impl FormTypeInterface for BillableSearchType {
    fn class(&self) -> &'static str {
        BILLABLE_SEARCH_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let choices = php_array!["all" => Value::Null, "yes" => true, "no" => false];
        set_defaults(
            resolver,
            [("label", "billable".into()), ("choices", choices.into())],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `VisibilityType`.
#[derive(Debug)]
struct VisibilityType;

impl FormTypeInterface for VisibilityType {
    fn class(&self) -> &'static str {
        VISIBILITY_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let choices = php_array![
            "both" => Visibility::Both.value(),
            "yes" => Visibility::Visible.value(),
            "no" => Visibility::Hidden.value(),
        ];
        set_defaults(
            resolver,
            [("label", "visible".into()), ("choices", choices.into())],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `PageSizeType`.
#[derive(Debug)]
struct PageSizeType;

impl FormTypeInterface for PageSizeType {
    fn class(&self) -> &'static str {
        PAGE_SIZE_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let choices = PhpArray::from_iter(PAGE_SIZES.map(|size| (size, Value::Int(size))));
        set_defaults(
            resolver,
            [
                ("label", "pageSize".into()),
                ("choices", choices.into()),
                ("placeholder", Value::Null.into()),
                ("choice_translation_domain", false.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
