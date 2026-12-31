//! `EventSubscriber/NotificationSubscriber.php`: shows the notices in the next
//! page, and tells the clients of the API about them.

use std::sync::{Arc, LazyLock};

use kimai_rs::controller::{locale, render_view};
use kimai_rs::doctrine::mapping::TIMESHEET;
use kimai_rs::error::throwable;
use kimai_rs::event_subscriber::listen;
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::regex::Pcre;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::url::parse_url;
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::event::{ExceptionEvent, ResponseEvent};
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::KernelEvents;

use crate::notice::{self, Receipt};

/// The records whose notices the page after a redirect shows.
const SESSION_KEY: &str = "_automatic_breaks_redirect";
/// The seconds after which the session forgets them.
const PATIENCE: i64 = 300;
/// The most ids in the header.
const MOST_IDS: usize = 100;

/// The element of a page that begins with the notices.
static BODY: LazyLock<Option<Pcre>> = LazyLock::new(|| {
    let names = "kiosk-stopped|kiosk-started|page-body";
    let pattern = format!(r#"/<div\b[^>]*class="[^"]*\b(?:{names})\b[^"]*"[^>]*>/"#);
    Pcre::new(pattern.as_bytes()).ok()
});

pub(crate) fn register(
    services: &Arc<Services>,
    dispatcher: &dyn EventDispatcherInterface,
) -> Result<(), Throwable> {
    listen(
        services,
        dispatcher,
        KernelEvents::RESPONSE,
        -16,
        on_response,
    )?;
    listen(
        services,
        dispatcher,
        KernelEvents::EXCEPTION,
        0,
        on_exception,
    )
}

/// `exception($event)`.
#[expect(
    clippy::unnecessary_wraps,
    reason = "all listeners have the same signature"
)]
fn on_exception(_: &Services, event: &mut ExceptionEvent) -> Result<(), Throwable> {
    if event.is_main_request() {
        notice::forget();
    }
    Ok(())
}

/// What the plugin needs of an answer.
struct Answer {
    status: i64,
    /// The address to which a redirect goes.
    target: Option<PhpString>,
    is_html: bool,
}

impl Answer {
    fn of(response: &Response) -> Self {
        let headers = response.headers();
        let kind = headers.get("Content-Type", None).unwrap_or_default();
        let location = || headers.get("Location", None).unwrap_or_default();
        Self {
            status: response.get_status_code(),
            target: response.is_redirect(None).then(location),
            is_html: kind.to_string_lossy().contains("text/html"),
        }
    }
}

/// `response($event)`.
fn on_response(services: &Services, event: &mut ResponseEvent) -> Result<(), Throwable> {
    if !event.is_main_request() {
        return Ok(());
    }
    let answer = event.get_response().with(Answer::of);
    if answer.status >= 400 {
        notice::forget();
        return Ok(());
    }
    let mut receipts = notice::take(&services.database).unwrap_or_else(|error| {
        // The record is stored already, so this is no error for the user.
        let error = error.message.to_string_lossy();
        tracing::error!("Automatic-break receipts could not be published. {error}");
        Vec::new()
    });
    let request = event.get_request();
    let path = request
        .with_mut(Request::get_path_info)
        .map_err(throwable)?;
    let is_api = path.as_bytes().starts_with(b"/api/");
    if !is_api {
        follow_redirect(
            services,
            request,
            &path,
            answer.target.as_ref(),
            &mut receipts,
        )?;
    }
    if receipts.is_empty() {
        return Ok(());
    }

    let mut ids: Vec<i64> = Vec::new();
    for receipt in &receipts {
        if !ids.contains(&receipt.record) {
            ids.push(receipt.record);
        }
    }
    let shown = ids.iter().take(MOST_IDS).map(i64::to_string);
    let shown = shown.collect::<Vec<_>>().join(",");
    let count = ids.len().to_string();
    let mark = |response: &mut Response| {
        let headers = response.headers_mut();
        headers.set(b"X-Automatic-Breaks", shown.as_str(), true)?;
        headers.set(b"X-Automatic-Breaks-Count", count.as_str(), true)?;
        headers.set(b"Cache-Control", "private, no-store", true)
    };
    event.get_response().with_mut(mark).map_err(throwable)?;
    if is_api || answer.target.is_some() || !answer.is_html {
        return Ok(());
    }

    let locale = locale(request);
    let notices = receipts.iter().map(|receipt| receipt.message(&locale));
    let notices = notices.collect::<Result<Vec<_>, _>>().map_err(throwable)?;
    let notices = PhpArray::list(notices.into_iter().map(Value::from));
    let template = "@AutomaticBreaks/notifications.html.twig";
    let panel = render_view(
        services,
        request,
        template,
        php_array!["notices" => notices],
    )?;
    let show = |response: &mut Response| {
        let page = response
            .get_content()
            .map(|page| with_panel(page.as_bytes(), &panel));
        page.map_or(Ok(()), |page| {
            response.set_content(Some(page.into())).map(drop)
        })
    };
    event.get_response().with_mut(show).map_err(throwable)
}

/// The page with the notices at the start of its content, or else at its end.
fn with_panel(page: &[u8], panel: &[u8]) -> Vec<u8> {
    let start = BODY.as_ref().and_then(|body| {
        let groups = body.captures_from(page, 0).ok()??;
        groups.first().copied().flatten().map(|(_, end)| end)
    });
    let tag = b"</body>";
    let end = || page.windows(tag.len()).rposition(|part| part == tag);
    match start.or_else(end) {
        Some(place) => [&page[..place], panel, &page[place..]].concat(),
        None => page.to_vec(),
    }
}

/// A redirect has no place for a notice, so the session keeps it for the next
/// page.
fn follow_redirect(
    services: &Services,
    request: &RequestHandle,
    path: &PhpString,
    target: Option<&PhpString>,
    receipts: &mut Vec<Receipt>,
) -> Result<(), Throwable> {
    let has_session = request.with(|request| request.has_session(false));
    let Some(user) = services.current_user()?.filter(|_| has_session) else {
        return Ok(());
    };
    let session = request.with_mut(Request::get_session).map_err(throwable)?;
    let now = DateTimeImmutable::now().get_timestamp();
    let stored = session.get(SESSION_KEY, Value::Null).map_err(throwable)?;
    if let Some(stored) = stored.as_array() {
        let value = |name: &str| stored.get(&Key::from(name));
        let is_target = matches!(value("target"), Some(Value::String(target)) if target == path);
        let is_old = value("time").map_or(0, to_int) <= now - PATIENCE;
        if is_target || is_old {
            session.remove(SESSION_KEY).map_err(throwable)?;
        }
        if is_target && !is_old && value("actor") == Some(&Value::Int(user.id())) {
            let ids = value("ids").and_then(Value::as_array);
            for id in ids.into_iter().flat_map(PhpArray::values) {
                receipts.extend(receipt(services, id)?);
            }
        }
    }
    if let Some(target) = target
        && !receipts.is_empty()
    {
        let target = parse_url(target.as_bytes()).and_then(|url| url.path);
        let ids = receipts.iter().map(|receipt| Value::from(receipt.record));
        let next = php_array![
            "actor" => user.id(),
            "time" => now,
            "target" => target.map_or(Value::Null, |path| Value::from(PhpString::from(path))),
            "ids" => PhpArray::list(ids),
        ];
        session.set(SESSION_KEY, next.into()).map_err(throwable)?;
    }
    Ok(())
}

/// The notice of a stored record that the user can see.
fn receipt(services: &Services, id: &Value) -> Result<Option<Receipt>, Throwable> {
    let manager = services.database.manager().map_err(throwable)?;
    let record = run_now(manager.find(TIMESHEET, id.clone())).map_err(throwable)?;
    let Some(record) = record.map(Timesheet::from_object) else {
        return Ok(None);
    };
    if !services.is_granted_on("view", &record.value())? {
        return Ok(None);
    }
    Receipt::of(&record).map_err(throwable)
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::content(
        r#"<body><div class="page"><div id="a" class="x page-body y">text</div></div></body>"#,
        r#"<body><div class="page"><div id="a" class="x page-body y">*text</div></div></body>"#
    )]
    #[case::other_page(
        r#"<body><div class="page">text</div></body>"#,
        r#"<body><div class="page">text</div>*</body>"#
    )]
    #[case::part("text", "text")]
    fn places(#[case] page: &str, #[case] expected: &str) {
        let page = with_panel(page.as_bytes(), b"*");
        assert_eq!(String::from_utf8_lossy(&page), expected);
    }
}
