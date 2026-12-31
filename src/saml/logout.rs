//! `src/Saml/SamlLogoutSubscriber.php`: a user who signs out here also signs
//! out at the identity provider.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Handle, Value};
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_foundation::redirect_response::RedirectResponse;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use symfony_security_http::event::LogoutEvent;

use super::authenticator::SESSION_INDEX;
use super::toolkit::logout::{Query, process};
use super::toolkit::messages::new_id;
use super::toolkit::response::Failure;
use super::{Saml, now, stopped};
use crate::doctrine::entity::text;
use crate::error::throwable;
use crate::event_subscriber::listen;
use crate::services::Services;

/// Adds the listener.
///
/// # Errors
///
/// The dispatcher refuses it.
pub fn register(
    services: &Arc<Services>,
    dispatcher: &dyn EventDispatcherInterface,
) -> Result<(), Throwable> {
    listen(services, dispatcher, LogoutEvent::CLASS, 0, logout)
}

/// `logout($event)`.
fn logout(services: &Services, event: &mut LogoutEvent) -> Result<(), Throwable> {
    let Some(token) = event.get_token().cloned() else {
        return Ok(());
    };
    if !token.has_attribute(SESSION_INDEX) {
        return Ok(());
    }
    let saml = Saml::new(services)?;
    let query = event.get_request().with(|request| {
        let get = |name: &str| text(&request.query().all().get(&name.into()).cloned()?);
        Query {
            request: get("SAMLRequest"),
            response: get("SAMLResponse"),
            state: get("RelayState"),
            algorithm: get("SigAlg"),
            signature: get("Signature"),
        }
    });
    let id = new_id().map_err(|error| stopped(&error))?;
    let url = match process(&saml.settings, &saml.address, &query, &id, now()) {
        Ok(url) => url,
        Err(Failure::Invalid(_)) => {
            let index = token.get_attribute(SESSION_INDEX).unwrap_or(Value::Null);
            saml.logout(&token.get_user_identifier(), text(&index).as_deref())?
        }
        Err(Failure::Thrown(error)) => return Err(stopped(&error)),
    };
    if let Some(url) = url {
        let response = RedirectResponse::new(url, 302, Vec::<(&str, &str)>::new());
        let response = Response::from(response.map_err(throwable)?);
        event.set_response(Handle::new(response));
    }
    Ok(())
}
