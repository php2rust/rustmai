//! A port of [`LockdownPerUserBundle`](https://www.kimai.org/store/keleo-lockdown-per-user-bundle.html).
//!
//! A user can have an own period whose records nobody can change.

use std::sync::Arc;

use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::event_subscriber::listen;
use kimai_rs::form::entity::TIMEZONE_TYPE;
use kimai_rs::lockdown::Lockdown;
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::user::entity::preference;
use kimai_rs::user::preference::Field;
use kimai_rs::user::timezone_of;
use kimai_rs::validator::setting::{SettingFormat, SettingRule};
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_form::extension::core::types::text_type;
use symfony_http_kernel::event::ControllerEvent;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::KernelEvents;

const START: &str = "lockdown_period_start";
const END: &str = "lockdown_period_end";
const TIMEZONE: &str = "lockdown_period_timezone";
const GRACE: &str = "lockdown_grace_period";

static MIGRATIONS: [Migration; 1] = [Migration::new(
    "20993112235959",
    include_str!("../migrations/Version20993112235959.sql"),
)];

/// `getPreferenceValue($name)`.
fn stored(user: &Object, name: &str) -> Result<Option<String>, Thrown> {
    let Some(preference) = preference(user, name)? else {
        return Ok(None);
    };
    let value = kimai_rs::user::preference::value(&preference)?;
    Ok(text(&value))
}

/// The dates of the period as texts for the form.
#[derive(Default)]
struct Dates {
    start: Option<String>,
    end: Option<String>,
    grace: Option<String>,
}

impl Dates {
    /// Reads the dates one after the other. The first one that is not valid
    /// stops this, and those before it stay.
    fn read(
        &mut self,
        [start, end, grace]: [Option<&str>; 3],
        zone: &DateTimeZone,
        user_zone: &DateTimeZone,
    ) -> Result<(), Thrown> {
        let date =
            |text: &str| DateTimeImmutable::new(text, Some(zone)).map_err(|error| thrown(&error));
        let text = |date: &DateTimeImmutable| date.set_timezone(user_zone).format("D, d M Y H:i:s");
        if let Some(start) = start {
            self.start = Some(text(&date(start)?));
        }
        if let Some(end) = end {
            let end = date(end)?;
            // PHP gives the date object of the end when the grace period is
            // not valid; the form cannot show it.
            if let Some(grace) = grace {
                self.grace = Some(text(&end.modify(grace).map_err(|error| thrown(&error))?));
            }
            self.end = Some(text(&end));
        }
        Ok(())
    }

    fn of(user: &Object) -> Result<Self, Thrown> {
        let zone = |name: &str| DateTimeZone::new(name).map_err(|error| thrown(&error));
        let user_zone = zone(&timezone_of(user)?)?;
        let period_zone = match stored(user, TIMEZONE)? {
            Some(name) => zone(&name)?,
            None => user_zone.clone(),
        };
        let texts = [
            stored(user, START)?,
            stored(user, END)?,
            stored(user, GRACE)?,
        ];
        let mut dates = Self::default();
        let texts = texts.each_ref().map(Option::as_deref);
        if dates.read(texts, &period_zone, &user_zone).is_err() {
            dates.start = Some("invalid".to_owned());
        }
        Ok(dates)
    }
}

/// `prepareUserProfileSettings($event)`: the period of the user replaces that
/// of the application for this request.
fn use_own_period(services: &Services, event: &mut ControllerEvent) -> Result<(), Throwable> {
    if !event.is_main_request() {
        return Ok(());
    }
    let Some(user) = services.current_user()? else {
        return Ok(());
    };
    if user.preference(START).is_none() {
        return Ok(());
    }
    for name in [START, END, GRACE, TIMEZONE] {
        let value = user.preference(name).map_or(Value::Null, Value::from);
        let setting = format!("timesheet.rules.{name}");
        services.configuration.replace(&setting, value);
    }
    Ok(())
}

/// The plugin.
pub struct LockdownPerUser;

impl Plugin for LockdownPerUser {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "LockdownPerUserBundle",
            name: "Lockdown per user",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn settings(&self) -> &'static str {
        include_str!("../settings.yaml")
    }

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "bundle_migration_lockdown",
            namespace: "LockdownPerUserBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn preferences(&self, services: &Services, user: &Object) -> Result<Vec<Field>, Throwable> {
        if !services.is_granted("lockdown_per_user")? {
            return Ok(Vec::new());
        }
        let dates = if Lockdown::new(&services.configuration).is_active() {
            Dates::of(user).map_err(throwable)?
        } else {
            Dates::default()
        };
        let field = |name, label: &'static str, order, help: Option<String>| Field {
            name,
            section: "LockdownPerUser",
            order,
            class: text_type::CLASS,
            options: php_array![
                "help" => help.map_or(Value::Null, Value::from),
                "translation_domain" => "system-configuration",
                "label" => label,
                "required" => false,
            ],
            constraints: vec![Arc::new(SettingRule::new(SettingFormat::Date))],
            is_enabled: true,
        };
        let zone = Field {
            name: TIMEZONE,
            section: "LockdownPerUser",
            order: 2020,
            class: TIMEZONE_TYPE,
            options: php_array![
                "translation_domain" => "system-configuration",
                "label" => "timesheet.rules.lockdown_period_timezone",
                "required" => false,
            ],
            constraints: Vec::new(),
            is_enabled: true,
        };
        let start = "timesheet.rules.lockdown_period_start";
        let end = "timesheet.rules.lockdown_period_end";
        let grace = "timesheet.rules.lockdown_grace_period";
        Ok(vec![
            field(START, start, 2000, dates.start),
            field(END, end, 2010, dates.end),
            zone,
            field(GRACE, grace, 2030, dates.grace),
        ])
    }

    fn listeners(
        &self,
        services: &Arc<Services>,
        dispatcher: &dyn EventDispatcherInterface,
    ) -> Result<(), Throwable> {
        listen(
            services,
            dispatcher,
            KernelEvents::CONTROLLER,
            200,
            use_own_period,
        )
    }
}
