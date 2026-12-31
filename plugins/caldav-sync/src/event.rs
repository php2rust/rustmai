//! `Sync/EventFactory.php`: a record as an event of iCalendar.

use kimai_rs::doctrine::entity::{id, read, read_text, related, text as text_of};
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::url::parse_url;
use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use symfony_routing::url_generator::ReferenceType;

use crate::colors::nearest;
use crate::settings::Settings;

const PREFIX: &str = "kimai-";
const SUFFIX: &str = ".ics";
const DEFAULT_HOST: &str = "kimai";
/// The longest line in bytes. The space at the start of the next line is a part of it.
const LINE_LENGTH: usize = 75;
const BREAK: &str = "\r\n";
/// The time of the last change, which is different each time.
const STAMP: &str = "DTSTAMP:";

/// `resourceName($id)`.
pub(crate) fn resource_name(id: i64) -> String {
    format!("{PREFIX}{id}{SUFFIX}")
}

/// `isOwn($resource)`: this plugin wrote the event.
pub(crate) fn is_own(resource: &str) -> bool {
    let id = resource.strip_prefix(PREFIX);
    let id = id.and_then(|rest| rest.strip_suffix(SUFFIX));
    id.is_some_and(|id| !id.is_empty() && id.bytes().all(|digit| digit.is_ascii_digit()))
}

/// `utc($moment)`.
fn utc(date: &DateTimeImmutable) -> Result<String, Thrown> {
    let zone = DateTimeZone::new("UTC").map_err(|error| thrown(&error))?;
    Ok(date.set_timezone(&zone).format("Ymd\\THis\\Z"))
}

/// `text($value)`: a text without the signs that iCalendar uses.
fn text(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    let mut letters = value.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' | ';' | ',' => escaped.extend(['\\', letter]),
            '\r' | '\n' => {
                if letter == '\r' {
                    letters.next_if_eq(&'\n');
                }
                escaped.push_str("\\n");
            }
            _ => escaped.push(letter),
        }
    }
    escaped
}

/// `fold($line)`: a long line goes on in the next one after a space.
fn fold(line: &str) -> String {
    let mut folded = String::with_capacity(line.len());
    let mut length = 0;
    for letter in line.chars() {
        if length + letter.len_utf8() > LINE_LENGTH {
            folded.push_str(BREAK);
            folded.push(' ');
            length = 1;
        }
        folded.push(letter);
        length += letter.len_utf8();
    }
    folded
}

/// `normalize($ics)`: the lines of an event without the time of the change.
pub(crate) fn normalize(event: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in event.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        match (lines.last_mut(), line.strip_prefix([' ', '\t'])) {
            (Some(last), Some(rest)) => last.push_str(rest),
            _ => lines.push(line.to_owned()),
        }
    }
    let blanks = [' ', '\t', '\n', '\r', '\0', '\x0b'];
    let lines = lines.into_iter();
    let lines = lines.map(|line| line.trim_end_matches(blanks).to_owned());
    lines
        .filter(|line| !line.is_empty() && !line.starts_with(STAMP))
        .collect()
}

/// The name and the colour of an entity.
struct Part {
    name: Option<String>,
    color: Option<String>,
}

impl Part {
    fn new(entity: Option<&Object>) -> Result<Self, Thrown> {
        let value = |property| entity.map_or(Ok(Value::Null), |entity| read(entity, property));
        let color = value("color")?;
        Ok(Self {
            name: text_of(&value("name")?),
            color: text_of(&color).filter(|_| color.is_truthy()),
        })
    }

    fn name(&self) -> &str {
        self.name.as_deref().unwrap_or("?")
    }
}

/// `link($timesheet)`: the page of the record in the language of its user.
fn link(
    services: &Services,
    settings: &Settings,
    record: &Object,
) -> Result<Option<String>, Thrown> {
    if settings.kimai_url.is_empty() {
        return Ok(None);
    }
    let user = related(record, "user")?;
    let user = user.as_ref().map(User::from_entity).transpose()?;
    let languages = user.as_ref().map(User::language).into_iter().chain(["en"]);
    let id = id(record)?;
    let path = languages.filter_map(|language| {
        let parameters = php_array!["id" => id, "_locale" => language];
        let path = ReferenceType::AbsolutePath;
        let router = &services.router;
        router.generate(b"timesheet_edit", parameters, path).ok()
    });
    let path = path.map(|path| path.to_string_lossy().into_owned()).next();
    Ok(path.map(|path| format!("{}{path}", settings.kimai_url)))
}

/// `build($timesheet)`: none for a record that is not finished.
pub(crate) fn build(
    services: &Services,
    settings: &Settings,
    record: &Object,
) -> Result<Option<String>, Thrown> {
    let Some(timesheet) = Timesheet::of(&Value::Object(record.clone())) else {
        return Ok(None);
    };
    let (Some(begin), Some(end)) = (timesheet.begin()?, timesheet.end()?) else {
        return Ok(None);
    };
    let project = timesheet.project()?;
    let customer = project.as_ref().map(|project| related(project, "customer"));
    let customer = Part::new(customer.transpose()?.flatten().as_ref())?;
    let activity = Part::new(timesheet.activity()?.as_ref())?;
    let project = Part::new(project.as_ref())?;
    let mut title = format!("{} › {}", customer.name(), project.name());
    if let Some(name) = activity.name.as_deref().filter(|name| !name.is_empty()) {
        title.push_str(" · ");
        title.push_str(name);
    }
    // iCalendar wants the end after the begin.
    let end = if end.get_timestamp() <= begin.get_timestamp() {
        let later = begin.modify("+1 minute");
        later.map_err(|error| thrown(&error))?
    } else {
        end
    };
    let host = parse_url(settings.kimai_url.as_bytes()).and_then(|url| url.host);
    let host = host.map(|host| String::from_utf8_lossy(&host).into_owned());
    let host = host.as_deref().filter(|host| !host.is_empty());
    let host = host.unwrap_or(DEFAULT_HOST);
    let id = id(record)?;
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_owned(),
        "VERSION:2.0".to_owned(),
        "PRODID:-//Kimai CalDavSyncBundle//EN".to_owned(),
        "CALSCALE:GREGORIAN".to_owned(),
        "BEGIN:VEVENT".to_owned(),
        format!("UID:{PREFIX}{id}@{host}"),
        format!("{STAMP}{}", utc(&DateTimeImmutable::now())?),
        format!("DTSTART:{}", utc(&begin)?),
        format!("DTEND:{}", utc(&end)?),
        format!("SUMMARY:{}", text(&title)),
    ];
    let description = read_text(record, "description")?;
    let description = description.trim();
    if !description.is_empty() {
        lines.push(format!("DESCRIPTION:{}", text(description)));
    }
    let names = [customer.name.clone(), project.name.clone()];
    let names = names.into_iter().flatten().chain(timesheet.tag_names()?);
    let mut categories: Vec<String> = Vec::new();
    for name in names.filter(|name| !name.trim().is_empty()) {
        let name = text(&name);
        if !categories.contains(&name) {
            categories.push(name);
        }
    }
    if !categories.is_empty() {
        lines.push(format!("CATEGORIES:{}", categories.join(",")));
    }
    let color = activity.color.or(project.color).or(customer.color);
    if let Some(color) = color.as_deref().and_then(nearest) {
        lines.push(format!("COLOR:{color}"));
    }
    if let Some(link) = link(services, settings, record)? {
        lines.push(format!("URL:{link}"));
    }
    lines.extend(["TRANSP:TRANSPARENT", "END:VEVENT", "END:VCALENDAR"].map(str::to_owned));
    let mut event = String::new();
    for line in &lines {
        event.push_str(&fold(line));
        event.push_str(BREAK);
    }
    Ok(Some(event))
}
