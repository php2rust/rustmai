//! A port of [`HolidayBundle`](https://github.com/shrippen/kimai-holiday-bundle).

mod access;
mod actions;
mod api;
mod approval;
mod calculator;
mod calendar;
mod command;
mod contract;
mod controller;
mod error;
mod form;
mod ics;
mod importer;
mod locks;
mod model;
mod notifier;
mod page;
mod records;
mod settings;
mod store;
mod undo;
mod vacation;
mod working_time;

use std::sync::Arc;

use kimai_rs::calendar::CalendarSource;
use kimai_rs::command::command;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::page_actions::{Actions, Buttons};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::system_setting::Section;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::twig::translator::Messages;
use kimai_rs::user::User;
use kimai_rs::validator::RuleContext;
use kimai_rs::working_time::year::Year;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Thrown, Value};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_form::form_type_extension_interface::FormTypeExtensionRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::contract::Contract;
use crate::settings::Settings;
use crate::store::Store;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

static MIGRATIONS: [Migration; 6] = [
    Migration::new(
        "20260810000000",
        include_str!("../migrations/Version20260810000000.sql"),
    ),
    Migration::new(
        "20260810100000",
        include_str!("../migrations/Version20260810100000.sql"),
    ),
    Migration::new(
        "20260810120000",
        include_str!("../migrations/Version20260810120000.sql"),
    ),
    Migration::new(
        "20260810140000",
        include_str!("../migrations/Version20260810140000.sql"),
    ),
    Migration::new(
        "20260925000000",
        include_str!("../migrations/Version20260925000000.sql"),
    ),
    Migration::new(
        "20260925120000",
        include_str!("../migrations/Version20260925120000.sql"),
    ),
];

/// `TimesheetWorkday::NON_WORKDAY_ERROR`.
const NO_WORKDAY: &str = "holiday-timesheet-non-workday-01";

/// The plugin.
pub struct Holiday;

/// `HolidayBundleLookup` of other plugins: the day (`Y-m-d`) is a holiday of
/// the group of the user.
///
/// # Errors
///
/// The database does not answer.
pub fn is_holiday(database: &RequestDatabase, user: &User, day: &str) -> Result<bool, Thrown> {
    let store = Store(database);
    let Some(group) = contract::group_of(store, user)? else {
        return Ok(false);
    };
    Ok(!store.holidays(group.id, day, day)?.is_empty())
}

impl Plugin for Holiday {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "HolidayBundle",
            name: "Working Hours & Holidays",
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
        let mut classes = controller::classes(services);
        classes.extend([api::class(services), ics::class(services)]);
        classes
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "bundle_migration_holiday",
            namespace: "HolidayBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn form_types(&self, _: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        form::all()
    }

    fn form_extensions(&self, context: &Arc<FormContext>) -> Vec<FormTypeExtensionRef> {
        form::extensions(context)
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(command::Sync)?])
    }

    /// `PermissionSectionSubscriber`.
    fn permission_sections(&self) -> &'static [(&'static str, &'static str)] {
        const TITLE: &str = "holiday.permission_section";
        &[
            (TITLE, "hours_"),
            (TITLE, "contract"),
            (TITLE, "absence"),
            (TITLE, "public_holiday"),
            (TITLE, "workdays_override"),
            (TITLE, "booking_contract"),
            (TITLE, "times_contract"),
        ]
    }

    /// `SystemConfigurationSubscriber`.
    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        sections.extend(settings::sections());
        sections.push(settings::carry_over()?);
        Ok(())
    }

    fn calendar_sources(
        &self,
        services: &Services,
        _: &User,
    ) -> Result<Vec<CalendarSource>, Throwable> {
        calendar::sources(services)
    }

    fn change_working_times(
        &self,
        database: &RequestDatabase,
        user: &User,
        year: &mut Year,
        until: &DateTimeImmutable,
    ) -> Result<(), Thrown> {
        working_time::change(database, user, year, until)
    }

    /// `TimesheetWorkdayValidator`.
    fn check_record(
        &self,
        rules: &RuleContext,
        record: &Timesheet,
        context: &mut ExecutionContext,
    ) -> Result<(), ValidatorError> {
        let settings = Settings::load(&rules.database)?;
        if !settings.allows_only_workdays()
            || rules.is_granted("workdays_override_timesheet", &Value::Null)?
        {
            return Ok(());
        }
        let Some(begin) = record.begin()? else {
            return Ok(());
        };
        let owner = rules.owner(record)?;
        let contract = Contract::new(Store(&rules.database), &owner)?;
        if contract.has_hours() && contract.expected(&begin) <= 0 {
            context
                .build_violation("holiday.error.timesheet_non_workday")?
                .at_path("begin_date")
                .set_translation_domain("validators")
                .set_code(NO_WORKDAY)
                .add_violation()?;
        }
        Ok(())
    }

    fn change_actions(&self, buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
        actions::change(buttons, actions)
    }

    /// `onMainMenu($event)`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted("absence", &Value::Null)? {
            let page = MenuItem::page(
                "holiday_absence",
                "holiday.menu.absence",
                "holiday_absence",
                "holiday",
            );
            if let Some(contract) = menu.item("contract") {
                contract.add(page);
            } else {
                let mut contract = MenuItem::group("contract", "work_contract", "contract");
                contract.add(page);
                menu.main.push(contract);
            }
            if let Some(reporting) = menu.item("reporting") {
                reporting.add(MenuItem::page(
                    "absence_calendar_report",
                    "holiday.menu.absence_calendar",
                    "holiday_absence_calendar",
                    "calendar",
                ));
            }
        }
        if is_granted("edit_public_holidays", &Value::Null)? {
            menu.admin.add(MenuItem::page(
                "public_holidays",
                "holiday.menu.public_holidays",
                "holiday_public_holidays",
                "public-holiday",
            ));
        }
        Ok(())
    }

    fn menu_priority(&self) -> i32 {
        -10
    }
}
