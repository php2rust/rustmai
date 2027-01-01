//! `src/Controller/ProjectController.php`: the list of the projects. The
//! pages for one project are in `project_form.rs` and `project_details.rs`.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::data_table::{Columns, DataTable, SortBy};
use super::entity_export::entity_file;
use super::entity_pages::{Deletion, Detail, EntityPages, Routes, list, now, signed_in};
use super::page_setup::PageSetup;
use super::search::{handle_search, query_object};
use super::{
    Body, action, deny_access_unless_granted_on, project_details, project_form, redirect_to_route,
    render, url,
};
use crate::budget::Owner;
use crate::doctrine::entity::{id, related};
use crate::doctrine::mapping::{PROJECT, PROJECT_COMMENT, PROJECT_RATE};
use crate::error::throwable;
use crate::export::entity::{Extra, PROJECT_COLUMNS};
use crate::form::project::{PROJECT_COMMENT_FORM, PROJECT_RATE_FORM, PROJECT_TEAM_PERMISSION_FORM};
use crate::form::select::PROJECT_TYPE;
use crate::form::toolbar::project::{self as toolbar, PROJECT_TOOLBAR_FORM};
use crate::own_field::{self, Location};
use crate::project::{link, service};
use crate::repository::query::ProjectQuery;
use crate::repository::{choices, project};
use crate::services::Services;

const CLASS: &str = "App\\Controller\\ProjectController";
/// The name of the class of the query, which is also that of its default
/// search.
const QUERY: &str = "ProjectQuery";
const ROUTE: &str = "admin_project";

/// The comments on a project.
pub(super) const COMMENTS: Detail = Detail {
    class: PROJECT_COMMENT,
    form: PROJECT_COMMENT_FORM,
    add: "project_comment_add",
};

/// The pages for one project.
pub(super) const PAGES: EntityPages = EntityPages {
    class: PROJECT,
    name: "project",
    owner: Owner::Project,
    page_setup,
    routes: Routes {
        list: ROUTE,
        details: "project_details",
        permissions: "admin_project_permissions",
        create_team: "project_team_create",
        delete: "admin_project_delete",
        edit_rate: "admin_project_rate_edit",
    },
    rate: Detail {
        class: PROJECT_RATE,
        form: PROJECT_RATE_FORM,
        add: "admin_project_rate_add",
    },
    permission_form: PROJECT_TEAM_PERMISSION_FORM,
    link,
    deletion: Deletion {
        event: "kimai.projectDelete",
        field: PROJECT_TYPE,
        // The other projects of the customer that began and did not end yet.
        replacements: |manager, viewer, deleted, today| {
            let customer = related(deleted, "customer")?;
            let customers: Vec<i64> = customer.as_ref().map(id).transpose()?.into_iter().collect();
            choices::projects(
                manager,
                viewer,
                &[],
                &customers,
                Some(today),
                Some(id(deleted)?),
            )
        },
        delete: service::delete,
    },
};

pub(super) fn class(services: &Arc<Services>) -> Class {
    let id_of = |name| Parameter::new(name).typed("int");
    let id = || vec![id_of("id")];
    let optional = |name| id_of(name).nullable().with_default(Value::Null);
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    Class::new(CLASS)
        .with_method(action("indexAction", vec![id_of("page")], index))
        .with_method(action("exportAction", vec![], export))
        .with_method(action("createAction", vec![], project_form::create))
        .with_method(action(
            "createWithCustomerAction",
            vec![id_of("customer")],
            project_form::create_with_customer,
        ))
        .with_method(action("editAction", id(), project_form::edit))
        .with_method(action("teamPermissions", id(), |s, r, a| {
            PAGES.permissions(s, r, a)
        }))
        .with_method(action("createTeam", id(), |s, r, a| {
            PAGES.create_team(s, r, a)
        }))
        .with_method(action("deleteAction", id(), |s, r, a| {
            PAGES.delete(s, r, a)
        }))
        .with_method(action("detailsAction", id(), project_details::details))
        .with_method(action(
            "activitiesAction",
            vec![optional("id"), optional("project"), id_of("page")],
            project_details::activities,
        ))
        .with_method(action("addCommentAction", id(), |s, r, a| {
            PAGES.add_comment(&COMMENTS, s, r, a)
        }))
        .with_method(action("addRateAction", id(), |s, r, a| {
            PAGES.add_rate(s, r, a)
        }))
        .with_method(action(
            "editRateAction",
            vec![id_of("id"), id_of("rate")],
            |s, r, a| PAGES.edit_rate(s, r, a),
        ))
}

/// `createPageSetup()`.
pub(super) fn page_setup() -> PageSetup {
    PageSetup::new("projects").with_help("project.html")
}

/// `getToolbarForm($query)`: the search form.
fn toolbar_form(
    services: &Services,
    factory: &dyn FormFactoryInterface,
    query: &ProjectQuery,
) -> Result<FormRef, Throwable> {
    let options = php_array![
        "method" => "GET",
        "action" => url(services, ROUTE, php_array!["page" => query.base.page])?,
    ];
    let data = toolbar::data(query);
    factory
        .create_named("", PROJECT_TOOLBAR_FORM, data, options)
        .map_err(throwable)
}

/// The columns that the user can see.
fn columns(services: &Services, fields: &[Object]) -> Result<Columns, Throwable> {
    let project = Value::from("project");
    let mut columns = Columns::default();
    columns.add("name", "alwaysVisible", SortBy::Name);
    columns.add("customer", "d-none", SortBy::Name);
    columns.add_with_title("comment", "d-none", "description");
    columns.add_with_title("number", "d-none w-min", "project_number");
    for name in ["orderNumber", "orderDate", "project_start", "project_end"] {
        columns.add(name, "d-none", SortBy::Name);
    }
    columns.add_with_title("lockedUntil", "d-none", "project_locked_until");
    columns.add_fields(fields).map_err(throwable)?;
    for (name, permission) in [("budget", "budget_money"), ("timeBudget", "budget_time")] {
        if services.is_granted_on(permission, &project)? {
            columns.add_with_title(name, "d-none text-end w-min", name);
        }
    }
    columns.add("billable", "d-none text-center w-min", SortBy::Nothing);
    columns.add("team", "text-center w-min", SortBy::Nothing);
    columns.add("visible", "d-none text-center w-min", SortBy::Name);
    columns.add("actions", "actions", SortBy::Name);
    Ok(columns)
}

/// `indexAction($page)`: the list.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted_on(services, "listing", &"project".into())?;
    let user = signed_in(services)?;
    let mut query = ProjectQuery::new(services.viewer(&user)?);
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
    let result = project::find(manager, &query).map_err(throwable)?;
    let fields =
        own_field::columns(own_field::Owner::Project, Location::List).map_err(throwable)?;
    let table = DataTable {
        name: "project_admin".into(),
        query: query_object(
            "App\\Repository\\Query\\ProjectQuery",
            &query.base,
            query.count_filter(),
            &search,
        ),
        records: result.records,
        pagination: result.pagination,
        pagination_route: Some("admin_project_paginated"),
        reload_events: "kimai.projectUpdate kimai.projectDelete kimai.projectTeamUpdate",
        search_form: Some(form),
        batch_form: None,
        columns: columns(services, &fields)?,
    };
    let page = page_setup().with_actions("projects");
    let parameters = php_array![
        "page_setup" => page.value(),
        "dataTable" => Value::new_object(table),
        "metaColumns" => list(fields),
        "now" => DateTime::object(now(&user)?),
    ];
    render(services, request, "project/index.html.twig", parameters)
}

/// `exportAction()`: a workbook with all projects that the search finds.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted_on(services, "listing", &"project".into())?;
    let user = signed_in(services)?;
    let mut query = ProjectQuery::new(services.viewer(&user)?);
    let factory = services.form_factory(request, &user)?;
    let form = toolbar_form(services, &*factory, &query)?;
    let parameters = request.with(|request| request.query().all().clone());
    form.submit(Value::Array(parameters), false)
        .map_err(throwable)?;
    toolbar::apply(&form, &mut query).map_err(throwable)?;

    let manager = services.database.manager().map_err(throwable)?;
    let projects = project::find_all(manager, &query).map_err(throwable)?;
    entity_file(
        services,
        request,
        &PROJECT_COLUMNS,
        Extra::Fields(own_field::Owner::Project, Location::Export),
        &projects,
        "projects",
    )
}
