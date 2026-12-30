//! `src/Controller/Reporting/ProjectViewController.php`,
//! `ProjectInactiveController.php` and `ProjectDateRangeController.php`: the
//! work and the budgets of the projects.

use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::super::entity_pages::signed_in;
use super::super::{action, deny_access_unless_granted, deny_access_unless_granted_on, render};
use super::{Values, month_file, sent_form, template_file, translations};
use crate::budget::Budget;
use crate::date_time_factory::{DateTimeFactory, end_of_month, start_of_month};
use crate::doctrine::entity::{id, text};
use crate::error::throwable;
use crate::export::project_report::{date_range_file, date_range_lines};
use crate::form::project_reporting::{
    PROJECT_DATE_RANGE_FORM, PROJECT_INACTIVE_FORM, PROJECT_VIEW_FORM,
};
use crate::reporting::project::{
    CustomerProjects, ProjectView, budgets_between, by_customer, entries,
};
use crate::repository::project_report::{
    BudgetFilter, Filter, find_for_date_range, find_for_view, find_inactive,
};
use crate::services::Services;

pub(super) fn classes(services: &Arc<Services>) -> Vec<Class> {
    let class = |name: &str| format!("App\\Controller\\Reporting\\Project{name}Controller");
    let [view, inactive, date_range] = ["View", "Inactive", "DateRange"].map(class);
    vec![
        Class::new(&view)
            .with_method(action(services, &view, "__invoke", vec![], show_overview))
            .with_method(action(services, &view, "export", vec![], export_overview)),
        Class::new(&inactive).with_method(action(
            services,
            &inactive,
            "__invoke",
            vec![],
            show_inactive,
        )),
        Class::new(&date_range)
            .with_method(action(
                services,
                &date_range,
                "__invoke",
                vec![],
                show_date_range,
            ))
            .with_method(action(
                services,
                &date_range,
                "export",
                vec![],
                export_date_range,
            )),
    ]
}

/// The reports show budgets, so the user needs to see them in any project.
fn deny_access_without_budget(services: &Services) -> Result<(), Throwable> {
    deny_access_unless_granted(services, "report:project")?;
    deny_access_unless_granted_on(services, "budget_any", &"project".into())
}

/// The customer and the option for projects without work.
fn filter(values: &Values, budget: BudgetFilter) -> Result<Filter, Throwable> {
    let customer = values.get("customer");
    let customer = customer.as_object().map(id).transpose();
    Ok(Filter {
        customer: customer.map_err(throwable)?,
        budget,
        includes_no_work: values.get("includeNoWork").is_truthy(),
    })
}

/// The overview by customer, for the template.
fn overview_entries(views: Vec<ProjectView>) -> Result<PhpArray, Throwable> {
    let customers = by_customer(views, |view| &view.budget.entity).map_err(throwable)?;
    entries(&customers, ProjectView::value).map_err(throwable)
}

/// `getData($request, $service)` of `ProjectViewController`.
fn overview(services: &Arc<Services>, request: &RequestHandle) -> Result<PhpArray, Throwable> {
    deny_access_without_budget(services)?;
    let user = signed_in(services)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let values = Values::of(php_array![
        "customer" => Value::Null,
        "budgetType" => true,
        "includeNoWork" => false,
    ]);
    let form = sent_form(
        services,
        request,
        PROJECT_VIEW_FORM,
        &values,
        PhpArray::new(),
    )?;
    let budget = match values.get("budgetType") {
        Value::Null => BudgetFilter::All,
        budget if budget.is_truthy() => BudgetFilter::With,
        _ => BudgetFilter::Without,
    };
    let filter = filter(&values, budget)?;
    let (viewer, database) = (services.viewer(&user)?, &services.database);
    let now = dates.date("now").map_err(throwable)?;
    let manager = database.manager().map_err(throwable)?;
    let projects = find_for_view(manager, &viewer, &filter, &now).map_err(throwable)?;
    let views = ProjectView::load(database, &dates, &projects).map_err(throwable)?;
    let form = form.create_view(None).map_err(throwable)?;
    Ok(php_array![
        "entries" => overview_entries(views)?,
        "form" => view_object(&form),
        "now" => DateTime::object(now),
    ])
}

/// `__invoke()` of `ProjectViewController`.
fn show_overview(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let mut parameters = overview(services, request)?;
    parameters.insert("report_title", "report_project_view".into());
    parameters.insert("tableName", "project_view_reporting".into());
    parameters.insert("export_route", "report_project_view_export".into());
    render(
        services,
        request,
        "reporting/project_view.html.twig",
        parameters,
    )
}

/// `export()` of `ProjectViewController`.
fn export_overview(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let parameters = overview(services, request)?;
    let template = "reporting/project_list_export.html.twig";
    template_file(services, request, template, parameters, "project-overview")
}

/// The columns that the report without work does not have.
const SKIPPED_COLUMNS: [&str; 6] = [
    "today",
    "week",
    "month",
    "projectStart",
    "projectEnd",
    "comment",
];

/// `__invoke()` of `ProjectInactiveController`.
fn show_inactive(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_without_budget(services)?;
    let user = signed_in(services)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let last_year = dates.date("-1 year").map_err(throwable)?;
    let values = Values::of(php_array!["lastChange" => DateTime::object(last_year.clone())]);
    let form = sent_form(
        services,
        request,
        PROJECT_INACTIVE_FORM,
        &values,
        PhpArray::new(),
    )?;
    let since = date_of(&values.get("lastChange")).unwrap_or(last_year);
    let (viewer, database) = (services.viewer(&user)?, &services.database);
    let now = dates.date("now").map_err(throwable)?;
    let manager = database.manager().map_err(throwable)?;
    let projects = find_inactive(manager, &viewer, &since, &now).map_err(throwable)?;
    let views = ProjectView::load(database, &dates, &projects).map_err(throwable)?;
    let form = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "entries" => overview_entries(views)?,
        "form" => view_object(&form),
        "report_title" => "report_inactive_project",
        "tableName" => "inactive_project_reporting",
        "now" => DateTime::object(now),
        "skipColumns" => PhpArray::list(SKIPPED_COLUMNS.map(Value::from)),
    ];
    render(
        services,
        request,
        "reporting/project_inactive.html.twig",
        parameters,
    )
}

/// The report about the work in a month.
struct DateRange {
    /// The form, as a view.
    form: Value,
    begin: DateTimeImmutable,
    end: DateTimeImmutable,
    customers: Vec<CustomerProjects<Budget>>,
    groups_by_customer: bool,
}

/// `getData($request, $service)` of `ProjectDateRangeController`.
fn date_range(services: &Arc<Services>, request: &RequestHandle) -> Result<DateRange, Throwable> {
    deny_access_without_budget(services)?;
    let user = signed_in(services)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let first = dates.date("now").and_then(|now| start_of_month(&now));
    let first = first.map_err(throwable)?;
    let values = Values::of(php_array![
        "month" => DateTime::object(first.clone()),
        "customer" => Value::Null,
        "includeNoWork" => false,
        "budgetType" => Value::Null,
        "view" => "0",
    ]);
    let form = sent_form(
        services,
        request,
        PROJECT_DATE_RANGE_FORM,
        &values,
        PhpArray::new(),
    )?;
    let begin = date_of(&values.get("month")).unwrap_or(first);
    let end = end_of_month(&begin).map_err(throwable)?;
    let budget = match text(&values.get("budgetType")).as_deref() {
        Some("none") => BudgetFilter::Without,
        Some("full") => BudgetFilter::Full,
        Some("month") => BudgetFilter::Monthly,
        _ => BudgetFilter::All,
    };
    let filter = filter(&values, budget)?;
    let (viewer, database) = (services.viewer(&user)?, &services.database);
    let manager = database.manager().map_err(throwable)?;
    let projects = find_for_date_range(manager, &viewer, &filter, [&begin, &end]);
    let budgets = projects.and_then(|projects| budgets_between(database, projects, &begin, &end));
    let customers = by_customer(budgets.map_err(throwable)?, |budget| &budget.entity);
    let form = form.create_view(None).map_err(throwable)?;
    Ok(DateRange {
        form: view_object(&form),
        begin,
        end,
        customers: customers.map_err(throwable)?,
        groups_by_customer: text(&values.get("view")).as_deref() == Some("1"),
    })
}

/// `__invoke()` of `ProjectDateRangeController`.
fn show_date_range(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let report = date_range(services, request)?;
    let entries = entries(&report.customers, Budget::value).map_err(throwable)?;
    let parameters = php_array![
        "report_title" => "report_project_daterange",
        "entries" => entries,
        "form" => report.form,
        "queryBegin" => DateTime::object(report.begin),
        "queryEnd" => DateTime::object(report.end),
    ];
    render(
        services,
        request,
        "reporting/project/daterange.html.twig",
        parameters,
    )
}

/// `export()` of `ProjectDateRangeController`.
fn export_date_range(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let report = date_range(services, request)?;
    let shows_rates = services.is_granted("view_rate_other_timesheet")?;
    let lines =
        date_range_lines(&report.customers, report.groups_by_customer).map_err(throwable)?;
    let texts = [
        "customer",
        "project",
        "duration",
        "revenue",
        "costs",
        "profit",
        "sum.total",
    ];
    let texts = translations(request, &texts)?;
    let translate = |text: &str| texts.get(text).cloned().unwrap_or_default();
    let content = date_range_file(&lines, shows_rates, translate);
    month_file(content.map_err(throwable)?, "projects", &report.begin)
}
