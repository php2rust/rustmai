//! A port of [`WsTimesheetBundle`](https://github.com/websystemspl/kimai-ws-timesheet).
//!
//! The list of the own records shows the descriptions, the form of a record
//! has one list with all projects, and a page changes the records of a person
//! by day, week or month.

mod columns;
mod controller;
mod form;
mod period;

use std::sync::Arc;

use kimai_rs::event_subscriber::listen;
use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::page_actions::{Actions, Buttons};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_form::form_type_extension_interface::FormTypeExtensionRef;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::KernelEvents;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::controller::{PERMISSIONS, ROUTE};
use crate::form::MergedProjects;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

const DOMAIN: &str = "ws_timesheet";
/// The buttons on the page for a week: the name, the view, the title and the
/// icon.
const VIEWS: [(&str, &str, &str, &str); 3] = [
    (
        "ws_time_editor_day",
        "day",
        "time_editor.open.day",
        "calendar",
    ),
    (
        "ws_time_editor_week",
        "week",
        "time_editor.open.week",
        "edit",
    ),
    (
        "ws_time_editor_month",
        "month",
        "time_editor.open.month",
        "calendar",
    ),
];

/// `allowed()`.
fn is_allowed(is_granted: Checker<'_, Error>) -> Result<bool, Error> {
    for permission in PERMISSIONS {
        if !is_granted(permission, &Value::Null)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The plugin.
pub struct WsTimesheet;

impl Plugin for WsTimesheet {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "WsTimesheetBundle",
            name: "WsTimesheet",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        vec![controller::class(services)]
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn form_extensions(&self, context: &Arc<FormContext>) -> Vec<FormTypeExtensionRef> {
        vec![Arc::new(MergedProjects(Arc::clone(context)))]
    }

    /// `onMenu($event)`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_allowed(is_granted)? {
            let title = "time_editor.title";
            let page = MenuItem::page("ws_time_editor", title, ROUTE, "edit").with_domain(DOMAIN);
            if let Some(times) = menu.times() {
                times.add(page);
            }
        }
        Ok(())
    }

    fn menu_priority(&self) -> i32 {
        90
    }

    /// `onWeeklyTimes($event)`: the same person and date.
    fn change_actions(&self, buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
        let context = buttons.context;
        if buttons.name != "weekly-times" || !is_allowed(context.is_granted)? {
            return Ok(());
        }
        let sent = |name: &str| context.query.get(&Key::from(name));
        let user = sent("user").map_or(0, to_int);
        let date = sent("date").and_then(Value::to_php_string);
        for (name, view, title, icon) in VIEWS {
            let mut parameters: PhpArray = php_array!["view" => view];
            if user != 0 {
                parameters.insert("user", user.into());
            }
            if let Some(date) = date.clone().map(Value::String).filter(Value::is_truthy) {
                parameters.insert("date", date);
            }
            let button = php_array![
                "url" => context.path(ROUTE, parameters)?,
                "title" => context.translate(title, DOMAIN)?,
                "icon" => icon,
            ];
            actions.add(name, button);
        }
        Ok(())
    }

    fn listeners(
        &self,
        services: &Arc<Services>,
        dispatcher: &dyn EventDispatcherInterface,
    ) -> Result<(), Throwable> {
        listen(
            services,
            dispatcher,
            KernelEvents::CONTROLLER,
            0,
            columns::on_controller,
        )
    }
}
