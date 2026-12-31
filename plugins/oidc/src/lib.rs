//! A port of [`OidcBundle`](https://github.com/pokertour/Kimai-OIDC-plugin).
//!
//! Users sign in with a provider of `OpenID` Connect. They must already have an
//! account here. The settings are in the environment, as in the original:
//! `KIMAI_OIDC_ENABLED`, `KIMAI_OIDC_CONFIG` and `KIMAI_OIDC_CLIENT_SECRET`. The
//! reason of a failed sign-in is in the log of this program.

mod account;
mod authenticator;
mod client;
mod controller;
mod encoding;
mod failure;
mod id_token;
mod settings;

use std::sync::Arc;

use kimai_rs::plugin::{Metadata, PageView, Place, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::PhpArray;
use php2rs_compatibility_tools::value::html::htmlspecialchars;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::user::user_provider_interface::UserProviderInterface;
use symfony_security_http::authentication::authenticator_manager::AuthenticatorInterface;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::authenticator::OidcAuthenticator;
use crate::controller::{SCRIPT, START};
use crate::settings::{Settings, is_enabled};

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The page with the form for the sign-in.
const LOGIN: &str = "login";

/// `LoginButton::addScript($event)`.
fn script(page: &PageView<'_>) -> Result<String, Error> {
    if !is_enabled() || page.route != Some(LOGIN) || page.user.is_some() {
        return Ok(String::new());
    }
    let Ok(settings) = Settings::read() else {
        return Ok(String::new());
    };
    let values = [
        ("src", page.path(SCRIPT, PhpArray::new())?),
        ("data-oidc-url", page.path(START, PhpArray::new())?),
        ("data-oidc-label", settings.button_label),
        ("data-oidc-variant", settings.button_variant),
    ];
    let values = values.map(|(name, value)| {
        let value = htmlspecialchars(value.as_bytes());
        let value = String::from_utf8_lossy(&value);
        format!(" {name}=\"{value}\"")
    });
    Ok(format!("<script defer{}></script>", values.concat()))
}

/// The plugin.
pub struct Oidc;

impl Plugin for Oidc {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "OidcBundle",
            name: "OIDC",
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

    fn authenticators(
        &self,
        services: &Arc<Services>,
        _: &Arc<dyn UserProviderInterface>,
    ) -> Result<Vec<Arc<dyn AuthenticatorInterface>>, Throwable> {
        Ok(vec![Arc::new(OidcAuthenticator(Arc::clone(services)))])
    }

    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        match place {
            Place::Javascript => script(page),
            _ => Ok(String::new()),
        }
    }
}
