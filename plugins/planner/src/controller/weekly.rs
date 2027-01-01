//! The pages of `Controller/WeeklyPlannerController.php`. [`super::activity`]
//! has the actions for one activity.

use std::collections::HashSet;
use std::sync::Arc;

use kimai_rs::controller::form_page::is_sent;
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::search::{handle_search, query_object_with};
use kimai_rs::controller::{
    Body, access_denied, action, deny_access_unless_granted, find, locale, render, signed_in, url,
};
use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::entity::{id, read, related, write};
use kimai_rs::doctrine::mapping::{PROJECT, TEAM, USER};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::object::view_object;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::extension::core::types::form_type;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_view::view_object as form_view;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::{Source, UPDATED, activity, flash_success, json, redirect_to_week};
use crate::entity::{DAY, date, midnight, new_activity};
use crate::form::{SEARCH_FORM, apply, search_data};
use crate::query::PlannerQuery;
use crate::repository::{confirm, find as find_entity};
use crate::service::{
    Confirmation, WeeklyPlanner, common_projects, prepare_confirmation, visible_users,
};
use crate::voter::CREATE;

pub(super) const CLASS: &str = "KimaiPlugin\\PlannerBundle\\Controller\\WeeklyPlannerController";
pub(super) const PERMISSION: &str = "view_planner";
const DEFAULT_WEEKS: i64 = 4;
const WEEKS: [i64; 4] = [1, 2, 4, 8];
/// The number of weeks in the session.
const SESSION_KEY: &str = "planner_weeks";
const HELP: &str = "planner.html";

pub(super) fn class(services: &Arc<Services>) -> Class {
    let method = |name, names: &[&str], body: Body| {
        let parameters = names.iter().map(|name| Parameter::new(*name));
        action(services, CLASS, name, parameters.collect(), body)
    };
    Class::new(CLASS)
        .with_method(method("index", &[], index))
        .with_method(method("week", &["date"], week))
        .with_method(method("combinations", &["user"], combinations))
        .with_method(method("createActivity", &[], activity::create))
        .with_method(method("editActivity", &["id"], activity::edit))
        .with_method(method("moveActivity", &["id"], activity::change))
        .with_method(method("splitActivity", &["id"], activity::split))
        .with_method(method("joinActivity", &["id", "other"], activity::join))
        .with_method(method("deleteActivity", &["id"], activity::delete))
        .with_method(method("confirmTentative", &["id"], confirm_tentative))
}

/// `index($request)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let today = midnight("today").map_err(throwable)?;
    let weeks = resolve_weeks(request)?;
    render_week(services, request, &today, weeks)
}

/// `week($date, $request)`. A text that is no date shows this week.
fn week(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let date = arguments.get(1).and_then(Value::to_php_string);
    let date = date.unwrap_or_default();
    let date = midnight(&date.to_string_lossy()).or_else(|_| midnight("today"));
    let weeks = resolve_weeks(request)?;
    render_week(services, request, &date.map_err(throwable)?, weeks)
}

/// `resolveWeeks($request)`: the session remembers the number of weeks.
fn resolve_weeks(request: &RequestHandle) -> Result<i64, Throwable> {
    let wanted = Source::Query.number(request, "weeks")?;
    let has_session = request.with(|request| request.has_session(false));
    let session = if has_session {
        Some(request.with_mut(Request::get_session).map_err(throwable)?)
    } else {
        None
    };
    if WEEKS.contains(&wanted) {
        if let Some(session) = session {
            session
                .set(SESSION_KEY, Value::Int(wanted))
                .map_err(throwable)?;
        }
        return Ok(wanted);
    }
    let stored = session.map(|session| session.get(SESSION_KEY, Value::Null));
    Ok(match stored.transpose().map_err(throwable)? {
        Some(Value::Int(weeks)) if WEEKS.contains(&weeks) => weeks,
        _ => DEFAULT_WEEKS,
    })
}

/// The team of a user who has only one: the search starts with it.
fn first_teams(services: &Services, user: &User) -> Result<Vec<Object>, Throwable> {
    let viewer = services.viewer(user)?;
    let [team] = viewer.teams.as_slice() else {
        return Ok(Vec::new());
    };
    let team = find_entity(&services.database, TEAM, team.id);
    Ok(team.map_err(throwable)?.into_iter().collect())
}

/// The ids of the users for whom the user can plan.
fn creatable_users(services: &Services, users: &[Object]) -> Result<Vec<i64>, Throwable> {
    let mut found = Vec::new();
    for user in users {
        let probe = new_activity().map_err(throwable)?;
        write(&probe, "user", Value::Object(user.clone())).map_err(throwable)?;
        if services.is_granted_on(CREATE, &Value::Object(probe))? {
            found.push(id(user).map_err(throwable)?);
        }
    }
    Ok(found)
}

/// The days of the links above the table.
struct Links {
    monday: DateTimeImmutable,
    days: PhpArray,
}

fn links(selected: &DateTimeImmutable, weeks: i64) -> Result<Links, Thrown> {
    let monday = modify(selected, "this week monday 00:00:00")?;
    let day = |modifier: &str| Ok::<_, Thrown>(modify(&monday, modifier)?.format(DAY));
    let today = modify(&midnight("today")?, "this week monday")?;
    Ok(Links {
        days: php_array![
            "prevWeek" => day("-1 week")?,
            "nextWeek" => day("+1 week")?,
            "prevPeriod" => day(&format!("-{weeks} weeks"))?,
            "nextPeriod" => day(&format!("+{weeks} weeks"))?,
            "todayWeek" => today.format(DAY),
        ],
        monday,
    })
}

/// `renderWeek($dateString, $request, $weeks)`.
fn render_week(
    services: &Arc<Services>,
    request: &RequestHandle,
    selected: &DateTimeImmutable,
    weeks: i64,
) -> Result<Response, Throwable> {
    let user = signed_in(services)?;
    let mut query = PlannerQuery::new();
    let data = search_data(&query, first_teams(services, &user)?);
    let form = services
        .form_factory(request, &user)?
        .create_named("", SEARCH_FORM, data, php_array!["method" => "GET"])
        .map_err(throwable)?;
    let Some(search) = handle_search(services, request, &user, &form, "PlannerQuery")? else {
        return redirect_to_week(services, &selected.format(DAY));
    };
    apply(&form, &mut query).map_err(throwable)?;

    let users = visible_users(services, &user, Some(&query))?;
    let links = links(selected, weeks).map_err(throwable)?;
    let locale = locale(request);
    let planner = WeeklyPlanner {
        services,
        locale: &locale,
        viewer: services.viewer(&user)?,
    };
    let planner = planner.data(&users, &links.monday, weeks, query.planning);
    let mut planner = planner.map_err(throwable)?;
    if query.is_ordered_by_free_hours() {
        planner.sort_by_free_hours();
    }

    let view = form_view(&form.create_view(None).map_err(throwable)?);
    let page = PageSetup::new("planner.title")
        .with_help(HELP)
        .with_pagination_form(view.clone());
    let can_create = services.is_granted("create_planner")?;
    let creatable = if can_create {
        creatable_users(services, &users)?
    } else {
        Vec::new()
    };
    let is_ordered_by_free_hours = query.is_ordered_by_free_hours().into();
    let query_view = query_object_with(
        "KimaiPlugin\\PlannerBundle\\Repository\\Query\\PlannerQuery",
        &query.base,
        query.count_filter(),
        &search,
        [
            ("isOrderedByFreeHours", is_ordered_by_free_hours),
            ("getPlanning", query.planning.value().into()),
        ],
    );
    let mut parameters = php_array![
        "page_setup" => page.value(),
        "toolbarForm" => view,
        "query" => query_view,
        "plannerData" => Value::new_object(planner),
        "selectedDate" => Value::new_object(selected.clone()),
        "currentWeek" => Value::new_object(links.monday),
        "weeks" => weeks,
        "weekOptions" => PhpArray::list(WEEKS.map(Value::Int)),
        "canCreate" => can_create,
        "creatableUsers" => PhpArray::list(creatable.into_iter().map(Value::Int)),
    ];
    for (name, day) in links.days.iter() {
        parameters.insert(name.clone(), day.clone());
    }
    render(services, request, "@Planner/index.html.twig", parameters)
}

/// `combinations($user, $commonProjects)`: the projects that a user needs
/// often.
fn combinations(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let current = signed_in(services)?;
    let wanted = arguments.get(1).map_or(0, to_int);
    let user = if wanted > 0 && wanted != current.id() {
        if !services.is_granted("edit_other_planner")? && !services.is_granted("view_all_data")? {
            return Err(access_denied("Access Denied."));
        }
        let user = find(services, USER, wanted)?;
        User::from_entity(&user).map_err(throwable)?
    } else {
        current
    };
    let projects = common_projects(services, &user)?;
    let combinations = projects.iter().map(combination);
    let combinations: Vec<_> = combinations.collect::<Result<_, _>>().map_err(throwable)?;
    json(PhpArray::list(combinations.into_iter().flatten()), 200)
}

fn combination(project: &Object) -> Result<Option<Value>, Thrown> {
    let Some(customer) = related(project, "customer")? else {
        return Ok(None);
    };
    let combination = php_array![
        "customerId" => read(&customer, "id")?,
        "customerName" => read(&customer, "name")?,
        "projectId" => read(project, "id")?,
        "projectName" => read(project, "name")?,
    ];
    Ok(Some(combination.into()))
}

/// The day of the address, or today.
fn day_of(request: &RequestHandle) -> Result<String, Throwable> {
    let date = Source::Query.text(request, "date")?;
    let date = Some(date).filter(|date| !date.is_empty());
    let date = date.and_then(|date| midnight(&date).ok());
    let date = date.map_or_else(|| midnight("today"), Ok);
    Ok(date.map_err(throwable)?.format(DAY))
}

/// `TentativeConfirmation` for the template.
fn confirmation_view(project: Object, confirmation: &Confirmation) -> Result<Value, Thrown> {
    let activities = &confirmation.activities;
    let mut users = HashSet::new();
    let (mut first, mut last): (Option<DateTimeImmutable>, Option<DateTimeImmutable>) =
        (None, None);
    for activity in activities {
        if let Some(user) = related(activity, "user")? {
            users.insert(id(&user)?);
        }
        if let Some(begin) = date(activity, "begin")?
            && first.as_ref().is_none_or(|first| begin < *first)
        {
            first = Some(begin);
        }
        if let Some(end) = date(activity, "end")?
            && last.as_ref().is_none_or(|last| end > *last)
        {
            last = Some(end);
        }
    }
    let count = |count: usize| Value::from(count.to_string());
    let day = |day: Option<DateTimeImmutable>| day.map_or(Value::Null, Value::new_object);
    Ok(view_object(
        "KimaiPlugin\\PlannerBundle\\Planner\\TentativeConfirmation",
        [
            ("getProject", Value::Object(project)),
            ("isEmpty", Value::Bool(activities.is_empty())),
            ("getCount", count(activities.len())),
            ("getSkippedCount", count(confirmation.skipped.len())),
            ("getUserCount", count(users.len())),
            ("getBegin", day(first)),
            ("getEnd", day(last)),
        ],
    ))
}

/// `confirmTentative($project, $request, $confirmer)`.
fn confirm_tentative(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let project_id = arguments.get(1).map_or(0, to_int);
    let project = find(services, PROJECT, project_id)?;
    deny_access_unless_granted(services, PERMISSION)?;
    deny_access_unless_granted(services, "edit_planner")?;
    if !services.is_granted_on("access", &Value::Object(project.clone()))? {
        return Err(access_denied("Access Denied."));
    }
    let date = day_of(request)?;
    let confirmation = prepare_confirmation(services, project_id)?;
    let address = php_array!["id" => project_id, "date" => date.as_str()];
    let address = url(services, "planner_confirm_tentative", address)?;
    let attributes = php_array!["data-form-event" => "kimai.plannerActivityUpdate"];
    let options = php_array![
        "csrf_token_id" => "planner_confirm_tentative",
        "attr" => attributes,
        "action" => address,
        "method" => "POST",
    ];
    let form = services
        .form_factory(request, &signed_in(services)?)?
        .create(form_type::CLASS, Value::Null, options)
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        confirm(&services.database, &confirmation.activities).map_err(throwable)?;
        flash_success(request, UPDATED)?;
        return redirect_to_week(services, &date);
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "form" => form_view(&view),
        "confirmation" => confirmation_view(project, &confirmation).map_err(throwable)?,
        "date" => date,
    ];
    let page = "@Planner/confirm_tentative.html.twig";
    render(services, request, page, parameters)
}
