//! A port of [`FavouriteTimesheetApiBundle`](https://github.com/Benimautner/FavouriteTimesheetApiBundle).
//!
//! `/api/timesheets/favourite` has the records that the user can start again:
//! the selected ones, and then the recent ones.
//!
//! The PHP plugin gives the records without the groups of the serializer, so
//! each user gets the budgets, the settings and the members of the teams. This
//! port gives what the description of its API promises: the records as in
//! `/api/timesheets/recent`.

use std::sync::Arc;

use kimai_rs::api;
use kimai_rs::controller::api_timesheet::expanded_record;
use kimai_rs::controller::{action, deny_access_unless_granted, signed_in};
use kimai_rs::error::throwable;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::timesheet::favorite::favorites;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

const CLASS: &str =
    "KimaiPlugin\\FavouriteTimesheetApiBundle\\Controller\\FavouriteTimesheetApiController";
/// The number of records, if the user selected fewer.
const LIMIT: usize = 5;

/// `cgetAction()`.
fn list(services: &Arc<Services>, _: &RequestHandle, _: &[Value]) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    deny_access_unless_granted(services, "view_own_timesheet")?;
    let viewer = services.viewer(&signed_in(services)?)?;
    let favorites = favorites(&services.database, &viewer, LIMIT).map_err(throwable)?;
    let entries = favorites.iter().map(|favorite| {
        let entry = php_array![
            "timesheet" => expanded_record(services, &favorite.record)?,
            "isFavorite" => favorite.is_favorite,
        ];
        Ok(Value::Array(entry))
    });
    let entries = entries.collect::<Result<Vec<_>, Throwable>>()?;
    api::response(&PhpArray::list(entries).into())
}

/// The plugin.
pub struct FavouriteTimesheetApi;

impl Plugin for FavouriteTimesheetApi {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "FavouriteTimesheetApiBundle",
            name: "FavouriteTimesheetApi",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        let action = action(services, CLASS, "cgetAction", vec![], list);
        vec![Class::new(CLASS).with_method(action)]
    }
}
