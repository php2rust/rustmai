//! `src/EventSubscriber/Actions/DashboardSubscriber.php`.

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use twig::Error;

use super::{Actions, Context, submenu};
use crate::widget::{Widget, WidgetObject};

/// The boxes of the page that the payload has with a name.
fn widgets<'a>(payload: &'a PhpArray, name: &str) -> Vec<&'a dyn Widget> {
    let widgets = payload.get(&Key::from(name)).and_then(Value::as_array);
    let widgets = widgets.into_iter().flat_map(PhpArray::values);
    widgets
        .filter_map(WidgetObject::of)
        .map(WidgetObject::widget)
        .collect()
}

/// The attributes of a button that changes the dashboard with the API. The
/// page can ask the user a question first.
fn attributes(url: Value, method: &str, message: &str, question: Option<&str>) -> PhpArray {
    let mut attributes = php_array![
        "data-href" => url,
        "data-method" => method,
        "data-event" => "kimai.dashboardUpdate",
    ];
    if let Some(question) = question {
        attributes.insert("data-question", question.into());
    }
    for result in ["error", "success"] {
        let text = format!("action.{message}.{result}");
        attributes.insert(format!("data-msg-{result}").as_str(), text.into());
    }
    attributes
}

/// The buttons of the dashboard, and those to change it.
pub(super) fn page(context: &Context<'_>, payload: &PhpArray) -> Result<Actions, Error> {
    let mut actions = Actions::default();
    if context.view != "edit" {
        let url = context.path("dashboard_edit", PhpArray::new())?;
        actions.add("settings", php_array!["url" => url, "title" => "settings"]);
        return Ok(actions);
    }
    let save = php_array![
        "title" => "action.save",
        "onclick" => "saveDashboard(); return false;",
        "icon" => "save",
    ];
    actions.add("save", save);

    let shown: Vec<_> = widgets(payload, "widgets").iter().map(|w| w.id()).collect();
    let mut children = PhpArray::new();
    for widget in widgets(payload, "available") {
        if widget.is_internal() || shown.contains(&widget.id()) {
            continue;
        }
        let url = context.path("post_dashboard_widget", php_array!["widget" => widget.id()])?;
        let add = php_array![
            "url" => "#",
            "class" => "api-link",
            "attr" => attributes(url, "POST", "update", None),
            "title" => widget.title(),
            "translation_domain" => widget.domain(),
        ];
        children.insert(widget.id(), add.into());
    }
    if !children.is_empty() {
        actions.add("widget_add", submenu(children));
    }

    let url = context.path("delete_dashboard_widgets", PhpArray::new())?;
    let reset = php_array![
        "title" => "action.reset",
        "url" => "#",
        "icon" => "delete",
        "class" => "api-link",
        "attr" => attributes(url, "DELETE", "delete", Some("confirm.delete")),
    ];
    actions.add("reset", reset);
    Ok(actions)
}
