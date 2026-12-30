//! `src/EventSubscriber/Actions/TagsSubscriber.php` and `TagSubscriber.php`.

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Value, php_array};
use twig::Error;

use super::{Actions, Context, submenu};

/// `TagsSubscriber`: the buttons of the list.
pub(super) fn list(context: &Context<'_>) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    if context.can("manage_tag")? || context.can("create_tag")? {
        actions.add_create(context.path("tags_create", PhpArray::new())?);
    }
    Ok(actions)
}

/// `TagSubscriber`: the buttons of a row of the list.
pub(super) fn row(context: &Context<'_>, tag: &Object) -> Result<Actions, Error> {
    let tag = tag.properties();
    let value = |name: &str| tag.get(&Key::from(name)).cloned().unwrap_or_default();
    let path = |route: &str| context.path(route, php_array!["id" => value("id")]);
    let mut actions = Actions::default();
    if matches!(value("id"), Value::Null) {
        return Ok(actions);
    }
    if context.can("manage_tag")? {
        actions.add("edit", context.edit(path("tags_edit")?));
    }
    if context.can("view_other_timesheet")? {
        let query = php_array!["tags" => value("name")];
        let url = context.path("admin_timesheet", query)?;
        let records = php_array!["title" => "timesheet.filter", "url" => url];
        actions.add("filter", submenu(php_array!["timesheet" => records]));
    }
    if context.is_index() && context.can("delete_tag")? {
        actions.add_api_delete(path("delete_tag")?, "kimai.tagDelete kimai.tagUpdate");
    }
    Ok(actions)
}
