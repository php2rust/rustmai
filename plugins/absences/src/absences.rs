//! `Controller/AbsencesController.php`: the absences of a user, and those of a
//! team.

use std::sync::Arc;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{action, deny_access_unless_granted, flash, render, signed_in};
use kimai_rs::date_time_factory::modify;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::model::{self, HOLIDAY_STYLE, initials, label, labels, style};
use crate::page::{Source, Texts, day_of, days_of, has_token, redirect, year, zone_of};
use crate::people::{People, Person};
use crate::store::{
    self, Absence, BLANKS, DAY, Holiday, Range, Reason, absences_between, holidays_between,
};
use crate::summary::{balance, by_type, date, date_value, describe};
use crate::{MINE, OWN, TEAM};

const CLASS: &str = "KimaiPlugin\\AbsencesBundle\\Controller\\AbsencesController";
const MONTH: &str = "Y-m";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let id = vec![Parameter::new("id").typed("int")];
    Class::new(CLASS)
        .with_method(action(services, CLASS, "mine", vec![], mine))
        .with_method(action(services, CLASS, "team", vec![], team))
        .with_method(action(services, CLASS, "save", vec![], save))
        .with_method(action(services, CLASS, "delete", id, delete))
}

/// `mine($request)`.
fn mine(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, OWN)?;
    let me = signed_in(services)?;
    let year = year(request, &me)?;
    let person = Person::find(&services.database, me.id()).map_err(throwable)?;
    let page = PageSetup::new("absences.mine.title").with_actions(MINE);
    let mut parameters = php_array![
        "page_setup" => page.value(),
        "year" => year,
        "target" => Value::Object(person.entity.clone()),
        "back" => "mine",
    ];
    add_person(services, &person, year, &mut parameters).map_err(throwable)?;
    render(services, request, "@Absences/mine.html.twig", parameters)
}

/// The first day of the month in the address, or of the current one.
fn month_of(request: &RequestHandle, zone: &DateTimeZone) -> Result<DateTimeImmutable, Throwable> {
    let month = Source::Query.text(request, "month")?;
    let month = DateTimeImmutable::create_from_format("!Y-m", &month, Some(zone));
    let month = month.unwrap_or_else(|_| DateTimeImmutable::now().set_timezone(zone));
    modify(&month, "first day of this month midnight").map_err(throwable)
}

/// `team($request)`.
fn team(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, OWN)?;
    deny_access_unless_granted(services, TEAM)?;
    let me = signed_in(services)?;
    let people = People::of(&services.database, &me).map_err(throwable)?;
    let year = year(request, &me)?;
    let target = people.get(Source::Query.number(request, "user")?);
    let target = target.or_else(|| people.first());
    let month = month_of(request, &zone_of(&me)?)?;
    let texts = Texts::of(request);
    let page = PageSetup::new("absences.team.title").with_actions(TEAM);
    let user = target.map_or(Value::Null, |person| Value::Object(person.entity.clone()));
    let other = |step| modify(&month, step).map(|month| month.format(MONTH));
    let mut parameters = php_array![
        "page_setup" => page.value(),
        "year" => year,
        "target" => user,
        "people" => people.value(),
        "back" => "team",
        "grid" => grid(services, &people, &month, &texts)?,
        "month" => month.format(MONTH),
        "month_date" => DateTime::object(month.clone()),
        "prev_month" => other("-1 month").map_err(throwable)?,
        "next_month" => other("+1 month").map_err(throwable)?,
    ];
    if let Some(person) = target {
        add_person(services, person, year, &mut parameters).map_err(throwable)?;
    }
    render(services, request, "@Absences/team.html.twig", parameters)
}

/// `personData($person, $year)`: the absences and the holidays of a year.
fn add_person(
    services: &Services,
    person: &Person,
    year: i64,
    parameters: &mut PhpArray,
) -> Result<(), Thrown> {
    let days = days_of(year);
    let absences = absences_between(&services.database, &days, &[person.id], &[])?;
    let mut rows = describe(absences, person)?;
    rows.sort_by(|row, other| {
        let (row, other) = (&row.absence, &other.absence);
        let by_date = other.date.cmp(&row.date);
        by_date.then_with(|| row.kind.cmp(&other.kind))
    });
    let today = DateTimeImmutable::now().set_timezone(&person.timezone()?);
    let today = today.format(DAY);
    let holidays = holidays_between(&services.database, &days)?;
    let holidays: Result<Vec<_>, Thrown> = holidays
        .iter()
        .map(|holiday| {
            Ok(Value::from(php_array![
                "day" => date_value(&holiday.date)?,
                "name" => holiday.name.as_str(),
                "half_day" => holiday.is_half_day,
                "past" => holiday.date < today,
            ]))
        })
        .collect();
    let rows_value = PhpArray::list(rows.iter().map(super::summary::Described::value));
    parameters.insert("rows", rows_value.into());
    parameters.insert("by_type", by_type(&rows).into());
    parameters.insert("balance", balance(person, &rows).into());
    parameters.insert("holidays", PhpArray::list(holidays?).into());
    parameters.insert("types", labels().into());
    parameters.insert("today", today.into());
    Ok(())
}

/// A day of the table for a month.
struct Day {
    /// `Y-m-d`.
    key: String,
    date: DateTimeImmutable,
    is_weekend: bool,
    holiday: Option<Holiday>,
}

impl Day {
    fn value(&self) -> Value {
        let holiday = self.holiday.as_ref().map(Holiday::value);
        php_array![
            "key" => self.key.as_str(),
            "number" => self.date.format("j"),
            "date" => DateTime::object(self.date.clone()),
            "weekend" => self.is_weekend,
            "holiday" => holiday.map_or(Value::Null, Value::from),
        ]
        .into()
    }
}

/// The hours of an absence in the table: a number without zeros at its end.
fn short_hours(hours: f64) -> String {
    let hours = model::plain(hours);
    format!("{}h", hours.trim_end_matches('0').trim_end_matches('.'))
}

/// A cell of the table: a person on a day.
fn cell(
    person: &Person,
    day: &Day,
    absences: &[&Absence],
    texts: &Texts,
) -> Result<Value, Throwable> {
    let (mut class, mut text, mut title) = (String::new(), String::new(), String::new());
    if let Some(holiday) = &day.holiday {
        class = format!("bg-{HOLIDAY_STYLE}");
        let values = php_array!["%name%" => holiday.name.as_str()];
        title = texts.text_with(holiday.title(), &values)?;
    } else if day.is_weekend || person.seconds_on(&date(&day.key).map_err(throwable)?) == 0 {
        "bg-weekend".clone_into(&mut class);
    }
    for absence in absences {
        class = format!("bg-{}", style(&absence.kind));
        let mut own = texts.text(label(&absence.kind))?;
        if let Some(hours) = absence.hours {
            text = short_hours(hours);
            own = format!("{own} ({})", model::hours(hours));
        } else {
            text = texts.text(initials(&absence.kind))?;
        }
        let comment = absence.comment.as_deref();
        if let Some(comment) = comment.filter(|comment| !comment.is_empty()) {
            own = format!("{own}: {comment}");
        }
        let all = format!("{title} {own}");
        all.trim_matches(BLANKS).clone_into(&mut title);
    }
    Ok(php_array!["class" => class, "text" => text, "title" => title].into())
}

/// `grid($people, $month)`: a row for each person with a cell for each day.
fn grid(
    services: &Services,
    people: &People,
    month: &DateTimeImmutable,
    texts: &Texts,
) -> Result<PhpArray, Throwable> {
    let load = || {
        let last = modify(month, "last day of this month")?;
        let span = [month.format(DAY), last.format(DAY)];
        let holidays = holidays_between(&services.database, &span)?;
        let absences = absences_between(&services.database, &span, &people.ids(), &[])?;
        let mut days = Vec::new();
        let mut date = month.clone();
        while date <= last {
            let key = date.format(DAY);
            let holiday = holidays.iter().find(|holiday| holiday.date == key);
            let next = modify(&date, "+1 day")?;
            days.push(Day {
                holiday: holiday.cloned(),
                is_weekend: matches!(date.format("N").as_str(), "6" | "7"),
                key,
                date,
            });
            date = next;
        }
        Ok::<_, Thrown>((days, absences))
    };
    let (days, absences) = load().map_err(throwable)?;
    let mut rows = Vec::new();
    for person in people.iter() {
        let mut cells = Vec::new();
        for day in &days {
            let own = absences
                .iter()
                .filter(|absence| absence.user == person.id && absence.date == day.key);
            cells.push(cell(person, day, &own.collect::<Vec<_>>(), texts)?);
        }
        rows.push(Value::from(php_array![
            "person" => Value::Object(person.entity.clone()),
            "cells" => PhpArray::list(cells),
        ]));
    }
    Ok(php_array![
        "days" => PhpArray::list(days.iter().map(Day::value)),
        "rows" => PhpArray::list(rows),
    ])
}

/// `backTo($request)`: the page with the form.
fn back(services: &Services, request: &RequestHandle) -> Result<Response, Throwable> {
    let month = Source::Form.text(request, "month")?;
    let is_team = Source::Form.text(request, "back")? == "team" && services.is_granted(TEAM)?;
    let mut parameters = PhpArray::new();
    let names: &[_] = if is_team {
        &["year", "user"]
    } else {
        &["year"]
    };
    for name in names {
        let number = Source::Form.number(request, name)?;
        if number != 0 {
            parameters.insert(*name, number.into());
        }
    }
    if !is_team {
        return redirect(services, MINE, parameters);
    }
    let is_digits = |text: &str| text.bytes().all(|digit| digit.is_ascii_digit());
    // PHP's `$` also takes a line end after the month.
    let digits = month.strip_suffix('\n').unwrap_or(&month).split_once('-');
    if digits.is_some_and(|(year, number)| {
        (year.len(), number.len()) == (4, 2) && is_digits(year) && is_digits(number)
    }) {
        parameters.insert("month", month.into());
    }
    redirect(services, TEAM, parameters)
}

/// `resolveTarget($me, $userId)`: the user, or a person of the teams that the
/// user leads.
fn target(services: &Services, me: &User, id: i64) -> Result<Option<Person>, Throwable> {
    let database = &services.database;
    if id == me.id() {
        return Person::find(database, id).map(Some).map_err(throwable);
    }
    if !services.is_granted(TEAM)? {
        return Ok(None);
    }
    let people = People::of(database, me).map_err(throwable)?;
    Ok(people.get(id).cloned())
}

/// The absence in the form. The inner error is a translation key.
fn sent(request: &RequestHandle) -> Result<Result<Range, &'static str>, Throwable> {
    let field = |name| Source::Form.text(request, name);
    let day = |text: &str| day_of(text.trim_matches(BLANKS));
    let from = day(&field("from")?);
    let to = field("to")?;
    let to = if to.trim_matches(BLANKS).is_empty() {
        from.clone()
    } else {
        day(&to)
    };
    let kind = field("type")?;
    let has_hours = field("mode")? == "hours";
    let (Some(from), Some(to)) = (from, to) else {
        return Ok(Err("absences.error.invalid_dates"));
    };
    if has_hours && from != to {
        return Ok(Err("absences.error.hours_single_day"));
    }
    let hours = if has_hours {
        let hours = field("hours")?.replace(',', ".");
        Some(to_float(&hours.into()))
    } else {
        None
    };
    Ok(Ok(Range {
        kind,
        days: [from, to],
        hours,
        comment: field("comment")?,
    }))
}

/// `save($request)`.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, OWN)?;
    let me = signed_in(services)?;
    if !has_token(services, request, "absences_save")? {
        return back(services, request);
    }
    let user = Source::Form.get(request, "user")?;
    let user = if user.is_null() {
        me.id()
    } else {
        to_int(&user)
    };
    let Some(person) = target(services, &me, user)? else {
        flash(request, "error", "absences.error.target_not_allowed")?;
        return back(services, request);
    };
    let range = match sent(request)? {
        Ok(range) => range,
        Err(error) => {
            flash(request, "error", error)?;
            return back(services, request);
        }
    };
    let saved = range.save(&services.database, &person, me.id());
    let saved = match saved.map_err(throwable)? {
        Ok(saved) => saved,
        Err(error) => {
            flash(request, "error", error)?;
            return back(services, request);
        }
    };
    let texts = Texts::of(request);
    if !saved.days.is_empty() {
        let dates: Result<Vec<_>, _> = saved.days.iter().map(|day| texts.date(day)).collect();
        let values = php_array![
            "%type%" => texts.text(label(&range.kind))?,
            "%name%" => person.name.as_str(),
            "%dates%" => dates?.join(", "),
        ];
        let message = texts.message("absences.flash.saved", &values)?;
        flash(request, "success", &message)?;
    }
    if !saved.skipped.is_empty() {
        let skipped = |(day, (key, name)): &(String, Reason)| {
            let mut values = PhpArray::new();
            if let Some(name) = name {
                values.insert("%name%", name.as_str().into());
            }
            let reason = texts.message(key, &values)?;
            Ok::<_, Throwable>(format!("{} ({reason})", texts.date(day)?))
        };
        let days: Result<Vec<_>, _> = saved.skipped.iter().map(skipped).collect();
        let values = php_array!["%days%" => days?.join("; ")];
        let message = texts.message("absences.flash.skipped", &values)?;
        flash(request, "warning", &message)?;
    }
    back(services, request)
}

/// `delete($id, $request)`.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, OWN)?;
    let me = signed_in(services)?;
    if !has_token(services, request, "absences_delete")? {
        return back(services, request);
    }
    let id = arguments.get(1).map_or(0, to_int);
    let absence = store::find(&services.database, id).map_err(throwable)?;
    let owner = absence
        .as_ref()
        .map(|absence| target(services, &me, absence.user));
    let owner = owner.transpose()?.flatten();
    let Some(absence) = absence.filter(|_| owner.is_some()) else {
        flash(request, "error", "absences.error.delete_not_allowed")?;
        return back(services, request);
    };
    store::delete(&services.database, id).map_err(throwable)?;
    let texts = Texts::of(request);
    let values = php_array!["%date%" => texts.date(&absence.date)?];
    let message = texts.message("absences.flash.deleted", &values)?;
    flash(request, "success", &message)?;
    back(services, request)
}
