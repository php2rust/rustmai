//! `src/Controller/ContractController.php`: the working times of a user in a
//! year, compared with the contract.

use std::sync::Arc;

use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_form::form_view::view_object as form_view;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::exception::Error as SecurityError;

use super::calendar::Profile;
use super::entity_pages::signed_in;
use super::page_setup::PageSetup;
use super::reporting::{Values, sent_form};
use super::timesheet_form::find;
use super::{action, deny_access_unless_granted, render};
use crate::date_time_factory::{DateTimeFactory, modify};
use crate::doctrine::mapping::USER;
use crate::error::throwable;
use crate::form::reporting::CONTRACT_BY_USER_FORM;
use crate::plugin::{self, DetailsPage, plugins};
use crate::services::Services;
use crate::twig::object::view_object;
use crate::user::User;
use crate::working_time::mode::{NONE, calculator_for};
use crate::working_time::summary;
use crate::working_time::year::Year;

const CLASS: &str = "App\\Controller\\ContractController";

pub(super) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "__invoke", vec![], show))
}

/// The time that the user has to work on each day of this week.
fn week(user: &User, dates: &DateTimeFactory) -> Result<PhpArray, Thrown> {
    let calculator = calculator_for(user);
    let now = dates.date("now")?;
    let (mut day, end) = (dates.start_of_week(&now)?, dates.end_of_week(&now)?);
    let mut days = Vec::new();
    while day < end {
        let hours = calculator
            .is_work_day(&day)
            .then(|| calculator.work_hours(&day));
        days.push(Value::from(php_array![
            "date" => DateTime::object(day.clone()),
            "duration" => hours.map_or(Value::Null, Value::Int),
        ]));
        day = modify(&day, "+1 day")?;
    }
    Ok(PhpArray::list(days))
}

/// The first moment of the year of a date for a user, who can have another
/// time zone than the date.
fn start_of_year(user: &User, date: &DateTimeImmutable) -> Result<DateTimeImmutable, Thrown> {
    let zone = DateTimeZone::new(user.timezone()).map_err(|error| thrown(&error))?;
    let date = DateTimeImmutable::new(&date.format("Y-01-01 00:00:00"), Some(&zone));
    date.map_err(|error| thrown(&error))
}

/// `__invoke()`.
fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_REMEMBERED")?;
    let current = signed_in(services)?;
    let dates = DateTimeFactory::for_user(&current).map_err(throwable)?;
    let default_date = dates.start_of_year().map_err(throwable)?;
    let now = dates.date("now").map_err(throwable)?;

    let entity = Value::Object(find(services, USER, current.id())?);
    let values = Values::new(default_date.clone(), entity);
    let options = php_array!["include_user" => services.is_granted("hours_other_profile")?];
    let form = sent_form(services, request, CONTRACT_BY_USER_FORM, &values, options)?;
    let profile = Profile::of(services, &values.get("user"))?;
    if !services.is_granted_on("hours", &profile.value)? {
        let message = "Cannot access user contract settings";
        return Err(throwable(SecurityError::access_denied(message)));
    }

    let user = &profile.user;
    let date = date_of(&values.get("date")).unwrap_or(default_date);
    let date = start_of_year(user, &date).map_err(throwable)?;
    let year = Year::load(&services.database, user, &date, &now).map_err(throwable)?;
    let view = form.create_view(None).map_err(throwable)?;
    let payload = php_array![
        "profile" => profile.value.clone(),
        "year" => DateTime::object(date),
    ];
    let page = PageSetup::new("work_times")
        .with_help("contract.html")
        .with_entity_actions("contract", "index", payload)
        .with_pagination_form(form_view(&view));

    let mut summaries = Vec::new();
    for plugin in plugins() {
        let added = plugin.year_summaries(&services.database, user, &year, &now);
        summaries.extend(added.map_err(throwable)?);
    }

    let has_contract = user.contract_mode() != NONE;
    let days = if has_contract {
        week(user, &dates).map_err(throwable)?
    } else {
        PhpArray::new()
    };
    let boxes = view_object(
        "App\\WorkingTime\\Model\\BoxConfiguration",
        [
            ("isDecimal", false.into()),
            ("isCollapsed", (!summaries.is_empty()).into()),
        ],
    );
    let parameters = php_array![
        "days" => days,
        "withWorkHourConfiguration" => has_contract,
        "box_configuration" => boxes,
        "page_setup" => page.value(),
        "decimal" => false,
        "summaries" => summary::value(&summaries, &year.date).map_err(throwable)?,
        "boxes" => plugin::boxes(&DetailsPage::Contract(&year)),
        "year" => year.value(&profile.value, &now),
        "now" => DateTime::object(now),
        "user" => profile.value,
    ];
    render(services, request, "contract/status.html.twig", parameters)
}
