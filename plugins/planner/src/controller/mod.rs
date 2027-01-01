//! `Controller/`, `API/` and `Feed/`.

mod activity;
mod api;
mod calendar;
mod reservation;
mod weekly;

use std::sync::Arc;

use kimai_rs::controller::{flash, number_of, url};
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value, php_array};
use symfony_http_foundation::input_bag::InputBag;
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_csrf::CsrfToken;

const TOKEN_ERROR: &str = "action.csrf.error";
const UPDATED: &str = "action.update.success";
const DELETED: &str = "action.delete.success";

/// The controllers of the routes.
pub(crate) fn classes(services: &Arc<Services>) -> Vec<Class> {
    let [activities, holidays] = api::classes(services);
    let [calendar, feed] = calendar::classes(services);
    vec![
        weekly::class(services),
        reservation::class(services),
        calendar,
        feed,
        activities,
        holidays,
    ]
}

/// A field of the address, or of the form that a user sent.
#[derive(Clone, Copy)]
enum Source {
    Query,
    Form,
}

impl Source {
    fn read<T>(self, request: &RequestHandle, read: impl FnOnce(&InputBag) -> T) -> T {
        request.with(|request| match self {
            Self::Query => read(request.query()),
            Self::Form => read(request.request()),
        })
    }

    /// `getString($name)`.
    fn text(self, request: &RequestHandle, name: &str) -> Result<String, Throwable> {
        let value = self.read(request, |bag| bag.get(name, Value::Null));
        Ok(text(&value.map_err(throwable)?).unwrap_or_default())
    }

    /// `getInt($name)`.
    fn number(self, request: &RequestHandle, name: &str) -> Result<i64, Throwable> {
        self.read(request, |bag| number_of(bag, name))
    }
}

/// `isCsrfTokenValid($name, $token)`.
fn is_token_valid(services: &Services, name: &str, token: &str) -> Result<bool, Throwable> {
    let token = CsrfToken::new(name, Some(token));
    services
        .csrf_tokens
        .is_token_valid(&token)
        .map_err(throwable)
}

/// If the form has the token with this name.
fn has_token(services: &Services, request: &RequestHandle, name: &str) -> Result<bool, Throwable> {
    is_token_valid(services, name, &Source::Form.text(request, "_token")?)
}

/// `redirectToRoute($route, $parameters)`.
fn redirect(services: &Services, route: &str, parameters: PhpArray) -> Result<Response, Throwable> {
    let address = url(services, route, parameters)?;
    let address: PhpString = address.to_php_string().unwrap_or_default();
    kimai_rs::controller::redirect_to(address, 302)
}

/// The page of a day.
fn redirect_to_week(services: &Services, date: &str) -> Result<Response, Throwable> {
    redirect(services, "planner_week", php_array!["date" => date])
}

/// `new JsonResponse($data, $status)`.
fn json(data: PhpArray, status: i64) -> Result<Response, Throwable> {
    JsonResponse::new(data.into(), status, Vec::<(&str, &str)>::new(), false)
        .map(Response::from)
        .map_err(throwable)
}

/// `flashSuccess($message)`.
fn flash_success(request: &RequestHandle, message: &str) -> Result<(), Throwable> {
    flash(request, "success", message)
}
