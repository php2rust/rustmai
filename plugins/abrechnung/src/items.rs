//! `Repository/OpenItemsRepository.php`, `Service/OpenItems.php` and
//! `Service/ItemGrouper.php`: the records of the page by customer and project.

use std::cmp::Ordering;

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, read, read_text};
use kimai_rs::error::throwable;
use kimai_rs::repository::query::{Order, State, TimesheetQuery, Viewer};
use kimai_rs::repository::timesheet::{find_all, query_builder, team_restrictions};
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::user::display_name_of;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_kernel::exception::Throwable;

use crate::filter::{DEFAULT_ORDER, Filter};

/// `strcasecmp()`.
pub(crate) fn compare(left: &str, right: &str) -> Ordering {
    let bytes = |text: &str| text.to_ascii_lowercase().into_bytes();
    bytes(left).cmp(&bytes(right))
}

/// `billableQuery($currentUser, $filter)`.
fn billable(viewer: Viewer, filter: &Filter) -> TimesheetQuery {
    let mut query = TimesheetQuery::new(Some(viewer));
    query.is_billable = Some(true);
    query.state = Some(State::Stopped);
    query.is_exported = filter.state.is_exported();
    query
}

/// `countItems($currentUser, $filter)` without a filter.
pub(crate) fn count(database: &RequestDatabase, viewer: Viewer) -> Result<i64, Thrown> {
    let restricted = team_restrictions(database)?;
    let query = billable(viewer, &Filter::default());
    let mut builder = query_builder(database.manager()?, &query, &restricted)?;
    builder.reset_dql_part("orderBy");
    builder.select(vec!["COUNT(t.id)".into()])?;
    run_now(builder.get_query()?.get_single_scalar_result()).map(|count| to_int(&count))
}

/// The first and the last moment of the period.
pub(crate) type Range = Option<[DateTimeImmutable; 2]>;

/// `findItems()`.
fn find(
    database: &RequestDatabase,
    viewer: Viewer,
    filter: &Filter,
    range: Range,
) -> Result<Vec<Timesheet>, Thrown> {
    let mut query = billable(viewer, filter);
    let is_by_user = filter.base.order_by == "user";
    let column = if is_by_user {
        DEFAULT_ORDER
    } else {
        &filter.base.order_by
    };
    column.clone_into(&mut query.base.order_by);
    query.base.order = filter.base.order;
    query.base.search_term.clone_from(&filter.base.search_term);
    query.users.clone_from(&filter.users);
    query.customers.clone_from(&filter.customers);
    if let Some([begin, end]) = range {
        query.begin = Some(begin);
        query.end = Some(end);
    }
    let records = find_all(database, &query)?.into_iter();
    let mut records: Vec<_> = records
        .filter_map(|record| Timesheet::of(&Value::Object(record)))
        .collect();
    if is_by_user {
        let mut named = Vec::new();
        for record in records {
            let name = record.user()?.map(|user| display_name_of(&user));
            let begin = record.begin()?.map(|begin| begin.get_timestamp());
            named.push((name.transpose()?.unwrap_or_default(), begin, record));
        }
        named.sort_by(|left, right| {
            let order = compare(&left.0, &right.0).then_with(|| left.1.cmp(&right.1));
            match filter.base.order {
                Order::Ascending => order,
                Order::Descending => order.reverse(),
            }
        });
        records = named.into_iter().map(|(_, _, record)| record).collect();
    }
    Ok(records)
}

/// `lacksAmount($timesheet)`: a billable record that is worth nothing.
/// Somebody who cannot see the amount does not learn this.
pub(crate) fn lacks_amount(services: &Services, record: &Timesheet) -> Result<bool, Throwable> {
    let is_empty = || Ok(record.is_billable()? && record.rate()? == 0.0);
    let is_empty: Result<bool, Thrown> = is_empty();
    Ok(is_empty.map_err(throwable)? && services.is_granted_on("view_rate", &record.value())?)
}

/// What the user can see and do with a record.
#[derive(Debug, Clone, Copy)]
enum Right {
    /// The rate.
    Rate,
    Edit,
    Mark,
    Unmark,
}

/// `rights($item)`.
struct Row {
    rights: Vec<Right>,
    lacks_amount: bool,
}

impl Row {
    fn of(services: &Services, record: &Timesheet) -> Result<Self, Throwable> {
        let value = record.value();
        let is_exported = record.is_exported().map_err(throwable)?;
        let can_export = services.is_granted_on("edit_export", &value)?;
        let mut rights = Vec::new();
        if services.is_granted_on("view_rate", &value)? {
            rights.push(Right::Rate);
        }
        if services.is_granted_on("edit", &value)? {
            rights.push(Right::Edit);
        }
        if can_export && !is_exported {
            rights.push(Right::Mark);
        }
        if can_export && is_exported && services.is_granted("edit_exported_timesheet")? {
            rights.push(Right::Unmark);
        }
        Ok(Self {
            rights,
            lacks_amount: !is_exported && lacks_amount(services, record)?,
        })
    }

    fn has(&self, right: Right) -> bool {
        let is_right = |other: &Right| *other as u8 == right as u8;
        self.rights.iter().any(is_right)
    }

    fn view(&self) -> PhpArray {
        php_array![
            "rate_visible" => self.has(Right::Rate),
            "no_amount" => self.lacks_amount,
            "can_edit" => self.has(Right::Edit),
            "can_mark" => self.has(Right::Mark),
            "can_unmark" => self.has(Right::Unmark),
        ]
    }
}

/// `EMPTY_GROUP`: the sums of a customer, of a project or of all records.
#[derive(Default)]
pub(crate) struct Sums {
    pub(crate) duration: i64,
    /// The sum of the amounts that the user can see.
    pub(crate) amount: f64,
    pub(crate) hides_amount: bool,
    without_amount: i64,
    /// The begin of the oldest open record.
    oldest: Option<(i64, Value)>,
    pub(crate) markable: Vec<i64>,
    pub(crate) unmarkable: Vec<i64>,
    selectable: Vec<i64>,
}

pub(crate) fn list(ids: &[i64]) -> PhpArray {
    PhpArray::list(ids.iter().map(|id| Value::from(*id)))
}

impl Sums {
    /// `add($group, $item, $row)`.
    fn add(&mut self, record: &Timesheet, row: &Row) -> Result<(), Thrown> {
        self.duration += record.duration()?.unwrap_or(0);
        if row.has(Right::Rate) {
            self.amount += record.rate()?;
        } else {
            self.hides_amount = true;
        }
        self.without_amount += i64::from(row.lacks_amount);
        if !record.is_exported()?
            && let Some(begin) = record.begin()?
        {
            let moment = begin.get_timestamp();
            if self.oldest.as_ref().is_none_or(|oldest| moment < oldest.0) {
                self.oldest = Some((moment, read(record.object(), "begin")?));
            }
        }
        let id = id(record.object())?;
        let (can_mark, can_unmark) = (row.has(Right::Mark), row.has(Right::Unmark));
        if can_mark {
            self.markable.push(id);
        }
        if can_unmark {
            self.unmarkable.push(id);
        }
        if can_mark || can_unmark {
            self.selectable.push(id);
        }
        Ok(())
    }

    /// The values for the template, after those of the group.
    fn view(&self, mut group: PhpArray) -> PhpArray {
        let oldest = self.oldest.as_ref();
        for (name, value) in [
            ("duration", self.duration.into()),
            ("amount", self.amount.into()),
            ("rate_hidden", self.hides_amount.into()),
            ("no_amount", self.without_amount.into()),
            (
                "oldest",
                oldest.map_or(Value::Null, |(_, begin)| begin.clone()),
            ),
            ("markable_ids", list(&self.markable).into()),
            ("unmarkable_ids", list(&self.unmarkable).into()),
            ("selectable_ids", list(&self.selectable).into()),
        ] {
            group.insert(name, value);
        }
        group
    }
}

/// The records of a project.
pub(crate) struct ProjectGroup {
    id: i64,
    project: Object,
    pub(crate) name: String,
    items: Vec<Value>,
    pub(crate) sums: Sums,
}

/// The projects of a customer.
pub(crate) struct CustomerGroup {
    id: i64,
    customer: Object,
    pub(crate) name: String,
    pub(crate) currency: String,
    pub(crate) projects: Vec<ProjectGroup>,
    sums: Sums,
}

/// The records of the page.
#[derive(Default)]
pub(crate) struct Groups {
    pub(crate) customers: Vec<CustomerGroup>,
    rows: PhpArray,
    pub(crate) sums: Sums,
    count: i64,
    /// The sums of the amounts by currency.
    amounts: Vec<(String, f64)>,
}

impl Groups {
    /// `grouped($user, $filter, $dateFrom, $dateTo)`.
    pub(crate) fn load(
        services: &Services,
        viewer: Viewer,
        filter: &Filter,
        range: Range,
    ) -> Result<Self, Throwable> {
        let mut groups = Self::default();
        for record in find(&services.database, viewer, filter, range).map_err(throwable)? {
            let row = Row::of(services, &record)?;
            groups.add(&record, &row).map_err(throwable)?;
        }
        groups.customers.sort_by(|a, b| compare(&a.name, &b.name));
        for customer in &mut groups.customers {
            customer.projects.sort_by(|a, b| compare(&a.name, &b.name));
        }
        Ok(groups)
    }

    fn add(&mut self, record: &Timesheet, row: &Row) -> Result<(), Thrown> {
        let (Some(project), Some(customer)) = (record.project()?, record.customer()?) else {
            return Ok(());
        };
        self.count += 1;
        self.sums.add(record, row)?;
        self.rows.insert(id(record.object())?, row.view().into());

        let customer_id = id(&customer)?;
        let place = self.customers.iter().position(|one| one.id == customer_id);
        let place = place.map_or_else(
            || {
                self.customers.push(CustomerGroup {
                    id: customer_id,
                    name: read_text(&customer, "name")?,
                    currency: read_text(&customer, "currency")?,
                    customer,
                    projects: Vec::new(),
                    sums: Sums::default(),
                });
                Ok::<_, Thrown>(self.customers.len() - 1)
            },
            Ok,
        )?;
        let group = &mut self.customers[place];
        group.sums.add(record, row)?;
        if row.has(Right::Rate) {
            let rate = record.rate()?;
            let mut amounts = self.amounts.iter_mut();
            match amounts.find(|(currency, _)| *currency == group.currency) {
                Some((_, amount)) => *amount += rate,
                None => self.amounts.push((group.currency.clone(), rate)),
            }
        }

        let project_id = id(&project)?;
        let place = group.projects.iter().position(|one| one.id == project_id);
        let place = place.map_or_else(
            || {
                group.projects.push(ProjectGroup {
                    id: project_id,
                    name: read_text(&project, "name")?,
                    project,
                    items: Vec::new(),
                    sums: Sums::default(),
                });
                Ok::<_, Thrown>(group.projects.len() - 1)
            },
            Ok,
        )?;
        let group = &mut group.projects[place];
        group.items.push(record.value());
        group.sums.add(record, row)
    }

    /// `groups`, `rows`, `totals` and the ids for the template.
    pub(crate) fn view(&self) -> PhpArray {
        let groups = self.customers.iter().map(|group| {
            let projects = group.projects.iter().map(|project| {
                let view = php_array![
                    "project" => Value::Object(project.project.clone()),
                    "items" => PhpArray::list(project.items.iter().cloned()),
                ];
                (project.id, Value::from(project.sums.view(view)))
            });
            let view = php_array![
                "customer" => Value::Object(group.customer.clone()),
                "currency" => group.currency.as_str(),
                "projects" => PhpArray::from_iter(projects),
            ];
            (group.id, Value::from(group.sums.view(view)))
        });
        let amounts = self.amounts.iter();
        let amounts = amounts.map(|(currency, amount)| (currency.as_str(), Value::from(*amount)));
        let totals = php_array![
            "duration" => self.sums.duration,
            "count" => self.count,
            "amounts" => PhpArray::from_iter(amounts),
            "rate_hidden" => self.sums.hides_amount,
            "no_amount" => self.sums.without_amount,
            "customers" => i64::try_from(self.customers.len()).unwrap_or(i64::MAX),
        ];
        php_array![
            "groups" => PhpArray::from_iter(groups),
            "rows" => self.rows.clone(),
            "totals" => totals,
            "markable_ids" => list(&self.sums.markable),
            "unmarkable_ids" => list(&self.sums.unmarkable),
        ]
    }
}
