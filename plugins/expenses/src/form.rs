//! `Form/ExpenseType.php`, `Form/ExpenseCategoryType.php` and
//! `Form/TrimmedDecimalType.php`.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::doctrine::entity::{id_of, read, related};
use kimai_rs::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT};
use kimai_rs::form::date_time::DATE_TIME_PICKER_TYPE;
use kimai_rs::form::{FormContext, define, option, query, set_defaults};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_doctrine_bridge::form::types::entity_type;
use symfony_form::callable::Callable;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{checkbox_type, number_type, text_type, textarea_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_form::form_view::FormViewRef;
use symfony_options_resolver::OptionsResolver;

use crate::entity::{CATEGORY, EXPENSE};

/// `ExpenseType::class`.
pub(crate) const EXPENSE_FORM: &str =
    "KimaiPlugin\\KimaiExpensesCommunityBundle\\Form\\ExpenseType";
/// `ExpenseCategoryType::class`.
pub(crate) const CATEGORY_FORM: &str =
    "KimaiPlugin\\KimaiExpensesCommunityBundle\\Form\\ExpenseCategoryType";
const TRIMMED_DECIMAL: &str = "KimaiPlugin\\KimaiExpensesCommunityBundle\\Form\\TrimmedDecimalType";
const CAN_EDIT_COST: &str = "can_edit_cost";
const TIMEZONE: &str = "timezone";
const MIN_DECIMALS: &str = "min_decimals";

pub(crate) fn all(context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
    vec![
        Arc::new(ExpenseForm(Arc::clone(context))),
        Arc::new(CategoryForm),
        Arc::new(TrimmedDecimal),
    ]
}

/// A field for a customer, a project or an activity, which can be empty.
fn entities(class: &str) -> PhpArray {
    php_array![
        "class" => class,
        "choice_label" => "name",
        "required" => false,
        "placeholder" => "— None —",
    ]
}

/// The attribute of a project for the script of the page.
fn customer_attribute() -> Value {
    Callable::new(|arguments| {
        let customer = match arguments.first() {
            Some(Value::Object(project)) => related(project, "customer")?,
            _ => None,
        };
        let id = customer.map(|customer| id_of(&customer)).transpose()?;
        let id = id.flatten().map(|id| id.to_string());
        Ok(php_array!["data-customer" => id.unwrap_or_default()].into())
    })
    .to_value()
}

/// The attribute of a category for the script of the page.
fn cost_attribute() -> Value {
    Callable::new(|arguments| {
        let cost = match arguments.first() {
            Some(Value::Object(category)) => read(category, "defaultCost")?,
            _ => Value::Null,
        };
        Ok(php_array!["data-default-cost" => cost].into())
    })
    .to_value()
}

struct ExpenseForm(Arc<FormContext>);

impl ExpenseForm {
    fn category(&self) -> PhpArray {
        let visible = query(&self.0, |context| {
            let mut builder = context.database.manager()?.create_query_builder();
            builder
                .select(vec!["category".into()])?
                .from(CATEGORY, "category", None)?
                .and_where(vec!["category.visible = :visible".into()])?
                .set_parameter("visible", true, None)
                .order_by("category.name", Some("ASC".into()))?;
            Ok(builder)
        });
        php_array![
            "class" => CATEGORY,
            "choice_label" => "name",
            "placeholder" => "Select a category",
            "choice_attr" => cost_attribute(),
            "query_builder" => visible,
        ]
    }
}

impl FormTypeInterface for ExpenseForm {
    fn class(&self) -> &'static str {
        EXPENSE_FORM
    }

    /// `category` stays before `cost`, because `setCategory()` also changes
    /// the cost.
    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let mut project = entities(PROJECT);
        project.insert("choice_attr", customer_attribute());
        let date = php_array![
            "label" => "Date and time",
            "model_timezone" => "UTC",
            "view_timezone" => option(options, TIMEZONE),
        ];
        let billable = php_array!["required" => false, "label" => "Billable"];
        let description = php_array!["required" => false, "label" => "Description"];
        let cost = php_array![
            "label" => "Cost per unit",
            MIN_DECIMALS => 2,
            "disabled" => !option(options, CAN_EDIT_COST).is_truthy(),
        ];
        for (name, class, options) in [
            ("customer", entity_type::CLASS, entities(CUSTOMER)),
            ("project", entity_type::CLASS, project),
            ("activity", entity_type::CLASS, entities(ACTIVITY)),
            ("category", entity_type::CLASS, self.category()),
            (
                "quantity",
                TRIMMED_DECIMAL,
                php_array!["label" => "Quantity"],
            ),
            ("date", DATE_TIME_PICKER_TYPE, date),
            ("billable", checkbox_type::CLASS, billable),
            ("description", textarea_type::CLASS, description),
            ("cost", TRIMMED_DECIMAL, cost),
        ] {
            builder.add(name.into(), Some(class), options)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(resolver, [("data_class", EXPENSE.into())])?;
        define(resolver, CAN_EDIT_COST, &["bool"], false)?;
        define(resolver, TIMEZONE, &["string"], "UTC")
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct CategoryForm;

impl FormTypeInterface for CategoryForm {
    fn class(&self) -> &'static str {
        CATEGORY_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let unit = php_array!["label" => "Unit", "help" => "Examples: mile, km, item, night."];
        let cost = php_array!["label" => "Default cost per unit", "scale" => 4, "html5" => true];
        let visible = php_array!["required" => false, "label" => "Visible to users"];
        let help = php_array![
            "required" => false,
            "label" => "Help text",
            "help" => "Displayed when creating an expense.",
        ];
        let description = php_array!["required" => false, "label" => "Description"];
        for (name, class, options) in [
            ("name", text_type::CLASS, php_array!["label" => "Name"]),
            ("unit", text_type::CLASS, unit),
            ("defaultCost", number_type::CLASS, cost),
            ("visible", checkbox_type::CLASS, visible),
            ("helpText", textarea_type::CLASS, help),
            ("description", textarea_type::CLASS, description),
        ] {
            builder.add(name.into(), Some(class), options)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(resolver, [("data_class", CATEGORY.into())])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A number without the zeros at its end.
struct TrimmedDecimal;

/// `trim($value, $minDecimals)`, or `None` for a text that is no number.
fn trim(value: &str, min_decimals: usize) -> Option<String> {
    let is_digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let (whole, fraction) = match value.split_once('.') {
        Some((whole, fraction)) if is_digits(fraction) => (whole, fraction),
        Some(_) => return None,
        None => (value, ""),
    };
    if !is_digits(whole.strip_prefix('-').unwrap_or(whole)) {
        return None;
    }
    let fraction = format!("{:0<min_decimals$}", fraction.trim_end_matches('0'));
    Some(if fraction.is_empty() {
        whole.to_owned()
    } else {
        format!("{whole}.{fraction}")
    })
}

impl FormTypeInterface for TrimmedDecimal {
    fn class(&self) -> &'static str {
        TRIMMED_DECIMAL
    }

    fn get_parent(&self) -> Option<String> {
        Some(number_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(resolver, [("scale", 4.into()), ("html5", true.into())])?;
        define(resolver, MIN_DECIMALS, &["int"], 0)
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, options: &PhpArray) -> Result<(), Error> {
        let min_decimals = usize::try_from(to_int(&option(options, MIN_DECIMALS)));
        if let Value::String(value) = view.var("value")
            && let Some(value) = trim(&value.to_string_lossy(), min_decimals.unwrap_or_default())
        {
            view.set_var("value", value.into());
        }
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
