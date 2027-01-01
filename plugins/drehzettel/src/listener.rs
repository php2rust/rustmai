//! `EventSubscriber/InvalidRulesSubscriber.php`,
//! `EventSubscriber/SchemaSubscriber.php` and
//! `EventSubscriber/ScheduledMailSubscriber.php`.

use std::sync::Arc;

use kimai_rs::cache;
use kimai_rs::controller::{locale, render};
use kimai_rs::error::{exception, throwable};
use kimai_rs::event_subscriber::listen;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use psr_cache::{CacheItemInterface as _, CacheItemPoolInterface as _, Ttl};
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::{Controller, ControllerResult};
use symfony_http_kernel::event::{ControllerEvent, ExceptionEvent, TerminateEvent};
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::{KernelEvents, response_handle};

use crate::api_error::{ApiError, CONFLICT, UNAVAILABLE};
use crate::domain::rules::INVALID_RULES;
use crate::engagements::INSTALL_COMMAND;
use crate::film::Film;
use crate::page::{can_manage, plain_setup};
use crate::store::Store;

const ROUTES: &str = "drehzettel_";
const API_ROUTES: &str = "drehzettel_api_";
const PING: &str = "drehzettel_api_ping";
const POOL: &str = "drehzettel";
const CACHE_KEY: &str = "drehzettel_scheduled_mail_check";
/// The seconds between two looks for mails that are due.
const INTERVAL: i64 = 600;

pub(crate) fn register(
    services: &Arc<Services>,
    dispatcher: &dyn EventDispatcherInterface,
) -> Result<(), Throwable> {
    listen(
        services,
        dispatcher,
        KernelEvents::EXCEPTION,
        0,
        on_exception,
    )?;
    let context = Arc::new(Arc::clone(services));
    listen(
        &context,
        dispatcher,
        KernelEvents::CONTROLLER,
        0,
        on_controller,
    )?;
    listen(
        services,
        dispatcher,
        KernelEvents::TERMINATE,
        0,
        on_terminate,
    )
}

/// A page with a status.
fn page(
    services: &Services,
    request: &RequestHandle,
    action: &'static str,
    status: i64,
    mut parameters: PhpArray,
) -> Result<Response, Throwable> {
    parameters.insert("page_setup", plain_setup(locale(request), action)?);
    let name = action.trim_start_matches(ROUTES);
    let template = format!("@Drehzettel/drehzettel/{name}.html.twig");
    let mut response = render(services, request, &template, parameters)?;
    response.set_status_code(status, None).map_err(throwable)?;
    Ok(response)
}

/// The rules of an engagement name a gage for no hours.
fn is_invalid_rules(error: &Throwable) -> bool {
    let error = error.downcast_ref::<Thrown>();
    error.is_some_and(|error| error.class.as_bytes() == INVALID_RULES.as_bytes())
}

/// `onException($event)`.
fn on_exception(services: &Services, event: &mut ExceptionEvent) -> Result<(), Throwable> {
    if !event.is_main_request() || !is_invalid_rules(event.get_throwable()) {
        return Ok(());
    }
    let request = event.get_request().clone();
    let id = if can_manage(services)? {
        request.with(|request| request.attributes().get("id", Value::Null))
    } else {
        Value::Null
    };
    let parameters = php_array!["engagement_id" => id];
    let response = page(
        services,
        &request,
        "drehzettel_invalid_rules",
        CONFLICT,
        parameters,
    )?;
    event.set_response(response_handle(response));
    Ok(())
}

/// `onController($event)`.
fn on_controller(services: &Arc<Services>, event: &mut ControllerEvent) -> Result<(), Throwable> {
    let request = event.get_request().clone();
    let route = request.with(|request| request.attributes().get("_route", Value::Null));
    let route = route.to_php_string().unwrap_or_default();
    let route = route.to_string_lossy();
    if !event.is_main_request()
        || !route.starts_with(ROUTES)
        || route == PING
        || Store(&services.database).is_current().map_err(throwable)?
    {
        return Ok(());
    }
    let is_api = route.starts_with(API_ROUTES);
    let services = Arc::clone(services);
    let controller = Controller::new(move |_| {
        let response = if is_api {
            let message = format!("Drehzettel database update pending: run {INSTALL_COMMAND}.");
            ApiError::update_pending(&message).response()?
        } else {
            let parameters = php_array!["command" => INSTALL_COMMAND];
            page(
                &services,
                &request,
                "drehzettel_update_pending",
                UNAVAILABLE,
                parameters,
            )?
        };
        Ok(ControllerResult::Response(response_handle(response)))
    });
    event.set_controller(controller, None);
    Ok(())
}

/// Sends the mails that are due, at most one time in ten minutes.
fn send_mails(services: &Services) -> Result<(), Throwable> {
    let pool = cache::pool(&services.config().data_dir, POOL)?;
    let mut item = pool.get_item(CACHE_KEY.as_bytes()).map_err(throwable)?;
    if item.is_hit() {
        return Ok(());
    }
    let sent = Film::new(&services.database).send_due(services, &DateTimeImmutable::now());
    item.set(sent.map_err(throwable)?.into());
    item.expires_after(Some(Ttl::Seconds(INTERVAL)));
    pool.save(&item);
    Ok(())
}

/// `onTerminate($event)`.
fn on_terminate(services: &Services, event: &mut TerminateEvent) -> Result<(), Throwable> {
    if event.is_main_request()
        && Store(&services.database).is_current().map_err(throwable)?
        && let Err(error) = send_mails(services)
    {
        let error = exception(&error).message;
        let error = error.to_string_lossy();
        tracing::error!("Drehzettel: scheduled mail check failed: {error}");
    }
    Ok(())
}
