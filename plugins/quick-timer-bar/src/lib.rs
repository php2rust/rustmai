//! A port of [`QuickTimerBarBundle`](https://github.com/FaliseDotCom/kimai-quick-timer-bar-bundle).
//!
//! A bar on each page starts, changes and stops a record, and adds one that
//! has ended.

mod controller;
mod entry;
mod input;
mod times;
mod view;

use std::sync::Arc;

use inline_edit::assets;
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

/// The right to use the bar.
const PERMISSION: &str = "create_own_timesheet";
/// `PreferenceSubscriber::PREFERENCE`: if the user has the bar.
const PREFERENCE: &str = "timer_bar_enabled";

/// `PreferenceSubscriber::isEnabled($user)`: active, if the user has no
/// preference.
fn is_enabled(user: &User) -> bool {
    let preference = user.preference(PREFERENCE);
    preference.is_none_or(|value| Value::from(value).is_truthy())
}

/// `getAssetVersion()`.
fn version() -> i64 {
    assets::version(env!("CARGO_PKG_VERSION"))
}

/// The plugin.
pub struct QuickTimerBar;

impl Plugin for QuickTimerBar {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "QuickTimerBarBundle",
            name: "Quick start bar",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        controller::classes(services)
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

    /// `PreferenceSubscriber::onUserPreferences($event)`.
    fn preferences(&self, _: &Services, _: &Object) -> Result<Vec<Field>, Throwable> {
        Ok(vec![Field {
            name: PREFERENCE,
            section: "behaviour",
            order: 810,
            class: YES_NO_TYPE,
            options: PhpArray::new(),
            constraints: Vec::new(),
            is_enabled: true,
        }])
    }

    /// `ContentSubscriber::onContentStart($event)`.
    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        let user = page.user.filter(|user| is_enabled(user));
        let Some(user) = user.filter(|_| place == Place::ContentStart) else {
            return Ok(String::new());
        };
        if !(page.is_granted)(PERMISSION, &Value::Null)? {
            return Ok(String::new());
        }
        let parameters = php_array![
            "timer_bar" => view::bar(page, user)?,
            "timer_bar_version" => version(),
            "show_continue" => page.route == Some("timesheet"),
        ];
        page.render("@QuickTimerBar/bar.html.twig", parameters)
    }
}
