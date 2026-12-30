//! `src/Controller/TagController.php`: the pages for the tags, and
//! `deleteAction()` of `src/API/TagController.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use symfony_form::form_factory_interface::FormFactoryInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::data_table::{Columns, DataTable, SortBy};
use super::entity_pages::{flash_thrown, signed_in};
use super::form_page::{UPDATE_ERROR, UPDATE_SUCCESS, is_sent};
use super::page_setup::PageSetup;
use super::search::{handle_search, query_object};
use super::timesheet_form::find;
use super::{Body, action, deny_access_unless_granted, flash, redirect_to_route, render, url};
use crate::api::no_content;
use crate::doctrine::entity::{id_of, write};
use crate::doctrine::mapping::TAG;
use crate::error::throwable;
use crate::form::multi_update::{self, MULTI_UPDATE_TABLE};
use crate::form::tag::TAG_EDIT_FORM;
use crate::form::toolbar::tag::{self as toolbar, TAG_TOOLBAR_FORM};
use crate::repository::query::TagQuery;
use crate::repository::tag;
use crate::services::Services;

const CLASS: &str = "App\\Controller\\TagController";
const API: &str = "App\\API\\TagController";
/// The name of the class of the query, which is also that of its default
/// search.
const QUERY: &str = "TagQuery";
const ROUTE: &str = "tags";

pub(super) fn classes(services: &Arc<Services>) -> [Class; 2] {
    let id_of = |name| Parameter::new(name).typed("int");
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let pages = Class::new(CLASS)
        .with_method(action("listTags", vec![id_of("page")], list))
        .with_method(action("editAction", vec![id_of("id")], edit))
        .with_method(action("createAction", vec![], create))
        .with_method(action("multiDelete", vec![], delete_selected))
        .with_method(action("multiInvisible", vec![], |s, r, _| {
            show_selected(s, r, false)
        }))
        .with_method(action("multiVisible", vec![], |s, r, _| {
            show_selected(s, r, true)
        }));
    let delete = super::action(services, API, "deleteAction", vec![id_of("id")], delete);
    [pages, Class::new(API).with_method(delete)]
}

/// `new PageSetup('tags')` with the page of the help.
fn page_setup() -> PageSetup {
    PageSetup::new("tags").with_help("tags.html")
}

/// `getToolbarForm($query)`: the search form.
fn toolbar_form(
    services: &Services,
    factory: &dyn FormFactoryInterface,
    query: &TagQuery,
) -> Result<FormRef, Throwable> {
    let options = php_array![
        "method" => "GET",
        "action" => url(services, ROUTE, php_array!["page" => query.base.page])?,
    ];
    let data = toolbar::data(query);
    factory
        .create_named("", TAG_TOOLBAR_FORM, data, options)
        .map_err(throwable)
}

/// `getMultiUpdateForm()`: the actions for the selected rows, if the user has
/// the permission for one.
fn batch_form(
    services: &Services,
    factory: &dyn FormFactoryInterface,
) -> Result<Option<FormRef>, Throwable> {
    let mut actions = PhpArray::new();
    let route = |route| url(services, route, PhpArray::new());
    if services.is_granted("manage_tag")? {
        actions.insert("visible", route("tags_multi_visible")?);
        actions.insert("invisible", route("tags_multi_invisible")?);
    }
    if services.is_granted("delete_tag")? {
        actions.insert("delete", route("tags_multi_delete")?);
    }
    if actions.is_empty() {
        return Ok(None);
    }
    let options = php_array![
        "action" => route(ROUTE)?,
        "method" => "POST",
        "actions" => actions,
        "entity_class" => TAG,
    ];
    let data = multi_update::table_data();
    let form = factory.create(MULTI_UPDATE_TABLE, data, options);
    form.map(Some).map_err(throwable)
}

/// `listTags($page)`.
fn list(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_tag")?;
    let user = signed_in(services)?;
    let mut query = TagQuery::default();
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
    let result = tag::find(manager, &query).map_err(throwable)?;
    let batch_form = batch_form(services, &*factory)?;
    let mut columns = if batch_form.is_some() {
        Columns::with_selection()
    } else {
        Columns::default()
    };
    columns.add("name", "alwaysVisible", SortBy::Name);
    columns.add("amount", "text-center w-min", SortBy::Name);
    columns.add("visible", "d-none text-center w-min", SortBy::Name);
    columns.add("actions", "actions", SortBy::Name);
    let table = DataTable {
        name: "admin_tags",
        query: query_object(
            "App\\Repository\\Query\\TagQuery",
            &query.base,
            query.count_filter(),
            &search,
        ),
        records: result.records,
        pagination: result.pagination,
        pagination_route: Some("tags_paginated"),
        reload_events: "kimai.tagUpdate",
        search_form: Some(form),
        batch_form,
        columns,
    };
    let parameters = php_array![
        "page_setup" => page_setup().with_actions("tags").value(),
        "dataTable" => Value::new_object(table),
    ];
    render(services, request, "tags/index.html.twig", parameters)
}

/// The form for a new or a stored tag.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    tag: &Object,
) -> Result<Response, Throwable> {
    let action = match id_of(tag).map_err(throwable)? {
        Some(id) => url(services, "tags_edit", php_array!["id" => id])?,
        None => url(services, "tags_create", PhpArray::new())?,
    };
    let options = php_array!["action" => action, "method" => "POST"];
    let value = Value::Object(tag.clone());
    let form = services
        .form_factory(request, &signed_in(services)?)?
        .create(TAG_EDIT_FORM, value.clone(), options)
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        match services.database.store(tag) {
            Ok(()) => {
                flash(request, "success", UPDATE_SUCCESS)?;
                return redirect_to_route(services, request, ROUTE);
            }
            Err(error) => flash_thrown(request, &error, UPDATE_ERROR)?,
        }
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => page_setup().value(),
        "tag" => value,
        "form" => view_object(&view),
    ];
    render(services, request, "tags/edit.html.twig", parameters)
}

/// `editAction($tag)`.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let tag = find(services, TAG, arguments.get(1).map_or(0, to_int))?;
    deny_access_unless_granted(services, "view_tag")?;
    deny_access_unless_granted(services, "manage_tag")?;
    save(services, request, &tag)
}

/// `createAction()`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_tag")?;
    deny_access_unless_granted(services, "manage_tag")?;
    let tag = construct(TAG, &[]).map_err(throwable)?;
    save(services, request, &tag)
}

/// Changes the tags that the user selected in the list.
fn change_selected(
    services: &Arc<Services>,
    request: &RequestHandle,
    change: impl FnOnce(&[Object]) -> Result<(), Thrown>,
) -> Result<Response, Throwable> {
    let factory = services.form_factory(request, &signed_in(services)?)?;
    if let Some(form) = batch_form(services, &*factory)?
        && is_sent(request, &form)?
    {
        let data = form.get_data().map_err(throwable)?;
        let tags = match multi_update::values(&data).get(&Key::from("entities")) {
            Some(Value::Array(tags)) => tags
                .values()
                .filter_map(Value::as_object)
                .cloned()
                .collect(),
            _ => Vec::new(),
        };
        // The original also has this message after a change.
        match change(&tags) {
            Ok(()) => flash(request, "success", "action.delete.success")?,
            Err(error) => flash_thrown(request, &error, "action.delete.error")?,
        }
    }
    redirect_to_route(services, request, ROUTE)
}

/// `multiDelete()`.
fn delete_selected(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_tag")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, "delete_tag")?;
    change_selected(services, request, |tags| {
        tag::delete_all(services.database.manager()?, tags)
    })
}

/// `multiUpdateVisible($visible)`.
fn show_selected(
    services: &Arc<Services>,
    request: &RequestHandle,
    is_visible: bool,
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "view_tag")?;
    deny_access_unless_granted(services, "manage_tag")?;
    change_selected(services, request, |tags| {
        for tag in tags {
            write(tag, "visible", Value::Bool(is_visible))?;
        }
        tag::store_all(services.database.manager()?, tags)
    })
}

/// `deleteAction($tag)` of the API.
fn delete(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let tag = find(services, TAG, arguments.get(1).map_or(0, to_int))?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, "delete_tag")?;
    services.database.remove(&tag).map_err(throwable)?;
    no_content()
}
