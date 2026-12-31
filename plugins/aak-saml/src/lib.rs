//! A port of [`AakSamlBundle`](https://github.com/itk-kimai/AakSamlBundle).
//!
//! Copyright ITK Development, AGPL-3.0.
//!
//! After each sign-in with SAML, a user becomes a member of the team of the
//! unit that the identity provider names, and the manager of the unit leads
//! the team. A log keeps the claims.

mod claims;
mod command;
mod entity;
mod hydrate;
mod log;

use std::sync::Arc;

use kimai_rs::command::command;
use kimai_rs::error::throwable;
use kimai_rs::event_subscriber::listen;
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::plugin::{EntityClass, Metadata, Plugin};
use kimai_rs::saml;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use kimai_rs::user::external::{load, replace_user};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_kernel::exception::Throwable;
use symfony_security_http::event::CheckPassportEvent;

use crate::claims::Claims;
use crate::hydrate::Hydrator;

/// The listener comes after the one that finds the user.
const PRIORITY: i64 = 200;

macro_rules! migrations {
    ($($version:literal),*) => {
        [$(Migration::new($version, include_str!(concat!("../migrations/Version", $version, ".sql")))),*]
    };
}

static MIGRATIONS: [Migration; 6] = migrations![
    "20240624095950",
    "20240624102712",
    "20240626140248",
    "20240701112200",
    "20240709120116",
    "20240906082305"
];

/// The plugin.
pub struct AakSaml;

/// `checkPassport($event)`.
fn check_passport(services: &Services, event: &mut CheckPassportEvent) -> Result<(), Throwable> {
    let passport = event.get_passport();
    let Some(claims) = saml::claims(passport) else {
        return Ok(());
    };
    let reference = passport.get_user().map_err(throwable)?;
    let database = &services.database;
    let Some(user) = User::of(&reference) else {
        return Ok(());
    };
    let username = user.username().to_owned();
    let entity = load(database, user).map_err(throwable)?;
    let (Some(entity), Some(request)) = (entity, services.request_stack.get_main_request()) else {
        return Ok(());
    };
    let hydrator = Hydrator {
        database,
        users: services.user_service(&request, &User::guest(user.locale()))?,
    };
    let result = Claims::new(&claims).and_then(|claims| hydrator.hydrate(&entity, &claims));
    log::log_claims(database, &username, claims, result.as_ref().err()).map_err(throwable)?;
    result.map_err(throwable)?;
    // The user of the session has the new values, such as the roles.
    let user = User::from_entity(&entity).map_err(throwable)?;
    let user = user.with_default_preferences(&services.configuration);
    replace_user(passport, Arc::new(user)).map_err(throwable)
}

impl Plugin for AakSaml {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "AakSamlBundle",
            name: "City of Aarhus AD/SAML integration",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "bundle_migration_aak_saml",
            namespace: "AakSamlBundle\\Migrations",
            all: &MIGRATIONS,
        })
    }

    fn entities(&self) -> &'static [EntityClass] {
        &entity::ENTITIES
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(command::Update)?])
    }

    fn listeners(
        &self,
        services: &Arc<Services>,
        dispatcher: &dyn EventDispatcherInterface,
    ) -> Result<(), Throwable> {
        let name = CheckPassportEvent::CLASS;
        listen(services, dispatcher, name, PRIORITY, check_passport)
    }
}
