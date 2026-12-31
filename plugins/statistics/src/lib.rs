//! A port of [`StatisticsBundle`](https://github.com/backoffice-plus/kimai-statistics-bundle).
//!
//! `/api/statistics` gives the times of each day, activity and user.

mod repository;

use std::sync::Arc;

use kimai_rs::api;
use kimai_rs::api::details::user_of_list;
use kimai_rs::api::parameters::{Parameters, Rule};
use kimai_rs::controller::entity_pages::signed_in;
use kimai_rs::controller::{action, deny_access_unless_granted};
use kimai_rs::date_time_factory::{DateTimeFactory, year_of};
use kimai_rs::doctrine::entity::id_of;
use kimai_rs::error::throwable;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::repository::query::UserQuery;
use kimai_rs::repository::user;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

const CLASS: &str = "KimaiPlugin\\StatisticsBundle\\Controller\\StatisticsController";

/// The first and the last moment that the client asks for, or those of this
/// year.
fn period(
    request: &RequestHandle,
    dates: &DateTimeFactory,
) -> Result<[DateTimeImmutable; 2], Throwable> {
    let parameters = Parameters::of_query(request);
    let year = dates.date("now").and_then(|now| year_of(&now));
    let mut period = year.map_err(throwable)?;
    for (date, name) in period.iter_mut().zip(["begin", "end"]) {
        let text = parameters.text(name, Rule::DateTime)?;
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            *date = dates.date(&text).map_err(throwable)?;
        }
    }
    Ok(period)
}

/// The users whose times are in the answer, or nothing for all users.
fn users(services: &Services, current: &User) -> Result<Option<Vec<Object>>, Throwable> {
    if services.is_granted("view_all_data")? {
        return Ok(None);
    }
    let manager = services.database.manager().map_err(throwable)?;
    if services.is_granted("export_other_timesheet")? {
        let viewer = services.viewer(current)?;
        let teams = viewer.team_ids();
        let mut query = UserQuery::new(viewer);
        query.teams = teams;
        query.is_system_account = Some(false);
        return user::find_all(manager, &query).map(Some).map_err(throwable);
    }
    if services.is_granted("export_own_timesheet")? {
        let user = user::find_by_identifier(manager, current.username()).map_err(throwable)?;
        return Ok(Some(user.into_iter().collect()));
    }
    Ok(Some(Vec::new()))
}

/// `getAction($paramFetcher)`.
fn statistics(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_REMEMBERED")?;
    let user = signed_in(services)?;
    let dates = DateTimeFactory::for_user(&user).map_err(throwable)?;
    let [begin, end] = period(request, &dates)?;
    let users = users(services, &user)?;
    let ids = users.iter().flatten().map(id_of);
    let ids: Vec<i64> = ids
        .filter_map(Result::transpose)
        .collect::<Result<_, _>>()
        .map_err(throwable)?;
    let manager = services.database.manager().map_err(throwable)?;
    let rows = repository::days(manager, &begin, &end, users.is_some().then_some(&*ids))
        .map_err(throwable)?;
    let users = users.map(|users| {
        users
            .iter()
            .map(user_of_list)
            .collect::<Result<Vec<_>, _>>()
    });
    let users = users.transpose().map_err(throwable)?;
    let answer = php_array![
        "users" => users.map_or(Value::Null, |users| PhpArray::list(users).into()),
        "statistics" => rows,
    ];
    api::response(&answer.into())
}

/// The plugin.
pub struct Statistics;

impl Plugin for Statistics {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "StatisticsBundle",
            name: "StatisticsBundle",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        let action = action(services, CLASS, "getAction", vec![], statistics);
        vec![Class::new(CLASS).with_method(action)]
    }
}
