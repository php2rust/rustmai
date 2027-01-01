//! `EventSubscriber/Actions/`: the buttons of the pages and of the rows.

use kimai_rs::page_actions::{Actions, Buttons};
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use twig::Error;

use crate::page::MANAGE;

const DIALOG: &str = "modal-ajax-form";

/// Adds the buttons for a page or a row of the plugin.
pub(crate) fn change(buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
    match buttons.name {
        "drehzettel_engagement" => engagement_row(buttons, actions),
        "drehzettel_form" => {
            form_page(buttons.payload, actions);
            Ok(())
        }
        "drehzettel_month" => month_page(buttons, actions),
        "drehzettel_overview" => overview(buttons, actions),
        "drehzettel_ruleset" => ruleset_row(buttons, actions),
        "drehzettel_rulesets" => {
            let url = buttons
                .context
                .path("drehzettel_overview", PhpArray::new())?;
            actions.add("back", link(url, "back"));
            Ok(())
        }
        "drehzettel_week" => week_page(buttons, actions),
        _ => Ok(()),
    }
}

/// A value that is not `null`.
fn field(values: &PhpArray, name: &str) -> Option<Value> {
    let value = values.get(&Key::from(name)).cloned();
    value.filter(|value| !value.is_null())
}

fn link(url: Value, title: &str) -> PhpArray {
    php_array!["url" => url, "title" => title]
}

/// The same for a page that opens in a dialog.
fn dialog(url: Value, class: &str, title: &str) -> PhpArray {
    php_array!["url" => url, "class" => class, "title" => title]
}

/// The same for a file in another tab.
fn file(url: Value, title: &str) -> PhpArray {
    php_array!["url" => url, "target" => "_blank", "title" => title]
}

/// The id of the engagement of the page.
fn engagement(payload: &PhpArray) -> Option<Value> {
    field(field(payload, "engagement")?.as_array()?, "id")
}

/// The same with the values of the page.
fn view(payload: &PhpArray) -> Option<(Value, PhpArray)> {
    Some((
        engagement(payload)?,
        field(payload, "view")?.as_array()?.clone(),
    ))
}

/// The values for the address of a period.
fn period(id: &Value, view: &PhpArray, year: &str, part: &str) -> PhpArray {
    php_array![
        "id" => id.clone(),
        "year" => field(view, year).unwrap_or_default(),
        part => field(view, part).unwrap_or_default(),
    ]
}

/// `EngagementActions`.
fn engagement_row(buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
    let Some(id) = engagement(buttons.payload) else {
        return Ok(());
    };
    let context = buttons.context;
    let path = |route| context.path(route, php_array!["id" => id.clone()]);
    actions.add(
        "calendar",
        link(path("drehzettel_week")?, "drehzettel.open"),
    );
    if context.can(MANAGE)? {
        actions.add("edit", context.edit(path("drehzettel_engagement_edit")?));
        let rules = path("drehzettel_engagement_rules")?;
        actions.add("settings", link(rules, "drehzettel.rules.edit"));
        actions.add_delete(path("drehzettel_engagement_delete")?);
    }
    Ok(())
}

/// `FormPageActions`.
fn form_page(payload: &PhpArray, actions: &mut Actions) {
    if let Some(url) = field(payload, "delete") {
        actions.add_delete(url);
    }
    if let Some(url) = field(payload, "back") {
        actions.add("back", link(url, "back"));
    }
}

/// `MonthActions`.
fn month_page(buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
    if let Some((id, view)) = view(buttons.payload) {
        let month = period(&id, &view, "year", "month");
        let url = buttons.context.path("drehzettel_month_pdf", month)?;
        actions.add("pdf", file(url, "drehzettel.action.month_pdf"));
    }
    Ok(())
}

/// `OverviewActions`.
fn overview(buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
    let context = buttons.context;
    let path = |route| context.path(route, PhpArray::new());
    if context.can(MANAGE)? {
        let create = path("drehzettel_engagement_new")?;
        actions.add(
            "create",
            dialog(create, DIALOG, "drehzettel.engagement.new"),
        );
        let rules = path("drehzettel_ruleset_list")?;
        actions.add("list", link(rules, "drehzettel.rulesets"));
    }
    let signature = path("drehzettel_signature")?;
    actions.add("invoice-template", link(signature, "drehzettel.signature"));
    Ok(())
}

/// `RulesetActions`.
fn ruleset_row(buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
    let context = buttons.context;
    let id = field(buttons.payload, "id");
    let key = field(buttons.payload, "key").unwrap_or_default();
    let path =
        |route, name: &str, value: &Value| context.path(route, php_array![name => value.clone()]);
    if let Some(id) = &id {
        let url = path("drehzettel_ruleset_edit", "id", id)?;
        actions.add("edit", dialog(url, "", "edit"));
    } else {
        let url = path("drehzettel_ruleset_view", "key", &key)?;
        actions.add("details", link(url, "details"));
    }
    let copy = path("drehzettel_ruleset_new", "from", &key)?;
    actions.add("copy", link(copy, "drehzettel.ruleset.copy"));
    if let Some(id) = &id {
        actions.add_delete(path("drehzettel_ruleset_delete", "id", id)?);
    }
    Ok(())
}

/// `WeekActions`.
fn week_page(buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
    let Some((id, view)) = view(buttons.payload) else {
        return Ok(());
    };
    let context = buttons.context;
    let week = period(&id, &view, "year", "week");
    let month = period(&id, &view, "month_year", "month");
    let save = php_array![
        "buttonType" => "submit",
        "class" => "btn-primary",
        "attr" => php_array!["form" => "drehzettel-form"],
        "title" => "action.save",
    ];
    actions.add("save", save);
    let url = context.path("drehzettel_week_pdf", week.clone())?;
    actions.add("pdf", file(url, "drehzettel.action.week_pdf"));
    let url = context.path("drehzettel_month_pdf", month)?;
    actions.add("calendar", file(url, "drehzettel.action.month_pdf"));
    let url = context.path("drehzettel_week_mail", week)?;
    actions.add("mail", dialog(url, DIALOG, "drehzettel.action.mail"));
    let path = |route| context.path(route, php_array!["id" => id.clone()]);
    let url = path("drehzettel_mail_settings")?;
    actions.add("repeat", dialog(url, DIALOG, "drehzettel.mail.settings"));
    if context.can(MANAGE)? {
        let edit = path("drehzettel_engagement_edit")?;
        let edit = dialog(edit, DIALOG, "action.edit");
        actions.add_to_submenu("edit", "edit", edit);
        let rules = path("drehzettel_engagement_rules")?;
        let rules = link(rules, "drehzettel.rules.edit");
        actions.add_to_submenu("edit", "rules", rules);
        let delete = path("drehzettel_engagement_delete")?;
        let delete = dialog(delete, "modal-ajax-form text-red", "action.delete");
        actions.add_to_submenu("edit", "trash", delete);
    }
    Ok(())
}
