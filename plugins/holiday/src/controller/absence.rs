//! `Controller/AbsenceController.php`: the list of the absences, its file and
//! the address of the calendar.

use std::collections::HashMap;
use std::sync::Arc;

use kimai_rs::controller::action;
use kimai_rs::controller::data_table::{Columns, DataTable, SortBy};
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::search::{Search, query_object};
use kimai_rs::error::throwable;
use kimai_rs::form::user::USER_TYPE;
use kimai_rs::pagination::Pagination;
use kimai_rs::repository::query::{BaseQuery, Order};
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::value::html::htmlspecialchars;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_routing::url_generator::ReferenceType;

use super::{absence_form, decision, numbers, year};
use crate::access::require;
use crate::contract::Contract;
use crate::ics;
use crate::model::{Absence, Kind, Status, current_year, today};
use crate::page::{After, Page, RELOAD, Target, form_view, setup};
use crate::settings::Settings;
use crate::vacation::Vacation;

const CLASS: &str = "KimaiPlugin\\HolidayBundle\\Controller\\AbsenceController";
pub(super) const PERMISSION: &str = "absence";
pub(super) const ROUTE: &str = "holiday_absence";
pub(super) const HELP: &str =
    "https://github.com/shrippen/kimai-holiday-bundle/blob/main/README.md#absences";
const HELP_CALENDAR: &str =
    "https://github.com/shrippen/kimai-holiday-bundle/blob/main/README.md#personal-calendar-ics";
const CALENDAR_TOKEN: &str = "holiday_ics_regenerate";
/// The bytes at the start of a file with UTF-8.
const MARK: &str = "\u{feff}";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, parameters: &[&str], body| numbers(services, CLASS, name, parameters, body);
    let name = vec![Parameter::new("action").typed("string")];
    Class::new(CLASS)
        .with_method(method("index", &["year"], index))
        .with_method(method("ics", &[], calendar))
        .with_method(method("regenerateIcs", &[], regenerate))
        .with_method(method("export", &["year"], export))
        .with_method(method("create", &[], absence_form::create))
        .with_method(method("edit", &["id"], absence_form::edit))
        .with_method(method("delete", &["id"], absence_form::delete))
        .with_method(method("bulkApprove", &[], decision::approve_all))
        .with_method(method("bulkReject", &[], decision::reject_all))
        .with_method(method("approve", &["id"], decision::approve))
        .with_method(method("reject", &["id"], decision::reject))
        .with_method(action(services, CLASS, "reopen", name, decision::reopen))
}

/// The list of a year.
pub(super) fn list(page: &Page<'_>, year: i64, user: i64) -> Target {
    let values = php_array!["year" => year, "user" => page.access.parameter(user)];
    Target::new(ROUTE, values)
}

/// What the page shows of the absences.
#[derive(Default)]
struct Summary {
    days: HashMap<i64, f64>,
    requested: f64,
    sick: f64,
    has_requested: bool,
}

impl Summary {
    fn new(contract: &Contract<'_>, absences: &[Absence], year: i64) -> Result<Self, Throwable> {
        let mut summary = Self::default();
        for absence in absences {
            let days = contract
                .count_days(absence, year, None)
                .map_err(throwable)?;
            summary.days.extend(absence.id.map(|id| (id, days)));
            match (absence.status, absence.kind) {
                (Status::Requested, kind) => {
                    summary.has_requested = true;
                    if kind == Kind::Vacation {
                        summary.requested += days;
                    }
                }
                (Status::Approved, Kind::Sickness) => summary.sick += days,
                _ => {}
            }
        }
        Ok(summary)
    }
}

fn columns(page: &Page<'_>, is_selectable: bool) -> Result<Columns, Throwable> {
    let mut columns = Columns::default().with_loose_titles();
    if is_selectable {
        let none = PhpArray::new();
        let title = page.trans_in("kpu.bulk.select_all", &none, Some("kpu"))?;
        let title = htmlspecialchars(title.as_bytes());
        let title = String::from_utf8_lossy(&title);
        let field = format!(
            "<input type=\"checkbox\" class=\"form-check-input m-0 align-middle kpu-select-all\" \
             data-kpu-form=\"holiday-absence-bulk\" aria-label=\"{title}\" title=\"{title}\">"
        );
        let select = php_array![
            "class" => "alwaysVisible multiCheckbox w-min",
            "orderBy" => false,
            "title" => false,
            "html_after" => field,
        ];
        columns.add_column("select", select);
    }
    for (name, class, title) in [
        ("type", "d-none d-md-table-cell", "holiday.absence.type"),
        ("period", "alwaysVisible", "holiday.absence.period"),
        ("days", "text-end w-min", "holiday.absence.days"),
        (
            "half_day",
            "d-none d-lg-table-cell text-center w-min",
            "holiday.absence.half_day",
        ),
        ("comment", "d-none d-xl-table-cell", "comment"),
        ("status", "w-min", "status"),
    ] {
        let column = php_array!["class" => class, "orderBy" => false, "title" => title];
        columns.add_column(name, column);
    }
    columns.add("actions", "actions alwaysVisible", SortBy::Name);
    Ok(columns)
}

fn table(absences: &[Absence], columns: Columns) -> Result<Value, Throwable> {
    let mut records = Vec::new();
    for absence in absences {
        let values = absence.value(Value::Null).map_err(throwable)?;
        let values = values.as_array().cloned().unwrap_or_default();
        records.extend(StdClass::object(values).as_object().cloned());
    }
    let total = i64::try_from(records.len()).unwrap_or(i64::MAX);
    let query = BaseQuery::new("id", Order::Ascending);
    let table = DataTable {
        name: "holiday_absences".into(),
        query: query_object(
            "App\\Repository\\Query\\BaseQuery",
            &query,
            0,
            &Search::default(),
        ),
        records,
        pagination: Pagination::new(total, total.max(10), 1),
        pagination_route: None,
        reload_events: "",
        search_form: None,
        batch_form: None,
        columns,
    };
    Ok(Value::new_object(table))
}

/// `createUserForm($user, $year)`.
fn user_form(page: &Page<'_>, user: i64, year: i64) -> Result<Value, Throwable> {
    if !page.access.can_list_others()? {
        return Ok(Value::Null);
    }
    let action = page.url(ROUTE, php_array!["year" => year])?;
    let user = crate::access::entity(page.services(), user).map_err(throwable)?;
    let user = user.map_or(Value::Null, Value::Object);
    let field = php_array!["label" => false, "required" => true];
    page.choice_form(action, USER_TYPE, field, ("user", user))
}

/// The links to the other years.
fn period(page: &Page<'_>, year: i64, user: i64) -> Result<PhpArray, Throwable> {
    let link = |year| {
        let target = list(page, year, user);
        page.url(target.route, target.values)
    };
    let today = current_year();
    Ok(php_array![
        "prev" => link(year - 1)?,
        "next" => link(year + 1)?,
        "today" => if year == today { Value::Null } else { link(today)? },
    ])
}

/// `index($year)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, PERMISSION)?;
    let year = year(arguments);
    let user = page.access.target(request)?;
    let id = user.id();
    let (store, settings) = (page.store(), Settings::load(&services.database));
    let settings = settings.map_err(throwable)?;
    let absences = store.absences_of_year(id, year).map_err(throwable)?;
    let contract = Contract::new(store, &user).map_err(throwable)?;
    let account = Vacation {
        store,
        settings: &settings,
        contract: &contract,
        user: id,
    };
    let account = account.of_year(year, &today()).map_err(throwable)?;
    let summary = Summary::new(&contract, &absences, year)?;
    let has_calendar = page.access.can_manage_calendar(id)?;
    if page.access.is_own(id) && has_calendar {
        ics::token_of(store, id).map_err(throwable)?;
    }
    let is_selectable = page.access.can_approve(id)? && summary.has_requested;
    let can_create = page.access.can_edit(id)?;
    let table = table(&absences, columns(&page, is_selectable)?)?;
    let actions = php_array![
        "user" => id,
        "year" => year,
        "can_create" => can_create,
        "can_ics" => has_calendar,
    ];
    let title = page.trans("holiday.page.absence", &php_array!["%year%" => year])?;
    let setup = PageSetup::new(title)
        .with_entity_actions("holiday_absences", "index", actions.into())
        .with_help(HELP);
    let days = summary.days.into_iter();
    let days = days.map(|(id, days)| (Key::Int(id), days.into()));
    let parameters = php_array![
        "page_setup" => setup.value(),
        "dataTable" => table,
        "year" => year,
        "target_user" => page.access.value(id)?,
        "user_param" => page.access.parameter(id),
        "user_form" => user_form(&page, id, year)?,
        "absence_days" => days.collect::<PhpArray>(),
        "can_create" => can_create,
        "update_hint" => php_array![
            "version" => env!("CARGO_PKG_VERSION"),
            "enabled" => settings.checks_updates(),
        ],
        "bulk_enabled" => is_selectable,
        "kpi" => php_array![
            "taken" => account.used,
            "requested" => summary.requested,
            "sick" => summary.sick,
        ],
        "account" => account.value().map_err(throwable)?,
        "period" => period(&page, year, id)?,
    ];
    page.render("absence/index", parameters)
}

/// The user of the address, whose calendar the signed-in user can change.
fn calendar_user(page: &Page<'_>) -> Result<User, Throwable> {
    let user = page.access.target(page.request)?;
    require(page.access.can_manage_calendar(user.id())?)?;
    Ok(user)
}

/// `ics()`: the address of the calendar.
fn calendar(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, PERMISSION)?;
    let user = calendar_user(&page)?.id();
    let store = page.store();
    let token = if page.access.is_own(user) {
        ics::token_of(store, user).map(Some)
    } else {
        store.token(user)
    };
    let address = |token: String| {
        let values = php_array!["token" => token];
        let kind = ReferenceType::AbsoluteUrl;
        services.router.generate(b"holiday_user_ics", values, kind)
    };
    let address = token.map_err(throwable)?.map(address).transpose();
    let year = page.year()?;
    let values = php_array!["user" => page.access.parameter(user), "year" => year];
    let action = page.url("holiday_absence_ics_regenerate", values)?;
    let form = page.plain_form(CALENDAR_TOKEN, action, RELOAD)?;
    let back = list(&page, year, user);
    let parameters = php_array![
        "page_setup" => setup("holiday.absence.ics.title", HELP_CALENDAR),
        "form" => form_view(&form)?,
        "ics_url" => address.map_err(throwable)?.map_or(Value::Null, Value::from),
        "target_user" => page.access.value(user)?,
        "back" => page.url(back.route, back.values)?,
    ];
    page.render("absence/ics", parameters)
}

/// `regenerateIcs()`.
fn regenerate(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, PERMISSION)?;
    page.check_token(CALENDAR_TOKEN)?;
    let user = calendar_user(&page)?.id();
    ics::new_token(page.store(), user).map_err(throwable)?;
    page.flash_result(&page.message("holiday.absence.ics.regenerated")?)?;
    page.done(list(&page, page.year()?, user), After::Stay)
}

/// `csvLine($fields)`. A program for tables must not calculate a field.
fn line(fields: &[String]) -> String {
    let fields = fields.iter().map(|field| {
        let is_formula = field.starts_with(['=', '+', '-', '@', '\t', '\r']);
        let mark = if is_formula { "'" } else { "" };
        format!("\"{mark}{}\"", field.replace('"', "\"\""))
    });
    fields.collect::<Vec<_>>().join(",") + "\n"
}

/// `export($year)`: a file with the absences of a year.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, PERMISSION)?;
    let year = year(arguments);
    let user = page.access.target(request)?;
    let store = page.store();
    let absences = store.absences_of_year(user.id(), year).map_err(throwable)?;
    let contract = Contract::new(store, &user).map_err(throwable)?;
    let titles = [
        "user",
        "holiday.absence.type",
        "status",
        "holiday.absence.start",
        "holiday.absence.end",
        "holiday.absence.days",
        "holiday.absence.half_day",
        "holiday.absence.duration",
        "comment",
    ];
    let titles = titles.map(|title| page.text(title));
    let titles = titles.into_iter().collect::<Result<Vec<_>, _>>()?;
    let mut file = MARK.to_owned() + &line(&titles);
    for absence in absences {
        let days = contract.count_days(&absence, year, None);
        let duration = absence.duration.map(hours);
        let status = match absence.status {
            Status::New => "open",
            status => status.name(),
        };
        let status = format!("kpu.status.{status}");
        let is_half_day = if absence.is_half_day { "yes" } else { "no" };
        file += &line(&[
            user.display_name().to_owned(),
            page.text(&absence.kind.label())?,
            page.trans_in(&status, &PhpArray::new(), Some("kpu"))?,
            absence.start,
            absence.end,
            page.amount(days.map_err(throwable)?)?,
            page.text(is_half_day)?,
            duration.map_or(Ok(String::new()), |hours| page.amount(hours))?,
            absence.comment.unwrap_or_default(),
        ]);
    }
    let name = format!("attachment; filename=\"absences-{year}.csv\"");
    let headers = [
        ("Content-Type", "text/csv; charset=UTF-8"),
        ("Content-Disposition", name.as_str()),
    ];
    let headers = ResponseHeaderBag::new(headers).map_err(throwable)?;
    Response::new(Some(file), 200, headers).map_err(throwable)
}

/// The hours of a number of seconds.
#[expect(
    clippy::cast_precision_loss,
    reason = "PHP also divides the seconds as a float"
)]
pub(super) fn hours(seconds: i64) -> f64 {
    seconds as f64 / 3600.0
}
