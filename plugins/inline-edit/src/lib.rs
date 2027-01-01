//! A port of [`InlineTimesheetEditBundle`](https://github.com/FaliseDotCom/kimai-inline-timesheet-edit-bundle).
//!
//! The user edits the own records in the lists of the records. A click on a
//! record shows its fields, and the server saves only what changed.

pub mod assets;
pub mod choices;
mod controller;
mod describer;
mod editor;
mod options;
pub mod quick_creator;

use std::sync::Arc;

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::plugin::{Metadata, PageView, Place, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use kimai_rs::user::User;
use kimai_rs::user::preference::Field;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use twig::Error;
use twig::loader::CompiledEntry;

kimai_rs::plugin_files!();
kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// `PreferenceSubscriber::PREFERENCE`: if the user edits records in the list.
const PREFERENCE: &str = "inline_edit_enabled";
/// `ScriptSubscriber::LIST_ROUTES`.
const LISTS: [&str; 4] = [
    "timesheet",
    "timesheet_paginated",
    "admin_timesheet",
    "admin_timesheet_paginated",
];

/// What `trim()` of PHP removes.
const BLANKS: [char; 6] = [' ', '\n', '\r', '\t', '\u{b}', '\0'];

/// `trim($text)`.
#[must_use]
pub fn trim(text: &str) -> &str {
    text.trim_matches(BLANKS)
}

/// `PreferenceSubscriber::isEnabled($user)`: active, if the user has no
/// preference.
fn is_enabled(user: &User) -> bool {
    let preference = user.preference(PREFERENCE);
    preference.is_none_or(|value| Value::from(value).is_truthy())
}

/// The plugin.
pub struct InlineTimesheetEdit;

impl Plugin for InlineTimesheetEdit {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "InlineTimesheetEditBundle",
            name: "Inline timesheet editing",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        vec![controller::class(services), assets::class(services)]
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn preference_values(&self, _: &SystemConfiguration) -> Vec<(&'static str, Option<String>)> {
        vec![(PREFERENCE, Some("1".to_owned()))]
    }

    /// `PreferenceSubscriber::onUserPreferences($event)`: after the daily
    /// statistics of the list.
    fn preferences(&self, _: &Services, _: &Object) -> Result<Vec<Field>, Throwable> {
        Ok(vec![Field {
            name: PREFERENCE,
            section: "behaviour",
            order: 820,
            class: YES_NO_TYPE,
            options: PhpArray::new(),
            constraints: Vec::new(),
            is_enabled: true,
        }])
    }

    /// `ScriptSubscriber`.
    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        let template = match place {
            Place::Stylesheet => "@InlineTimesheetEdit/stylesheet.html.twig",
            Place::Javascript => "@InlineTimesheetEdit/script.html.twig",
            _ => return Ok(String::new()),
        };
        let is_list = page.route.is_some_and(|route| LISTS.contains(&route));
        if !is_list || !page.user.is_some_and(is_enabled) {
            return Ok(String::new());
        }
        let html = page.render(
            template,
            php_array!["version" => assets::version(env!("CARGO_PKG_VERSION"))],
        )?;
        Ok(html.trim_end().to_owned())
    }
}
