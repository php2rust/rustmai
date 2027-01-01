//! `Calendar/`: the feed with the plan of a user for other calendars.

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::constants::SOFTWARE;
use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id_of, read, read_text, related, text, write};
use kimai_rs::error::throwable;
use kimai_rs::routing::Router;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::hash::{Output, hash};
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::url::parse_url;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_kernel::exception::Throwable;
use symfony_routing::url_generator::ReferenceType;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::entity::{DAY, FEED_TOKEN, dates, hours_per_day, is_on, is_tentative, name_of};
use crate::repository::{filled, random_text};

/// `SETTING_COMMENTS` and the other settings.
pub(crate) const COMMENTS: &str = "planner.calendar_comments";
pub(crate) const COMMENTS_USER_CHOICE: &str = "planner.calendar_comments_user";
pub(crate) const HASH_TOKENS: &str = "planner.calendar_hash_tokens";
pub(crate) const INCLUDE: &str = "include";
/// `HASH_PLAIN_TOKENS_SQL`.
pub(crate) const HASH_PLAIN_TOKENS: &str = include_str!("hash_plain_tokens.sql");
/// The number of random bytes in a token.
const TOKEN_BYTES: i64 = 32;
/// The number of bytes in a line of a calendar.
const LINE: usize = 75;

/// A setting that is on or off. Nothing stored is the first value.
fn is_setting_on(configuration: &SystemConfiguration, name: &str, default: bool) -> bool {
    match configuration.find(name) {
        Value::Null => default,
        Value::Bool(is_on) => is_on,
        Value::Int(number) => number == 1,
        Value::String(text) if text.is_empty() => default,
        Value::String(text) => text == "1" || text == "true",
        _ => false,
    }
}

/// `CalendarFeedSettings`.
pub(crate) struct Settings<'a>(pub(crate) &'a SystemConfiguration);

impl Settings<'_> {
    /// `includeCommentsByDefault()`.
    pub(crate) fn includes_comments(&self) -> bool {
        self.0.find(COMMENTS) == INCLUDE.into()
    }

    /// `mayUsersChooseComments()`.
    pub(crate) fn users_choose_comments(&self) -> bool {
        is_setting_on(self.0, COMMENTS_USER_CHOICE, false)
    }

    /// `includeComments($userChoice)`.
    pub(crate) fn includes_comments_for(&self, choice: Option<bool>) -> bool {
        choice
            .filter(|_| self.users_choose_comments())
            .unwrap_or_else(|| self.includes_comments())
    }

    /// `hashTokens()`.
    fn hashes_tokens(&self) -> bool {
        is_setting_on(self.0, HASH_TOKENS, true)
    }
}

fn hash_of(token: &str) -> Result<Value, Thrown> {
    Ok(Value::String(hash(
        b"sha256",
        token.as_bytes(),
        Output::Hex,
    )?))
}

/// `CalendarFeedTokens`.
pub(crate) struct Tokens<'a> {
    pub(crate) database: &'a RequestDatabase,
    pub(crate) settings: &'a Settings<'a>,
}

impl Tokens<'_> {
    fn find(&self, criteria: &PhpArray) -> Result<Option<Object>, Thrown> {
        let repository = self.database.manager()?.get_repository(FEED_TOKEN)?;
        run_now(repository.find_one_by(criteria, None))
    }

    /// `findByUser($user)`.
    pub(crate) fn of_user(&self, user: &User) -> Result<Option<Object>, Thrown> {
        self.find(&php_array!["user" => user.id()])
    }

    /// `resetToken($user)`: a new address for the calendar.
    pub(crate) fn reset(&self, user: &Object, old: Option<Object>) -> Result<String, Thrown> {
        let token = random_text(TOKEN_BYTES)?;
        let is_hashed = self.settings.hashes_tokens();
        let feed = match old {
            Some(feed) => feed,
            None => construct(FEED_TOKEN, &[])?,
        };
        let stored = if is_hashed {
            hash_of(&token)?
        } else {
            token.as_str().into()
        };
        write(&feed, "user", Value::Object(user.clone()))?;
        self.set(&feed, stored, is_hashed)?;
        Ok(token)
    }

    fn set(&self, feed: &Object, token: Value, is_hashed: bool) -> Result<(), Thrown> {
        write(feed, "token", token)?;
        write(feed, "hashed", Value::Bool(is_hashed))?;
        self.database.store(feed)
    }

    /// `findFeed($token)`. The route only has tokens with the right format.
    pub(crate) fn find_feed(&self, token: &str) -> Result<Option<Object>, Thrown> {
        let hashed = hash_of(token)?;
        let feed = self.find(&php_array!["token" => hashed.clone(), "hashed" => true])?;
        if feed.is_some() {
            return Ok(feed);
        }
        let feed = self.find(&php_array!["token" => token, "hashed" => false])?;
        if let Some(feed) = &feed
            && self.settings.hashes_tokens()
        {
            self.set(feed, hashed, true)?;
        }
        Ok(feed)
    }
}

/// `getToken($user)`: a hashed token is not known.
pub(crate) fn plain_token(feed: &Object) -> Result<Option<String>, Thrown> {
    Ok(if is_on(feed, "hashed")? {
        None
    } else {
        text(&read(feed, "token")?)
    })
}

/// `getIncludeComments()`.
pub(crate) fn comments_choice(feed: &Object) -> Result<Option<bool>, Thrown> {
    let choice = read(feed, "includeComments")?;
    Ok((!choice.is_null()).then(|| choice.is_truthy()))
}

/// `CalendarFeedBuilder`.
pub(crate) struct Builder<'a> {
    pub(crate) router: &'a Router,
    pub(crate) user: &'a User,
    pub(crate) includes_comments: bool,
}

impl Builder<'_> {
    fn text(&self, key: &str, values: &PhpArray) -> Result<String, Throwable> {
        let translator = RequestTranslator::new(self.user.language().to_owned());
        let text = translator.trans(Some(key.as_bytes()), values, None, None);
        Ok(text.map_err(throwable)?.to_string_lossy().into_owned())
    }

    fn url(&self, route: &str, parameters: PhpArray) -> Result<String, Throwable> {
        let kind = ReferenceType::AbsoluteUrl;
        let url = self.router.generate(route.as_bytes(), parameters, kind);
        Ok(url.map_err(throwable)?.to_string_lossy().into_owned())
    }

    /// The name of the server, for the ids of the events.
    fn host(&self) -> Result<String, Throwable> {
        let url = self.url("planner", PhpArray::new())?;
        let host = parse_url(url.as_bytes()).and_then(|url| url.host);
        let host = host.map(|host| String::from_utf8_lossy(&host).into_owned());
        let host = host.filter(|host| !host.is_empty());
        Ok(host.unwrap_or_else(|| "kimai".to_owned()))
    }

    /// `build($user, $activities, $includeComments)`.
    pub(crate) fn build(&self, activities: &[Object]) -> Result<String, Throwable> {
        let name = php_array!["%name%" => self.user.display_name()];
        let name = self.text("planner.calendar.name", &name)?;
        let mut lines = vec![
            "BEGIN:VCALENDAR".to_owned(),
            "VERSION:2.0".to_owned(),
            format!("PRODID:-//{SOFTWARE}//PlannerBundle//EN"),
            "CALSCALE:GREGORIAN".to_owned(),
            "METHOD:PUBLISH".to_owned(),
            format!("X-WR-CALNAME:{}", escape(&name)),
            "REFRESH-INTERVAL;VALUE=DURATION:PT1H".to_owned(),
            "X-PUBLISHED-TTL:PT1H".to_owned(),
        ];
        let now = utc_now().map_err(throwable)?;
        let host = self.host()?;
        for activity in activities {
            self.add(&mut lines, activity, &now, &host)?;
        }
        lines.push("END:VCALENDAR".to_owned());
        let lines: Vec<_> = lines.iter().map(|line| fold(line)).collect();
        Ok(lines.join("\r\n") + "\r\n")
    }

    /// The lines of one activity.
    fn add(
        &self,
        lines: &mut Vec<String>,
        activity: &Object,
        now: &str,
        host: &str,
    ) -> Result<(), Throwable> {
        let id = id_of(activity).map_err(throwable)?;
        let days = dates(activity).map_err(throwable)?;
        let (Some(id), Some([begin, end])) = (id, days) else {
            return Ok(());
        };
        let none = PhpArray::new();
        let hours = hours_per_day(activity).map_err(throwable)?;
        let (hours, label) = if let Some(hours) = hours {
            let hours = format_hours(hours);
            (hours.clone(), format!("{hours}h"))
        } else {
            let day = self.text("planner.whole_day", &none)?;
            (day.clone(), day)
        };
        let end = modify(&end, "+1 day").map_err(throwable)?;
        let url = php_array![
            "_locale" => self.user.language(),
            "date" => begin.format(DAY),
        ];
        let summary = format!("{} ({label})", self.title(activity)?);
        let description = self.description(activity, &hours)?;
        lines.extend([
            "BEGIN:VEVENT".to_owned(),
            format!("UID:planner-activity-{id}@{host}"),
            format!("DTSTAMP:{now}"),
            format!("DTSTART;VALUE=DATE:{}", begin.format("Ymd")),
            format!("DTEND;VALUE=DATE:{}", end.format("Ymd")),
            format!("SUMMARY:{}", escape(&summary)),
            format!("DESCRIPTION:{}", escape(&description)),
            format!("URL:{}", self.url("planner_week", url)?),
        ]);
        lines.push("TRANSP:TRANSPARENT".to_owned());
        if is_tentative(activity).map_err(throwable)? {
            lines.push("STATUS:TENTATIVE".to_owned());
        }
        lines.push("END:VEVENT".to_owned());
        Ok(())
    }

    /// The name of an activity. Many calendars do not show a status, so the
    /// name tells that the activity is tentative.
    fn title(&self, activity: &Object) -> Result<String, Throwable> {
        let none = PhpArray::new();
        let name = if is_on(activity, "timeOff").map_err(throwable)? {
            self.text("planner.time_off", &none)?
        } else {
            name_of(activity).map_err(throwable)?.unwrap_or_default()
        };
        if !is_tentative(activity).map_err(throwable)? {
            return Ok(name);
        }
        Ok(format!(
            "{}: {name}",
            self.text("planner.tentative", &none)?
        ))
    }

    fn description(&self, activity: &Object, hours: &str) -> Result<String, Throwable> {
        let none = PhpArray::new();
        let mut lines = Vec::new();
        for part in ["customer", "project"] {
            if let Some(entity) = related(activity, part).map_err(throwable)? {
                let name = read_text(&entity, "name").map_err(throwable)?;
                lines.push(format!("{}: {name}", self.text(part, &none)?));
            }
        }
        let label = self.text("planner.hours_per_day", &none)?;
        lines.push(format!("{label}: {hours}"));
        if self.includes_comments
            && let Some(comment) = filled(activity, "comment").map_err(throwable)?
        {
            lines.extend([String::new(), comment]);
        }
        Ok(lines.join("\n"))
    }
}

/// The time of the answer in UTC.
fn utc_now() -> Result<String, Thrown> {
    let zone = DateTimeZone::new("UTC").map_err(|error| thrown(&error))?;
    let now = DateTimeImmutable::now().set_timezone(&zone);
    Ok(now.format("Ymd\\THis\\Z"))
}

/// `formatHours($hours)`.
fn format_hours(hours: f64) -> String {
    let hours = format!("{:.2}", round(hours, 2));
    let hours = hours.trim_end_matches('0');
    hours.trim_end_matches('.').to_owned()
}

/// `escape($text)`.
fn escape(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\n' => escaped.push_str("\\n"),
            '\\' | ';' | ',' => escaped.extend(['\\', character]),
            _ => escaped.push(character),
        }
    }
    escaped
}

/// `fold($line)`: the next lines start with a space, which is one of their
/// bytes.
fn fold(line: &str) -> String {
    let mut folded = String::with_capacity(line.len());
    let mut length = 0;
    for character in line.chars() {
        if length + character.len_utf8() > LINE {
            folded.push_str("\r\n ");
            length = 1;
        }
        folded.push(character);
        length += character.len_utf8();
    }
    folded
}
