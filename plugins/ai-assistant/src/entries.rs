//! `Service/TimeEntryService.php`.

use std::sync::Arc;

use kimai_rs::doctrine::entity::{read_text, write};
use kimai_rs::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT};
use kimai_rs::mail::exception;
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::user::User;
use kimai_rs::user::external::load;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::functions::round;
use php2rs_compatibility_tools::value::ops::{div, mul, to_float, to_int};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;

/// The names that a missing value gets.
const NO_CLIENT: &str = "Unknown Client";
const NO_PROJECT: &str = "General";
const NO_WORK: &str = "General work";
const ACTIVITY_NAME: &str = "Work";
/// An entry without times begins at this hour.
const FIRST_HOUR: i64 = 9;
/// The minutes of an entry without a duration.
const USUAL_DURATION: i64 = 60;
const MINUTES_PER_HOUR: i64 = 60;
/// Only a description with fewer bytes or words can be a project.
const LONGEST_NAME: usize = 50;
const MOST_WORDS: usize = 3;

/// The value of an entry, or null.
fn value(entry: &Value, name: &str) -> Value {
    let Value::Array(values) = entry else {
        return Value::Null;
    };
    values.get(&Key::from(name)).cloned().unwrap_or_default()
}

/// The text of an entry, or `None` for null.
fn text(entry: &Value, name: &str) -> Result<Option<String>, Thrown> {
    match value(entry, name) {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text.to_string_lossy().into_owned())),
        _ => Err(exception(format!("The value \"{name}\" is not a text"))),
    }
}

/// A text that is not empty for PHP.
fn filled(text: Option<String>) -> Option<String> {
    text.filter(|text| !matches!(text.as_str(), "" | "0"))
}

/// The service for one request.
pub(crate) struct Entries<'a> {
    manager: &'a Arc<EntityManager>,
    user: Object,
    zone: DateTimeZone,
}

impl<'a> Entries<'a> {
    pub(crate) fn new(services: &'a Services, user: &User) -> Result<Self, Thrown> {
        let entity = load(&services.database, user)?;
        Ok(Self {
            manager: services.database.manager()?,
            user: entity.ok_or_else(|| exception("The user does not exist"))?,
            zone: DateTimeZone::new(user.timezone()).map_err(exception)?,
        })
    }

    fn find(&self, class: &str, criteria: &PhpArray) -> Result<Option<Object>, Thrown> {
        run_now(
            self.manager
                .get_repository(class)?
                .find_one_by(criteria, None),
        )
    }

    fn save(&self, entity: Object) -> Result<Object, Thrown> {
        self.manager.persist(&entity)?;
        run_now(self.manager.flush())?;
        Ok(entity)
    }

    /// `findOrCreateCustomer($name)`.
    fn customer(&self, entry: &Value) -> Result<Object, Thrown> {
        let name = text(entry, "client")?.unwrap_or_else(|| NO_CLIENT.to_owned());
        if let Some(customer) = self.find(CUSTOMER, &php_array!["name" => name.as_str()])? {
            return Ok(customer);
        }
        let customer = construct(CUSTOMER, &[name.into()])?;
        write(&customer, "country", "US".into())?;
        write(&customer, "currency", "USD".into())?;
        // The original forgets it, and the database refuses the customer.
        let zone = self.zone.get_name();
        write(&customer, "timezone", zone.into())?;
        self.save(customer)
    }

    fn existing_project(&self, name: &str, customer: &Object) -> Result<Option<Object>, Thrown> {
        let customer = Value::Object(customer.clone());
        self.find(PROJECT, &php_array!["name" => name, "customer" => customer])
    }

    /// `findOrCreateProject($name, $customer)`.
    fn project(&self, name: &str, customer: &Object) -> Result<Object, Thrown> {
        if let Some(project) = self.existing_project(name, customer)? {
            return Ok(project);
        }
        let project = construct(PROJECT, &[])?;
        write(&project, "name", name.into())?;
        write(&project, "customer", Value::Object(customer.clone()))?;
        self.save(project)
    }

    /// `findDefaultActivity()`.
    fn activity(&self) -> Result<Object, Thrown> {
        if let Some(activity) = self.find(ACTIVITY, &php_array!["name" => ACTIVITY_NAME])? {
            return Ok(activity);
        }
        let activity = construct(ACTIVITY, &[])?;
        write(&activity, "name", ACTIVITY_NAME.into())?;
        self.save(activity)
    }

    /// `previewEntries($entries, $user)`.
    pub(crate) fn preview(&self, entries: &Value) -> Result<PhpArray, Thrown> {
        let Value::Array(entries) = entries else {
            return Err(exception("The entries are not a list"));
        };
        let row = |entry| self.preview_entry(entry).map(Value::from);
        let rows = entries.values().map(row).collect::<Result<Vec<_>, _>>()?;
        Ok(PhpArray::list(rows))
    }

    fn preview_entry(&self, entry: &Value) -> Result<PhpArray, Thrown> {
        let customer = self.customer(entry)?;
        let project = text(entry, "project")?;
        let project = self.project(project.as_deref().unwrap_or(NO_PROJECT), &customer)?;
        let activity = self.activity()?;
        let (duration, rate) = (value(entry, "duration"), value(entry, "rate"));
        let hours = div(&duration, &Value::Int(MINUTES_PER_HOUR))?;
        let total = round(&mul(&hours, &rate)?, 2)?;
        Ok(php_array![
            "date" => value(entry, "date"),
            "start_time" => value(entry, "start_time"),
            "end_time" => value(entry, "end_time"),
            "duration" => duration,
            "description" => value(entry, "description"),
            "customer" => read_text(&customer, "name")?,
            "project" => read_text(&project, "name")?,
            "activity" => read_text(&activity, "name")?,
            "billable" => value(entry, "billable"),
            "rate" => rate,
            "total" => total,
        ])
    }

    /// `createTimesheetEntries($entries, $user)` and `saveEntries($timesheets)`:
    /// how many records there are now.
    pub(crate) fn store(&self, entries: &PhpArray) -> Result<i64, Thrown> {
        let records = entries.values().map(|entry| self.record(entry));
        let records = records.collect::<Result<Vec<_>, _>>()?;
        let count = i64::try_from(records.len()).map_err(exception)?;
        for record in records {
            self.manager.persist(record.object())?;
        }
        // The flush has its own transaction.
        run_now(self.manager.flush())?;
        Ok(count)
    }

    /// `createTimesheetFromEntry($entry, $user)`.
    fn record(&self, entry: &Value) -> Result<Timesheet, Thrown> {
        let customer = self.customer(entry)?;
        let (project, description) = self.detect_project(entry, &customer)?;
        let project = self.project(&project, &customer)?;
        let activity = self.activity()?;
        let record = Timesheet::new(&self.user)?;
        record.set_project(&project)?;
        record.set_activity(&activity)?;
        record.set_description(Some(&description))?;
        let (begin, end) = self.times(entry)?;
        record.set_begin(&begin)?;
        record.set_end(Some(&end))?;
        let rate = value(entry, "rate");
        if value(entry, "billable").is_truthy() && rate.is_truthy() {
            record.set_hourly_rate(Some(to_float(&rate)))?;
        }
        Ok(record)
    }

    /// The begin and the end of an entry.
    fn times(&self, entry: &Value) -> Result<(DateTimeImmutable, DateTimeImmutable), Thrown> {
        let date = text(entry, "date")?.ok_or_else(|| exception("The date is missing"))?;
        let day =
            DateTimeImmutable::new(&date, Some(&self.zone)).map_err(|error| thrown(&error))?;
        let start = filled(text(entry, "start_time")?);
        if let (Some(start), Some(end)) = (start, filled(text(entry, "end_time")?)) {
            let time = |time: &str| {
                let text = format!("{date} {time}");
                DateTimeImmutable::create_from_format("Y-m-d H:i", &text, Some(&self.zone))
                    .map_err(|_| exception("Invalid date/time format"))
            };
            return Ok((time(&start)?, time(&end)?));
        }
        let begin = day.set_time(FIRST_HOUR, 0, 0, 0).map_err(exception)?;
        let duration = match value(entry, "duration") {
            Value::Null => USUAL_DURATION,
            duration => to_int(&duration),
        };
        let end = begin.modify(&format!("+{duration} minutes"));
        Ok((begin, end.map_err(exception)?))
    }

    /// `detectProjectName($entry, $customer)`: the project and the description.
    fn detect_project(&self, entry: &Value, customer: &Object) -> Result<(String, String), Thrown> {
        let description = filled(text(entry, "description")?);
        let project = filled(text(entry, "project")?).filter(|name| name != "null");
        let work = |name: &str| format!("Work on {name}");
        if let Some(project) = project {
            let description = description.unwrap_or_else(|| work(&project));
            return Ok((project, description));
        }
        let Some(description) = description else {
            return Ok((NO_PROJECT.to_owned(), NO_WORK.to_owned()));
        };
        if let Some((name, task)) = description.split_once(':') {
            let name = name.trim();
            if self.existing_project(name, customer)?.is_some() {
                let task = filled(Some(task.trim().to_owned()));
                return Ok((name.to_owned(), task.unwrap_or_else(|| work(name))));
            }
        }
        let name = description.trim();
        let is_word = name.len() <= LONGEST_NAME && !name.contains(' ');
        let can_be_name = is_word || name.split(' ').count() <= MOST_WORDS;
        if can_be_name && self.existing_project(name, customer)?.is_some() {
            return Ok((name.to_owned(), work(name)));
        }
        Ok((NO_PROJECT.to_owned(), description))
    }
}
