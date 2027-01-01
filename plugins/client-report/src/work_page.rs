//! `Controller/WorkReportController.php` and `WorkReport/WorkReportPdf.php`:
//! the work report as a page and as a PDF.

use std::sync::Arc;

use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, locale, render, render_view_in, signed_in, url,
};
use kimai_rs::doctrine::entity::{read, read_text, related};
use kimai_rs::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, TAG, TEAM, USER};
use kimai_rs::error::throwable;
use kimai_rs::pdf;
use kimai_rs::services::Services;
use kimai_rs::user::display_name_of;
use php2rs_compatibility_tools::value::ops::compare;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::repository::{Order, find_each, find_named, find_visible};
use crate::request::{DAY, Failure, PERIODS, Parser, WorkQuery, ids};
use crate::share::{download, file_name};
use crate::work::{extend, rows};
use crate::{VIEW, branding, work};

const CLASS: &str = "KimaiPlugin\\ClientReportBundle\\Controller\\WorkReportController";
pub(crate) const ROUTE: &str = "work_report";
/// A table with more days than this needs a wide page.
const DAYS_OF_WEEK: i64 = 7;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, body: Body| action(services, CLASS, name, vec![], body);
    Class::new(CLASS)
        .with_method(method("index", index))
        .with_method(method("pdf", pdf))
}

/// `index()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, VIEW)?;
    let user = signed_in(services)?;
    let parser = Parser::new(services, request, &user)?;
    let (query, error) = match parser.parse(request) {
        Ok(query) => (query, Value::Null),
        Err(Failure::Request { message, .. }) => match parser.default_query() {
            Ok(query) => (query, message.into()),
            Err(Failure::Request { message, .. }) => {
                return Err(throwable(Thrown::new(
                    "LogicException",
                    message.as_str(),
                    0,
                )));
            }
            Err(Failure::Other(error)) => return Err(error),
        },
        Err(Failure::Other(error)) => return Err(error),
    };
    let report = work::build(&parser, &query)?;
    let sees_others = services.is_granted("view_other_timesheet")?;
    let is_billable = query.filters.is_billable;
    let parameters = php_array![
        "r" => report,
        "query" => php_array!["billable" => is_billable.map_or(Value::Null, Value::Bool)],
        "error" => error,
        "presets" => presets(services, &query)?,
        "pdf_params" => query.parameters().map_err(throwable)?,
        "see_others" => sees_others,
        "options" => options(&parser, sees_others)?,
        "selected" => selected(&query).map_err(throwable)?,
    ];
    render(
        services,
        request,
        "@ClientReport/work/index.html.twig",
        parameters,
    )
}

/// `presets($query)`: the links to the periods.
fn presets(services: &Services, query: &WorkQuery) -> Result<PhpArray, Throwable> {
    let filters = query.filter_parameters().map_err(throwable)?;
    let presets = PERIODS.iter().map(|period| {
        let mut parameters = php_array!["period" => *period];
        extend(&mut parameters, &filters);
        Ok(php_array![
            "key" => *period,
            "url" => url(services, ROUTE, parameters)?,
            "active" => query.period.as_deref() == Some(*period),
        ])
    });
    Ok(rows(presets.collect::<Result<Vec<_>, Throwable>>()?))
}

/// The entities in the order of their keys.
fn ordered(
    entities: Vec<Object>,
    key: impl Fn(&Object) -> Result<PhpArray, Thrown>,
) -> Result<Vec<Object>, Thrown> {
    let keyed = entities.into_iter().map(|entity| {
        let key = Value::Array(key(&entity)?);
        Ok((key, entity))
    });
    let mut keyed = keyed.collect::<Result<Vec<_>, Thrown>>()?;
    keyed.sort_by(|(key, _), (other, _)| compare(key, other));
    Ok(keyed.into_iter().map(|(_, entity)| entity).collect())
}

/// `sortedProjects()`: by the customer.
fn projects(services: &Services) -> Result<Vec<Object>, Thrown> {
    let projects = find_visible(&services.database, PROJECT, Order::Id)?;
    ordered(projects, |project| {
        let customer = related(project, "customer")?;
        let customer = customer.map(|customer| read_text(&customer, "name"));
        let customer = customer.transpose()?.unwrap_or_default();
        let name = read_text(project, "name")?;
        Ok(php_array![customer.to_lowercase(), name.to_lowercase()])
    })
}

/// The entities in the lists of the form.
fn options(parser: &Parser<'_>, sees_others: bool) -> Result<PhpArray, Throwable> {
    let services = parser.services;
    let database = &services.database;
    let (mut users, mut teams) = (Vec::new(), Vec::new());
    if sees_others {
        for user in find_each(database, USER).map_err(throwable)? {
            let subject = Value::Object(user.clone());
            if services.is_granted_on("access_user", &subject)? {
                users.push(user);
            }
        }
        teams = find_named(database, TEAM).map_err(throwable)?;
    }
    let list = |entities: Vec<Object>| PhpArray::list(entities.into_iter().map(Value::Object));
    let lists = || -> Result<PhpArray, Thrown> {
        // Persons who are active come first.
        let users = ordered(users, |user| {
            let is_disabled = !read(user, "enabled")?.is_truthy();
            Ok(php_array![
                is_disabled,
                display_name_of(user)?.to_lowercase()
            ])
        })?;
        let mut visible = Vec::new();
        for team in teams {
            if parser.can_see_team(&team)? {
                visible.push(team);
            }
        }
        Ok(php_array![
            "users" => list(users),
            "teams" => list(visible),
            "customers" => list(find_visible(database, CUSTOMER, Order::Name)?),
            "projects" => list(projects(services)?),
            "activities" => list(find_visible(database, ACTIVITY, Order::Name)?),
            "tags" => list(find_named(database, TAG)?),
        ])
    };
    lists().map_err(throwable)
}

/// `selectedIds($query)`.
fn selected(query: &WorkQuery) -> Result<PhpArray, Thrown> {
    let lists = query.filters.lists().into_iter().map(|(name, entities)| {
        let ids = ids(entities)?.into_iter();
        let ids: PhpArray = ids.map(|id| (Key::from(id), Value::from(true))).collect();
        Ok((name, Value::Array(ids)))
    });
    lists.collect()
}

/// `pdf($request)`.
fn pdf(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, VIEW)?;
    let user = signed_in(services)?;
    let parser = Parser::new(services, request, &user)?;
    match parser.parse(request) {
        Ok(query) => pdf_response(&parser, request, &query, &locale(request)),
        Err(Failure::Request { message, status }) => {
            let headers = [("Content-Type", "text/plain; charset=utf-8")];
            let headers = ResponseHeaderBag::new(headers).map_err(throwable)?;
            Response::new(Some(message), status, headers).map_err(throwable)
        }
        Err(Failure::Other(error)) => Err(error),
    }
}

/// `response($report, $locale)`.
pub(crate) fn pdf_response(
    parser: &Parser<'_>,
    request: &RequestHandle,
    query: &WorkQuery,
    language: &str,
) -> Result<Response, Throwable> {
    let parameters = php_array![
        "r" => work::build(parser, query)?,
        "branding" => branding::view(),
        "locale" => language,
    ];
    let template = "@ClientReport/work/report.pdf.twig";
    let page = render_view_in(parser.services, request, language, template, parameters)?;
    let options = pdf::Options {
        format: "A4".to_owned(),
        is_landscape: query.range.days() > DAYS_OF_WEEK,
        ..pdf::Options::default()
    };
    let who = match query.filters.users.as_slice() {
        [user] => read_text(user, "username").map_err(throwable)?,
        _ => "team".to_owned(),
    };
    let [begin, end] = [&query.range.begin, &query.range.end].map(|day| day.format(DAY));
    let name = file_name(&format!("work-report-{who}-{begin}-{end}"));
    download(&page, &options, &name)
}
