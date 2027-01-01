//! `Controller/AbsenceCalendarController.php`: the absences of several users
//! in a year or in a month.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{access_denied, locale};
use kimai_rs::date_time_factory::{modify, utc_date};
use kimai_rs::doctrine::entity::{items, read, related};
use kimai_rs::doctrine::mapping::{TEAM, USER};
use kimai_rs::error::throwable;
use kimai_rs::form::entity::TEAM_TYPE;
use kimai_rs::format::month_and_year;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::{number, numbers, year};
use crate::access::{entity, members, not_found};
use crate::contract::{Contract, is_weekend};
use crate::model::{Kind, Status, current_year, date_value, today};
use crate::page::Page;

const CLASS: &str = "KimaiPlugin\\HolidayBundle\\Controller\\AbsenceCalendarController";
const YEAR: &str = "holiday_absence_calendar";
const MONTH: &str = "holiday_absence_calendar_month";
const HELP: &str =
    "https://github.com/shrippen/kimai-holiday-bundle/blob/main/README.md#absence-calendar";
const VIEW_OTHER: &str = "view_other_absence";
const VIEW_TEAM: &str = "view_team_absence";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(numbers(services, CLASS, "index", &["year"], index))
        .with_method(numbers(services, CLASS, "month", &["year", "month"], month))
}

/// `index($year)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, super::absence::PERMISSION)?;
    Calendar::new(&page, year(arguments), None)?.show()
}

/// `month($year, $month)`.
fn month(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, super::absence::PERMISSION)?;
    let month = valid_month(arguments)?;
    Calendar::new(&page, year(arguments), Some(month))?.show()
}

/// The month of the address, which is its second number.
pub(super) fn valid_month(arguments: &[Value]) -> Result<i64, Throwable> {
    let month = number(arguments, 2).filter(|month| (1..=12).contains(month));
    month.ok_or_else(|| not_found("Invalid month"))
}

fn id_of(entity: &Object) -> Result<i64, Thrown> {
    Ok(to_int(&read(entity, "id")?))
}

/// The day of the month of a date.
fn day_of(date: &DateTimeImmutable) -> i64 {
    date.format("j").parse().unwrap_or_default()
}

fn first_day(year: i64, month: i64) -> String {
    format!("{year:04}-{month:02}-01")
}

/// One month for the template. The days of the users have the ids as keys.
struct Month {
    days: i64,
    weekend: PhpArray,
    entries: HashMap<i64, BTreeMap<i64, Vec<Value>>>,
}

impl Month {
    fn new(year: i64, month: i64) -> Result<Self, Thrown> {
        let first = utc_date(&first_day(year, month))?;
        let days = first.format("t").parse().unwrap_or_default();
        let mut weekend = PhpArray::new();
        for day in 1..=days {
            let date = utc_date(&format!("{year:04}-{month:02}-{day:02}"))?;
            weekend.insert(Key::Int(day), is_weekend(&date).into());
        }
        Ok(Self {
            days,
            weekend,
            entries: HashMap::new(),
        })
    }
}

/// The names of the public holidays by month and day.
type Holidays = BTreeMap<i64, BTreeMap<i64, String>>;

struct Calendar<'a> {
    page: &'a Page<'a>,
    year: i64,
    month: Option<i64>,
    teams: Vec<Object>,
    /// The id of the team in the address.
    team: i64,
}

impl<'a> Calendar<'a> {
    fn new(page: &'a Page<'a>, year: i64, month: Option<i64>) -> Result<Self, Throwable> {
        let mut calendar = Self {
            page,
            year,
            month,
            teams: Vec::new(),
            team: page.number("team")?,
        };
        calendar.teams = calendar.selectable_teams()?;
        Ok(calendar)
    }

    /// `getSelectableTeams()`.
    fn selectable_teams(&self) -> Result<Vec<Object>, Throwable> {
        let access = &self.page.access;
        let (sees_others, sees_team) = (access.has(VIEW_OTHER)?, access.has(VIEW_TEAM)?);
        if !sees_others && !sees_team {
            return Ok(Vec::new());
        }
        let services = self.page.services();
        if sees_others && access.sees_all()? {
            let all = || {
                let manager = services.database.manager()?;
                run_now(manager.get_repository(TEAM)?.find_all())
            };
            return all().map_err(throwable);
        }
        let own = || -> Result<_, Thrown> {
            let mut teams = Vec::new();
            let Some(user) = entity(services, access.user.id())? else {
                return Ok(teams);
            };
            for membership in items(&user, "memberships")? {
                if sees_team || read(&membership, "teamlead")?.is_truthy() {
                    teams.extend(related(&membership, "team")?);
                }
            }
            Ok(teams)
        };
        own().map_err(throwable)
    }

    fn selected_team(&self) -> Result<Option<&Object>, Throwable> {
        for team in &self.teams {
            if id_of(team).map_err(throwable)? == self.team {
                return Ok(Some(team));
            }
        }
        Ok(None)
    }

    /// `resolveUsers($request)`.
    fn users(&self) -> Result<Vec<Object>, Throwable> {
        let (access, services) = (&self.page.access, self.page.services());
        let (sees_others, sees_team) = (access.has(VIEW_OTHER)?, access.has(VIEW_TEAM)?);
        let own = entity(services, access.user.id()).map_err(throwable)?;
        if !sees_others && !sees_team {
            return Ok(own.into_iter().collect());
        }
        let enabled = |team: &Object| -> Result<Vec<Object>, Thrown> {
            let mut users = Vec::new();
            for (user, _) in members(team)? {
                if read(&user, "enabled")?.is_truthy() {
                    users.push(user);
                }
            }
            Ok(users)
        };
        if self.team > 0 {
            return match self.selected_team()? {
                Some(team) => enabled(team).map_err(throwable),
                None => Err(access_denied("You cannot view this team.")),
            };
        }
        let mut users = Vec::new();
        if sees_others {
            let all = || {
                let manager = services.database.manager()?;
                run_now(manager.get_repository(USER)?.find_all())
            };
            for user in all().map_err(throwable)? {
                let id = id_of(&user).map_err(throwable)?;
                let is_enabled = read(&user, "enabled").map_err(throwable)?;
                if is_enabled.is_truthy() && access.can_access(id)? {
                    users.push(user);
                }
            }
            return Ok(users);
        }
        users.extend(own);
        let mut known = vec![access.user.id()];
        for team in &self.teams {
            for user in enabled(team).map_err(throwable)? {
                let id = id_of(&user).map_err(throwable)?;
                if !known.contains(&id) {
                    known.push(id);
                    users.push(user);
                }
            }
        }
        Ok(users)
    }

    /// The first and the last day of the calendar.
    fn period(&self) -> Result<[String; 2], Thrown> {
        let first = first_day(self.year, self.month.unwrap_or(1));
        let last = utc_date(&first_day(self.year, self.month.unwrap_or(12)))?;
        let last = modify(&last, "last day of this month")?;
        Ok([first, last.format(crate::model::DAY)])
    }

    /// The months with their data.
    fn months(&self, users: &[Object]) -> Result<PhpArray, Thrown> {
        let store = self.page.store();
        let numbers = match self.month {
            Some(month) => month..=month,
            None => 1..=12,
        };
        let mut months = BTreeMap::new();
        for month in numbers {
            months.insert(month, Month::new(self.year, month)?);
        }
        let [from, to] = self.period()?;
        let details = users.iter().map(User::from_entity);
        let details = details.collect::<Result<Vec<_>, _>>()?;
        let ids: Vec<_> = details.iter().map(User::id).collect();
        let mut contracts = HashMap::new();
        let mut holidays: HashMap<i64, Holidays> = HashMap::new();
        for user in &details {
            let contract = Contract::new(store, user)?;
            if let Some(group) = &contract.group
                && !holidays.contains_key(&group.id)
            {
                let mut days = Holidays::new();
                for holiday in store.holidays(group.id, &from, &to)? {
                    let date = utc_date(&holiday.date)?;
                    let month = date.format("n").parse().unwrap_or_default();
                    let names = days.entry(month).or_default();
                    names.insert(day_of(&date), holiday.name);
                }
                holidays.insert(group.id, days);
            }
            contracts.insert(user.id(), contract);
        }
        for absence in store.visible(&ids, &from, &to)? {
            let entry = entry(absence.kind, absence.status == Status::Requested);
            let Some(contract) = contracts.get(&absence.user) else {
                continue;
            };
            for date in absence.days()? {
                let is_year = date.format("Y").parse() == Ok(self.year);
                let month = date.format("n").parse().ok();
                let month = month.and_then(|month| months.get_mut(&month));
                if let Some(month) = month.filter(|_| is_year)
                    && contract.is_workday(&date)?
                {
                    let days = month.entries.entry(absence.user).or_default();
                    days.entry(day_of(&date)).or_default().push(entry.clone());
                }
            }
        }
        let mut result = PhpArray::new();
        let today = today();
        for (number, mut month) in months {
            let mut grid = PhpArray::new();
            for (id, user) in ids.iter().zip(users) {
                let days = month.entries.remove(id).unwrap_or_default().into_iter();
                let days = days.map(|(day, entries)| (Key::Int(day), list(entries)));
                let group = contracts
                    .get(id)
                    .and_then(|contract| contract.group.as_ref());
                let names = group
                    .and_then(|group| holidays.get(&group.id)?.get(&number))
                    .into_iter()
                    .flatten()
                    .map(|(day, name)| (Key::Int(*day), name.as_str().into()));
                let row = php_array![
                    "user" => Value::Object(user.clone()),
                    "days" => days.collect::<PhpArray>(),
                    "holidays" => names.collect::<PhpArray>(),
                ];
                grid.insert(Key::Int(*id), row.into());
            }
            let first = first_day(self.year, number);
            let is_now = today.get(..7) == first.get(..7);
            let values = php_array![
                "date" => date_value(&first)?,
                "daysInMonth" => month.days,
                "weekend" => month.weekend,
                "today" => if is_now { day_of(&utc_date(&today)?).into() } else { Value::Null },
                "grid" => grid,
            ];
            result.insert(Key::Int(number), values.into());
        }
        Ok(result)
    }

    /// The link to a month, or to a year.
    fn link(&self, team: &Value, year: i64, month: Option<i64>) -> Result<Value, Throwable> {
        let team = team.clone();
        match month {
            Some(month) => self.page.url(
                MONTH,
                php_array!["year" => year, "month" => month, "team" => team],
            ),
            None => self
                .page
                .url(YEAR, php_array!["year" => year, "team" => team]),
        }
    }

    /// The links to the other months or years.
    fn links(&self, team: &Value) -> Result<PhpArray, Throwable> {
        let this_year = current_year();
        let today = DateTimeImmutable::now();
        let this_month = today.format("n").parse().unwrap_or(1);
        let link = |year, month| self.link(team, year, month);
        let mut links = if let Some(month) = self.month {
            let near = |step: i64| {
                let months = self.year * 12 + month - 1 + step;
                link(months.div_euclid(12), Some(months.rem_euclid(12) + 1))
            };
            let is_now = (self.year, month) == (this_year, this_month);
            let today = (!is_now).then(|| link(this_year, Some(this_month)));
            php_array![
                "unit" => "month",
                "prev" => near(-1)?,
                "next" => near(1)?,
                "today" => today.transpose()?.unwrap_or(Value::Null),
            ]
        } else {
            let is_now = self.year == this_year;
            let today = (!is_now).then(|| {
                let team = php_array!["team" => team.clone()];
                self.page.url(YEAR, team)
            });
            php_array![
                "unit" => "year",
                "prev" => link(self.year - 1, None)?,
                "next" => link(self.year + 1, None)?,
                "today" => today.transpose()?.unwrap_or(Value::Null),
            ]
        };
        let default = if self.year == this_year {
            this_month
        } else {
            1
        };
        let units = php_array![
            "month" => link(self.year, Some(self.month.unwrap_or(default)))?,
            "year" => link(self.year, None)?,
        ];
        links.insert("units", units.into());
        Ok(links)
    }

    fn team_form(&self, team: &Value) -> Result<Value, Throwable> {
        if self.teams.is_empty() {
            return Ok(Value::Null);
        }
        let teams = self.teams.iter().cloned().map(Value::Object);
        let field = php_array![
            "label" => false,
            "required" => false,
            "choices" => PhpArray::list(teams),
            "placeholder" => "holiday.calendar.all_teams",
        ];
        let action = self.link(&Value::Null, self.year, self.month)?;
        self.page
            .choice_form(action, TEAM_TYPE, &field, ("team", team.clone()))
    }

    /// `renderCalendar()`.
    fn show(&self) -> Result<Response, Throwable> {
        let page = self.page;
        let users = self.users()?;
        let team = self.selected_team()?;
        let team_id = team.map(id_of).transpose().map_err(throwable)?;
        let team_id = team_id.map_or(Value::Null, Value::from);
        let team = team.map_or(Value::Null, |team| Value::Object(team.clone()));
        let today = DateTimeImmutable::now();
        let month = self.month;
        let month = month.unwrap_or_else(|| today.format("n").parse().unwrap_or(1));
        let first = first_day(self.year, month);
        let period = match self.month {
            Some(_) => {
                let date = utc_date(&first);
                let name = date.and_then(|date| month_and_year(&locale(page.request), &date));
                name.map_err(throwable)?
            }
            None => self.year.to_string(),
        };
        let values = php_array!["%period%" => period];
        let title = page.trans("holiday.page.absence_calendar", &values)?;
        let setup = PageSetup::new(title)
            .with_entity_actions(YEAR, "index", php_array!["year" => self.year])
            .with_help(HELP);
        let legend = Kind::ALL.map(|kind| {
            let entry = php_array!["icon" => kind.icon(), "label" => kind.label()];
            Value::from(entry)
        });
        let parameters = php_array![
            "page_setup" => setup.value(),
            "year" => self.year,
            "month" => self.month.map_or(Value::Null, Value::from),
            "month_date" => date_value(&first).map_err(throwable)?,
            "months" => self.months(&users).map_err(throwable)?,
            "selected_team" => team.clone(),
            "team_form" => self.team_form(&team)?,
            "period" => self.links(&team_id)?,
            "type_legend" => PhpArray::list(legend),
        ];
        page.render("report/absence_calendar", parameters)
    }
}

fn list(values: Vec<Value>) -> Value {
    PhpArray::list(values).into()
}

/// An absence on a day.
fn entry(kind: Kind, is_requested: bool) -> Value {
    php_array![
        "type" => kind.name(),
        "icon" => kind.icon(),
        "label" => kind.label(),
        "requested" => is_requested,
    ]
    .into()
}
