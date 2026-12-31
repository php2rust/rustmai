//! `src/Controller/QuickEntryController.php`: the page with the times of a
//! week in one table.

use std::collections::BTreeMap;
use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, date_of, thrown};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::calendar::{Profile, data};
use super::entity_pages::signed_in;
use super::form_page::{UPDATE_ERROR, UPDATE_SUCCESS};
use super::page_setup::PageSetup;
use super::timesheet_form::{FormPage, find};
use super::{action, deny_access_unless_granted, flash, redirect_to, render, url};
use crate::date_time_factory::{DateTimeFactory, modify};
use crate::doctrine::entity::{id_of, text};
use crate::doctrine::mapping::USER;
use crate::error::throwable;
use crate::form::date_range::DateRange;
use crate::form::quick_entry::{QUICK_ENTRY_FORM, WEEK_BY_USER_FORM};
use crate::own_field::{self, Location, Owner};
use crate::project::is_visible_at;
use crate::quick_entry::{self, Row};
use crate::repository::query::TimesheetQuery;
use crate::repository::timesheet::find_all;
use crate::services::Services;
use crate::timesheet::favorite::favorites;
use crate::timesheet::record::Timesheet;
use crate::user::User;
use crate::working_time;

const CLASS: &str = "App\\Controller\\QuickEntryController";

pub(super) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "quickEntry", vec![], show))
}

/// The records of one project and activity, one for each day.
struct Work {
    project: Option<Object>,
    activity: Option<Object>,
    /// A record can have another time zone, and then a day that is not in the
    /// week.
    days: Vec<(String, Option<DateTimeImmutable>, Option<Timesheet>)>,
}

/// The week that the page shows.
struct Week {
    begin: DateTimeImmutable,
    end: DateTimeImmutable,
    days: Vec<DateTimeImmutable>,
}

impl Week {
    fn of(dates: &DateTimeFactory, date: &DateTimeImmutable) -> Result<Self, Thrown> {
        let (begin, end) = (dates.start_of_week(date)?, dates.end_of_week(date)?);
        let mut days = Vec::new();
        let mut day = begin.clone();
        while day < end {
            let next = modify(&day, "+1 day")?;
            days.push(day);
            day = next;
        }
        Ok(Self { begin, end, days })
    }

    /// A row without records.
    fn work_of(&self, record: &Timesheet) -> Result<Work, Thrown> {
        let days = self.days.iter();
        let days = days.map(|day| (key(day), Some(day.clone()), None));
        Ok(Work {
            project: record.project()?,
            activity: record.activity()?,
            days: days.collect(),
        })
    }

    /// The days for the template.
    fn value(&self) -> PhpArray {
        let mut days = PhpArray::new();
        for day in &self.days {
            let value = php_array!["day" => DateTime::object(day.clone())];
            days.insert(key(day).as_str(), value.into());
        }
        days
    }
}

fn key(day: &DateTimeImmutable) -> String {
    day.format("Y-m-d")
}

/// `buildGroupIdentifier($timesheet, $metaFields, $counter)`: records with
/// other values of the own fields get other rows.
fn identifier(record: &Timesheet, fields: &[Object], counter: usize) -> Result<String, Thrown> {
    let id = |entity: Option<Object>| {
        let id = entity.as_ref().map(id_of).transpose()?.flatten();
        Ok::<_, Thrown>(id.map_or_default(|id| id.to_string()))
    };
    let mut identifier = format!("{}_{}", id(record.project()?)?, id(record.activity()?)?);
    if counter > 0 {
        identifier.push('_');
        identifier.push_str(&counter.to_string());
    }
    for field in fields {
        let name = own_field::name(field)?;
        let field = own_field::field(record.object(), &name)?;
        let value = field.as_ref().map(own_field::value).transpose()?;
        let value = value.as_ref().and_then(text).unwrap_or_default();
        identifier.extend(["_", &name, "#", &value]);
    }
    Ok(identifier)
}

/// The stored records of the week as rows. A second record of a day with the
/// same work gets another row.
fn stored_rows(
    week: &Week,
    records: Vec<Object>,
    fields: &[Object],
) -> Result<Vec<(String, Work)>, Thrown> {
    let mut rows: BTreeMap<String, Work> = BTreeMap::new();
    for record in records.into_iter().map(Timesheet::from_object) {
        let Some(begin) = record.begin()? else {
            continue;
        };
        let day = key(&begin);
        let has_record = |id: &str| {
            let days = rows.get(id).map(|work| &work.days);
            days.is_some_and(|days| {
                let mut days = days.iter();
                days.any(|(name, _, record)| *name == day && record.is_some())
            })
        };
        let mut counter = 0;
        let mut id = identifier(&record, fields, counter)?;
        while has_record(&id) {
            counter += 1;
            id = identifier(&record, fields, counter)?;
        }
        let work = match rows.entry(id) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(week.work_of(&record)?)
            }
        };
        if let Some(cell) = work.days.iter_mut().find(|(name, ..)| *name == day) {
            cell.2 = Some(record);
        } else {
            work.days.push((day, None, Some(record)));
        }
    }
    Ok(rows.into_iter().collect())
}

/// The page for a user and a week.
struct WeekPage<'a> {
    page: FormPage<'a>,
    services: &'a Arc<Services>,
    profile: &'a Profile,
    /// The user of the records.
    owner: Object,
    week: Week,
    /// The own fields that the rows have.
    fields: Vec<Object>,
}

impl WeekPage<'_> {
    /// Adds rows with the work that the user often does.
    fn add_recent(&self, rows: &mut Vec<(String, Work)>) -> Result<(), Throwable> {
        let configuration = &self.services.configuration;
        let amount = to_int(&configuration.find("quick_entry.recent_activities"));
        let amount = usize::try_from(amount).unwrap_or(0);
        if amount == 0 {
            return Ok(());
        }
        let weeks = to_int(&configuration.find("quick_entry.recent_activity_weeks"));
        let oldest = (weeks > 0).then(|| modify(&self.week.begin, &format!("-{weeks} weeks")));
        let oldest = oldest.transpose().map_err(throwable)?;
        let owner = self.services.viewer(&self.profile.user)?;
        let found = favorites(&self.services.database, &owner, amount).map_err(throwable)?;
        for favorite in found {
            let record = favorite.record;
            let begin = record.begin().map_err(throwable)?;
            let is_old = oldest
                .as_ref()
                .is_some_and(|oldest| Some(oldest) > begin.as_ref());
            if is_old && !favorite.is_favorite {
                continue;
            }
            let id = identifier(&record, &self.fields, 0).map_err(throwable)?;
            if rows.iter().any(|(other, _)| *other == id) {
                continue;
            }
            if let Some(project) = record.project().map_err(throwable)? {
                let is_visible = |date| is_visible_at(&project, date).map_err(throwable);
                // A project can begin and end in the week. It is better not
                // to have its row than to have those that ended.
                if !is_visible(&self.week.begin)? && !is_visible(&self.week.end)? {
                    continue;
                }
            }
            if self.services.is_granted_on("start", &record.value())? {
                rows.push((id, self.week.work_of(&record).map_err(throwable)?));
            }
        }
        Ok(())
    }

    /// An empty record for a cell of the table.
    fn empty_record(
        &self,
        day: &DateTimeImmutable,
        begin: &DateTimeImmutable,
        work: Option<&Work>,
    ) -> Result<Timesheet, Thrown> {
        let record = Timesheet::new(&self.owner)?;
        record.set_duration(None)?;
        if let Some(work) = work {
            if let Some(project) = &work.project {
                record.set_project(project)?;
            }
            if let Some(activity) = &work.activity {
                record.set_activity(activity)?;
            }
        }
        let part = |format| begin.format(format).parse().unwrap_or_default();
        let time = day.set_time(part("H"), part("i"), 0, 0);
        record.set_begin(&time.map_err(|error| thrown(&error))?)?;
        self.page.service.prepare(&record, &PhpArray::new())?;
        Ok(record)
    }

    /// A row of the form for the work.
    fn row(&self, work: &Work, begin: &DateTimeImmutable) -> Result<Value, Thrown> {
        let mut records = Vec::new();
        for (_, day, record) in &work.days {
            records.push(match (record, day) {
                (Some(record), _) => record.clone(),
                (None, Some(day)) => self.empty_record(day, begin, Some(work))?,
                (None, None) => continue,
            });
        }
        let (project, activity) = (work.project.clone(), work.activity.clone());
        let owner = &self.owner;
        Row::value_of(owner, project, activity, &records, &self.fields, false)
    }

    /// A row in which the user can select the work.
    fn empty_row(&self, begin: &DateTimeImmutable, is_prototype: bool) -> Result<Value, Thrown> {
        let days = self.week.days.iter();
        let records: Vec<_> = days
            .map(|day| self.empty_record(day, begin, None))
            .collect::<Result<_, _>>()?;
        let owner = &self.owner;
        Row::value_of(owner, None, None, &records, &self.fields, is_prototype)
    }

    /// The rows of the form, and the hidden row for new ones. Without a
    /// `least` number of rows, the user cannot make new ones.
    fn rows(
        &self,
        work: &[(String, Work)],
        begin: &DateTimeImmutable,
        least: Option<usize>,
    ) -> Result<(PhpArray, Value), Thrown> {
        let mut rows = Vec::new();
        for (_, work) in work {
            rows.push(self.row(work, begin)?);
        }
        let Some(least) = least else {
            return Ok((PhpArray::list(rows), Value::Null));
        };
        let prototype = self.empty_row(begin, true)?;
        while rows.len() < least {
            rows.push(self.empty_row(begin, false)?);
        }
        Ok((PhpArray::list(rows), prototype))
    }

    /// Saves the durations; the result tells if there was a change to save.
    /// An empty duration deletes a record.
    fn save(&self, rows: &[Row]) -> Result<bool, Throwable> {
        let (mut changed, mut deleted) = (Vec::new(), Vec::new());
        for record in rows.iter().flat_map(Row::records) {
            let is_granted = |attribute| {
                let value = record.value();
                self.services.is_granted_on(attribute, &value)
            };
            if record.id().map_err(throwable)?.is_none() {
                let has_duration = record.duration().map_err(throwable)?.is_some();
                if has_duration && is_granted("create")? {
                    changed.push(record);
                }
                continue;
            }
            let is_empty = record.stored_duration().map_err(throwable)?.is_none();
            // A running record has no duration too.
            if is_empty && !record.is_running().map_err(throwable)? {
                if is_granted("delete")? {
                    deleted.push(record);
                }
            } else if is_granted("edit")? {
                changed.push(record);
            }
        }
        let service = &self.page.service;
        let result = if deleted.is_empty() {
            Ok(())
        } else {
            service.delete_all(&deleted)
        };
        let result = result.and_then(|()| {
            if changed.is_empty() {
                Ok(())
            } else {
                service.store_all(&changed)
            }
        });
        if let Err(error) = result {
            self.page.flash_error(&error.into(), UPDATE_ERROR)?;
            return Ok(false);
        }
        Ok(!changed.is_empty() || !deleted.is_empty())
    }
}

/// The form for the week and the user.
fn week_form(
    services: &Arc<Services>,
    request: &RequestHandle,
    page: &FormPage<'_>,
    current: &User,
    today: &Value,
) -> Result<FormRef, Throwable> {
    let user = Value::Object(find(services, USER, current.id())?);
    let options = php_array![
        "method" => "GET",
        "include_user" => services.is_granted("view_other_timesheet")?,
        "start_date" => today.clone(),
        "attr" => php_array!["name" => "quick_entry_weekrange_form"],
    ];
    let values = StdClass::object(php_array!["date" => today.clone(), "user" => user]);
    let form = page
        .factory
        .create_named("", WEEK_BY_USER_FORM, values, options);
    let form = form.map_err(throwable)?;
    let submitted = request.with(|request| request.query().all().clone());
    form.submit(submitted.into(), false).map_err(throwable)?;
    Ok(form)
}

/// `quickEntry()`.
fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "quick-entry")?;
    let current = signed_in(services)?;
    let dates = DateTimeFactory::for_user(&current).map_err(throwable)?;
    let today = DateTime::object(dates.date("now").map_err(throwable)?);
    let page = FormPage::new(&super::timesheet::OWN, services, request)?;
    let week_form = week_form(services, request, &page, &current, &today)?;
    let profile = Profile::of(services, &data(&week_form, "user", Value::Null)?)?;
    let dates = DateTimeFactory::for_user(&profile.user).map_err(throwable)?;
    let begin = match date_of(&data(&week_form, "date", today)?) {
        Some(date) => date,
        None => dates.date("now").map_err(throwable)?,
    };
    let week_page = WeekPage {
        page,
        services,
        profile: &profile,
        owner: find(services, USER, profile.user.id())?,
        week: Week::of(&dates, &begin).map_err(throwable)?,
        fields: own_field::columns(Owner::Timesheet, Location::QuickEntry).map_err(throwable)?,
    };
    let week = &week_page.week;

    // A user sees all own records, but of others only those with a work to
    // which the user has access.
    let viewer = if profile.is_other {
        Some(services.viewer(&current)?)
    } else {
        None
    };
    let query = TimesheetQuery {
        users: vec![profile.user.id()],
        begin: Some(week.begin.clone()),
        end: Some(week.end.clone()),
        ..TimesheetQuery::new(viewer)
    };
    let records = find_all(&services.database, &query).map_err(throwable)?;
    let mut work = stored_rows(week, records, &week_page.fields).map_err(throwable)?;
    let defaults = (!profile.is_other).then_some(&services.configuration);
    let is_locked =
        working_time::is_approved(&services.database, &profile.user, defaults, &week.end)
            .map_err(throwable)?;
    if !is_locked {
        week_page.add_recent(&mut work)?;
    }

    let default_begin = text(&services.configuration.find("timesheet.default_begin"));
    let default_begin = dates.date(&default_begin.unwrap_or_default());
    let can_create = services.is_granted(if profile.is_other {
        "create_other_timesheet"
    } else {
        "create_own_timesheet"
    })?;
    let least = can_create.then(|| {
        let least = services.configuration.find("quick_entry.minimum_rows");
        let least = usize::try_from(to_int(&least)).unwrap_or(0);
        if is_locked { 0 } else { least }
    });
    let (rows, prototype) = week_page
        .rows(&work, &default_begin.map_err(throwable)?, least)
        .map_err(throwable)?;
    let options = php_array![
        "prototype_data" => prototype,
        "end_date" => DateTime::object(week.end.clone()),
    ];
    let form = week_page.page.factory.create(
        QUICK_ENTRY_FORM,
        quick_entry::week(&rows).map_err(throwable)?,
        options,
    );
    let form = form.map_err(throwable)?;
    if week_page.page.is_sent(&form)? {
        let data = form.get_data().map_err(throwable)?;
        let rows = quick_entry::sent_rows(&data, &rows).map_err(throwable)?;
        if week_page.save(&rows)? {
            flash(request, "success", UPDATE_SUCCESS)?;
            let parameters = php_array!["date" => key(&begin), "user" => profile.user.id()];
            let url = text(&url(services, "quick_entry", parameters)?);
            return redirect_to(url.unwrap_or_default(), 302);
        }
    }

    let range = Value::new_object(DateRange {
        begin: Some(week.begin.clone()),
        end: Some(week.end.clone()),
    });
    let payload = php_array!["user" => profile.value.clone(), "query" => range.clone()];
    let week_view = week_form.create_view(None).map_err(throwable)?;
    let setup = PageSetup::new("quick_entry.title")
        .with_help("weekly-times.html")
        .with_pagination_form(view_object(&week_view))
        .with_entity_actions("weekly-times", "index", payload);
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => setup.value(),
        "days" => week.value(),
        "form" => view_object(&view),
        "metaColumns" => PhpArray::list(week_page.fields.iter().cloned().map(Value::Object)),
        "locked" => is_locked,
        "user" => profile.value.clone(),
        "query" => range,
    ];
    render(services, request, "quick-entry/index.html.twig", parameters)
}
