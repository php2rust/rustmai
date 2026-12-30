//! `src/EventSubscriber/Actions/PermissionsSubscriber.php`.

use php2rs_compatibility_tools::value::PhpArray;
use twig::Error;

use super::{Actions, Context};

/// `PermissionsSubscriber`: the button of the page with the permissions.
pub(super) fn permissions(context: &Context<'_>) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    if context.can("role_permissions")? {
        actions.add_create(context.path("admin_user_roles", PhpArray::new())?);
    }
    Ok(actions)
}
