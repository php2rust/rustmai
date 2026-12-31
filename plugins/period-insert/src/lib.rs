//! A port of [`PeriodInsertBundle`](https://github.com/lnNgyn1/PeriodInsertBundle).
//!
//! A user makes the same record for each day of a period.

mod controller;
mod form;
mod period;
mod rules;

use std::sync::Arc;

use kimai_rs::form::FormContext;
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::plugin::{EntityClass, Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::system_setting::{Section, Setting};
use kimai_rs::twig::translator::Messages;
use kimai_rs::validator::RuleContext;
use php2rs_compatibility_tools::value::Value;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::controller::ROUTE;
use crate::form::{WITH_ABSENCES, WITH_FREE_DAYS};

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The plugin.
pub struct PeriodInsert;

impl Plugin for PeriodInsert {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "PeriodInsertBundle",
            name: "Period Insert",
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

    fn entities(&self) -> &'static [EntityClass] {
        &period::CLASSES
    }

    fn validators(
        &self,
        rules: &Arc<RuleContext>,
    ) -> Vec<(String, Arc<dyn ConstraintValidatorInterface>)> {
        vec![rules::validator(rules)]
    }

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![
            Arc::new(form::PeriodForm(Arc::clone(context))),
            Arc::new(form::FirstForm(Arc::clone(context))),
        ]
    }

    fn permission_sections(&self) -> &'static [(&'static str, &'static str)] {
        &[("Period Insert", "_period_insert")]
    }

    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted("ROLE_SUPER_ADMIN", &Value::Null)? || is_granted(ROUTE, &Value::Null)? {
            let page = MenuItem::page(ROUTE, "periodinsert", ROUTE, "fas fa-clone");
            menu.system.add(page);
        }
        Ok(())
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        let settings = [WITH_ABSENCES, WITH_FREE_DAYS];
        let settings = settings.map(|name| Setting::new(name, YES_NO_TYPE).message(name));
        sections.push(Section::new("periodinsert", settings.into()));
        Ok(())
    }
}
