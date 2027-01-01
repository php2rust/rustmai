//! `Service/CalendarImportService.php` and `Service/ImportItem.php`: the rows
//! of the page, and the records for the rows that the user selects.

use kimai_rs::controller::locale;
use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::entity::{read, read_text, related};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::timesheet::service::{Error, TimesheetService};
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::regex::{MatchError, Pcre};
use php2rs_compatibility_tools::value::html::html_entity_decode;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::strip_tags::strip_tags;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::Throwable;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::account::{disconnect, is_on, save};
use crate::client::{Client, Stop, item, text_of};
use crate::link;
use crate::rules::trim;
use crate::target::{Targets, Texts};

/// `GoogleCalendarLink::TYPE_EVENT` and `TYPE_TASK`.
const EVENT: &str = "event";
const TASK: &str = "task";
const IGNORED_EVENTS: [&str; 4] = ["workingLocation", "outOfOffice", "birthday", "fromGmail"];
/// The value of `<input type="datetime-local">`.
const INPUT: &str = "Y-m-d\\TH:i";

/// A row: an event or a task.
pub(crate) struct Item {
    kind: &'static str,
    id: String,
    title: String,
    source: String,
    begin: DateTimeImmutable,
    end: DateTimeImmutable,
    project: Option<Object>,
    project_source: Option<&'static str>,
    activity: Option<Object>,
    activity_source: Option<&'static str>,
    description: String,
    is_selected: bool,
    /// The row has this record already.
    record: Option<Object>,
    pub(crate) error: Option<String>,
}

impl Item {
    /// A row with the id, the title and the description of its source.
    fn new(
        kind: &'static str,
        data: &Value,
        title: String,
        source: String,
        [begin, end]: [DateTimeImmutable; 2],
    ) -> Self {
        let description = title.clone();
        Self {
            kind,
            id: text_of(data, "id").unwrap_or_default(),
            title,
            source,
            begin,
            end,
            project: None,
            project_source: None,
            activity: None,
            activity_source: None,
            description,
            is_selected: false,
            record: None,
            error: None,
        }
    }

    fn key(&self) -> String {
        link::key(self.kind, &self.id)
    }

    /// The row for the template.
    pub(crate) fn value(&self) -> Value {
        let entity = |entity: &Option<Object>| entity.clone().map_or(Value::Null, Value::Object);
        let text = |text: Option<&str>| text.map_or(Value::Null, Value::from);
        Value::Array(php_array![
            "type" => self.kind,
            "key" => self.key(),
            "title" => self.title.as_str(),
            "begin" => DateTime::object(self.begin.clone()),
            "end" => DateTime::object(self.end.clone()),
            "project" => entity(&self.project),
            "projectSource" => text(self.project_source),
            "activity" => entity(&self.activity),
            "activitySource" => text(self.activity_source),
            "description" => self.description.as_str(),
            "selected" => self.is_selected,
            "registered" => self.record.is_some(),
            "timesheet" => entity(&self.record),
            "error" => text(self.error.as_deref()),
        ])
    }
}

/// The events and the tasks of one user.
pub(crate) struct Import<'a> {
    services: &'a Services,
    account: &'a Object,
    targets: &'a Targets,
    zone: DateTimeZone,
    translator: RequestTranslator,
    records: TimesheetService,
}

/// `toPlainText($html)`.
fn plain_text(html: &str) -> Result<String, MatchError> {
    let ends = Pcre::new(br"/<br\s*\/?>|<\/p>|<\/li>/i");
    let text = match ends {
        Ok(ends) => ends.replace(html.as_bytes(), b"\n")?,
        Err(_) => html.as_bytes().to_vec(),
    };
    let text = html_entity_decode(&strip_tags(&text, b""));
    Ok(trim(&String::from_utf8_lossy(&text)).to_owned())
}

/// A text without the blanks at its ends.
fn trimmed(data: &Value, name: &str) -> String {
    trim(&text_of(data, name).unwrap_or_default()).to_owned()
}

fn is_true(data: &Value, name: &str) -> bool {
    item(data, name) == Value::Bool(true)
}

impl<'a> Import<'a> {
    pub(crate) fn new(
        services: &'a Services,
        request: &RequestHandle,
        user: &User,
        account: &'a Object,
        targets: &'a Targets,
    ) -> Result<Self, Throwable> {
        let zone = DateTimeZone::new(user.timezone());
        Ok(Self {
            services,
            account,
            targets,
            zone: zone.map_err(|error| throwable(thrown(&error)))?,
            translator: RequestTranslator::new(locale(request)),
            records: services.timesheet_service(request, user)?,
        })
    }

    fn translated(&self, key: &str, values: &PhpArray) -> Result<String, Thrown> {
        let text = self
            .translator
            .trans(Some(key.as_bytes()), values, None, None)?;
        Ok(text.to_string_lossy().into_owned())
    }

    /// The time in an answer, in the time zone of the user.
    fn time(&self, text: &str) -> Result<DateTimeImmutable, Thrown> {
        let time = DateTimeImmutable::new(text, None).map_err(|error| thrown(&error))?;
        Ok(time.set_timezone(&self.zone))
    }

    /// The title, or a text in its place.
    fn title(&self, data: &Value, name: &str) -> Result<String, Thrown> {
        match trimmed(data, name).as_str() {
            "" | "0" => self.translated("gcal.no_title", &PhpArray::new()),
            title => Ok(title.to_owned()),
        }
    }

    /// `createEventItem()`: nothing for an event that the user does not want.
    fn event(&self, event: &Value) -> Result<Option<Item>, Thrown> {
        let kind = text_of(event, "eventType");
        let times = ["start", "end"].map(|name| text_of(&item(event, name), "dateTime"));
        let [Some(begin), Some(end)] = times else {
            return Ok(None);
        };
        let is_free = text_of(event, "transparency").as_deref() == Some("transparent");
        if text_of(event, "status").as_deref() == Some("cancelled")
            || kind.is_some_and(|kind| IGNORED_EVENTS.contains(&kind.as_str()))
            || is_free && is_on(self.account, "skipFree")?
        {
            return Ok(None);
        }
        let mut is_meeting = false;
        if let Value::Array(guests) = item(event, "attendees") {
            for guest in guests.values() {
                if !is_true(guest, "self") {
                    is_meeting |= !is_true(guest, "resource");
                } else if text_of(guest, "responseStatus").as_deref() == Some("declined")
                    && is_on(self.account, "skipDeclined")?
                {
                    return Ok(None);
                }
            }
        }
        let description = text_of(event, "description").unwrap_or_default();
        let source = plain_text(&description);
        let source = source.map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0));
        let times = [self.time(&begin)?, self.time(&end)?];
        let title = self.title(event, "summary")?;
        let mut item = Item::new(EVENT, event, title, source?, times);
        if is_meeting {
            let title = php_array!["%title%" => item.title.as_str()];
            item.description = self.translated("gcal.meeting_description", &title)?;
        }
        Ok(Some(item))
    }

    /// `createTaskItem()`: a task ends when the user completes it.
    fn task(&self, task: &Value) -> Result<Option<Item>, Thrown> {
        let is_completed = text_of(task, "status").as_deref() == Some("completed");
        let end = text_of(task, "completed").filter(|end| !end.is_empty());
        let Some(end) = end.filter(|_| is_completed && !is_true(task, "deleted")) else {
            return Ok(None);
        };
        let end = self.time(&end)?;
        let minutes = to_int(&read(self.account, "taskDuration")?);
        let begin = modify(&end, &format!("-{minutes} minutes"))?;
        let (title, notes) = (self.title(task, "title")?, trimmed(task, "notes"));
        Ok(Some(Item::new(TASK, task, title, notes, [begin, end])))
    }

    /// The answers of Google as rows.
    fn read(&self, from: &DateTimeImmutable, until: &DateTimeImmutable) -> Result<Vec<Item>, Stop> {
        let client = Client::new(self.services, self.account);
        let mut items = Vec::new();
        if is_on(self.account, "syncEvents")? {
            for event in client.events(from, until)? {
                items.extend(self.event(&event)?);
            }
        }
        if is_on(self.account, "syncTasks")? {
            for task in client.tasks(from, until)? {
                items.extend(self.task(&task)?);
            }
        }
        Ok(items)
    }

    /// `loadItems($account, $from, $until)`: the rows by their begin.
    pub(crate) fn load(
        &self,
        from: &DateTimeImmutable,
        until: &DateTimeImmutable,
    ) -> Result<Vec<Item>, Stop> {
        let items = self.read(from, until);
        if let Err(Stop::Google(refusal)) = &items
            && refusal.loses_access
        {
            disconnect(self.account)?;
        }
        // The account can have a new token, or none.
        save(&self.services.database, self.account)?;
        let mut items = items?;
        items.sort_by_key(|item| item.begin.format("U.u"));
        self.complete(&mut items)?;
        Ok(items)
    }

    /// Adds the known records, or the projects and activities that fit.
    fn complete(&self, items: &mut [Item]) -> Result<(), Thrown> {
        let ids = items.iter().map(|item| item.id.as_str().into()).collect();
        let links = link::find(&self.services.database, self.account, ids)?;
        let now = DateTimeImmutable::now();
        let rules = read_text(self.account, "mappingRules")?;
        for item in items {
            if let Some(link) = links.get(&item.key()) {
                item.record = related(link, "timesheet")?;
            }
            if item.record.is_some() {
                continue;
            }
            let texts = Texts {
                title: &item.title,
                description: &item.source,
                rules: &rules,
            };
            let project = self.targets.guess_project(texts)?;
            (item.project, item.project_source) = project.unzip();
            let activity = self.targets.guess_activity(item.project.as_ref(), texts)?;
            (item.activity, item.activity_source) = activity.unzip();
            // The user selects a row that has not ended.
            let is_complete = item.project.is_some() && item.activity.is_some();
            item.is_selected = is_complete && item.end <= now;
        }
        Ok(())
    }

    /// `parseDate($value, $timezone)`.
    fn sent_time(&self, row: &Value, name: &str) -> Option<DateTimeImmutable> {
        let Value::String(time) = item(row, name) else {
            return None;
        };
        let time = time.to_string_lossy();
        DateTimeImmutable::create_from_format(INPUT, &time, Some(&self.zone)).ok()
    }

    /// `applyInput($account, $items, $rows)`: the values that the user sent.
    /// Only the rows that were sent get a record.
    pub(crate) fn apply(&self, items: &mut [Item], rows: &PhpArray) -> Result<(), Thrown> {
        for item in items.iter_mut().filter(|item| item.record.is_none()) {
            let key = item.key();
            let Some(row @ Value::Array(_)) = rows.get(&Key::from(key.as_str())) else {
                item.is_selected = false;
                continue;
            };
            let number = |name| to_int(&self::item(row, name));
            item.is_selected = self::item(row, "selected").is_truthy();
            item.project = self.targets.project(number("project"))?;
            let project = item.project.as_ref();
            item.activity = self.targets.activity(number("activity"), project)?;
            (item.project_source, item.activity_source) = (None, None);
            item.description = trimmed(row, "description");
            if let Some(begin) = self.sent_time(row, "begin") {
                item.begin = begin;
            }
            if let Some(end) = self.sent_time(row, "end") {
                item.end = end;
            }
        }
        Ok(())
    }

    /// The record of a row, and the link between both.
    fn create(&self, item: &Item, link: Option<&Object>) -> Result<Object, Error> {
        let (Some(project), Some(activity)) = (&item.project, &item.activity) else {
            let text = self.translated("gcal.error_missing_target", &PhpArray::new())?;
            return Err(Error::Other(Thrown::new("LogicException", text, 0)));
        };
        let Some(user) = related(self.account, "user")? else {
            return Err(Error::Other(Thrown::new("LogicException", "No user", 0)));
        };
        let record = Timesheet::new(&user)?;
        record.set_begin(&item.begin)?;
        record.set_end(Some(&item.end))?;
        let duration = item.end.get_timestamp() - item.begin.get_timestamp();
        record.set_duration(Some(duration))?;
        record.set_project(project)?;
        record.set_activity(activity)?;
        let description = if item.description.is_empty() {
            &item.title
        } else {
            &item.description
        };
        record.set_description(Some(description))?;
        self.records.save(&record)?;

        // A record that was deleted leaves its link.
        let link = match link {
            Some(link) => link.clone(),
            None => link::new(self.account, item.kind, &item.id)?,
        };
        link::set(&link, record.value(), &item.title)?;
        save(&self.services.database, &link)?;
        Ok(record.object().clone())
    }

    /// The text for a row that has no record because of an error.
    fn describe(&self, error: &Error) -> Result<String, Thrown> {
        let key = match error {
            Error::Invalid(violations) if !violations.is_empty() => {
                let texts = violations.iter().map(|violation| {
                    let text = violation.get_message().to_php_string();
                    text.to_string_lossy().into_owned()
                });
                return Ok(texts.collect::<Vec<_>>().join(" "));
            }
            Error::Invalid(_) => return Ok(error.message()),
            Error::Denied(_) => "gcal.error_not_allowed",
            // The log has the details.
            Error::CannotStop(_) | Error::Other(_) => {
                tracing::error!("Google Calendar import failed: {}", error.message());
                "gcal.error_unexpected"
            }
        };
        self.translated(key, &PhpArray::new())
    }

    /// `register($account, $items)`: makes the records of the selected rows,
    /// and gives their number. A row that fails gets an error.
    pub(crate) fn register(&self, items: &mut [Item]) -> Result<usize, Thrown> {
        let database = &self.services.database;
        let ids = items.iter().map(|item| item.id.as_str().into()).collect();
        let links = link::find(database, self.account, ids)?;
        let mut created = 0;
        for item in items {
            if !item.is_selected || item.record.is_some() {
                continue;
            }
            let wrong = if item.project.is_none() || item.activity.is_none() {
                Some("gcal.error_missing_target")
            } else if item.end <= item.begin {
                Some("gcal.error_end_before_begin")
            } else {
                None
            };
            if let Some(key) = wrong {
                item.error = Some(self.translated(key, &PhpArray::new())?);
                continue;
            }
            match self.create(item, links.get(&item.key())) {
                Ok(record) => {
                    item.record = Some(record);
                    created += 1;
                }
                Err(error) => item.error = Some(self.describe(&error)?),
            }
            // After an error of the database no other row can be stored.
            if !database.manager()?.is_open() {
                break;
            }
        }
        Ok(created)
    }
}
