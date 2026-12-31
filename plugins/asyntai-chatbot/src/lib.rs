//! A port of [`AsyntaiChatbotBundle`](https://github.com/asyntai/kimai-ai-chatbot).
//!
//! Shows the chat of the service Asyntai in the pages. An administrator connects
//! an account and selects who sees the chat.

mod controller;
mod settings;

use std::sync::Arc;

use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::plugin::{Metadata, PageView, Place, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::json::{
    self, JSON_HEX_AMP, JSON_HEX_APOS, JSON_HEX_QUOT, JSON_HEX_TAG, JSON_UNESCAPED_SLASHES,
};
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::controller::{PERMISSION, ROUTE};
use crate::settings::Settings;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The places of the values in `widget.html`.
const SCRIPT_URL: &str = "__SCRIPT_URL__";
const SITE_ID: &str = "__SITE_ID__";
const DEPTH: usize = 512;

/// A text for the script.
fn quoted(text: &str) -> String {
    let flags =
        JSON_HEX_TAG | JSON_HEX_AMP | JSON_HEX_APOS | JSON_HEX_QUOT | JSON_UNESCAPED_SLASHES;
    let text = json::encode(&text.into(), flags, DEPTH).ok();
    text.and_then(|text| text.json).unwrap_or_default()
}

/// `WidgetSubscriber::addWidget($event)`.
fn widget(page: &PageView<'_>) -> String {
    let settings = Settings(page.configuration);
    let is_shown = if page.user.is_some() {
        settings.shows_to_users()
    } else {
        settings.shows_on_login()
    };
    let Some(site_id) = settings.site_id().filter(|_| is_shown) else {
        return String::new();
    };
    let script = include_str!("widget.html").trim_end();
    let (start, rest) = script.split_once(SCRIPT_URL).unwrap_or_default();
    let (middle, end) = rest.split_once(SITE_ID).unwrap_or_default();
    let (url, id) = (quoted(&settings.script_url()), quoted(&site_id));
    [start, &url, middle, &id, end].concat()
}

/// The plugin.
pub struct AsyntaiChatbot;

impl Plugin for AsyntaiChatbot {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "AsyntaiChatbotBundle",
            name: "Asyntai AI Chatbot",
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

    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted(PERMISSION, &Value::Null)? {
            let page = MenuItem::page(ROUTE, "asyntai.title", ROUTE, "fas fa-comments");
            menu.system.add(page);
        }
        Ok(())
    }

    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        Ok(match place {
            Place::HtmlHead => widget(page),
            _ => String::new(),
        })
    }
}
