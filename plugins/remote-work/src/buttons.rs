//! `EventSubscriber/`: the buttons of the page, of a day and of a user.

use kimai_rs::doctrine::entity::{id, related};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::page_actions::{Actions, Buttons, Context};
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, php_array};
use twig::Error;

use crate::controller::{
    DELETE, DELETE_OTHERS, EDIT, EDIT_OTHERS, PAGE_ACTIONS, ROUTE, VIEW, VIEW_OTHERS,
};
use crate::entity::REMOTE_WORK;
use crate::service::DAY;

/// `EventSubscriber/RemoteWorkActionSubscriber.php`.
fn add_for_day(context: &Context<'_>, work: &Object, actions: &mut Actions) -> Result<(), Error> {
    let Some(user) = related(work, "user")? else {
        return Ok(());
    };
    let is_own = context.user_id == Some(id(&user)?);
    let can = |own, other| context.can(if is_own { own } else { other });
    let address = php_array!["id" => id(work)?];
    if can(EDIT, EDIT_OTHERS)? {
        let url = context.path("remote_work_edit", address.clone())?;
        actions.add("edit", context.edit(url));
    }
    if can(DELETE, DELETE_OTHERS)? {
        actions.add_confirmed_link(context.path("remote_work_delete", address)?);
    }
    Ok(())
}

/// `EventSubscriber/RemoteWorkPageActionSubscriber.php`.
fn add_for_page(
    context: &Context<'_>,
    payload: &PhpArray,
    actions: &mut Actions,
) -> Result<(), Error> {
    let Some(year) = payload.get(&Key::from("year")).and_then(date_of) else {
        return Ok(());
    };
    let Some(user) = object_of(payload, "profile", USER) else {
        return Ok(());
    };
    let address = php_array!["year" => year.format(DAY), "profile" => id(user)?];
    let export = context.path("remote_work_export", address.clone())?;
    actions.add("download", php_array!["url" => export, "title" => "export"]);
    let calendar = context.path("remote_work_ical", address)?;
    actions.add("calendar", php_array!["url" => calendar, "title" => "ical"]);
    Ok(())
}

/// `EventSubscriber/UserSubscriber.php`.
fn add_for_user(context: &Context<'_>, user: &Object, actions: &mut Actions) -> Result<(), Error> {
    let user = id(user)?;
    let is_own = context.user_id == Some(user);
    if context.can(if is_own { VIEW } else { VIEW_OTHERS })? {
        let url = context.path(ROUTE, php_array!["user" => user])?;
        let page = php_array!["url" => url, "title" => ROUTE];
        actions.add_to_submenu("report", ROUTE, page);
    }
    Ok(())
}

fn object_of<'a>(payload: &'a PhpArray, name: &str, class: &str) -> Option<&'a Object> {
    let object = payload.get(&Key::from(name))?.as_object()?;
    object.instance_of(class).then_some(object)
}

pub(crate) fn add(buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
    let (context, payload) = (buttons.context, buttons.payload);
    match buttons.name {
        ROUTE => match object_of(payload, ROUTE, REMOTE_WORK) {
            Some(work) => add_for_day(context, work, actions),
            None => Ok(()),
        },
        PAGE_ACTIONS => add_for_page(context, payload, actions),
        "user" => match object_of(payload, "user", USER) {
            Some(user) => add_for_user(context, user, actions),
            None => Ok(()),
        },
        _ => Ok(()),
    }
}
