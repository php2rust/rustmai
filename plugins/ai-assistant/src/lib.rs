//! A port of [`AIBundle`](https://github.com/jcroucher/kimai_ai_plugin).
//!
//! A window on each page talks with the API of `OpenAI`. It answers questions,
//! and makes time records from a text. The page of the administrator has the
//! key for the API. The variable `AI_OPENAI_URL` has another address of an API
//! with the same messages.
//!
//! As in the original, a customer, a project or the activity `Work` that does
//! not exist is made for each user, also when the user only looks at the
//! records. The script of the original writes the answers as HTML into the
//! page; here they are text.

mod chat;
mod entries;
mod openai;
mod settings;

use std::sync::Arc;

use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::plugin::{Metadata, PageView, Place, Plugin, PublicFile};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::Value;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();
kimai_rs::plugin_files!();

/// The plugin.
pub struct AiAssistant;

impl Plugin for AiAssistant {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "AIBundle",
            name: "AI Assistant",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        vec![settings::class(services), chat::class(services)]
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn files(&self) -> &'static [PublicFile] {
        FILES
    }

    /// `AssetSubscriber`.
    fn content(&self, place: Place, _: &PageView<'_>) -> Result<String, Error> {
        let content = match place {
            Place::Stylesheet => include_str!("style.html"),
            Place::Javascript => include_str!("script.html"),
            _ => "",
        };
        Ok(content.trim_end().to_owned())
    }

    /// `MenuSubscriber::onMenuConfigure($event)`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted("ROLE_SUPER_ADMIN", &Value::Null)? {
            let page = MenuItem::page(
                settings::ROUTE,
                "AI Assistant",
                settings::ROUTE,
                "fas fa-robot",
            );
            menu.system.add(page);
        }
        Ok(())
    }
}
