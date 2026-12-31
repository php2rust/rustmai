//! What the controllers have in common.

use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::doctrine::entity::text;
use kimai_rs::doctrine::mapping::PROJECT;
use kimai_rs::error::throwable;
use kimai_rs::repository::find_by_ids;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use symfony_http_foundation::input_bag::InputBag;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use crate::month::Month;

pub(crate) fn not_found() -> Throwable {
    HttpException::not_found(HttpArgs::message("Not Found")).throwable()
}

/// The project of the address.
pub(crate) fn project(services: &Services, arguments: &[Value]) -> Result<Object, Throwable> {
    let id = arguments.get(1).map_or(0, to_int);
    let manager = services.database.manager().map_err(throwable)?;
    let projects = find_by_ids(manager, PROJECT, &[id], &[]).map_err(throwable)?;
    projects.into_iter().next().ok_or_else(not_found)
}

/// `(string) $bag->get($name)`: it refuses a list.
pub(crate) fn text_of(bag: &InputBag, name: &str) -> Result<String, Throwable> {
    let value = bag.get(name, Value::Null).map_err(throwable)?;
    Ok(text(&value).unwrap_or_default())
}

/// The month of a date.
pub(crate) fn month_of(date: &DateTimeImmutable) -> Result<Month, Thrown> {
    let month = Month::read(&date.format("Y-m"));
    month.ok_or_else(|| Thrown::new("RangeException", "The date is out of range.", 0))
}

/// The month in which a user is now.
pub(crate) fn current_month(user: &User) -> Result<Month, Thrown> {
    month_of(&DateTimeFactory::for_user(user)?.date("now")?)
}
