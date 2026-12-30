//! `RedirectToLocaleSubscriber` and `LocaleNotFoundSubscriber`.

use std::sync::{Arc, LazyLock};

use php2rs_compatibility_tools::regex::Pcre;
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::event::{ExceptionEvent, RequestEvent};
use symfony_http_kernel::exception::{Throwable, instance_of};
use symfony_http_kernel::http_kernel::{KernelEvents, response_handle};

use super::listen;
use crate::controller::redirect_to;
use crate::error::throwable;
use crate::locales;
use crate::services::Services;

const NOT_FOUND: &str = "Symfony\\Component\\HttpKernel\\Exception\\NotFoundHttpException";

/// A path whose locale has more than a language: the locale and the rest.
static REGIONAL_PATH: LazyLock<Option<Pcre>> =
    LazyLock::new(|| Pcre::new(b"#^/([a-z]{2}(?:_[A-Za-z]{2,4})+)(/.*)?$#").ok());

pub(super) fn register(
    services: &Arc<Services>,
    dispatcher: &dyn EventDispatcherInterface,
) -> Result<(), Throwable> {
    let (request, exception) = (KernelEvents::REQUEST, KernelEvents::EXCEPTION);
    listen(services, dispatcher, request, 0, redirect_to_locale)?;
    listen(
        services,
        dispatcher,
        exception,
        10,
        redirect_to_known_locale,
    )
}

/// Sends the path `/` to the homepage in the user's language.
fn redirect_to_locale(services: &Services, event: &mut RequestEvent) -> Result<(), Throwable> {
    let request = event.get_request().clone();
    let path = request
        .with_mut(Request::get_path_info)
        .map_err(throwable)?;
    if !event.is_main_request() || path.as_bytes() != b"/" {
        return Ok(());
    }
    let host = request
        .with_mut(Request::get_scheme_and_http_host)
        .map_err(throwable)?;
    let referer = request.with(|request| request.headers().get("referer", None));
    if let Some(referer) = referer
        && let Some(start) = referer.as_bytes().get(..host.as_bytes().len())
        && start.eq_ignore_ascii_case(host.as_bytes())
    {
        return Ok(());
    }

    let language = match services.current_user()? {
        Some(user) => user.language().to_owned(),
        None => preferred_language(&request)?,
    };
    let locale = locales::nearest_translation(&language);
    let url = services
        .router
        .localized("homepage", locale)
        .map_err(throwable)?;
    event.set_response(response_handle(redirect_to(url, 302)?));
    Ok(())
}

/// The language of the browser that Kimai knows, or else English.
fn preferred_language(request: &RequestHandle) -> Result<String, Throwable> {
    let translated = locales::translated().iter().copied();
    let known: Vec<&str> = std::iter::once(locales::DEFAULT)
        .chain(translated.filter(|locale| *locale != locales::DEFAULT))
        .collect();
    let preferred = request
        .with_mut(|request| request.get_preferred_language(Some(&known)))
        .map_err(throwable)?;
    Ok(preferred.map_or_else(
        || locales::DEFAULT.to_owned(),
        |language| language.to_string_lossy().into_owned(),
    ))
}

/// Sends a path in a regional locale without translations to the nearest
/// locale that has them.
fn redirect_to_known_locale(_: &Services, event: &mut ExceptionEvent) -> Result<(), Throwable> {
    if !instance_of(event.get_throwable().as_ref(), NOT_FOUND) {
        return Ok(());
    }
    let request = event.get_request().clone();
    let path = request
        .with_mut(Request::get_path_info)
        .map_err(throwable)?;
    let Some(Ok(Some(groups))) = REGIONAL_PATH
        .as_ref()
        .map(|pattern| pattern.captures_from(path.as_bytes(), 0))
    else {
        return Ok(());
    };
    let group = |index: usize| {
        let (start, end) = groups.get(index).copied().flatten()?;
        path.as_bytes().get(start..end)
    };
    let Some(locale) = group(1).and_then(|locale| std::str::from_utf8(locale).ok()) else {
        return Ok(());
    };
    if !locales::is_known(locale) && !locales::is_known(locales::base(locale)) {
        return Ok(());
    }
    let nearest = locales::nearest_translation(locale);
    if nearest == locale {
        return Ok(());
    }

    let mut url = request
        .with_mut(Request::get_base_url)
        .map_err(throwable)?
        .as_bytes()
        .to_vec();
    url.push(b'/');
    url.extend_from_slice(nearest.as_bytes());
    url.extend_from_slice(group(2).unwrap_or(b"/"));
    let query = request.with(Request::get_query_string).map_err(throwable)?;
    if let Some(query) = query {
        url.push(b'?');
        url.extend_from_slice(query.as_bytes());
    }
    event.set_response(response_handle(redirect_to(url, 302)?));
    Ok(())
}
