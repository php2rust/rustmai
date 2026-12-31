//! A port of [`PomodoroBundle`](https://github.com/CameronCandau/kimai-pomodoro).
//!
//! A page and a small clock in the toolbar for the Pomodoro method: a time of
//! work, then a break. Both are records of the user.
//!
//! `pomodoro.break_destination` in the settings file has the ids of the project
//! and the activity of a break. Without it, the activity "Break" of the project
//! "Pomodoro" of the customer "Internal" gets the record.

mod controller;
mod form;
mod minutes;
mod repository;
mod session;

use std::sync::Arc;

use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::plugin::{Metadata, OwnPart, PageView, Place, Plugin};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::controller::{PERMISSION, ROUTE};
use crate::form::{BREAK, FOCUS, TimerForm};

kimai_rs::plugin_templates!();

/// The plugin.
pub struct Pomodoro;

impl Plugin for Pomodoro {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "PomodoroBundle",
            name: "Pomodoro",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn own_part(&self) -> Option<OwnPart> {
        Some(OwnPart {
            name: repository::PART,
            check: repository::check,
        })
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

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        let form = |kind| -> Arc<dyn FormTypeInterface> {
            Arc::new(TimerForm {
                kind,
                context: Arc::clone(context),
            })
        };
        vec![form(&FOCUS), form(&BREAK)]
    }

    /// `addMenuItem($event)`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted(PERMISSION, &Value::Null)? {
            let icon = "fas fa-hourglass-half";
            let page = MenuItem::page("pomodoro", "Pomodoro", ROUTE, icon);
            menu.main.push(page);
        }
        Ok(())
    }

    /// `addToolbarTimer($event)` and `addTimerScript($event)`.
    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        let is_place = matches!(place, Place::Toolbar | Place::Javascript);
        if !is_place || page.user.is_none() || !(page.is_granted)(PERMISSION, &Value::Null)? {
            return Ok(String::new());
        }
        if place == Place::Toolbar {
            return page.render("@Pomodoro/toolbar.html.twig", PhpArray::new());
        }
        let script = page.render("@Pomodoro/focus.js.twig", PhpArray::new())?;
        Ok(format!("<script>{script}</script>"))
    }
}
