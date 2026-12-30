//! `src/EventSubscriber/Actions/TeamsSubscriber.php` and `TeamSubscriber.php`.

use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use twig::Error;

use super::{Actions, Context};
use crate::doctrine::entity::id_of;

/// `TeamsSubscriber`: the buttons of the list.
pub(super) fn list(context: &Context<'_>) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    if context.can("create_team")? {
        actions.add_create(context.path("admin_team_create", PhpArray::new())?);
    }
    Ok(actions)
}

/// `TeamSubscriber`: the buttons of a team.
pub(super) fn entity(context: &Context<'_>, team: &Object) -> Result<Actions, Error> {
    let subject = Value::Object(Object::clone(team));
    let is_granted = |attribute: &str| (context.is_granted)(attribute, &subject);
    let mut actions = Actions::default();
    let Some(id) = id_of(team)? else {
        return Ok(actions);
    };
    let path = |route: &str| context.path(route, php_array!["id" => id]);
    if is_granted("edit")? {
        if context.view != "edit" {
            actions.add("edit", context.edit(path("admin_team_edit")?));
        }
        if context.can("create_team")? {
            let copy = php_array![
                "url" => path("team_duplicate")?,
                "title" => "copy",
                "class" => "modal-ajax-form",
            ];
            actions.add("copy", copy);
        }
    }
    if context.is_index() && is_granted("delete")? {
        actions.add_api_delete(path("delete_team")?, "kimai.teamDelete kimai.teamUpdate");
    }
    Ok(actions)
}
