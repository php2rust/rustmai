//! `Controller/WeekReportController.php`: the list with the weeks of all
//! users.

use std::cmp::Ordering;
use std::sync::Arc;

use kimai_rs::controller::data_table::{Columns, DataTable, SortBy};
use kimai_rs::controller::search::{handle_search, query_object};
use kimai_rs::controller::{locale, redirect_to_route, render, signed_in, url};
use kimai_rs::date_time_factory::modify;
use kimai_rs::error::throwable;
use kimai_rs::pagination::Pagination;
use kimai_rs::repository::query::Order;
use kimai_rs::search_term::SearchTerm;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::intl::zend_sort;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::compare;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

use super::{check_lead, with_tabs};
use crate::form::{ApprovalQuery, SEARCH_FORM};
use crate::people;
use crate::settings::{HIDE_APPROVED, SELF_APPROVE, Settings};
use crate::status::APPROVED;
use crate::week::{Week, Weeks, needs_work};
use crate::work::DAY;

const ROUTE: &str = "approval_bundle_to_approve";

/// `getToolbarForm($query)`.
fn search_form(
    services: &Services,
    request: &RequestHandle,
    query: &ApprovalQuery,
) -> Result<FormRef, Throwable> {
    let user = signed_in(services)?;
    let options = php_array![
        "method" => "GET",
        "action" => url(services, ROUTE, php_array!["page" => query.base.page])?,
        "timezone" => user.timezone(),
    ];
    let factory = services.form_factory(request, &user)?;
    let form = factory.create_named("", SEARCH_FORM, query.data(), options);
    form.map_err(throwable)
}

/// Tells if the filters of the user keep a week.
fn is_found(query: &ApprovalQuery, week: &Week) -> Result<bool, Thrown> {
    if !query.users.is_empty() && !query.users.contains(&week.user) {
        return Ok(false);
    }
    let range = query.range.as_ref();
    let range = range.and_then(|range| range.begin.as_ref().zip(range.end.as_ref()));
    if let Some((begin, end)) = range {
        let is_in = |day: &DateTimeImmutable| day >= begin && day <= end;
        if !is_in(&week.date) && !is_in(&modify(&week.date, "+6 days")?) {
            return Ok(false);
        }
    }
    if !query.statuses.is_empty() && !query.statuses.contains(&week.status) {
        return Ok(false);
    }
    let texts = [&week.name, &week.label, &week.status].map(|text| text.to_lowercase());
    let parts = query.base.search_term.iter().flat_map(SearchTerm::parts);
    let mut terms = parts.map(|part| part.term.to_lowercase());
    Ok(terms.all(|term| texts.iter().any(|text| text.contains(&term))))
}

/// `sortArrayByQuery()`. Two dates are never the same object in PHP, so the
/// order of two equal weeks comes from the sort function.
fn sort(weeks: &mut [Week], query: &ApprovalQuery) {
    let order_by = query.base.order_by.as_str();
    let fields = match order_by {
        "user" => ["user", "week", "status"],
        "status" => ["status", "user", "week"],
        _ => ["week", "user", "status"],
    };
    let by_text = |a: &str, b: &str| match compare(&a.into(), &b.into()) {
        // Two different texts, such as `1` and `1.0`, are not identical.
        Ordering::Equal if a != b => Ordering::Greater,
        ordering => ordering,
    };
    zend_sort(weeks, |a, b| {
        for field in fields {
            let ordering = match field {
                "user" => by_text(&a.name, &b.name),
                "status" => by_text(&a.status, &b.status),
                _ if a.date < b.date => Ordering::Less,
                _ => Ordering::Greater,
            };
            if ordering != Ordering::Equal {
                let is_reversed = field == order_by && query.base.order == Order::Descending;
                return if is_reversed {
                    ordering.reverse()
                } else {
                    ordering
                };
            }
        }
        Ordering::Equal
    });
}

/// The weeks before this one that need work, this week and the later weeks.
fn split(weeks: &[Week]) -> Result<[PhpArray; 3], Thrown> {
    let monday = modify(&DateTimeImmutable::now(), "next monday")?;
    let current = modify(&monday, "-2 week")?.format(DAY);
    let future = modify(&monday, "-1 week")?.format(DAY);
    let select = |is_selected: &dyn Fn(&Week) -> bool| {
        let weeks = weeks.iter().filter(|week| is_selected(week));
        PhpArray::list(weeks.map(|week| week.value().into()))
    };
    Ok([
        select(&|week| week.start < current && needs_work(week)),
        select(&|week| week.start >= current && week.start < future),
        select(&|week| week.start >= future),
    ])
}

fn columns() -> Columns {
    let mut columns = Columns::default();
    for name in ["user", "week", "status"] {
        columns.add_column(name, PhpArray::new());
    }
    columns.add("actions", "actions alwaysVisible", SortBy::Name);
    columns.fixed()
}

/// `toApprove($query)`.
pub(super) fn list(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check_lead(services)?;
    let user = signed_in(services)?;
    let mut query = ApprovalQuery::new();
    let form = search_form(services, request, &query)?;
    let Some(search) = handle_search(services, request, &user, &form, "ApprovalQuery")? else {
        return redirect_to_route(services, request, ROUTE);
    };
    if form.is_submitted() {
        query.apply(&form).map_err(throwable)?;
    }
    let settings = Settings::load(&services.database).map_err(throwable)?;
    let mut users = people::with_weeks(services, &settings, settings.text(SELF_APPROVE) == "1")?;
    let has_users = !users.is_empty();
    if !has_users {
        users.push(user);
    }
    let weeks = Weeks::new(&services.database, &settings, locale(request));
    let hides_approved = settings.is_on(HIDE_APPROVED, false);
    let mut found = Vec::new();
    for week in weeks.all(&users).map_err(throwable)? {
        let is_hidden = hides_approved && week.status == APPROVED;
        if !is_hidden && is_found(&query, &week).map_err(throwable)? {
            found.push(week);
        }
    }
    sort(&mut found, &query);
    let [past, current, future] = split(&found).map_err(throwable)?;
    let records = found.iter().map(|week| StdClass::object(week.value()));
    let records = records.filter_map(|week| week.as_object().cloned());
    let records: Vec<Object> = records.collect();
    let total = i64::try_from(records.len()).unwrap_or(i64::MAX);
    let filters = query.base.count_filter(&ApprovalQuery::default_base());
    let class = "KimaiPlugin\\ApprovalBundle\\Repository\\Query\\ApprovalQuery";
    let table = DataTable {
        name: "approval_all_entries".into(),
        query: query_object(class, &query.base, filters, &search),
        records,
        pagination: Pagination::new(total, total, 1),
        pagination_route: None,
        reload_events: "",
        search_form: Some(form),
        batch_form: None,
        columns: columns(),
    };
    let parameters = php_array![
        "current_tab" => "to_approve",
        "all_rows_datatable" => Value::new_object(table),
        "past_rows" => past,
        "current_rows" => current,
        "future_rows" => future,
        "warningNoUsers" => !has_users,
    ];
    let parameters = with_tabs(services, &settings, parameters)?;
    render(
        services,
        request,
        "@Approval/to_approve.html.twig",
        parameters,
    )
}
