//! `src/Controller/FavoriteController.php` and
//! `src/API/FavoritesController.php`: the records that a user starts again.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::api_timesheet::render_expanded;
use super::entity_pages::signed_in;
use super::timesheet_form::granted_record;
use super::{Body, action, deny_access_unless_granted, render};
use crate::api::no_content;
use crate::doctrine::RequestDatabase;
use crate::error::throwable;
use crate::services::Services;
use crate::timesheet::favorite;

const CLASS: &str = "App\\Controller\\FavoriteController";
const API_CLASS: &str = "App\\API\\FavoritesController";
/// The permission to start an own record.
const START: &str = "start_own_timesheet";

pub(super) fn classes(services: &Arc<Services>) -> [Class; 2] {
    let id = || vec![Parameter::new("id")];
    let method = |name, parameters, body: Body| action(services, API_CLASS, name, parameters, body);
    [
        Class::new(CLASS).with_method(action(services, CLASS, "favoriteAction", vec![], page)),
        Class::new(API_CLASS)
            .with_method(method("cgetTimesheets", vec![], list))
            .with_method(method("addTimesheet", id(), add))
            .with_method(method("removeTimesheet", id(), remove)),
    ]
}

/// `favoriteAction()`: the menu with the records.
fn page(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_REMEMBERED")?;
    deny_access_unless_granted(services, START)?;
    render(
        services,
        request,
        "favorite/index.html.twig",
        PhpArray::new(),
    )
}

/// `cgetTimesheets()`.
fn list(services: &Arc<Services>, _: &RequestHandle, _: &[Value]) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    deny_access_unless_granted(services, START)?;
    let viewer = services.viewer(&signed_in(services)?)?;
    let favorites = favorite::favorites(&services.database, &viewer, 0).map_err(throwable)?;
    render_expanded(
        services,
        favorites.into_iter().map(|favorite| favorite.record),
    )
}

/// Changes the favorites of the user with an own record.
fn change(
    services: &Services,
    arguments: &[Value],
    change: fn(&RequestDatabase, i64, i64) -> Result<(), Thrown>,
) -> Result<Response, Throwable> {
    let record = granted_record(services, arguments, Some(START), "is_owner")?;
    deny_access_unless_granted(services, "API")?;
    let user = signed_in(services)?;
    if let Some(id) = record.id().map_err(throwable)? {
        change(&services.database, user.id(), id).map_err(throwable)?;
    }
    no_content()
}

/// `addTimesheet($timesheet)`.
fn add(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    change(services, arguments, favorite::add)
}

/// `removeTimesheet($timesheet)`.
fn remove(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    change(services, arguments, favorite::remove)
}
