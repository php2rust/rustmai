//! A port of [`ApiUserPermissionsBundle`](https://github.com/backoffice-plus/kimai-apiuserpermissionsbundle).
//!
//! `/api/users/me/permissions` tells a client what the user can do with records.

use std::sync::Arc;

use kimai_rs::api;
use kimai_rs::controller::{action, deny_access_unless_granted};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

const CLASS: &str = "KimaiPlugin\\ApiUserPermissionsBundle\\Controller\\UserPermissionsController";

/// `mePermissionsAction()`: what the user can do with own records and with
/// those of others.
fn permissions(
    services: &Arc<Services>,
    _: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_REMEMBERED")?;
    let mut answer = PhpArray::new();
    for owner in ["own_timesheet", "other_timesheet"] {
        let mut rights = PhpArray::new();
        for right in ["view", "create", "edit", "delete"] {
            let is_granted = services.is_granted(&format!("{right}_{owner}"))?;
            rights.insert(right, is_granted.into());
        }
        answer.insert(owner, rights.into());
    }
    api::response(&answer.into())
}

/// The plugin.
pub struct ApiUserPermissions;

impl Plugin for ApiUserPermissions {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "ApiUserPermissionsBundle",
            name: "ApiUserPermissionsBundle",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        let action = action(services, CLASS, "mePermissionsAction", vec![], permissions);
        vec![Class::new(CLASS).with_method(action)]
    }
}
