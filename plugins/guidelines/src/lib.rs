//! A port of [`GuidelinesBundle`](https://github.com/moui/GuidelinesBundle).
//!
//! A box in the dashboard with the guidelines of a team, which an administrator
//! writes in Markdown. Two rules for the records can come with it: each record
//! needs a description, and no record is too far in the future.

mod command;
mod controller;
mod rules;
mod settings;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::twig::translator::Messages;
use kimai_rs::validator::RuleContext;
use kimai_rs::widget::dashboard::Usual;
use kimai_rs::widget::{Context, Widget};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_http_kernel::controller_resolver::Class;
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::command::AddWidget;
use crate::controller::{PERMISSION, ROUTE};
use crate::settings::Settings;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

const WIDGET: &str = "GuidelinesWidget";
/// The place after all other boxes.
const LAST: usize = 1000;

/// `Widget/GuidelinesWidget.php`.
struct GuidelinesWidget;

impl Widget for GuidelinesWidget {
    fn id(&self) -> &'static str {
        WIDGET
    }

    fn title(&self) -> &'static str {
        "guidelines.widget.title"
    }

    fn width(&self) -> i64 {
        4
    }

    fn height(&self) -> i64 {
        5
    }

    fn permissions(&self) -> &'static [&'static str] {
        &[]
    }

    fn template(&self) -> &'static str {
        "@Guidelines/widget.html.twig"
    }

    fn options(&self, _: &Context<'_>, options: &PhpArray) -> Result<PhpArray, Thrown> {
        Ok(options.clone())
    }

    fn data(&self, context: &Context<'_>, _: &PhpArray) -> Result<Value, Thrown> {
        let services = context.database.services();
        let services = services.ok_or_else(|| Thrown::new("LogicException", "No services.", 0))?;
        let settings = Settings(&services.configuration);
        Ok(php_array![
            "content" => settings.content(),
            "updated_at" => settings.updated_at(context.user.timezone())?,
            "updated_by" => settings.updated_by(),
        ]
        .into())
    }
}

/// The plugin.
pub struct Guidelines;

impl Plugin for Guidelines {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "GuidelinesBundle",
            name: "Guidelines",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn settings(&self) -> &'static str {
        include_str!("../settings.yaml")
    }

    fn configuration(&self) -> Vec<(&'static str, Value)> {
        settings::defaults()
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

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(AddWidget)?])
    }

    fn widgets(&self) -> Vec<Arc<dyn Widget>> {
        vec![Arc::new(GuidelinesWidget)]
    }

    /// `DashboardSubscriber`.
    fn change_dashboard(&self, _: i64, boxes: &mut Usual) {
        boxes.add(WIDGET, Some(LAST));
    }

    /// `MenuSubscriber`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted(PERMISSION, &Value::Null)? {
            menu.system
                .add(MenuItem::page(ROUTE, "guidelines.title", ROUTE, "help"));
        }
        Ok(())
    }

    fn menu_priority(&self) -> i32 {
        90
    }

    fn check_record(
        &self,
        rules: &RuleContext,
        record: &Timesheet,
        context: &mut ExecutionContext,
    ) -> Result<(), ValidatorError> {
        let settings = Settings(&rules.configuration);
        rules::check_description(&settings, record, context)?;
        rules::check_future(&settings, record, context)
    }
}
