//! `Controller/McpController.php`: the tools that list and find records.

use kimai_rs::date_time_factory::{end_of_day, start_of_day};
use kimai_rs::doctrine::entity::id;
use kimai_rs::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, TAG, TEAM, USER};
use kimai_rs::error::throwable;
use kimai_rs::form::toolbar::timesheet::selection_of;
use kimai_rs::repository;
use kimai_rs::repository::query::{
    ActivityQuery, BaseQuery, CustomerQuery, Order, ProjectQuery, State, TagQuery, TimesheetQuery,
    Viewer, Visibility,
};
use kimai_rs::repository::timesheet::{active_entries, find_by_ids, recent_activity_ids};
use kimai_rs::search_term::SearchTerm;
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};

use super::arguments::{Arguments, Tags, date, flag, integer, word};
use super::output::{counted, page};
use super::{Context, Done, Stop, output};

const MAX_SIZE: i64 = 200;
const DEFAULT_RECENT: i64 = 10;
const DEFAULT_MATCHES: i64 = 20;
const MAX_MATCHES: i64 = 100;

/// The labels and the columns of a list (`…_ORDER_ALLOWED`).
type Columns = [(&'static str, &'static str)];

const CUSTOMER_COLUMNS: [(&str, &str); 14] = [
    ("", "name"),
    ("description", "comment"),
    ("", "country"),
    ("", "number"),
    ("", "homepage"),
    ("", "email"),
    ("", "mobile"),
    ("", "fax"),
    ("", "phone"),
    ("", "currency"),
    ("", "contact"),
    ("", "company"),
    ("", "vat_id"),
    ("", "budget"),
];
const PROJECT_COLUMNS: [(&str, &str); 12] = [
    ("", "name"),
    ("description", "comment"),
    ("project_number", "number"),
    ("", "customer"),
    ("", "orderNumber"),
    ("", "orderDate"),
    ("", "project_start"),
    ("", "project_end"),
    ("project_locked_until", "lockedUntil"),
    ("", "budget"),
    ("", "timeBudget"),
    ("", "visible"),
];
const ACTIVITY_COLUMNS: [(&str, &str); 8] = [
    ("", "name"),
    ("description", "comment"),
    ("activity_number", "number"),
    ("", "customer"),
    ("", "project"),
    ("", "budget"),
    ("", "timeBudget"),
    ("", "visible"),
];
const TAG_COLUMNS: [(&str, &str); 2] = [("", "name"), ("", "amount")];
const TIMESHEET_COLUMNS: [(&str, &str); 11] = [
    ("", "begin"),
    ("", "end"),
    ("", "duration"),
    ("", "rate"),
    ("", "hourlyRate"),
    ("", "customer"),
    ("", "project"),
    ("", "activity"),
    ("", "description"),
    ("", "billable"),
    ("", "exported"),
];

/// `applyBaseListFilters($query, $arguments, $allowedOrderBy)`.
fn base(query: &mut BaseQuery, arguments: Arguments<'_>, columns: &Columns) {
    let positive = |name| arguments.integer(name).filter(|number| *number > 0);
    if let Some(page) = positive(&["page"]) {
        query.page = page;
    }
    if let Some(size) = positive(&["size"]) {
        query.page_size = size.min(MAX_SIZE);
    }
    match word(arguments.get(&["order"])).as_deref() {
        Some("asc") => query.order = Order::Ascending,
        Some("desc") => query.order = Order::Descending,
        _ => {}
    }
    let wanted = arguments.text(&["order_by", "orderBy"]).unwrap_or_default();
    let mut columns = columns.iter();
    let column = columns
        .find(|(label, column)| !wanted.is_empty() && (*label == wanted || *column == wanted));
    if let Some((_, column)) = column {
        (*column).clone_into(&mut query.order_by);
    }
    let term = arguments.text(&["search_term", "searchTerm"]);
    if let Some(term) = term.filter(|term| !term.is_empty()) {
        query.search_term = Some(SearchTerm::new(&term));
    }
}

/// `applyVisibilityFilter($query, $arguments)`.
fn visibility(arguments: Arguments<'_>) -> Visibility {
    let value = arguments.get(&["visibility"]);
    let visibility = integer(value).and_then(Visibility::from_value);
    visibility.unwrap_or_else(|| match word(value).as_deref() {
        Some("hidden" | "no") => Visibility::Hidden,
        Some("both") => Visibility::Both,
        _ => Visibility::Visible,
    })
}

/// The name that a tool looks for, and the most matches.
fn lookup(query: &mut BaseQuery, arguments: Arguments<'_>) -> Result<(), Stop> {
    let term = arguments.text(&["term", "searchTerm", "search_term"]);
    let term = term
        .filter(|term| !term.is_empty())
        .ok_or_else(|| Stop::Argument("Argument \"term\" is required for lookup.".to_owned()))?;
    let limit = arguments.integer(&["limit"]).filter(|limit| *limit > 0);
    query.search_term = Some(SearchTerm::new(&term));
    query.page_size = limit.unwrap_or(DEFAULT_MATCHES).min(MAX_MATCHES);
    "name".clone_into(&mut query.order_by);
    query.order = Order::Ascending;
    Ok(())
}

/// How a tool gives the records.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    /// A page of the list with all filters.
    List,
    /// The records with a name.
    Matches,
}

fn each(
    records: &[Object],
    write: impl Fn(&Object) -> Result<Value, Thrown>,
) -> Result<Vec<Value>, Thrown> {
    records.iter().map(write).collect()
}

impl Context<'_> {
    /// The ids of the records that exist.
    fn known(&self, class: &str, ids: &[i64]) -> Result<Vec<i64>, Thrown> {
        let found = repository::find_by_ids(self.manager()?, class, ids, &[])?;
        found.iter().map(id).collect()
    }

    fn viewer(&self) -> Result<Viewer, Stop> {
        Ok(self.services.viewer(&self.user)?)
    }

    fn needs_list(&self, name: &str) -> Result<(), Stop> {
        let message = format!("missing {name} listing permission.");
        self.needs(self.lists(name)?, &message)
    }

    /// `toolListCustomers($arguments)` and `toolLookupCustomers($arguments)`.
    pub(super) fn customers(&self, arguments: Arguments<'_>, shape: Shape) -> Done {
        self.needs_list("customer")?;
        let mut query = CustomerQuery::new(self.viewer()?);
        match shape {
            Shape::List => {
                base(&mut query.base, arguments, &CUSTOMER_COLUMNS);
                query.country = arguments.text(&["country"]);
            }
            Shape::Matches => lookup(&mut query.base, arguments)?,
        }
        query.visibility = visibility(arguments);
        let found = repository::customer::find(self.manager()?, &query)?;
        let records = &found.records;
        Ok(match shape {
            Shape::List => {
                let records = each(records, output::customer)?;
                page(&found.pagination, "customers", records)
            }
            Shape::Matches => counted("matches", each(records, |one| output::found(one, None))?),
        })
    }

    /// `toolListProjects($arguments)` and `toolLookupProjects($arguments)`.
    pub(super) fn projects(&self, arguments: Arguments<'_>, shape: Shape) -> Done {
        self.needs_list("project")?;
        let mut query = ProjectQuery::new(self.viewer()?);
        match shape {
            Shape::List => base(&mut query.base, arguments, &PROJECT_COLUMNS),
            Shape::Matches => lookup(&mut query.base, arguments)?,
        }
        query.visibility = visibility(arguments);
        query.customers = self.customers_in(arguments)?;
        let found = repository::project::find(self.manager()?, &query)?;
        let records = &found.records;
        Ok(match shape {
            Shape::List => {
                let records = each(records, output::project)?;
                page(&found.pagination, "projects", records)
            }
            Shape::Matches => {
                let write = |one: &Object| output::found(one, Some("customer"));
                counted("matches", each(records, write)?)
            }
        })
    }

    /// `toolListActivities($arguments)` and `toolLookupActivities($arguments)`.
    pub(super) fn activities(&self, arguments: Arguments<'_>, shape: Shape) -> Done {
        self.needs_list("activity")?;
        let mut query = ActivityQuery::new(self.viewer()?);
        match shape {
            Shape::List => base(&mut query.base, arguments, &ACTIVITY_COLUMNS),
            Shape::Matches => lookup(&mut query.base, arguments)?,
        }
        query.visibility = visibility(arguments);
        query.globals_only = arguments.flag(&["globals_only", "globalsOnly"]) == Some(true);
        query.customers = self.customers_in(arguments)?;
        query.projects = self.projects_in(arguments)?;
        let found = repository::activity::find(self.manager()?, &query)?;
        let records = &found.records;
        Ok(match shape {
            Shape::List => {
                let records = each(records, output::activity)?;
                page(&found.pagination, "activities", records)
            }
            Shape::Matches => {
                let write = |one: &Object| output::found(one, Some("project"));
                counted("matches", each(records, write)?)
            }
        })
    }

    /// `toolListTags($arguments)` and `toolLookupTags($arguments)`.
    pub(super) fn tags(&self, arguments: Arguments<'_>, shape: Shape) -> Done {
        self.needs(self.may("view_tag")?, "missing tag view permission.")?;
        let mut query = TagQuery::default();
        match shape {
            Shape::List => base(&mut query.base, arguments, &TAG_COLUMNS),
            Shape::Matches => lookup(&mut query.base, arguments)?,
        }
        query.visibility = visibility(arguments);
        let found = repository::tag::find(self.manager()?, &query)?;
        let rows = found.records.iter().map(|row| {
            let row = row.properties();
            let field = |name| row.get(&Key::from(name)).cloned().unwrap_or(Value::Null);
            let number = |name| match field(name) {
                Value::Null => Value::Null,
                value => Value::Int(to_int(&value)),
            };
            let is_visible = match field("visible") {
                Value::Null => Value::Null,
                value => Value::Bool(value.is_truthy()),
            };
            Value::Array(match shape {
                Shape::List => php_array![
                    "id" => number("id"),
                    "name" => field("name"),
                    "color" => field("color"),
                    "visible" => is_visible,
                    "amount" => number("amount"),
                ],
                Shape::Matches => php_array![
                    "id" => number("id"),
                    "name" => field("name"),
                    "visible" => is_visible,
                    "color" => field("color"),
                ],
            })
        });
        let rows = rows.collect();
        Ok(match shape {
            Shape::List => page(&found.pagination, "tags", rows),
            Shape::Matches => counted("matches", rows),
        })
    }

    fn customers_in(&self, arguments: Arguments<'_>) -> Result<Vec<i64>, Thrown> {
        self.known(CUSTOMER, &arguments.ids(&["customer_ids", "customers"]))
    }

    fn projects_in(&self, arguments: Arguments<'_>) -> Result<Vec<i64>, Thrown> {
        self.known(PROJECT, &arguments.ids(&["project_ids", "projects"]))
    }

    /// `toolListMyTimes($arguments)`.
    pub(super) fn my_times(&self, arguments: Arguments<'_>) -> Done {
        let is_granted = self.may("view_own_timesheet")?;
        self.needs(is_granted, "missing own timesheet view permission.")?;
        let mut query = TimesheetQuery::new(None);
        query.user = Some(self.user.id());
        base(&mut query.base, arguments, &TIMESHEET_COLUMNS);
        self.filter(&mut query, arguments)?;
        self.times(&query, output::timesheet)
    }

    /// `toolListAllTimes($arguments)`.
    pub(super) fn all_times(&self, arguments: Arguments<'_>) -> Done {
        let is_granted = self.may("view_other_timesheet")?;
        self.needs(is_granted, "missing team timesheet view permission.")?;
        let mut query = TimesheetQuery::new(Some(self.viewer()?));
        let mut columns = TIMESHEET_COLUMNS.to_vec();
        columns.push(("", "user"));
        base(&mut query.base, arguments, &columns);
        self.filter(&mut query, arguments)?;
        query.users = self.known(USER, &arguments.ids(&["user_ids", "users"]))?;
        let teams = arguments.ids(&["team_ids", "teams"]);
        let teams = repository::find_by_ids(self.manager()?, TEAM, &teams, &[])?;
        query.teams = selection_of(&teams).map_err(throwable)?;
        self.times(&query, output::timesheet_of_user)
    }

    fn times(
        &self,
        query: &TimesheetQuery,
        write: fn(&Timesheet) -> Result<Value, Thrown>,
    ) -> Done {
        let found = repository::timesheet::find_page(&self.services.database, query)?;
        let records = each(&found.records, |one| {
            write(&Timesheet::from_object(one.clone()))
        })?;
        Ok(page(&found.pagination, "timesheets", records))
    }

    /// `applyTimesheetFilters($query, $arguments, $includeUserFilters)`,
    /// without the users.
    fn filter(&self, query: &mut TimesheetQuery, arguments: Arguments<'_>) -> Result<(), Stop> {
        let dates = self.dates()?;
        let mut begin = arguments.date(&["begin"], &dates);
        let mut end = arguments.date(&["end"], &dates);
        let range = arguments.text(&["daterange"]).unwrap_or_default();
        if let Some((first, last)) = range.split_once(" - ") {
            begin = begin.or_else(|| date(first, &dates));
            end = end.or_else(|| date(last, &dates));
        }
        query.begin = begin.map(|date| start_of_day(&date)).transpose()?;
        query.end = end.map(|date| end_of_day(&date)).transpose()?;

        query.customers = self.customers_in(arguments)?;
        query.projects = self.projects_in(arguments)?;
        let activities = arguments.ids(&["activity_ids", "activities"]);
        query.activities = self.known(ACTIVITY, &activities)?;
        let tags = self.tags_named(&arguments.tags())?;
        query.tags = tags.iter().map(id).collect::<Result<_, _>>()?;

        let state = arguments.get(&["state"]);
        query.state = match (integer(state), word(state).as_deref()) {
            (Some(2), _) | (_, Some("running")) => Some(State::Running),
            (Some(3), _) | (_, Some("stopped")) => Some(State::Stopped),
            _ => None,
        };
        let exported = arguments.get(&["exported"]);
        query.is_exported = match (integer(exported), word(exported).as_deref()) {
            (Some(4), _) | (_, Some("yes")) => Some(true),
            (Some(5), _) | (_, Some("no")) => Some(false),
            _ => None,
        };
        query.is_billable = flag(arguments.get(&["billable"]));
        Ok(())
    }

    /// `toolListActiveTimesheets()`.
    pub(super) fn active_times(&self) -> Done {
        let records = active_entries(self.manager()?, Some(self.user.id()))?;
        plain_times(&records)
    }

    /// `toolListRecentTimesheets($arguments)`.
    pub(super) fn recent_times(&self, arguments: Arguments<'_>) -> Done {
        let is_granted = self.may("view_own_timesheet")?;
        self.needs(is_granted, "missing own timesheet view permission.")?;
        let begin = arguments.strict_date(&["begin"], &self.dates()?)?;
        let size = arguments.integer(&["size"]).filter(|size| *size > 0);
        let size = size.unwrap_or(DEFAULT_RECENT).min(MAX_SIZE);
        let (database, viewer) = (&self.services.database, self.viewer()?);
        let ids = recent_activity_ids(database, self.user.id(), begin.as_ref(), size, &viewer)?;
        plain_times(&find_by_ids(database, &viewer, &ids)?)
    }

    /// The tags with these ids and names, in this order, and each one only
    /// once.
    pub(super) fn tags_named(&self, tags: &Tags) -> Result<Vec<Object>, Thrown> {
        let manager = self.manager()?;
        let ids = PhpArray::list(tags.ids.iter().copied().map(Value::Int));
        let names = PhpArray::list(tags.names.iter().map(|name| name.as_str().into()));
        let mut found: Vec<Object> = Vec::new();
        for (property, values) in [("id", ids), ("name", names)] {
            if values.is_empty() {
                continue;
            }
            let mut builder = manager.create_query_builder();
            builder
                .select(vec!["tag".into()])?
                .from(TAG, "tag", None)?
                .and_where(vec![format!("tag.{property} IN (:values)").into()])?
                .set_parameter("values", values, None);
            for tag in repository::objects(&builder)? {
                let known = found.iter().map(id).collect::<Result<Vec<_>, _>>()?;
                if !known.contains(&id(&tag)?) {
                    found.push(tag);
                }
            }
        }
        Ok(found)
    }
}

fn plain_times(records: &[Object]) -> Done {
    let records = each(records, |one| {
        output::timesheet(&Timesheet::from_object(one.clone()))
    })?;
    Ok(counted("timesheets", records))
}
