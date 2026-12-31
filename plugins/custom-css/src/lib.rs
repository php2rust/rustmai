//! A port of [`CustomCSSBundle`](https://www.kimai.org/store/keleo-css-custom-bundle.html).
//!
//! An administrator can add CSS rules to all pages.

mod controller;
mod form;
mod repository;

use std::sync::Arc;

use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::plugin::{Metadata, PageView, Place, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::Value;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::controller::ROUTE;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// `renderStylesheet($event)`: the element with the rules.
fn style(css: &str) -> String {
    if css.is_empty() {
        return String::new();
    }
    let css = css
        .replace("</", "&lt;/")
        .replace("<s", "&lt;s")
        .replace(['\n', '\r'], " ");
    let css = css.trim_matches([' ', '\t', '\0', '\u{b}']);
    format!("<style type=\"text/css\">{css}</style>")
}

/// The plugin.
pub struct CustomCSS;

impl Plugin for CustomCSS {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "CustomCSSBundle",
            name: "Custom CSS",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn settings(&self) -> &'static str {
        include_str!("../settings.yaml")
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

    fn form_types(&self, _: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(form::CustomCssType)]
    }

    fn permission_sections(&self) -> &'static [(&'static str, &'static str)] {
        &[("Custom CSS", "_custom_css")]
    }

    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted("edit_custom_css", &Value::Null)? {
            let page = MenuItem::page("custom_css", "Custom CSS", ROUTE, "fab fa-css3");
            menu.system.add(page);
        }
        Ok(())
    }

    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        if place != Place::Stylesheet {
            return Ok(String::new());
        }
        Ok(style(&repository::read(page.data).to_string_lossy()))
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::style;

    #[rstest]
    #[case::nothing("", "")]
    #[case::lines("\n a {}\r\n b {}\n", "<style type=\"text/css\">a {}   b {}</style>")]
    #[case::tags(
        "</style><script",
        "<style type=\"text/css\">&lt;/style>&lt;script</style>"
    )]
    fn writes_the_element(#[case] css: &str, #[case] expected: &str) {
        assert_eq!(style(css), expected);
    }
}
