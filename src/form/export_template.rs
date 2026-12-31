//! `src/Form/ExportTemplateSpreadsheetForm.php` and its field types: the form
//! for the format of a file.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, text_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::validator::ConstraintObject;

use super::entity::{self, LANGUAGE_TYPE};
use super::fields::{SimpleType, YES_NO_TYPE};
use super::preferences::choices;
use super::setting::{CHOICE_ORDERED_TYPE, translated};
use super::{FormContext, set_defaults};
use crate::doctrine::mapping::EXPORT_TEMPLATE;
use crate::export::columns::own_columns;
use crate::validator::export_template::RENDERERS;

/// `ExportTemplateSpreadsheetForm::class`.
pub const EXPORT_TEMPLATE_FORM: &str = "App\\Form\\ExportTemplateSpreadsheetForm";
/// `ExportRendererType::class`.
const EXPORT_RENDERER_TYPE: &str = "App\\Form\\Type\\ExportRendererType";
/// `ExportColumnsType::class`.
const EXPORT_COLUMNS_TYPE: &str = "App\\Form\\Type\\ExportColumnsType";
/// `ExportSummaryColumnsType::class`.
const EXPORT_SUMMARY_COLUMNS_TYPE: &str = "App\\Form\\Type\\ExportSummaryColumnsType";
/// `PdfFontType::class`.
const PDF_FONT_TYPE: &str = "App\\Form\\Type\\PdfFontType";

/// `PdfFontType::AVAILABLE_FONTS`. The original also has the space before
/// one of the names.
const FONTS: [&str; 18] = [
    "times",
    "serif",
    "helvetica",
    "sans",
    "courier",
    "monospace",
    "mono",
    "sans-serif",
    "dejavusanscondensed",
    "dejavusans",
    "dejavuserif",
    "dejavuserifcondensed",
    "dejavusansmono",
    "freesans",
    "freeserif",
    " freemono",
    "sun-exta",
    "unbatang",
];
const PAGE_SIZES: [&str; 5] = ["A4", "A5", "A6", "Legal", "Letter"];

/// The columns of a time record before and after those with a duration.
const RECORD_START: [(&str, &str); 4] = [
    ("id", "id"),
    ("date", "date"),
    ("begin", "begin"),
    ("end", "end"),
];
const RECORD_END: [(&str, &str); 11] = [
    ("currency", "currency"),
    ("rate", "rate"),
    ("internalRate", "internal_rate"),
    ("hourlyRate", "hourly_rate"),
    ("fixedRate", "fixed_rate"),
    ("description", "description"),
    ("exported", "exported"),
    ("billable", "billable"),
    ("tags", "tags"),
    ("type", "type"),
    ("category", "category"),
];
/// The other groups of columns.
const GROUPS: [(&str, &[(&str, &str)]); 4] = [
    (
        "user",
        &[
            ("alias", "user.alias"),
            ("username", "user.name"),
            ("account_number", "user.account_number"),
        ],
    ),
    (
        "customer",
        &[
            ("customer", "customer.name"),
            ("number", "customer.number"),
            ("vat_id", "customer.vat_id"),
        ],
    ),
    (
        "project",
        &[
            ("project", "project.name"),
            ("project_number", "project.number"),
            ("orderNumber", "project.order_number"),
        ],
    ),
    (
        "activity",
        &[
            ("activity", "activity.name"),
            ("activity_number", "activity.number"),
        ],
    ),
];

/// The types of this file.
pub(super) fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    vec![
        Arc::new(ExportTemplateForm),
        Arc::new(ExportColumnsType(Arc::clone(context))),
        Arc::new(ExportSummaryColumnsType(Arc::clone(context))),
        Arc::new(SimpleType {
            class: EXPORT_RENDERER_TYPE,
            parent: choice_type::CLASS,
            defaults: || php_array!["choices" => same_names(&RENDERERS)],
        }),
        Arc::new(SimpleType {
            class: PDF_FONT_TYPE,
            parent: choice_type::CLASS,
            defaults: || {
                let mut fonts = PhpArray::new();
                for font in FONTS {
                    fonts.insert(entity::first_letter_large(font), font.into());
                }
                php_array!["choices" => fonts, "label" => "font", "multiple" => false]
            },
        }),
    ]
}

/// Choices that have their value as the name.
fn same_names(names: &[&'static str]) -> PhpArray {
    let pairs = names.iter().map(|&name| (name, name)).collect::<Vec<_>>();
    choices(&pairs)
}

/// `$translator->trans($id) . ' (' . $example . ')'`.
fn example(context: &FormContext, text: &str, example: &str) -> Result<Key, Error> {
    let text = translated(&context.translator, &[text], "")?;
    Ok(Key::from(format!("{text} ({example})").as_str()))
}

/// `ExportColumnsType`: the columns of a file, in the order of the user.
struct ExportColumnsType(Arc<FormContext>);

impl ExportColumnsType {
    /// The columns of a time record.
    fn record_columns(&self) -> Result<PhpArray, Error> {
        let mut columns = choices(&RECORD_START);
        for (time, name) in [
            ("1:30", "duration"),
            ("1:30:00", "duration_seconds"),
            ("1.5", "duration_decimal"),
        ] {
            columns.insert(example(&self.0, "duration", time)?, name.into());
        }
        for (label, name) in RECORD_END {
            columns.insert(label, name.into());
        }
        if self.0.configuration.is_break_time_enabled() {
            for (time, name) in [
                ("0:30", "break"),
                ("0:30:00", "break_seconds"),
                ("0.5", "break_decimal"),
            ] {
                columns.insert(example(&self.0, "break", time)?, name.into());
            }
        }
        Ok(columns)
    }
}

impl FormTypeInterface for ExportColumnsType {
    fn class(&self) -> &'static str {
        EXPORT_COLUMNS_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(CHOICE_ORDERED_TYPE.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let mut groups = php_array!["timesheet" => self.record_columns()?];
        for (group, columns) in GROUPS {
            groups.insert(group, choices(columns).into());
        }
        for column in own_columns()? {
            let group = Key::from(column.source.group());
            if let Some(Value::Array(columns)) = groups.get_mut(&group) {
                columns.insert(column.label.as_str(), column.id.into());
            }
        }
        set_defaults(
            resolver,
            [
                ("choices", groups.into()),
                ("label", "modal.columns.label".into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ExportSummaryColumnsType`: the columns of the summary in a PDF file.
struct ExportSummaryColumnsType(Arc<FormContext>);

impl FormTypeInterface for ExportSummaryColumnsType {
    fn class(&self) -> &'static str {
        EXPORT_SUMMARY_COLUMNS_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let mut columns = PhpArray::new();
        for (time, name) in [("1:30", "duration"), ("1.5", "duration_decimal")] {
            columns.insert(example(&self.0, "duration", time)?, name.into());
        }
        columns.insert("rate", "rate".into());
        columns.insert("internalRate", "internal_rate".into());
        for (budget, name) in [
            ("budget", "project_budget_money"),
            ("timeBudget", "project_budget_time"),
        ] {
            let budget = translated(&self.0.translator, &[budget], "")?;
            columns.insert(example(&self.0, "remaining_budget", &budget)?, name.into());
        }
        set_defaults(
            resolver,
            [
                ("choices", columns.into()),
                ("label", "export.summary".into()),
                ("multiple", true.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ExportTemplateSpreadsheetForm`.
struct ExportTemplateForm;

/// Adds the fields that the script of the page only shows for a PDF file.
fn add_pdf_fields(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
    let row = || php_array!["data-type" => "pdf"];
    let length = Length::new(LengthOptions {
        max: Some(100),
        ..LengthOptions::default()
    });
    let length = length.map_err(|error| Error::php(error.to_thrown()))?;
    let length: Arc<dyn Constraint> = Arc::new(length);
    let name = php_array![
        "label" => "title",
        "constraints" => ConstraintObject::list(&[length]),
        "attr" => php_array!["maxlength" => 100],
        "row_attr" => row(),
        "required" => false,
    ];
    builder.add("name".into(), Some(text_type::CLASS), name)?;
    for (field, class) in [
        ("summaryColumns", EXPORT_SUMMARY_COLUMNS_TYPE),
        ("font", PDF_FONT_TYPE),
    ] {
        let options = php_array!["row_attr" => row(), "required" => false];
        builder.add(field.into(), Some(class), options)?;
    }
    for (field, names) in [
        ("pageSize", PAGE_SIZES.as_slice()),
        ("orientation", &["portrait", "landscape"]),
    ] {
        let options = php_array![
            "label" => field,
            "choices" => same_names(names),
            "row_attr" => row(),
            "required" => false,
        ];
        builder.add(field.into(), Some(choice_type::CLASS), options)?;
    }
    Ok(())
}

impl FormTypeInterface for ExportTemplateForm {
    fn class(&self) -> &'static str {
        EXPORT_TEMPLATE_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let title = php_array!["label" => "name"];
        builder.add("title".into(), Some(text_type::CLASS), title)?;
        let renderer = php_array!["label" => "type"];
        builder.add("renderer".into(), Some(EXPORT_RENDERER_TYPE), renderer)?;
        let language = php_array!["required" => false];
        builder.add("language".into(), Some(LANGUAGE_TYPE), language)?;
        let columns = php_array!["required" => true];
        builder.add("columns".into(), Some(EXPORT_COLUMNS_TYPE), columns)?;
        let separator = php_array![
            "choices" => choices(&[("Comma (,)", ","), ("Semicolon (;)", ";")]),
            "row_attr" => php_array!["data-type" => "csv"],
            "required" => true,
        ];
        builder.add("separator".into(), Some(choice_type::CLASS), separator)?;
        add_pdf_fields(builder)?;
        let access = php_array!["label" => "user_access_all", "required" => false];
        builder.add("availableForAll".into(), Some(YES_NO_TYPE), access)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let attributes = php_array!["data-form-event" => "kimai.exportTemplate"];
        set_defaults(
            resolver,
            [
                ("data_class", EXPORT_TEMPLATE.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "export_template_create".into()),
                ("attr", attributes.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
