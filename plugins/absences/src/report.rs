//! `Controller/ReportController.php`: the absences of a team in a period.

use std::sync::Arc;

use kimai_rs::controller::{action, deny_access_unless_granted, render, signed_in};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::numeric::is_numeric;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_translation::php::csv::fputcsv;

use crate::model::{self, Kind, kind, label, labels};
use crate::page::{Source, Texts, days_of, year, zone_of};
use crate::people::People;
use crate::store::{DAY, absences_between, holidays_between};
use crate::summary::{Described, balance, by_type};
use crate::{REPORT, TEAM};

const CLASS: &str = "KimaiPlugin\\AbsencesBundle\\Controller\\ReportController";
const CSV_TITLES: [&str; 8] = [
    "absences.person",
    "date",
    "type",
    "absences.full_day",
    "hours",
    "absences.days",
    "comment",
    "absences.csv.source",
];

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "report", vec![], report))
        .with_method(action(services, CLASS, "export", vec![], export))
}

/// `filter($request, $me, $people)`: what the address selects.
struct Filter {
    days: [DateTimeImmutable; 2],
    year: i64,
    is_whole_year: bool,
    users: Vec<i64>,
    kinds: Vec<&'static Kind>,
    /// A translation key.
    error: Option<&'static str>,
}

/// `(array) ($query[$name] ?? [])`.
fn list_of(request: &RequestHandle, name: &str) -> Vec<Value> {
    match Source::Query.any(request, name) {
        Value::Null => Vec::new(),
        Value::Array(values) => values.values().cloned().collect(),
        value => vec![value],
    }
}

/// `is_numeric($id) ? (int) $id : 0`.
fn id_of(value: &Value) -> i64 {
    match value {
        Value::String(text) if is_numeric(text.as_bytes()) => to_int(value),
        _ => 0,
    }
}

impl Filter {
    fn of(request: &RequestHandle, me: &User, people: &People) -> Result<Self, Throwable> {
        let zone = zone_of(me)?;
        let year = year(request, me)?;
        let day = |text: &str| DateTimeImmutable::create_from_format("!Y-m-d", text, Some(&zone));
        let from = day(&Source::Query.text(request, "from")?);
        let to = day(&Source::Query.text(request, "to")?);
        let (period, error) = match (from, to) {
            (Ok(from), Ok(to)) if from > to => (None, Some("absences.error.range_order")),
            (Ok(from), Ok(to)) => (Some([from, to]), None),
            _ => (None, None),
        };
        let is_whole_year = period.is_none();
        let days = if let Some(period) = period {
            period
        } else {
            let wrong = |error| {
                throwable(Thrown::new(
                    "DateMalformedStringException",
                    format!("{error:?}"),
                    0,
                ))
            };
            let [first, last] = days_of(year);
            [day(&first).map_err(wrong)?, day(&last).map_err(wrong)?]
        };
        let users = list_of(request, "users").iter().map(id_of).collect();
        let kinds = list_of(request, "types");
        let kinds = kinds.iter().filter_map(|name| match name {
            Value::String(name) => kind(&name.to_string_lossy()),
            _ => None,
        });
        let mut filter = Self {
            days,
            year,
            is_whole_year,
            users,
            kinds: kinds.collect(),
            error,
        };
        // Nobody sees the absences of other teams.
        filter.users.retain(|id| people.get(*id).is_some());
        Ok(filter)
    }

    /// The first and the last day, as `Y-m-d`.
    fn span(&self) -> [String; 2] {
        [self.days[0].format(DAY), self.days[1].format(DAY)]
    }

    fn lists(&self) -> [(&'static str, PhpArray); 2] {
        let users = self.users.iter().map(|id| Value::Int(*id));
        let kinds = self.kinds.iter().map(|kind| Value::from(kind.name));
        [
            ("users", PhpArray::list(users)),
            ("types", PhpArray::list(kinds)),
        ]
    }

    fn value(&self) -> PhpArray {
        let [from, to] = &self.days;
        let mut value = php_array![
            "from" => DateTime::object(from.clone()),
            "to" => DateTime::object(to.clone()),
            "year" => self.year,
            "whole_year" => self.is_whole_year,
        ];
        for (name, list) in self.lists() {
            value.insert(name, list.into());
        }
        value.insert("error", self.error.map_or(Value::Null, Value::from));
        value
    }

    /// `query($filter)`: the address of the file.
    fn query(&self) -> PhpArray {
        let mut query = if self.is_whole_year {
            php_array!["year" => self.year]
        } else {
            let [from, to] = self.span();
            php_array!["from" => from, "to" => to]
        };
        for (name, list) in self.lists() {
            query.insert(name, list.into());
        }
        query
    }

    /// `rows($filter, $people)`, by the person and the date.
    fn rows(&self, services: &Services, people: &People) -> Result<Vec<Described>, Thrown> {
        let all = people.ids();
        let ids = if self.users.is_empty() {
            &all
        } else {
            &self.users
        };
        let absences = absences_between(&services.database, &self.span(), ids, &self.kinds)?;
        let mut rows = Vec::new();
        for absence in absences {
            if let Some(person) = people.get(absence.user) {
                rows.push(Described::new(absence, person)?);
            }
        }
        rows.sort_by(|row, other| {
            let by_person = row.person.cmp(&other.person);
            by_person.then_with(|| row.absence.date.cmp(&other.absence.date))
        });
        Ok(rows)
    }
}

/// The rights, and what both pages read.
fn read(
    services: &Services,
    request: &RequestHandle,
) -> Result<(People, Filter, Vec<Described>), Throwable> {
    deny_access_unless_granted(services, "view_reporting")?;
    deny_access_unless_granted(services, TEAM)?;
    let me = signed_in(services)?;
    let people = People::of(&services.database, &me).map_err(throwable)?;
    let filter = Filter::of(request, &me, &people)?;
    let rows = filter.rows(services, &people).map_err(throwable)?;
    Ok((people, filter, rows))
}

/// The sums of each person. Only a selected person can be without an absence.
fn summary(people: &People, filter: &Filter, rows: &[Described]) -> PhpArray {
    let all = people.ids();
    let ids = if filter.users.is_empty() {
        &all
    } else {
        &filter.users
    };
    let mut summary = Vec::new();
    for person in ids.iter().filter_map(|id| people.get(*id)) {
        let own: Vec<_> = rows
            .iter()
            .filter(|row| row.absence.user == person.id)
            .collect();
        if own.is_empty() && filter.users.is_empty() {
            continue;
        }
        let sum = |of: fn(&Described) -> f64| own.iter().fold(0.0, |sum, row| sum + of(row));
        let balance = filter
            .is_whole_year
            .then(|| balance(person, own.iter().copied()));
        summary.push(Value::from(php_array![
            "person" => Value::Object(person.entity.clone()),
            "by_type" => by_type(own.iter().copied()),
            "total_days" => model::days(sum(|row| row.days)),
            "total_hours" => model::hours(sum(|row| row.hours)),
            "balance" => balance.map_or(Value::Null, Value::from),
        ]));
    }
    PhpArray::list(summary)
}

/// `report($request)`.
fn report(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let (people, filter, rows) = read(services, request)?;
    let holidays = holidays_between(&services.database, &filter.span()).map_err(throwable)?;
    let parameters = php_array![
        "report_title" => REPORT.label,
        "filter" => filter.value(),
        "people" => people.value(),
        "types" => labels(),
        "summary" => summary(&people, &filter, &rows),
        "totals" => by_type(&rows),
        "rows" => PhpArray::list(rows.iter().map(Described::value)),
        "holiday_count" => i64::try_from(holidays.len()).unwrap_or(i64::MAX),
        "query" => filter.query(),
    ];
    render(services, request, "@Absences/report.html.twig", parameters)
}

/// `export($request)`: a file with commas.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let (_, filter, rows) = read(services, request)?;
    let texts = Texts::of(request);
    let line = |cells: Vec<String>| {
        let cells: Vec<_> = cells.into_iter().map(String::into_bytes).collect();
        fputcsv(&cells, b',', b'"', b"\n")
    };
    let titles: Result<Vec<_>, _> = CSV_TITLES.iter().map(|key| texts.text(key)).collect();
    let mut file = line(titles?);
    for row in rows {
        let is_full_day = row.absence.hours.is_none();
        let full_day = if is_full_day { "yes" } else { "no" };
        file.extend(line(vec![
            row.person.clone(),
            row.absence.date.clone(),
            texts.text(label(&row.absence.kind))?,
            texts.text(&format!("absences.csv.{full_day}"))?,
            model::plain(row.hours),
            model::plain(row.days),
            row.absence.comment.clone().unwrap_or_default(),
            texts.text(row.source_label())?,
        ]));
    }
    let [from, to] = filter.span();
    let name = format!("attachment; filename=\"absences_{from}_{to}.csv\"");
    let headers = [
        ("Content-Type", "text/csv; charset=utf-8"),
        ("Content-Disposition", name.as_str()),
    ];
    let headers = ResponseHeaderBag::new(headers).map_err(throwable)?;
    Response::new(Some(file), 200, headers).map_err(throwable)
}
