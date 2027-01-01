//! A port of [`CustomerDomainsBundle`](https://github.com/arabyhost/CustomerDomainsBundle).
//!
//! It shows when the domains and the certificates of the customers expire, and
//! writes a mail before they do.

mod address;
mod certificate;
mod command;
mod controller;
mod dates;
mod days;
mod notice;
mod registry;
mod watch;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::own_field::{FieldContext, OwnField, Owner};
use kimai_rs::plugin::{DetailsPage, Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::system_setting::{Section, Setting};
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_form::extension::core::types::text_type;
use symfony_http_kernel::controller_resolver::Class;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::regex::{Regex, RegexOptions};
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::command::Check;
use crate::controller::{PERMISSION, ROUTE};
use crate::notice::EMAIL;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

const DOMAIN_DAYS: &str = "customer_domains.domain_days";
const CERTIFICATE_DAYS: &str = "customer_domains.certificate_days";
/// Some addresses.
const EMAILS: &str =
    r"/^\s*([^\s,;@]+@[^\s,;@]+\.[^\s,;@]+([\s,;]+[^\s,;@]+@[^\s,;@]+\.[^\s,;@]+)*)?\s*$/";
/// Some numbers.
const DAYS: &str = r"/^[\d\s,;]*$/";
const MAX_FIELD: i64 = 1000;

/// A field of the settings.
fn setting(
    name: &'static str,
    help: &'static str,
    pattern: &str,
) -> Result<Setting, ValidatorError> {
    let rule = Regex::new(RegexOptions {
        pattern: Some(pattern.into()),
        ..RegexOptions::default()
    })?;
    let setting = Setting::new(name, text_type::CLASS)
        .message(name)
        .optional();
    Ok(setting.rule(rule).option("help", help))
}

/// The plugin.
pub struct CustomerDomains;

impl Plugin for CustomerDomains {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "CustomerDomainsBundle",
            name: "Customer domains",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn settings(&self) -> &'static str {
        include_str!("../settings.yaml")
    }

    fn configuration(&self) -> Vec<(&'static str, Value)> {
        vec![
            (EMAIL, "".into()),
            (DOMAIN_DAYS, "30, 14, 7, 1".into()),
            (CERTIFICATE_DAYS, "7, 1".into()),
        ]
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
        Ok(vec![command(Check)?])
    }

    /// `onSections($event)`.
    fn permission_sections(&self) -> &'static [(&'static str, &'static str)] {
        &[("customer_domains.title", "_customer_domains")]
    }

    /// `onSettings($event)`.
    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        let settings = vec![
            setting(EMAIL, "customer_domains.email_help", EMAILS)?,
            setting(DOMAIN_DAYS, "customer_domains.domain_days_help", DAYS)?,
            setting(
                CERTIFICATE_DAYS,
                "customer_domains.certificate_days_help",
                DAYS,
            )?,
        ];
        let section = Section::new("customer_domains", settings);
        sections.push(section.titled("customer_domains.title"));
        Ok(())
    }

    /// `onFields($event)`.
    fn own_fields(
        &self,
        _: &FieldContext<'_>,
        owner: Owner,
        _: &Object,
    ) -> Result<Vec<OwnField>, Thrown> {
        if owner != Owner::Customer {
            return Ok(Vec::new());
        }
        let length = Length::new(LengthOptions {
            max: Some(MAX_FIELD),
            ..LengthOptions::default()
        });
        let length = length.map_err(kimai_rs::mail::exception)?;
        Ok(vec![OwnField {
            label: Some("customer_domains.field".to_owned()),
            is_visible: false,
            constraints: vec![Arc::new(length)],
            options: php_array!["help" => "customer_domains.field_help", "required" => false],
            ..OwnField::new(address::FIELD, text_type::CLASS)
        }])
    }

    /// `onMenu($event)`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted(PERMISSION, &Value::Null)? {
            let page = MenuItem::page(ROUTE, "customer_domains.title", ROUTE, "fas fa-globe");
            menu.admin.add(page);
        }
        Ok(())
    }

    fn menu_priority(&self) -> i32 {
        90
    }

    /// `onPage($event)`.
    fn boxes(&self, page: &DetailsPage<'_>) -> Vec<&'static str> {
        match page {
            DetailsPage::Customer(_) => vec![controller::BOX],
            _ => Vec::new(),
        }
    }
}
