//! `Controller/CalendarFeedSettingsController.php` and
//! `Feed/CalendarFeedController.php`.

use std::sync::Arc;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, find, flash, is_on, render, signed_in,
};
use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::entity::{read, related, write};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_routing::url_generator::ReferenceType;

use super::{Source, TOKEN_ERROR, has_token, redirect};
use crate::calendar::{Builder, Settings, Tokens, comments_choice, plain_token};
use crate::repository::in_range;

const SETTINGS: &str = "KimaiPlugin\\PlannerBundle\\Controller\\CalendarFeedSettingsController";
const FEED: &str = "KimaiPlugin\\PlannerBundle\\Feed\\CalendarFeedController";
const ROUTE: &str = "planner_calendar";
const TOKEN: &str = "planner_calendar";
const PERMISSIONS: [&str; 2] = ["view_planner", "calendar_feed_planner"];
/// A hashed token is only known after it is made: the session brings it to
/// the next page.
const SESSION_NEW_TOKEN: &str = "planner_calendar_new_token";

pub(super) fn classes(services: &Arc<Services>) -> [Class; 2] {
    let method = |name, body: Body| action(services, SETTINGS, name, vec![], body);
    let token = vec![Parameter::new("token").typed("string")];
    [
        Class::new(SETTINGS)
            .with_method(method("show", show))
            .with_method(method("update", update)),
        Class::new(FEED).with_method(action(services, FEED, "feed", token, feed)),
    ]
}

fn check(services: &Services) -> Result<(), Throwable> {
    PERMISSIONS
        .iter()
        .try_for_each(|permission| deny_access_unless_granted(services, permission))
}

/// Takes the new token out of the session.
fn take_new_token(request: &RequestHandle) -> Result<Option<String>, Throwable> {
    let session = request.with_mut(Request::get_session).map_err(throwable)?;
    let token = session.remove(SESSION_NEW_TOKEN).map_err(throwable)?;
    Ok(match token {
        Value::String(token) => Some(token.to_string_lossy().into_owned()),
        _ => None,
    })
}

/// `show($request)`.
fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check(services)?;
    let user = signed_in(services)?;
    let new_token = take_new_token(request)?;
    let settings = Settings(&services.configuration);
    let tokens = Tokens {
        database: &services.database,
        settings: &settings,
    };
    let feed = tokens.of_user(&user).map_err(throwable)?;
    let stored = feed.as_ref().map(plain_token).transpose();
    let stored = stored.map_err(throwable)?.flatten();
    let choice = feed.as_ref().map(comments_choice).transpose();
    let choice = choice.map_err(throwable)?.flatten();
    let is_shown_once = new_token.is_some() && stored.is_none();
    let token = new_token.filter(|_| feed.is_some()).or(stored);
    let url = token.map(|token| {
        let parameters = php_array!["token" => token];
        let kind = ReferenceType::AbsoluteUrl;
        services
            .router
            .generate(b"planner_calendar_feed", parameters, kind)
            .map(Value::String)
    });
    let page = PageSetup::new("planner.calendar.title").with_help("planner.html");
    let parameters = php_array![
        "page_setup" => page.value(),
        "hasFeed" => feed.is_some(),
        "feedUrl" => url.transpose().map_err(throwable)?.unwrap_or_default(),
        "shownOnce" => is_shown_once,
        "canChooseComments" => settings.users_choose_comments(),
        "includeComments" => settings.includes_comments_for(choice),
    ];
    render(services, request, "@Planner/calendar.html.twig", parameters)
}

/// `update($request)`.
fn update(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check(services)?;
    let back = || redirect(services, ROUTE, PhpArray::new());
    if !has_token(services, request, TOKEN)? {
        flash(request, "error", TOKEN_ERROR)?;
        return back();
    }
    let user = signed_in(services)?;
    let settings = Settings(&services.configuration);
    let tokens = Tokens {
        database: &services.database,
        settings: &settings,
    };
    let feed = tokens.of_user(&user).map_err(throwable)?;
    match Source::Form.text(request, "action")?.as_str() {
        "remove" => {
            if let Some(feed) = feed {
                services.database.remove(&feed).map_err(throwable)?;
            }
            return back();
        }
        "reset" => {
            let user = find(services, USER, user.id())?;
            let token = tokens.reset(&user, feed).map_err(throwable)?;
            let session = request.with_mut(Request::get_session).map_err(throwable)?;
            session
                .set(SESSION_NEW_TOKEN, token.into())
                .map_err(throwable)?;
        }
        "save" => {}
        // A form without a known button changes nothing.
        _ => return back(),
    }
    if settings.users_choose_comments()
        && let Some(feed) = tokens.of_user(&user).map_err(throwable)?
    {
        let includes = Source::Form.read(request, |form| is_on(form, "include_comments"));
        // Only a choice that is not that of the organization is stored.
        let choice = Some(includes).filter(|includes| *includes != settings.includes_comments());
        if comments_choice(&feed).map_err(throwable)? != choice {
            write(
                &feed,
                "includeComments",
                choice.map_or(Value::Null, Value::Bool),
            )
            .and_then(|()| services.database.store(&feed))
            .map_err(throwable)?;
        }
    }
    back()
}

/// The user of a feed, if the user can have one.
fn user_of(services: &Services, feed: &Object) -> Result<Option<User>, Thrown> {
    let Some(entity) = related(feed, "user")? else {
        return Ok(None);
    };
    let user = User::from_entity(&entity)?;
    let mut is_permitted = read(&entity, "enabled")?.is_truthy();
    for permission in PERMISSIONS {
        is_permitted = is_permitted && services.permissions.has(&user, permission)?;
    }
    Ok(is_permitted.then_some(user))
}

/// The first and the last day of a feed.
fn feed_days(user: &User) -> Result<[DateTimeImmutable; 2], Thrown> {
    let zone = DateTimeZone::new(user.timezone()).map_err(|error| thrown(&error))?;
    let today = DateTimeImmutable::new("today", Some(&zone)).map_err(|error| thrown(&error))?;
    Ok([modify(&today, "-60 days")?, modify(&today, "+365 days")?])
}

/// `feed($token)`.
fn feed(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let not_found = || throwable(HttpException::not_found(HttpArgs::default()));
    let token = arguments.get(1).and_then(Value::to_php_string);
    let token = token.unwrap_or_default();
    let settings = Settings(&services.configuration);
    let tokens = Tokens {
        database: &services.database,
        settings: &settings,
    };
    let feed = tokens.find_feed(&token.to_string_lossy());
    let feed = feed.map_err(throwable)?.ok_or_else(not_found)?;
    let user = user_of(services, &feed).map_err(throwable)?;
    let user = user.ok_or_else(not_found)?;
    let [begin, end] = feed_days(&user).map_err(throwable)?;
    let activities = in_range(&services.database, &[user.id()], [&begin, &end]);
    let choice = comments_choice(&feed).map_err(throwable)?;
    let builder = Builder {
        router: &services.router,
        user: &user,
        includes_comments: settings.includes_comments_for(choice),
    };
    let calendar = builder.build(&activities.map_err(throwable)?)?;
    let headers = [
        ("Content-Type", "text/calendar; charset=utf-8"),
        ("Content-Disposition", "inline; filename=\"planner.ics\""),
        ("Cache-Control", "private, no-store"),
        // The address is a secret: search engines and other pages must not
        // know it.
        ("X-Robots-Tag", "noindex"),
        ("Referrer-Policy", "no-referrer"),
    ];
    let headers = ResponseHeaderBag::new(headers).map_err(throwable)?;
    Response::new(Some(calendar.into_bytes()), 200, headers).map_err(throwable)
}
