//! `Form/`: the forms of the pages.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::doctrine::entity::text;
use kimai_rs::form::date_range::{DATE_RANGE_TYPE, DateRange};
use kimai_rs::form::fields::{DATE_PICKER_TYPE, DURATION_TYPE};
use kimai_rs::form::period::WEEK_PICKER_TYPE;
use kimai_rs::form::search::SEARCH_TERM_TYPE;
use kimai_rs::form::select::CUSTOMER_TYPE;
use kimai_rs::form::toolbar::timesheet::{people, selected};
use kimai_rs::form::toolbar::{apply_base, base_data, set_toolbar_defaults, valid_values};
use kimai_rs::form::user::USER_TYPE;
use kimai_rs::form::{FormContext, option, set_defaults};
use kimai_rs::repository::query::{BaseQuery, Order};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{
    button_type, checkbox_type, choice_type, hidden_type, submit_type, text_type, url_type,
};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::{DefaultValue, OptionsResolver};

use crate::approval::stored_id;
use crate::settings as setting;
use crate::status::{APPROVED, DENIED, NOT_SUBMITTED, SUBMITTED};
use crate::work::DAYS;

pub(crate) const WEEK_FORM: &str = "KimaiPlugin\\ApprovalBundle\\Form\\WeekByUserForm";
pub(crate) const OVERTIME_FORM: &str = "KimaiPlugin\\ApprovalBundle\\Form\\OvertimeByUserForm";
pub(crate) const ALL_OVERTIME_FORM: &str = "KimaiPlugin\\ApprovalBundle\\Form\\OvertimeByAllForm";
pub(crate) const HOURS_FORM: &str = "KimaiPlugin\\ApprovalBundle\\Form\\AddWorkdayHistoryForm";
pub(crate) const CORRECTION_FORM: &str =
    "KimaiPlugin\\ApprovalBundle\\Form\\AddOvertimeHistoryForm";
pub(crate) const SETTINGS_FORM: &str = "KimaiPlugin\\ApprovalBundle\\Form\\SettingsForm";
pub(crate) const SEARCH_FORM: &str =
    "KimaiPlugin\\ApprovalBundle\\Form\\Toolbar\\ApprovalToolbarForm";

/// The fields of the form with the settings, which the controller stores in
/// this order.
pub(crate) const SETTINGS: [(&str, &str); 11] = [
    ("email_link_url", setting::LINK_URL),
    ("workflow_start", setting::WORKFLOW_START),
    ("approval_overtime_ny", setting::OVERTIME),
    ("approval_breakchecks_ny", setting::BREAK_CHECKS),
    ("approval_include_admin_ny", setting::INCLUDE_ADMIN),
    ("approval_teamlead_selfapprove_ny", setting::SELF_APPROVE),
    ("customer_for_free_days", setting::FREE_DAYS_CUSTOMER),
    ("approval_mail_submitted_ny", setting::MAIL_SUBMITTED),
    ("approval_mail_action_ny", setting::MAIL_ACTION),
    ("approval_expected_duration_ny", setting::EXPECTED_DURATION),
    ("approval_hide_approved_ny", setting::HIDE_APPROVED),
];

/// The columns by which the user can sort the list.
const ORDER_COLUMNS: [&str; 3] = ["user", "week", "status"];

/// The form types of the plugin.
pub(crate) fn all(context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
    vec![
        Arc::new(UserForm { class: WEEK_FORM }),
        Arc::new(UserForm {
            class: OVERTIME_FORM,
        }),
        Arc::new(AllOvertimeForm),
        Arc::new(HistoryForm { class: HOURS_FORM }),
        Arc::new(HistoryForm {
            class: CORRECTION_FORM,
        }),
        Arc::new(SettingsForm),
        Arc::new(SearchForm(Arc::clone(context))),
    ]
}

/// `WeekByUserForm` and `OvertimeByUserForm`.
struct UserForm {
    class: &'static str,
}

impl FormTypeInterface for UserForm {
    fn class(&self) -> &'static str {
        self.class
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let has_week = self.class == WEEK_FORM;
        if has_week {
            let week = php_array![
                "model_timezone" => option(options, "timezone"),
                "view_timezone" => option(options, "timezone"),
                "start_date" => option(options, "start_date"),
            ];
            builder.add("date".into(), Some(WEEK_PICKER_TYPE), week)?;
        }
        let user = php_array![
            "required" => true,
            "multiple" => false,
            "choices" => option(options, "users"),
            "width" => false,
        ];
        builder.add("user".into(), Some(USER_TYPE), user)?;
        if !has_week {
            let path = text(&option(options, "routePath")).unwrap_or_default();
            let button = php_array![
                "label" => "all",
                "attr" => php_array![
                    "class" => "btn btn-primary",
                    "onclick" => format!("window.location.href='{path}'"),
                ],
            ];
            builder.add("linkButton".into(), Some(button_type::CLASS), button)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("timezone", Value::Null.into()),
                ("start_date", Value::Null.into()),
                ("csrf_protection", false.into()),
                ("method", "GET".into()),
                ("users", DefaultValue::from(PhpArray::new())),
                ("routePath", "".into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `OvertimeByAllForm`.
struct AllOvertimeForm;

impl FormTypeInterface for AllOvertimeForm {
    fn class(&self) -> &'static str {
        ALL_OVERTIME_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let date = php_array!["label" => "label.date", "required" => true];
        builder.add("date".into(), Some(DATE_PICKER_TYPE), date)?;
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `AddWorkdayHistoryForm` and `AddOvertimeHistoryForm`.
struct HistoryForm {
    class: &'static str,
}

/// The fields of a form for the history with their values.
pub(crate) fn history_fields(class: &str) -> Vec<&'static str> {
    if class == HOURS_FORM {
        std::iter::once("user")
            .chain(DAYS)
            .chain(["validTill"])
            .collect()
    } else {
        vec!["user", "duration", "applyDate"]
    }
}

impl FormTypeInterface for HistoryForm {
    fn class(&self) -> &'static str {
        self.class
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        for name in history_fields(self.class) {
            let (class, options) = match name {
                "user" => (USER_TYPE, php_array!["multiple" => false]),
                "validTill" => (DATE_PICKER_TYPE, php_array!["label" => "label.valid_till"]),
                "applyDate" => (DATE_PICKER_TYPE, php_array!["label" => "date"]),
                "duration" => (DURATION_TYPE, php_array!["label" => "duration"]),
                day => {
                    let mut label = day.to_owned();
                    label[..1].make_ascii_uppercase();
                    let domain = "system-configuration";
                    let options = php_array!["label" => label, "translation_domain" => domain];
                    (DURATION_TYPE, options)
                }
            };
            let mut options = options;
            options.insert("required", true.into());
            builder.add(name.into(), Some(class), options)?;
        }
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `SettingsForm`. Its data are those of the fields.
struct SettingsForm;

impl FormTypeInterface for SettingsForm {
    fn class(&self) -> &'static str {
        SETTINGS_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let add = |name: &str, class, label: &str, mut options: PhpArray| {
            options.insert("label", label.into());
            options.insert("required", false.into());
            builder.add(name.into(), Some(class), options).map(drop)
        };
        let nothing = PhpArray::new;
        add(
            "customer_for_free_days",
            CUSTOMER_TYPE,
            "label.customer_for_free_days",
            nothing(),
        )?;
        // As in Symfony 6.4, an address without a protocol gets this one.
        let protocol = php_array!["default_protocol" => "http"];
        add(
            "email_link_url",
            url_type::CLASS,
            "label.email_link_url",
            protocol,
        )?;
        add(
            "workflow_start",
            text_type::CLASS,
            "label.workflow_start",
            nothing(),
        )?;
        for name in [
            "approval_overtime_ny",
            "approval_breakchecks_ny",
            "approval_include_admin_ny",
            "approval_teamlead_selfapprove_ny",
            "approval_mail_submitted_ny",
            "approval_mail_action_ny",
            "approval_expected_duration_ny",
            "approval_hide_approved_ny",
        ] {
            let label = format!("label.{name}");
            add(name, checkbox_type::CLASS, &label, nothing())?;
        }
        let submit = php_array![
            "label" => "action.save",
            "attr" => php_array!["class" => "btn btn-primary"],
        ];
        builder.add("submit".into(), Some(submit_type::CLASS), submit)?;
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ApprovalToolbarForm`.
struct SearchForm(Arc<FormContext>);

impl FormTypeInterface for SearchForm {
    fn class(&self) -> &'static str {
        SEARCH_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let add = |name: &str, class, options| builder.add(name.into(), Some(class), options);
        add("searchTerm", SEARCH_TERM_TYPE, PhpArray::new())?;
        let range = php_array![
            "required" => false,
            "allow_empty" => true,
            "timezone" => option(options, "timezone"),
        ];
        add("daterange", DATE_RANGE_TYPE, range)?;
        for (name, class, options) in people(&self.0)? {
            if name == "users" {
                add(name, class, options)?;
            }
        }
        let same = |names: &[&'static str]| -> PhpArray {
            let choices = names.iter().map(|name| (*name, Value::from(*name)));
            choices.collect()
        };
        let status = php_array![
            "required" => false,
            "placeholder" => "All",
            "choices" => same(&[SUBMITTED, DENIED, APPROVED, NOT_SUBMITTED]),
            "multiple" => true,
        ];
        add("status", choice_type::CLASS, status)?;
        add("page", hidden_type::CLASS, php_array!["empty_data" => 1])?;
        let order = php_array![
            "asc" => Order::Ascending.keyword(),
            "desc" => Order::Descending.keyword(),
        ];
        let order = php_array!["label" => "order", "search" => false, "choices" => order];
        add("order", choice_type::CLASS, order)?;
        let columns = php_array![
            "label" => "orderBy",
            "search" => false,
            "choices" => same(&ORDER_COLUMNS),
        ];
        add("orderBy", choice_type::CLASS, columns)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(resolver, [("timezone", Value::Null.into())])?;
        set_toolbar_defaults(resolver)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ApprovalQuery`.
#[derive(Debug, Clone)]
pub(crate) struct ApprovalQuery {
    pub(crate) base: BaseQuery,
    pub(crate) users: Vec<i64>,
    pub(crate) statuses: Vec<String>,
    pub(crate) range: Option<DateRange>,
}

impl ApprovalQuery {
    pub(crate) fn default_base() -> BaseQuery {
        BaseQuery::new("week", Order::Ascending)
    }

    pub(crate) fn new() -> Self {
        Self {
            base: Self::default_base(),
            users: Vec::new(),
            statuses: Vec::new(),
            range: None,
        }
    }

    /// The data of the form for the query.
    pub(crate) fn data(&self) -> Value {
        let mut data = base_data(&self.base);
        let range = DateRange {
            begin: None,
            end: None,
        };
        data.insert("daterange", Value::new_object(range));
        data.insert("users", PhpArray::new().into());
        data.insert("status", PhpArray::new().into());
        StdClass::object(data)
    }

    /// Puts the submitted data in the query.
    pub(crate) fn apply(&mut self, form: &FormRef) -> Result<(), Error> {
        let values = valid_values(form)?;
        apply_base(&values, &mut self.base);
        for user in selected(&option(&values, "users"))? {
            self.users.extend(stored_id(&Value::Object(user))?);
        }
        if let Value::Array(statuses) = option(&values, "status") {
            self.statuses = statuses.values().filter_map(text).collect();
        }
        self.range = DateRange::of(&option(&values, "daterange"));
        Ok(())
    }
}
