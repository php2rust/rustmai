//! `src/Controller/TeamController.php`: the pages for the teams.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_form::extension::core::types::form_type;
use symfony_form::form_factory_interface::FormFactoryInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::data_table::{Columns, DataTable, SortBy};
use super::entity_pages::{entity_url, flash_thrown, redirect_after_create, signed_in};
use super::form_page::{UPDATE_ERROR, UPDATE_SUCCESS, is_sent, show_save_error};
use super::page_setup::PageSetup;
use super::search::{handle_search, query_object};
use super::timesheet_form::find;
use super::{
    Body, action, deny_access_unless_granted, deny_access_unless_granted_on, flash, redirect_to,
    redirect_to_route, render, url,
};
use crate::doctrine::entity::{id_of, read_text};
use crate::doctrine::mapping::TEAM;
use crate::error::throwable;
use crate::form::select::{CUSTOMER_TYPE, PROJECT_TYPE};
use crate::form::team::TEAM_EDIT_FORM;
use crate::form::toolbar::team::{self as toolbar, TEAM_TOOLBAR_FORM};
use crate::repository::query::TeamQuery;
use crate::services::Services;
use crate::team::service::TeamService;
use crate::{repository, team};

const CLASS: &str = "App\\Controller\\TeamController";
/// The name of the class of the query, which is also that of its default
/// search.
const QUERY: &str = "TeamQuery";
const ROUTE: &str = "admin_team";
const EDIT_ROUTE: &str = "admin_team_edit";
/// The most names that a copy tries.
const MOST_NAMES: u32 = 9;

pub(super) fn class(services: &Arc<Services>) -> Class {
    let id_of = |name| Parameter::new(name).typed("int");
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    Class::new(CLASS)
        .with_method(action("listTeams", vec![id_of("page")], list))
        .with_method(action("createTeam", vec![], create))
        .with_method(action("duplicateTeam", vec![id_of("id")], duplicate))
        .with_method(action("editAction", vec![id_of("id")], edit))
        .with_method(action("editMemberAction", vec![id_of("id")], edit_member))
}

/// `new PageSetup('teams')` with the page of the help.
fn page_setup() -> PageSetup {
    PageSetup::new("teams").with_help("teams.html")
}

/// `getToolbarForm($query)`: the search form.
fn toolbar_form(
    services: &Services,
    factory: &dyn FormFactoryInterface,
    query: &TeamQuery,
) -> Result<FormRef, Throwable> {
    let options = php_array![
        "method" => "GET",
        "action" => url(services, ROUTE, php_array!["page" => query.base.page])?,
    ];
    let data = toolbar::data(query);
    factory
        .create_named("", TEAM_TOOLBAR_FORM, data, options)
        .map_err(throwable)
}

/// The columns of the list.
fn columns() -> Columns {
    let mut columns = Columns::default();
    columns.add("name", "alwaysVisible", SortBy::Name);
    let members = php_array![
        "title" => "team.member",
        "translation_domain" => "teams",
        "class" => "d-none d-sm-table-cell avatars avatar-list avatar-list-stacked",
        "orderBy" => false,
    ];
    columns.add_column("avatar", members);
    let amount = php_array![
        "title" => "amount",
        "class" => "d-sm-none text-center w-min",
        "orderBy" => false,
    ];
    columns.add_column("amount", amount);
    columns.add("actions", "actions", SortBy::Name);
    columns
}

/// `listTeams($page)`.
fn list(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_team")?;
    let user = signed_in(services)?;
    let mut query = TeamQuery::new(services.viewer(&user)?);
    query.base.page = arguments.get(1).map_or(1, to_int).max(1);
    let factory = services.form_factory(request, &user)?;
    let form = toolbar_form(services, &*factory, &query)?;
    let Some(search) = handle_search(services, request, &user, &form, QUERY)? else {
        return redirect_to_route(services, request, ROUTE);
    };
    if form.is_submitted() {
        toolbar::apply(&form, &mut query).map_err(throwable)?;
    }

    let manager = services.database.manager().map_err(throwable)?;
    let result = repository::team::find(manager, &query).map_err(throwable)?;
    let table = DataTable {
        name: "admin_teams".into(),
        query: query_object(
            "App\\Repository\\Query\\TeamQuery",
            &query.base,
            query.count_filter(),
            &search,
        ),
        records: result.records,
        pagination: result.pagination,
        pagination_route: Some("admin_team_paginated"),
        reload_events: "kimai.teamUpdate",
        search_form: Some(form),
        batch_form: None,
        columns: columns(),
    };
    let parameters = php_array![
        "page_setup" => page_setup().with_actions("teams").value(),
        "dataTable" => Value::new_object(table),
    ];
    render(services, request, "team/index.html.twig", parameters)
}

/// The form for a team, which sends its data to `action`.
fn edit_form(
    factory: &dyn FormFactoryInterface,
    team: &Object,
    action: Value,
) -> Result<FormRef, Throwable> {
    let options = php_array!["action" => action, "method" => "POST"];
    factory
        .create(TEAM_EDIT_FORM, Value::Object(team.clone()), options)
        .map_err(throwable)
}

/// A form with a box for each entity that a team can have access to. A script
/// sends each change to the API.
fn access_form(
    factory: &dyn FormFactoryInterface,
    team: &Object,
    [name, field, class]: [&str; 3],
) -> Result<Value, Throwable> {
    let (data, none) = (Value::Object(team.clone()), PhpArray::new());
    let form = factory.create_named(name, form_type::CLASS, data, none);
    let form = form.map_err(throwable)?;
    let options = php_array!["label" => false, "multiple" => true, "expanded" => true];
    form.add(field.into(), Some(class), &options)
        .map_err(throwable)?;
    let view = form.create_view(None).map_err(throwable)?;
    Ok(view_object(&view))
}

/// `renderEditScreen($team)` for a stored team, or for a new one.
fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    team: &Object,
) -> Result<Response, Throwable> {
    let user = signed_in(services)?;
    let factory = services.form_factory(request, &user)?;
    let is_new = id_of(team).map_err(throwable)?.is_none();
    let action = if is_new {
        url(services, "admin_team_create", PhpArray::new())?
    } else {
        entity_url(services, EDIT_ROUTE, team)?
    };
    let form = edit_form(&*factory, team, action)?;
    if is_sent(request, &form)? {
        match services.team_service(request, &user)?.save(team) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                return if is_new {
                    leave_new(services, request, team)
                } else {
                    leave(services, team)
                };
            }
            Err(error) => show_save_error(request, &error, &form)?,
        }
    }

    let access = |fields| {
        if is_new {
            return Ok(Value::Null);
        }
        access_form(&*factory, team, fields)
    };
    let customers = access(["team_customer_form", "customers", CUSTOMER_TYPE])?;
    let projects = access(["team_project_form", "projects", PROJECT_TYPE])?;
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => page_setup().value(),
        "team" => Value::Object(team.clone()),
        "form" => view_object(&view),
        "customerForm" => customers,
        "projectForm" => projects,
    ];
    render(services, request, "team/edit.html.twig", parameters)
}

/// The way to the page of a team that was stored before.
fn leave(services: &Services, team: &Object) -> Result<Response, Throwable> {
    let address = entity_url(services, EDIT_ROUTE, team)?;
    redirect_to(address.to_php_string().unwrap_or_default(), 302)
}

/// The way to the page of a new team, or to the list for a user who cannot
/// edit the team.
fn leave_new(
    services: &Services,
    request: &RequestHandle,
    team: &Object,
) -> Result<Response, Throwable> {
    // The user possibly leads the new team.
    services.permissions.forget_viewer();
    if services.is_granted_on("edit", &Value::Object(team.clone()))? {
        return redirect_after_create(&entity_url(services, EDIT_ROUTE, team)?);
    }
    redirect_to_route(services, request, ROUTE)
}

/// `createTeam()`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_team")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, "create_team")?;
    let team = TeamService::create(&services.database, "").map_err(throwable)?;
    show(services, request, &team)
}

/// `$repository->count(['name' => $name]) > 0`.
fn is_known(services: &Services, name: &str) -> Result<bool, Throwable> {
    let manager = services.database.manager().map_err(throwable)?;
    let teams = manager.get_repository(TEAM).map_err(throwable)?;
    let count = run_now(teams.count(&php_array!["name" => name]));
    Ok(count.map_err(throwable)? > 0)
}

/// `duplicateTeam($team)`: the form with a copy of the team.
fn duplicate(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let team = find(services, TEAM, arguments.get(1).map_or(0, to_int))?;
    deny_access_unless_granted(services, "view_team")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, "create_team")?;
    deny_access_unless_granted_on(services, "edit", &Value::Object(team.clone()))?;
    let name = read_text(&team, "name").map_err(throwable)?;
    let mut number = 1;
    while number < MOST_NAMES && is_known(services, &format!("{name} ({number})"))? {
        number += 1;
    }
    let copy = team::duplicate(&team, &format!("{name} ({number})")).map_err(throwable)?;
    show(services, request, &copy)
}

/// The team of the argument `id`, if the user can edit it.
fn editable(services: &Services, arguments: &[Value]) -> Result<Object, Throwable> {
    let team = find(services, TEAM, arguments.get(1).map_or(0, to_int))?;
    deny_access_unless_granted(services, "view_team")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted_on(services, "edit", &Value::Object(team.clone()))?;
    Ok(team)
}

/// `editAction($team)`.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    show(services, request, &editable(services, arguments)?)
}

/// `editMemberAction($team)`: the page has only the form for the members.
fn edit_member(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let team = editable(services, arguments)?;
    let user = signed_in(services)?;
    let factory = services.form_factory(request, &user)?;
    let action = entity_url(services, "admin_team_member", &team)?;
    let form = edit_form(&*factory, &team, action)?;
    if is_sent(request, &form)? {
        match services.team_service(request, &user)?.save(&team) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                return leave(services, &team);
            }
            Err(error) => flash_thrown(request, &error.into_thrown(), UPDATE_ERROR)?,
        }
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => page_setup().value(),
        "team" => Value::Object(team),
        "form" => view_object(&view),
    ];
    render(services, request, "team/edit_member.html.twig", parameters)
}
