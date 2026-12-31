//! What the controllers have in common.

use kimai_rs::controller::{flash, locale, redirect_to, url};
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::format::date_short;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::{
    DateTimeImmutable, DateTimeZone, date_default_timezone_get,
};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, PhpString, Thrown, Value};
use symfony_http_foundation::input_bag::InputBag;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use symfony_security_csrf::CsrfToken;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::summary::date;

const FLASH_DOMAIN: &str = "flashmessages";

/// The texts and the dates in the language of the request.
pub(crate) struct Texts {
    translator: RequestTranslator,
    locale: String,
}

impl Texts {
    pub(crate) fn new(locale: String) -> Self {
        Self {
            translator: RequestTranslator::new(locale.clone()),
            locale,
        }
    }

    pub(crate) fn of(request: &RequestHandle) -> Self {
        Self::new(locale(request))
    }

    fn find(
        &self,
        key: &str,
        values: &PhpArray,
        domain: Option<&str>,
    ) -> Result<String, Throwable> {
        let text = self
            .translator
            .trans(Some(key.as_bytes()), values, domain, None);
        Ok(text.map_err(throwable)?.to_string_lossy().into_owned())
    }

    /// A text of a page.
    pub(crate) fn text(&self, key: &str) -> Result<String, Throwable> {
        self.find(key, &PhpArray::new(), None)
    }

    /// A text of a page with values.
    pub(crate) fn text_with(&self, key: &str, values: &PhpArray) -> Result<String, Throwable> {
        self.find(key, values, None)
    }

    /// A message with values.
    pub(crate) fn message(&self, key: &str, values: &PhpArray) -> Result<String, Throwable> {
        self.find(key, values, Some(FLASH_DOMAIN))
    }

    /// `dateShort(new \DateTimeImmutable($day))`.
    pub(crate) fn date(&self, day: &str) -> Result<String, Throwable> {
        let zone = date_default_timezone_get().get_name();
        let text = date(day).and_then(|day| date_short(&self.locale, &zone, &day));
        text.map_err(throwable)
    }
}

/// A field of the address, or of the form that a user sent.
pub(crate) enum Source {
    Query,
    Form,
}

impl Source {
    fn with<T>(&self, request: &RequestHandle, read: impl FnOnce(&InputBag) -> T) -> T {
        request.with(|request| match self {
            Self::Query => read(request.query()),
            Self::Form => read(request.request()),
        })
    }

    /// `get($name)`: it refuses a list.
    pub(crate) fn get(&self, request: &RequestHandle, name: &str) -> Result<Value, Throwable> {
        self.with(request, |bag| bag.get(name, Value::Null))
            .map_err(throwable)
    }

    /// `(string) get($name)`.
    pub(crate) fn text(&self, request: &RequestHandle, name: &str) -> Result<String, Throwable> {
        Ok(text(&self.get(request, name)?).unwrap_or_default())
    }

    /// `getInt($name)`.
    pub(crate) fn number(&self, request: &RequestHandle, name: &str) -> Result<i64, Throwable> {
        self.get(request, name).map(|value| to_int(&value))
    }

    /// `all()[$name] ?? null`.
    pub(crate) fn any(&self, request: &RequestHandle, name: &str) -> Value {
        self.with(request, |bag| {
            let all = bag.all();
            all.get(&name.into()).cloned().unwrap_or_default()
        })
    }
}

/// Whether the form has the token with this name. If not, a message says so.
pub(crate) fn has_token(
    services: &Services,
    request: &RequestHandle,
    name: &str,
) -> Result<bool, Throwable> {
    let token = Source::Form.text(request, "_token")?;
    let token = CsrfToken::new(name, Some(&token));
    let is_valid = services.csrf_tokens.is_token_valid(&token);
    let is_valid = is_valid.map_err(throwable)?;
    if !is_valid {
        flash(request, "error", "action.csrf.error")?;
    }
    Ok(is_valid)
}

/// `redirectToRoute($route, $parameters)`.
pub(crate) fn redirect(
    services: &Services,
    route: &str,
    parameters: PhpArray,
) -> Result<Response, Throwable> {
    let address = url(services, route, parameters)?;
    let address: PhpString = address.to_php_string().unwrap_or_default();
    redirect_to(address, 302)
}

/// `new \DateTimeZone($user->getTimezone())`.
pub(crate) fn zone_of(user: &User) -> Result<DateTimeZone, Throwable> {
    let zone = DateTimeZone::new(user.timezone());
    zone.map_err(|error| throwable(php2rs_compatibility_tools::date::object::thrown(&error)))
}

pub(crate) fn year_in(zone: &DateTimeZone) -> i64 {
    let now = DateTimeImmutable::now().set_timezone(zone);
    to_int(&now.format("Y").into())
}

/// `year($request, $user)`: the year of the address, or the current one.
pub(crate) fn year(request: &RequestHandle, user: &User) -> Result<i64, Throwable> {
    let year = Source::Query.number(request, "year")?;
    if (2000..=2100).contains(&year) {
        return Ok(year);
    }
    zone_of(user).map(|zone| year_in(&zone))
}

/// The first and the last day of a year.
pub(crate) fn days_of(year: i64) -> [String; 2] {
    [format!("{year:04}-01-01"), format!("{year:04}-12-31")]
}

/// A day of a form, if it exists.
pub(crate) fn day_of(text: &str) -> Option<String> {
    let day = DateTimeImmutable::create_from_format("!Y-m-d", text, None).ok()?;
    let day = day.format(crate::store::DAY);
    (day == text).then_some(day)
}

/// The error of a method that reports only a [`Thrown`].
pub(crate) fn to_thrown(error: &Throwable) -> Thrown {
    Thrown::new("RuntimeException", error.to_string(), 0)
}
