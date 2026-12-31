//! `Controller/ProjectContextController.php`.

use std::sync::Arc;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::reporting::{Values, sent_form};
use kimai_rs::controller::{action, deny_access_unless_granted_on, render, signed_in};
use kimai_rs::date_time_factory::{DateTimeFactory, end_of_month, start_of_month};
use kimai_rs::doctrine::entity::{id, read};
use kimai_rs::error::throwable;
use kimai_rs::reporting::project::ProjectView;
use kimai_rs::reporting::project_details::{work_by_activity, work_by_user};
use kimai_rs::repository::project_report::Time;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::form::CONTEXT_FORM;
use crate::matrix::matrix;

const CLASS: &str = "KimaiPlugin\\ProjectContextReportBundle\\Controller\\ProjectContextController";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "report", vec![], report))
}

/// What the page shows about a project.
struct Project {
    view: Value,
    activities: Value,
    activity_share: Value,
    users: Value,
    budget: Value,
    /// The user can see the budget in money, and the one in hours.
    can_see_budgets: [bool; 2],
}

impl Default for Project {
    fn default() -> Self {
        Self {
            view: Value::Null,
            activities: PhpArray::new().into(),
            activity_share: PhpArray::new().into(),
            users: Value::Null,
            budget: Value::Null,
            can_see_budgets: [false; 2],
        }
    }
}

impl Project {
    fn load(
        services: &Services,
        dates: &DateTimeFactory,
        project: &Object,
        period: &[DateTimeImmutable; 2],
    ) -> Result<Self, Throwable> {
        let database = &services.database;
        let views = ProjectView::load(database, dates, std::slice::from_ref(project));
        let views = views.map_err(throwable)?;
        let Some(view) = views.first() else {
            return Ok(Self::default());
        };
        let can_see = |budget, right| -> Result<bool, Throwable> {
            let budget = to_float(&read(project, budget).map_err(throwable)?);
            Ok(budget > 0.0 && services.is_granted_on(right, &Value::Object(project.clone()))?)
        };
        let can_see_budgets = [can_see("budget", "budget")?, can_see("timeBudget", "time")?];
        let budget = if can_see_budgets.contains(&true) {
            view.budget.value().map_err(throwable)?
        } else {
            Value::Null
        };
        let project = id(project).map_err(throwable)?;
        let period = Time::Between(period);
        let users = work_by_user(database, project, period).map_err(throwable)?;
        Ok(Self {
            view: view.value().map_err(throwable)?,
            activities: work_by_activity(database, project, period).map_err(throwable)?,
            activity_share: work_by_activity(database, project, Time::Always).map_err(throwable)?,
            users: matrix(database, &users).map_err(throwable)?,
            budget,
            can_see_budgets,
        })
    }
}

/// `report()`.
fn report(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted_on(services, "details", &"project".into())?;
    let user = signed_in(services)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let values = Values::of(php_array!["project" => Value::Null, "month" => Value::Null]);
    let form = sent_form(services, request, CONTEXT_FORM, &values, PhpArray::new())?;
    let project = values.get("project");
    let month = date_of(&values.get("month"));
    let month = month.map_or_else(|| dates.date("now"), Ok);
    let month = month.map_err(throwable)?;
    let period = [start_of_month(&month), end_of_month(&month)].map(|day| day.map_err(throwable));
    let [begin, end] = period;
    let period = [begin?, end?];
    let shown = match project.as_object() {
        Some(entity) if services.is_granted_on("details", &project)? => {
            Project::load(services, &dates, entity, &period)?
        }
        _ => Project::default(),
    };
    let [can_see_money, can_see_time] = shown.can_see_budgets;
    let mut page = PageSetup::new("projects").with_help("project.html");
    if !project.is_null() {
        let payload = php_array!["project" => project.clone()];
        page = page.with_entity_actions("project", "project_context_report", payload);
    }
    let can_see_rates =
        !project.is_null() && services.is_granted_on("view_rate_other_timesheet", &Value::Null)?;
    let form = form.create_view(None).map_err(throwable)?;
    let [begin, end] = period;
    let parameters = php_array![
        "page_setup" => page.value(),
        "report_title" => "report_project_context",
        "project" => project,
        "project_view" => shown.view,
        "activities" => shown.activities,
        "activity_share" => shown.activity_share,
        "budget_stats" => shown.budget,
        "show_money_budget" => can_see_money,
        "show_time_budget" => can_see_time,
        "form" => view_object(&form),
        "now" => DateTime::object(dates.date("now").map_err(throwable)?),
        "view_revenue" => can_see_rates,
        "month_start" => DateTime::object(begin),
        "month_end" => DateTime::object(end),
        "user_activity" => shown.users,
    ];
    let template = "@ProjectContextReport/project_context.html.twig";
    render(services, request, template, parameters)
}
