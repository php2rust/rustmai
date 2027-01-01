//! A port of [`AbrechnungBundle`](https://github.com/shrippen/kimai-abrechnung-bundle).
//!
//! A page shows the billable records that no invoice has, by customer and
//! project. The user marks them as billed there, and can take this back.

mod billing;
mod command;
mod controller;
mod csv;
mod filter;
mod form;
mod items;
mod keeper;
mod undo;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::form::FormContext;
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::menu::{Badge, Checker, MainMenu, MenuItem};
use kimai_rs::page_actions::{Actions, Buttons};
use kimai_rs::plugin::{Metadata, PageView, Plugin};
use kimai_rs::services::Services;
use kimai_rs::system_setting::{Section, Setting};
use kimai_rs::timesheet::calculators::RecordCalculator;
use kimai_rs::twig::translator::{Messages, RequestTranslator};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_translation_contracts::TranslatorInterface as _;
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::command::CheckAmounts;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The name of the page in the menu.
const MENU: &str = "abrechnung";
/// `UpdateCheck::SETTING`: the page asks for a newer version of the plugin.
const UPDATE_CHECK: &str = "abrechnung.update_check";

/// The texts in the language of the page.
pub(crate) struct Texts(RequestTranslator);

impl Texts {
    pub(crate) fn new(locale: &str) -> Self {
        Self(RequestTranslator::new(locale.to_owned()))
    }

    fn translate(
        &self,
        id: &str,
        values: &PhpArray,
        domain: Option<&str>,
    ) -> Result<String, Thrown> {
        let text = self.0.trans(Some(id.as_bytes()), values, domain, None)?;
        Ok(text.to_string_lossy().into_owned())
    }

    pub(crate) fn text(&self, id: &str) -> Result<String, Thrown> {
        self.translate(id, &PhpArray::new(), None)
    }

    pub(crate) fn with(&self, id: &str, values: [(&str, Value); 1]) -> Result<String, Thrown> {
        let values = values.map(|(name, value)| (Key::from(name), value));
        self.translate(id, &PhpArray::from_iter(values), None)
    }

    /// The text of a message above the page.
    pub(crate) fn flash(&self, id: &str) -> Result<String, Thrown> {
        self.translate(id, &PhpArray::new(), Some("flashmessages"))
    }
}

/// The plugin.
pub struct Abrechnung;

impl Plugin for Abrechnung {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "AbrechnungBundle",
            name: "Abrechnung",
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

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(CheckAmounts)?])
    }

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![Arc::new(form::SearchForm(Arc::clone(context)))]
    }

    fn record_calculators(&self) -> &'static [&'static dyn RecordCalculator] {
        &[&keeper::AmountKeeper]
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        let setting = Setting::new(UPDATE_CHECK, YES_NO_TYPE)
            .message("abrechnung.update_check")
            .optional()
            .default(true)
            .option("help", "abrechnung.update_check_help");
        sections.push(Section::new("abrechnung", vec![setting]).titled("menu.abrechnung"));
        Ok(())
    }

    /// `MenuSubscriber`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        let is_user = is_granted("IS_AUTHENTICATED_REMEMBERED", &Value::Null)?;
        if !is_user || !is_granted("view_invoice", &Value::Null)? {
            return Ok(());
        }
        if let Some(invoices) = menu.item("invoices") {
            let item = MenuItem::page(MENU, "menu.abrechnung", controller::INDEX, "invoice");
            invoices.add(item.with_child_routes(&[controller::INDEX, controller::MARK]));
        }
        Ok(())
    }

    fn menu_priority(&self) -> i32 {
        -10
    }

    /// The number of open records.
    fn menu_badges(&self, page: &PageView<'_>) -> Result<Vec<(&'static str, Badge)>, Error> {
        let Some(user) = page.user else {
            return Ok(Vec::new());
        };
        if !(page.is_granted)("view_invoice", &Value::Null)? {
            return Ok(Vec::new());
        }
        let viewer = page.permissions.viewer_of(user)?;
        let count = items::count(page.database, viewer)?;
        let badge = Badge {
            text: count.to_string(),
            color: "primary",
        };
        Ok((count > 0).then_some((MENU, badge)).into_iter().collect())
    }

    /// `AbrechnungActionsSubscriber`.
    fn change_actions(&self, buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
        if buttons.name != "abrechnung" {
            return Ok(());
        }
        let get = |name: &str| buttons.payload.get(&Key::from(name));
        let all = get("mark_all").and_then(Value::as_array);
        let all_of = |name: &str| all.and_then(|all| all.get(&Key::from(name)));
        let ids = all_of("ids").and_then(Value::as_array);
        if let Some(ids) = ids.filter(|ids| !ids.is_empty()) {
            let text = |value: &Value| {
                let text = value.to_php_string().unwrap_or_default();
                text.to_string_lossy().into_owned()
            };
            let ids: Vec<_> = ids.values().map(text).collect();
            let attributes = php_array![
                "data-kpu-post" => all_of("url").cloned().unwrap_or_default(),
                "data-kpu-token" => all_of("token").cloned().unwrap_or_default(),
                "data-kpu-ids" => ids.join(","),
            ];
            let action = php_array![
                "url" => "#",
                "title" => "abrechnung.mark_all_visible",
                "attr" => attributes,
            ];
            actions.add("success", action);
        }
        if let Some(url) = get("csv_url").filter(|url| !url.is_null()) {
            let action = php_array!["url" => url.clone(), "title" => "abrechnung.csv"];
            actions.add("download", action);
        }
        if buttons.context.can("create_export")? {
            let parameters = get("export_params").and_then(Value::as_array);
            let url = buttons
                .context
                .path("export", parameters.cloned().unwrap_or_default())?;
            let action = php_array!["url" => url, "title" => "abrechnung.open_export"];
            actions.add("export", action);
        }
        Ok(())
    }
}
