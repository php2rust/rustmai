//! `WorkReport/WorkReportRequestParser.php`, `WorkReportQuery.php` and
//! `InvalidWorkReportRequest.php`: what the address of a work report selects.

use kimai_rs::doctrine::entity::{id, read_text};
use kimai_rs::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, TAG, TEAM, USER};
use kimai_rs::error::throwable;
use kimai_rs::repository::query::Viewer;
use kimai_rs::repository::{tag, user};
use kimai_rs::services::Services;
use kimai_rs::user::User;
use kimai_rs::user::external::load;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::Throwable;

use crate::repository::find;
use crate::work::extend;

/// `PERIODS`.
pub(crate) const PERIODS: [&str; 8] = [
    "today",
    "yesterday",
    "this_week",
    "last_week",
    "this_month",
    "last_month",
    "this_year",
    "last_year",
];
const THIS_WEEK: &str = PERIODS[2];
const MAX_DAYS: i64 = 366;
pub(crate) const DAY: &str = "Y-m-d";
const SECONDS_OF_DAY: i64 = 24 * 3600;
const NOT_VALID: i64 = 400;
const FORBIDDEN: i64 = 403;
const NOT_FOUND: i64 = 404;

/// Why there is no report.
pub(crate) enum Failure {
    /// `InvalidWorkReportRequest`.
    Request {
        message: String,
        status: i64,
    },
    Other(Throwable),
}

impl From<Thrown> for Failure {
    fn from(error: Thrown) -> Self {
        Self::Other(throwable(error))
    }
}

impl From<Throwable> for Failure {
    fn from(error: Throwable) -> Self {
        Self::Other(error)
    }
}

fn refused(message: impl Into<String>, status: i64) -> Failure {
    Failure::Request {
        message: message.into(),
        status,
    }
}

fn invalid(message: impl Into<String>) -> Failure {
    refused(message, NOT_VALID)
}

/// `createFromFormat('!Y-m-d')`, which also takes days that do not exist.
pub(crate) fn day(text: &str, zone: Option<&DateTimeZone>) -> Option<DateTimeImmutable> {
    let day = DateTimeImmutable::create_from_format("!Y-m-d", text, zone).ok()?;
    (day.format(DAY) == text).then_some(day)
}

/// `ctype_digit($text)`.
pub(crate) fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// The first and the last moment of a report.
pub(crate) struct Range {
    pub begin: DateTimeImmutable,
    pub end: DateTimeImmutable,
}

impl Range {
    fn new(first: &DateTimeImmutable, last: &DateTimeImmutable) -> Result<Self, Thrown> {
        let begin = first.set_time(0, 0, 0, 0);
        let end = last.set_time(23, 59, 59, 0);
        Ok(Self {
            begin: begin.map_err(|error| thrown(&error))?,
            end: end.map_err(|error| thrown(&error))?,
        })
    }

    /// The days from the first to the last one.
    pub(crate) fn days(&self) -> i64 {
        // A day in UTC always has the same length.
        let number = |date: &DateTimeImmutable| {
            let day = day(&date.format(DAY), Some(&DateTimeZone::utc()));
            day.map_or(0, |day| day.get_timestamp() / SECONDS_OF_DAY)
        };
        number(&self.end) - number(&self.begin) + 1
    }

    /// `periodRange($period, $timezone, $viewer)`.
    fn of(period: &str, zone: &DateTimeZone, viewer: &User) -> Result<Self, Failure> {
        let today = DateTimeImmutable::new("today", Some(zone));
        let today = today.map_err(|error| thrown(&error))?;
        let moved = |day: &DateTimeImmutable, by: &str| {
            let day = day.modify(by);
            day.map_err(|error| thrown(&error))
        };
        let day_of_year = |year: i64, month, day| {
            let day = today.set_date(to_int(&today.format("Y").into()) - year, month, day);
            day.map_err(|error| thrown(&error))
        };
        let this_week = || {
            let is_sunday = viewer.first_day_of_week() == "sunday";
            let (number, name) = if is_sunday {
                ("7", "last sunday")
            } else {
                ("1", "last monday")
            };
            if today.format("N") == number {
                Ok(today.clone())
            } else {
                moved(&today, name)
            }
        };
        let (first, last) = match period {
            "today" => (today.clone(), today),
            "yesterday" => {
                let day = moved(&today, "-1 day")?;
                (day.clone(), day)
            }
            THIS_WEEK => {
                let first = this_week()?;
                let last = moved(&first, "+6 days")?;
                (first, last)
            }
            "last_week" => {
                let week = this_week()?;
                (moved(&week, "-7 days")?, moved(&week, "-1 day")?)
            }
            "this_month" => (
                moved(&today, "first day of this month")?,
                moved(&today, "last day of this month")?,
            ),
            "last_month" => (
                moved(&today, "first day of last month")?,
                moved(&today, "last day of last month")?,
            ),
            "this_year" => (day_of_year(0, 1, 1)?, day_of_year(0, 12, 31)?),
            "last_year" => (day_of_year(1, 1, 1)?, day_of_year(1, 12, 31)?),
            _ => {
                let known = PERIODS.join(", ");
                let message = format!("Unknown period \"{period}\", use one of: {known}.");
                return Err(invalid(message));
            }
        };
        Ok(Self::new(&first, &last)?)
    }
}

/// `WorkReportQuery`.
pub(crate) struct WorkQuery {
    pub range: Range,
    pub zone: DateTimeZone,
    /// The name of the period, if the address has one.
    pub period: Option<String>,
    pub filters: Filters,
    pub has_entries: bool,
}

/// What limits the records.
#[derive(Default)]
pub(crate) struct Filters {
    pub users: Vec<Object>,
    pub teams: Vec<Object>,
    pub customers: Vec<Object>,
    pub projects: Vec<Object>,
    pub activities: Vec<Object>,
    pub tags: Vec<Object>,
    pub is_billable: Option<bool>,
}

impl Filters {
    /// The entities by the names of the parameters.
    pub(crate) const fn lists(&self) -> [(&'static str, &Vec<Object>); 6] {
        [
            ("users", &self.users),
            ("teams", &self.teams),
            ("customers", &self.customers),
            ("projects", &self.projects),
            ("activities", &self.activities),
            ("tags", &self.tags),
        ]
    }
}

pub(crate) fn ids(entities: &[Object]) -> Result<Vec<i64>, Thrown> {
    entities.iter().map(id).collect()
}

impl WorkQuery {
    /// `filterParams()`.
    pub(crate) fn filter_parameters(&self) -> Result<PhpArray, Thrown> {
        let mut parameters = PhpArray::new();
        for (name, entities) in self.filters.lists() {
            if !entities.is_empty() {
                let ids = ids(entities)?.into_iter().map(Value::Int);
                parameters.insert(name, PhpArray::list(ids).into());
            }
        }
        if let Some(is_billable) = self.filters.is_billable {
            parameters.insert("billable", if is_billable { "1" } else { "0" }.into());
        }
        Ok(parameters)
    }

    /// `toParams()`.
    pub(crate) fn parameters(&self) -> Result<PhpArray, Thrown> {
        let mut parameters = php_array![
            "begin" => self.range.begin.format(DAY),
            "end" => self.range.end.format(DAY),
        ];
        extend(&mut parameters, &self.filter_parameters()?);
        Ok(parameters)
    }
}

/// `WorkReportRequestParser`, for one request.
pub(crate) struct Parser<'a> {
    pub services: &'a Services,
    /// The person who looks at the report.
    pub user: &'a User,
    query: PhpArray,
    viewer: Viewer,
    entity: Option<Object>,
}

impl<'a> Parser<'a> {
    pub(crate) fn new(
        services: &'a Services,
        request: &RequestHandle,
        user: &'a User,
    ) -> Result<Self, Throwable> {
        let entity = load(&services.database, user).map_err(throwable)?;
        Ok(Self {
            services,
            user,
            query: request.with(|request| request.query().all().clone()),
            viewer: services.viewer(user)?,
            entity,
        })
    }

    /// `parse($request, $viewer)`.
    pub(crate) fn parse(&self, request: &RequestHandle) -> Result<WorkQuery, Failure> {
        let text = |name: &str| -> Result<String, Failure> {
            let value = request.with(|request| request.query().get(name, "".into()));
            let value = value.map_err(throwable)?;
            Ok(kimai_rs::doctrine::entity::text(&value).unwrap_or_default())
        };
        let zone = match text("timezone")? {
            name if name.is_empty() => self.zone()?,
            name => {
                let message = format!("Unknown timezone \"{name}\".");
                DateTimeZone::new(&name).map_err(|_| invalid(message))?
            }
        };
        let names = [text("period")?, text("begin")?, text("end")?];
        let (range, period) = self.dates(names.each_ref().map(|name| trim(name)), &zone)?;
        let mut filters = Filters {
            users: self.users(&self.list("users")?)?,
            teams: self.teams(&self.list("teams")?)?,
            ..Filters::default()
        };
        if !self.services.is_granted("view_other_timesheet")? {
            self.check_own(&filters)?;
            filters.users = self.entity.iter().cloned().collect();
        }
        filters.customers = self.entities("customers", "customer", CUSTOMER)?;
        filters.projects = self.entities("projects", "project", PROJECT)?;
        filters.activities = self.entities("activities", "activity", ACTIVITY)?;
        filters.tags = self.tags(&self.list("tags")?)?;
        filters.is_billable = answer(&text("billable")?, "billable")?;
        Ok(WorkQuery {
            range,
            zone,
            period,
            filters,
            has_entries: answer(&text("entries")?, "entries")?.unwrap_or(true),
        })
    }

    /// `defaults($viewer)`.
    pub(crate) fn default_query(&self) -> Result<WorkQuery, Failure> {
        let zone = self.zone()?;
        let sees_others = self.services.is_granted("view_other_timesheet")?;
        let own = self.entity.iter().filter(|_| !sees_others);
        Ok(WorkQuery {
            range: Range::of(THIS_WEEK, &zone, self.user)?,
            zone,
            period: Some(THIS_WEEK.to_owned()),
            filters: Filters {
                users: own.cloned().collect(),
                ..Filters::default()
            },
            has_entries: true,
        })
    }

    fn zone(&self) -> Result<DateTimeZone, Thrown> {
        DateTimeZone::new(self.user.timezone()).map_err(|error| thrown(&error))
    }

    /// `dates($period, $begin, $end)`.
    fn dates(
        &self,
        [period, begin, end]: [&str; 3],
        zone: &DateTimeZone,
    ) -> Result<(Range, Option<String>), Failure> {
        if !period.is_empty() {
            if !begin.is_empty() || !end.is_empty() {
                let message = "Pass either \"period\" or \"begin\" and \"end\", not both.";
                return Err(invalid(message));
            }
            let range = Range::of(period, zone, self.user)?;
            return Ok((range, Some(period.to_owned())));
        }
        match (begin.is_empty(), end.is_empty()) {
            (true, true) => {
                let range = Range::of(THIS_WEEK, zone, self.user)?;
                return Ok((range, Some(THIS_WEEK.to_owned())));
            }
            (false, false) => {}
            _ => {
                let message = "Both \"begin\" and \"end\" are required (format YYYY-MM-DD).";
                return Err(invalid(message));
            }
        }
        let date = |text: &str, name| {
            day(text, Some(zone)).ok_or_else(|| {
                invalid(format!(
                    "\"{name}\" must be a date in the format YYYY-MM-DD, got \"{text}\"."
                ))
            })
        };
        let range = Range::new(&date(begin, "begin")?, &date(end, "end")?)?;
        if range.end.get_timestamp() < range.begin.get_timestamp() {
            return Err(invalid("\"end\" is before \"begin\"."));
        }
        if range.days() > MAX_DAYS {
            let message = format!(
                "The period is longer than {MAX_DAYS} days, split it into smaller reports."
            );
            return Err(invalid(message));
        }
        Ok((range, None))
    }

    /// Who cannot see the times of others can only ask for the own ones. To
    /// ask for others is an error.
    fn check_own(&self, filters: &Filters) -> Result<(), Failure> {
        for user in &filters.users {
            let id = id(user)?;
            if id != self.user.id() {
                let message = format!("You may only report on your own time, not on user {id}.");
                return Err(refused(message, FORBIDDEN));
            }
        }
        if filters.teams.is_empty() {
            return Ok(());
        }
        let message = "You may only report on your own time, team filters are not available.";
        Err(refused(message, FORBIDDEN))
    }

    /// `list($request, $key)`: a list, or a text with commas.
    fn list(&self, name: &str) -> Result<Vec<String>, Failure> {
        let values = match self.query.get(&Key::from(name)) {
            Some(Value::Array(values)) => {
                let values = values.values().map(|value| {
                    let text = kimai_rs::doctrine::entity::text(value);
                    text.ok_or_else(|| invalid(format!("\"{name}\" must be a list of values.")))
                });
                values.collect::<Result<Vec<_>, _>>()?
            }
            value => {
                let text = value.and_then(kimai_rs::doctrine::entity::text);
                let text = text.unwrap_or_default();
                text.split(',').map(str::to_owned).collect()
            }
        };
        let mut result: Vec<String> = Vec::new();
        for value in values {
            let value = trim(&value);
            if !value.is_empty() && !result.iter().any(|known| known == value) {
                result.push(value.to_owned());
            }
        }
        Ok(result)
    }

    fn find(&self, class: &str, id: &str) -> Result<Option<Object>, Thrown> {
        find(&self.services.database, class, to_int(&id.into()))
    }

    fn users(&self, names: &[String]) -> Result<Vec<Object>, Failure> {
        let mut result = Vec::new();
        for name in names {
            let user = if is_digits(name) {
                self.find(USER, name)?
            } else {
                user::find_by_identifier(self.services.database.manager()?, name)?
            };
            let Some(user) = user else {
                return Err(refused(format!("Unknown user \"{name}\"."), NOT_FOUND));
            };
            let subject = Value::Object(user.clone());
            if !self.services.is_granted_on("access_user", &subject)? {
                let message = format!("You may not see the times of user \"{name}\".");
                return Err(refused(message, FORBIDDEN));
            }
            add(&mut result, user)?;
        }
        Ok(result)
    }

    /// The viewer sees all data, or leads the team.
    pub(crate) fn can_see_team(&self, team: &Object) -> Result<bool, Thrown> {
        let id = id(team)?;
        let mut teams = self.viewer.teams.iter();
        Ok(self.viewer.sees_all_data || teams.any(|team| team.id == id && team.is_led))
    }

    pub(crate) const fn viewer(&self) -> &Viewer {
        &self.viewer
    }

    fn teams(&self, names: &[String]) -> Result<Vec<Object>, Failure> {
        let mut result = Vec::new();
        for name in names {
            let team = is_digits(name).then(|| self.find(TEAM, name));
            let Some(team) = team.transpose()?.flatten() else {
                let message = format!("Unknown team \"{name}\", teams are given by id.");
                return Err(refused(message, NOT_FOUND));
            };
            if !self.can_see_team(&team)? {
                let name = read_text(&team, "name")?;
                let message = format!("You do not lead team \"{name}\".");
                return Err(refused(message, FORBIDDEN));
            }
            add(&mut result, team)?;
        }
        Ok(result)
    }

    fn tags(&self, names: &[String]) -> Result<Vec<Object>, Failure> {
        let mut result = Vec::new();
        for name in names {
            let found = if is_digits(name) {
                self.find(TAG, name)?
            } else {
                let id = tag::id_by_name(&self.services.database, &name.as_str().into())?;
                let found = id.map(|id| find(&self.services.database, TAG, to_int(&id)));
                found.transpose()?.flatten()
            };
            let Some(found) = found else {
                return Err(refused(format!("Unknown tag \"{name}\"."), NOT_FOUND));
            };
            add(&mut result, found)?;
        }
        Ok(result)
    }

    /// `resolve($values, $label, $finder)`.
    fn entities(&self, name: &str, label: &str, class: &str) -> Result<Vec<Object>, Failure> {
        let mut result = Vec::new();
        for id in self.list(name)? {
            if !is_digits(&id) {
                let message = format!("A {label} is given by its numeric id, got \"{id}\".");
                return Err(invalid(message));
            }
            let Some(entity) = self.find(class, &id)? else {
                return Err(refused(format!("Unknown {label} {id}."), NOT_FOUND));
            };
            add(&mut result, entity)?;
        }
        Ok(result)
    }
}

/// Adds an entity that is not in the list.
fn add(entities: &mut Vec<Object>, entity: Object) -> Result<(), Thrown> {
    if !ids(entities)?.contains(&id(&entity)?) {
        entities.push(entity);
    }
    Ok(())
}

/// `trim()`.
pub(crate) fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
}

/// `bool($value, $field)`.
fn answer(value: &str, name: &str) -> Result<Option<bool>, Failure> {
    match trim(value).to_ascii_lowercase().as_str() {
        "" | "all" => Ok(None),
        "1" | "true" | "yes" => Ok(Some(true)),
        "0" | "false" | "no" => Ok(Some(false)),
        _ => Err(invalid(format!(
            "\"{name}\" must be 1 or 0, got \"{value}\"."
        ))),
    }
}
