//! A port of [`DashNewsBundle`](https://github.com/synsi23b/DashNewsBundle).
//!
//! A box in the dashboard with news. The news of the original are in its code.
//! Here they are a setting, with one of them in each line.

use std::sync::Arc;

use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::system_setting::{Section, Setting};
use kimai_rs::twig::translator::Messages;
use kimai_rs::widget::dashboard::Usual;
use kimai_rs::widget::{Context, Widget};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use symfony_form::extension::core::types::textarea_type;
use symfony_validator::exception::Error as ValidatorError;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

const NEWS: &str = "dash_news.news";
const ID: &str = "DashNewsWidget";

/// `Widget/DashNewsWidget.php`.
struct DashNewsWidget;

impl Widget for DashNewsWidget {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> &'static str {
        "Dashboard News"
    }

    fn width(&self) -> i64 {
        4
    }

    fn height(&self) -> i64 {
        2
    }

    fn permissions(&self) -> &'static [&'static str] {
        &[]
    }

    fn template(&self) -> &'static str {
        "@DashNews/newswidget.html.twig"
    }

    fn options(&self, _: &Context<'_>, options: &PhpArray) -> Result<PhpArray, Thrown> {
        Ok(options.clone())
    }

    fn data(&self, context: &Context<'_>, _: &PhpArray) -> Result<Value, Thrown> {
        let services = context.database.services();
        let news = services.map(|services| services.configuration.find(NEWS));
        let news = news.unwrap_or_default().to_php_string().unwrap_or_default();
        let news = news.to_string_lossy();
        let lines = news.lines().map(str::trim).filter(|line| !line.is_empty());
        Ok(PhpArray::list(lines.map(Value::from)).into())
    }
}

/// The plugin.
pub struct DashNews;

impl Plugin for DashNews {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "DashNewsBundle",
            name: "Dashboard News",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn widgets(&self) -> Vec<Arc<dyn Widget>> {
        vec![Arc::new(DashNewsWidget)]
    }

    fn change_dashboard(&self, _: i64, boxes: &mut Usual) {
        boxes.add(ID, Some(0));
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        let news = Setting::new(NEWS, textarea_type::CLASS).optional();
        sections.push(Section::new("dash_news", vec![news]));
        Ok(())
    }
}
