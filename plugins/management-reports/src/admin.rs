//! `Controller/AdminReportsController.php`: the work contracts and the
//! customers without new records.

use std::sync::Arc;

use kimai_rs::controller::{
    action, deny_access_unless_granted, locale, number_of, render, signed_in,
};
use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::ADMIN;
use crate::contracts::contracts;
use crate::inactive::{Inactive, inactive};
use crate::text::{cell, csv, hours, translated, weekdays};

const CLASS: &str = "KimaiPlugin\\ManagementReportsBundle\\Controller\\AdminReportsController";
const INACTIVE_DAYS: [i64; 4] = [30, 60, 90, 180];
const DEFAULT_INACTIVE_DAYS: i64 = 60;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "contracts", vec![], contract_page))
        .with_method(action(
            services,
            CLASS,
            "contractsExport",
            vec![],
            contract_file,
        ))
        .with_method(action(
            services,
            CLASS,
            "inactiveCustomers",
            vec![],
            customer_page,
        ))
        .with_method(action(
            services,
            CLASS,
            "inactiveCustomersExport",
            vec![],
            customer_file,
        ))
}

/// The attributes `#[IsGranted]` of the class.
fn check(services: &Services) -> Result<(), Throwable> {
    deny_access_unless_granted(services, "view_reporting")?;
    deny_access_unless_granted(services, ADMIN)
}

/// `contracts($request)`.
fn contract_page(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check(services)?;
    let rows = contracts(&services.database).map_err(throwable)?;
    let days = weekdays(&locale(request), "EEE").map_err(throwable)?;
    let warnings = rows.iter().filter(|row| row.warning.is_some()).count();
    let parameters = php_array![
        "report_title" => "management_reports.contracts.title",
        "rows" => PhpArray::list(rows.iter().map(|row| row.value().into())),
        "days" => PhpArray::list(days.into_iter().map(Value::from)),
        "warnings" => i64::try_from(warnings).unwrap_or(i64::MAX),
    ];
    let template = "@ManagementReports/contracts.html.twig";
    render(services, request, template, parameters)
}

/// `contractsExport($request)`.
fn contract_file(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check(services)?;
    let [user, email, week, kind, warning] = translated(
        locale(request),
        [
            "user",
            "email",
            "management_reports.contracts.weekly_hours",
            "management_reports.contracts.contract_type",
            "management_reports.contracts.warning",
        ],
    )?;
    let mut titles = vec![user, email];
    titles.extend(weekdays(&locale(request), "EEEE").map_err(throwable)?);
    titles.extend([week, kind, warning]);

    let mut rows = Vec::new();
    for contract in contracts(&services.database).map_err(throwable)? {
        let texts = [&contract.kind, contract.warning.unwrap_or_default()];
        let texts = translated(locale(request), texts)?;
        let mut row = vec![contract.name, contract.email.unwrap_or_default()];
        row.extend(contract.days.map(|day| cell(hours(day))));
        row.push(cell(hours(contract.week)));
        row.extend(texts);
        rows.push(row);
    }
    csv("kimai_work_contracts.csv", titles, rows)
}

/// The number of days that the request has, and the customers.
fn customers(
    services: &Services,
    request: &RequestHandle,
) -> Result<(i64, Vec<Inactive>), Throwable> {
    check(services)?;
    let days = request.with(|request| number_of(request.query(), "days"))?;
    let days = if INACTIVE_DAYS.contains(&days) {
        days
    } else {
        DEFAULT_INACTIVE_DAYS
    };
    let dates = DateTimeFactory::for_user(&signed_in(services)?).map_err(throwable)?;
    let today = dates.date("today").map_err(throwable)?;
    let customers = inactive(&services.database, &today, days).map_err(throwable)?;
    Ok((days, customers))
}

/// `inactiveCustomers($request)`.
fn customer_page(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let (days, customers) = customers(services, request)?;
    let parameters = php_array![
        "report_title" => "management_reports.inactive_customers.title",
        "rows" => PhpArray::list(customers.iter().map(|row| row.value().into())),
        "days" => days,
        "day_options" => PhpArray::list(INACTIVE_DAYS.map(Value::Int)),
    ];
    let template = "@ManagementReports/inactive_customers.html.twig";
    render(services, request, template, parameters)
}

/// `inactiveCustomersExport($request)`.
fn customer_file(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let (days, customers) = customers(services, request)?;
    let [never, titles @ ..] = translated(
        locale(request),
        [
            "management_reports.inactive_customers.never",
            "customer",
            "last_record",
            "management_reports.inactive_customers.days_without_hours",
        ],
    )?;
    let rows = customers.into_iter().map(|customer| {
        let day = customer.day().unwrap_or_else(|| never.clone());
        let days = customer.last.map(|(_, days)| days.to_string());
        vec![customer.name, day, days.unwrap_or_default()]
    });
    let name = format!("kimai_inactive_customers_{days}d.csv");
    csv(&name, titles.to_vec(), rows)
}
