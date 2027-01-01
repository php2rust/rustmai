//! `src/Form/EntityFormTrait.php`, `ColorTrait.php` and the fields of
//! `src/Form/Type/*.php` that the forms of customers, projects and activities
//! have.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Thrown, Value, php_array};
use symfony_doctrine_bridge::form::types::entity_type;
use symfony_form::callable::Callable;
use symfony_form::callback_transformer::CallbackTransformer;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{
    color_type,
    choice_type, email_type, money_type, textarea_type, timezone_type,
};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_form::form_view::FormViewRef;
use symfony_intl::Locales;
use symfony_options_resolver::OptionsResolver;
use symfony_routing::url_generator::ReferenceType;
use symfony_translation_contracts::TranslatorInterface as _;

use super::fields::{DURATION_TYPE, META_FIELDS_TYPE, SimpleType, YES_NO_TYPE};
use super::{FormContext, is_on, merge_attributes, query, set_defaults};
use crate::configuration::SystemConfiguration;
use crate::doctrine::entity::text;
use crate::doctrine::mapping::{INVOICE_TEMPLATE, TEAM};
use crate::repository::choices;
use crate::{color, format, locales};

/// `MailType::class`.
pub const MAIL_TYPE: &str = "App\\Form\\Type\\MailType";
/// `TimezoneType::class`.
pub const TIMEZONE_TYPE: &str = "App\\Form\\Type\\TimezoneType";
/// `LanguageType::class`.
pub const LANGUAGE_TYPE: &str = "App\\Form\\Type\\LanguageType";
/// `UserLanguageType::class`.
pub const USER_LANGUAGE_TYPE: &str = "App\\Form\\Type\\UserLanguageType";
/// `UserLocaleType::class`.
pub const USER_LOCALE_TYPE: &str = "App\\Form\\Type\\UserLocaleType";
/// `InvoiceTemplateType::class`.
pub const INVOICE_TEMPLATE_TYPE: &str = "App\\Form\\Type\\InvoiceTemplateType";
/// `TeamType::class`.
pub const TEAM_TYPE: &str = "App\\Form\\Type\\TeamType";
/// `BillableType::class`.
const BILLABLE_TYPE: &str = "App\\Form\\Type\\BillableType";
/// `BudgetType::class`.
const BUDGET_TYPE: &str = "App\\Form\\Type\\BudgetType";
/// `ColorChoiceType::class`.
pub const COLOR_CHOICE_TYPE: &str = "App\\Form\\Type\\ColorChoiceType";
/// `ColorPickerType::class`.
pub const COLOR_PICKER_TYPE: &str = "App\\Form\\Type\\ColorPickerType";

/// The types of this file.
pub fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    vec![
        Arc::new(SimpleType {
            class: MAIL_TYPE,
            parent: email_type::CLASS,
            defaults: || php_array!["label" => "email"],
        }),
        Arc::new(SimpleType {
            class: BILLABLE_TYPE,
            parent: YES_NO_TYPE,
            defaults: || php_array!["label" => "billable", "help" => "help.billable"],
        }),
        Arc::new(SimpleType {
            class: BUDGET_TYPE,
            parent: choice_type::CLASS,
            defaults: || {
                php_array![
                    "label" => "budgetType",
                    "required" => false,
                    "search" => false,
                    "choices" => php_array!["budgetType_month" => "month"],
                ]
            },
        }),
        Arc::new(TimezoneType),
        Arc::new(LanguageType),
        Arc::new(UserLanguageType),
        Arc::new(UserLocaleType(Arc::clone(context))),
        Arc::new(ColorChoiceType(context.configuration.clone())),
        Arc::new(ColorPickerType),
        Arc::new(InvoiceTemplateType(Arc::clone(context))),
        Arc::new(TeamType(Arc::clone(context))),
    ]
}

/// A small form for the data of an entity. It has the usual protection and
/// tells the page which event follows.
pub(super) struct DataForm {
    pub(super) class: &'static str,
    pub(super) data_class: &'static str,
    /// The id of the token.
    pub(super) token: &'static str,
    /// The event that the page sends after the form is stored.
    pub(super) event: &'static str,
    pub(super) build: fn(&dyn FormBuilderInterface, &PhpArray) -> Result<(), Error>,
}

impl FormTypeInterface for DataForm {
    fn class(&self) -> &'static str {
        self.class
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        (self.build)(builder, options)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let attributes = php_array!["data-form-event" => self.event];
        set_defaults(
            resolver,
            [
                ("data_class", self.data_class.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", self.token.into()),
                ("attr", attributes.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The field of a form with the teams that see an entity.
pub(super) fn add_teams(builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
    let teams = php_array!["multiple" => true, "expanded" => true, "by_reference" => false];
    builder.add("teams".into(), Some(TEAM_TYPE), teams)?;
    Ok(())
}

/// The field with the teams of a new entity.
pub(super) fn add_first_teams(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
    let teams = php_array![
        "required" => false,
        "multiple" => true,
        "expanded" => false,
        "by_reference" => false,
        "help" => "help.teams",
    ];
    builder.add("teams".into(), Some(TEAM_TYPE), teams)?;
    Ok(())
}

/// The field for the text on an invoice (`InvoiceLabelType`).
pub(super) fn add_invoice_text(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
    let text = php_array![
        "label" => "invoiceLabel",
        "help" => "help.invoiceLabel",
        "required" => false,
    ];
    builder.add("invoiceText".into(), Some(textarea_type::CLASS), text)?;
    Ok(())
}

/// The field of a form for a comment.
pub(super) fn add_message(builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
    let message = php_array!["label" => false];
    builder.add("message".into(), Some(textarea_type::CLASS), message)?;
    Ok(())
}

/// `addCommonFields()`: the color, the budgets, the own fields and the
/// switches at the end of the form.
pub fn add_common_fields(
    builder: &dyn FormBuilderInterface,
    options: &PhpArray,
    currency: Value,
) -> Result<(), Error> {
    let color = php_array!["required" => false];
    builder.add("color".into(), Some(COLOR_CHOICE_TYPE), color)?;
    let (has_money, has_time) = (
        is_on(options, "include_budget"),
        is_on(options, "include_time"),
    );
    if has_money {
        let budget = php_array![
            "empty_data" => "0.00",
            "label" => "budget",
            "required" => false,
            "currency" => currency,
        ];
        builder.add("budget".into(), Some(money_type::CLASS), budget)?;
    }
    if has_time {
        let budget = php_array![
            "empty_data" => 0,
            "label" => "timeBudget",
            "icon" => "clock",
            "required" => false,
        ];
        builder.add("timeBudget".into(), Some(DURATION_TYPE), budget)?;
    }
    if has_money || has_time {
        builder.add("budgetType".into(), Some(BUDGET_TYPE), PhpArray::new())?;
    }
    builder.add("metaFields".into(), Some(META_FIELDS_TYPE), PhpArray::new())?;
    let visible = php_array!["label" => "visible", "help" => "help.visible"];
    builder.add("visible".into(), Some(YES_NO_TYPE), visible)?;
    builder.add("billable".into(), Some(BILLABLE_TYPE), PhpArray::new())?;
    Ok(())
}

/// `TimezoneType`: it has an own block in the form theme.
#[derive(Debug)]
struct TimezoneType;

impl FormTypeInterface for TimezoneType {
    fn class(&self) -> &'static str {
        TIMEZONE_TYPE
    }

    fn get_block_prefix(&self) -> String {
        "timezone_type".to_owned()
    }

    fn get_parent(&self) -> Option<String> {
        Some(timezone_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let defaults = [("label", "timezone".into()), ("intl", false.into())];
        set_defaults(resolver, defaults)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `LanguageType`: all languages, each one with its own name.
#[derive(Debug)]
struct LanguageType;

impl FormTypeInterface for LanguageType {
    fn class(&self) -> &'static str {
        LANGUAGE_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("choices", languages(locales::all())?.into()),
                ("label", "language".into()),
                ("choice_translation_domain", false.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `UserLanguageType` and its parent `LanguageType`: the languages that have
/// a translation, each one with its own name.
#[derive(Debug)]
struct UserLanguageType;

/// `ucfirst($text)`, which only changes an ASCII letter.
pub(super) fn first_letter_large(text: &str) -> Key {
    let mut text = text.as_bytes().to_vec();
    if let Some(first) = text.first_mut() {
        first.make_ascii_uppercase();
    }
    Key::from_bytes(&text)
}

/// `ucfirst(Locales::getName($locale, $locale))` for each language.
fn languages(locales: impl Iterator<Item = &'static str>) -> Result<PhpArray, Error> {
    let mut choices = PhpArray::new();
    for locale in locales {
        let name = Locales::get_name(locale, Some(locale))
            .map_err(|error| Error::php(Thrown::new(error.class(), error.message(), 0)))?;
        choices.insert(first_letter_large(&name), locale.into());
    }
    Ok(choices)
}

impl FormTypeInterface for UserLanguageType {
    fn class(&self) -> &'static str {
        USER_LANGUAGE_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                (
                    "choices",
                    languages(locales::translated().iter().copied())?.into(),
                ),
                ("label", "language".into()),
                ("choice_translation_domain", false.into()),
            ],
        )
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let transformer = CallbackTransformer::new(
            |value| {
                let locale = text(value);
                let nearest = |locale: String| locales::nearest_translation(&locale).into();
                Ok(locale.map_or(Value::Null, nearest))
            },
            |value| Ok(value.clone()),
        );
        builder.add_model_transformer(Arc::new(transformer), false)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `UserLocaleType`: all locales, each one with an example of its formats.
struct UserLocaleType(Arc<FormContext>);

/// `UserLocaleType::EXAMPLE_DATE`: the day cannot be a month, and the time
/// shows if a clock has 24 hours.
const EXAMPLE_DATE: &str = "2025-12-24 14:30:00";
/// `UserLocaleType::EXAMPLE_AMOUNT`.
const EXAMPLE_AMOUNT: f64 = 1234.56;

/// The name of a locale with a date, a time and an amount.
fn locale_label(locale: &str, name: &str, currency: &str) -> Result<String, Thrown> {
    let utc = DateTimeZone::new("UTC").map_err(|error| thrown(&error))?;
    let date = DateTimeImmutable::new(EXAMPLE_DATE, Some(&utc)).map_err(|error| thrown(&error))?;
    let day = format::date_short(locale, "UTC", &date)?;
    let time = format::time(locale, "UTC", &date)?;
    let amount = format::money(locale, EXAMPLE_AMOUNT, Some(currency), true)?.unwrap_or_default();
    Ok(format!("{name} – {day}, {time}, {amount}"))
}

impl FormTypeInterface for UserLocaleType {
    fn class(&self) -> &'static str {
        USER_LOCALE_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let route = PhpString::from("help_locales");
        let url = self
            .0
            .router
            .generate(&route, PhpArray::new(), ReferenceType::AbsolutePath)
            .map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))?;
        let link = self
            .0
            .translator
            .trans(Some(b"help_locales"), &PhpArray::new(), None, None)?;
        let (url, link) = (url.to_string_lossy(), link.to_string_lossy());
        let help = format!("<a href=\"{url}\" target=\"help_locales\">{link}</a>");
        let currency = self.0.configuration.default_currency();
        let label = Callable::new(move |arguments| {
            let argument = |index: usize| arguments.get(index).and_then(text).unwrap_or_default();
            let label = locale_label(&argument(0), &argument(1), &currency);
            label.map(Value::from).map_err(Error::php)
        });
        set_defaults(
            resolver,
            [
                ("choices", languages(locales::all())?.into()),
                ("label", "locale".into()),
                ("choice_translation_domain", false.into()),
                ("help_html", true.into()),
                ("help", help.into()),
                ("choice_label", label.to_value().into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ColorChoiceType`: the colors of the settings.
struct ColorChoiceType(SystemConfiguration);

impl FormTypeInterface for ColorChoiceType {
    fn class(&self) -> &'static str {
        COLOR_CHOICE_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let attributes = Callable::new(|arguments| {
            let color = arguments.first().cloned().unwrap_or_default();
            Ok(Value::Array(php_array!["data-color" => color]))
        });
        let mut choices = PhpArray::new();
        for (name, color) in self.0.theme_colors() {
            choices.insert(Key::from_bytes(name.as_bytes()), color.into());
        }
        set_defaults(
            resolver,
            [
                ("label", "color".into()),
                ("empty_data", Value::Null.into()),
                ("choice_attr", attributes.to_value().into()),
                ("choices", choices.into()),
                ("search", false.into()),
            ],
        )
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, _: &PhpArray) -> Result<(), Error> {
        merge_attributes(view, [("data-renderer", Value::from("color"))]);
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ColorPickerType`: any color.
struct ColorPickerType;

impl FormTypeInterface for ColorPickerType {
    fn class(&self) -> &'static str {
        COLOR_PICKER_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(color_type::CLASS.to_owned())
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let transformer = CallbackTransformer::new(
            |color| {
                let shown = text(color).filter(|color| !color.is_empty());
                Ok(shown.unwrap_or_else(|| color::DEFAULT.to_owned()).into())
            },
            |color| {
                Ok(if color.is_null() {
                    color::DEFAULT.into()
                } else {
                    color.clone()
                })
            },
        );
        builder.add_view_transformer(Arc::new(transformer), false)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("label", "color".into()),
                ("empty_data", Value::Null.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `InvoiceTemplateType`.
struct InvoiceTemplateType(Arc<FormContext>);

impl FormTypeInterface for InvoiceTemplateType {
    fn class(&self) -> &'static str {
        INVOICE_TEMPLATE_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(entity_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let templates = query(&self.0, |context| {
            choices::invoice_templates(context.database.manager()?)
        });
        set_defaults(
            resolver,
            [
                ("label", "template".into()),
                ("help", "help.invoiceTemplate".into()),
                ("class", INVOICE_TEMPLATE.into()),
                ("choice_label", "name".into()),
                ("query_builder", templates.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `TeamType`: the teams that the user leads.
struct TeamType(Arc<FormContext>);

impl FormTypeInterface for TeamType {
    fn class(&self) -> &'static str {
        TEAM_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(entity_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let teams = query(&self.0, |context| {
            choices::teams(context.database.manager()?, &context.viewer)
        });
        set_defaults(
            resolver,
            [
                ("label", "team".into()),
                ("class", TEAM.into()),
                ("choice_label", "name".into()),
                ("query_builder", teams.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
