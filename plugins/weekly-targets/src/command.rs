//! `Command/NotifyCommand.php`: sends the summary of a week to a server of
//! ntfy.

use std::env;
use std::fmt::Display;

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{
    ConsoleCommand, Definition, FAILURE, Result, SUCCESS, flag, has_flag, option, value,
};
use kimai_rs::date_time_factory::{DateTimeFactory, modify};
use kimai_rs::repository::user::find_by_identifier;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::json::{
    self, JSON_PRETTY_PRINT, JSON_UNESCAPED_SLASHES, JSON_UNESCAPED_UNICODE,
};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_console::ConsoleError;
use symfony_console::command::command::{Command, INVALID};
use symfony_console::input::input::Input;
use symfony_console::input::input_option::VALUE_REQUIRED;
use symfony_console::output::output::OutputInterface;
use symfony_http_client::contracts::HttpClientInterface as _;
use symfony_http_client::http_client::HttpClient;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::calculator::{Line, Summary};
use crate::date_format::DateFormat;

type Outcome<T> = std::result::Result<T, Thrown>;

const DEFAULT_TOPIC: &str = "kimai-weekly-targets";
/// In seconds.
const TIMEOUT: i64 = 15;
/// `HttpClient::create()`: the values of Symfony.
const MAX_CONNECTIONS: i64 = 6;
const MAX_PUSHES: i64 = 50;
/// The levels that `json_encode()` goes down.
const DEPTH: usize = 512;

/// `weekly-targets:notify`.
pub(crate) struct Notify;

/// A setting of the process; an empty text when it is absent.
fn variable(name: &str) -> String {
    env::var(name).unwrap_or_default()
}

/// `md($text)`: the text without the meanings of Markdown.
fn plain(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for letter in text.chars() {
        if "\\`*_[]<>#|~".contains(letter) {
            escaped.push('\\');
        }
        escaped.push(letter);
    }
    escaped
}

/// `duration($seconds)`: the hours and the minutes.
fn duration(seconds: i64) -> String {
    let sign = if seconds < 0 { "−" } else { "" };
    // `round()` gives the half of a minute to the next one.
    let minutes = (seconds.abs() + 30) / 60;
    let (hours, minutes) = (minutes / 60, minutes % 60);
    match (hours, minutes) {
        (0, _) => format!("{sign}{minutes}\u{a0}min"),
        (_, 0) => format!("{sign}{hours}\u{a0}h"),
        _ => format!("{sign}{hours}\u{a0}h {minutes}\u{a0}min"),
    }
}

/// `duration($seconds, true)`.
fn signed_duration(seconds: i64) -> String {
    let sign = if seconds < 0 { "" } else { "+" };
    format!("{sign}{}", duration(seconds))
}

/// The texts in the language of the user.
struct Texts(RequestTranslator);

impl Texts {
    fn text<const N: usize>(&self, id: &str, values: [(&str, String); N]) -> Outcome<String> {
        let values = values.into_iter();
        let values = values.map(|(name, value)| (Key::from(name), Value::from(value)));
        let values = PhpArray::from_iter(values);
        let text = self.0.trans(Some(id.as_bytes()), &values, None, None)?;
        Ok(text.to_string_lossy().into_owned())
    }

    /// The line of a target.
    fn target(&self, name: &str, line: Line) -> Outcome<String> {
        let seconds = line.target.map_or(0, |target| target.seconds);
        let is_limit = line.target.is_some_and(|target| target.is_limit);
        let sign = if is_limit { '≤' } else { '≥' };
        let mark = if line.is_ok() == Some(true) {
            '✅'
        } else {
            '❌'
        };
        let text = self.text(
            "weekly_targets.notify_line",
            [
                ("%tracked%", duration(line.actual)),
                ("%target%", format!("{sign} {}", duration(seconds))),
                (
                    "%diff%",
                    signed_duration(line.difference().unwrap_or_default()),
                ),
            ],
        )?;
        Ok(format!("- {mark} {}: {text}", plain(name)))
    }
}

/// The lines with a target, each with its name.
fn targets(summary: &Summary) -> Vec<(&str, Line)> {
    let mut targets = Vec::new();
    for group in &summary.groups {
        if group.has_own_target {
            targets.push((group.customer.name.as_str(), group.line));
        }
        let rows = group.rows.iter().filter(|row| row.line.target.is_some());
        targets.extend(rows.map(|row| (row.project.name.as_str(), row.line)));
    }
    targets
}

/// The part of a time in percent.
#[expect(
    clippy::cast_precision_loss,
    reason = "PHP divides the seconds as floats"
)]
fn share(seconds: i64, all: i64) -> String {
    let share = if all > 0 {
        (100.0 * seconds as f64 / all as f64).round()
    } else {
        0.0
    };
    if share < 1.0 {
        "<1".to_owned()
    } else {
        format!("{share}")
    }
}

/// The message for a week.
struct Message {
    title: String,
    /// The text in Markdown.
    text: String,
    /// The number of targets, and of those that are met.
    targets: usize,
    met: usize,
}

impl Message {
    fn new(texts: &Texts, summary: &Summary, week: &Week, format: DateFormat) -> Outcome<Self> {
        let Week { begin, end, now } = week;
        let targets = targets(summary);
        let is_met = |(_, line): &&(&str, Line)| line.is_ok() == Some(true);
        let met = targets.iter().filter(is_met).count();
        let number = begin.format("W").trim_start_matches('0').to_owned();
        let tracked = duration(summary.tracked);
        let title = if targets.is_empty() {
            let values = [("%number%", number.clone()), ("%tracked%", tracked.clone())];
            texts.text("weekly_targets.notify_title_no_targets", values)?
        } else {
            let values = [
                ("%number%", number.clone()),
                ("%met%", met.to_string()),
                ("%targets%", targets.len().to_string()),
            ];
            texts.text("weekly_targets.notify_title", values)?
        };
        let mut lines = Vec::new();
        if !targets.is_empty() {
            let heading = texts.text("weekly_targets.notify_targets", [])?;
            let mut heading = format!("**{heading}**");
            if let Some(total) = summary.total {
                let seconds = total.target.map_or(0, |target| target.seconds);
                let percent = total.percent().unwrap_or_default().round();
                let values = [
                    ("%tracked%", duration(total.actual)),
                    ("%target%", duration(seconds)),
                    ("%percent%", percent.to_string()),
                ];
                let planned = texts.text("weekly_targets.notify_planned", values)?;
                heading = format!("{heading}: {}", plain(&planned));
            }
            lines.push(heading);
            for (name, line) in &targets {
                lines.push(texts.target(name, *line)?);
            }
            let untargeted = summary.untargeted();
            if untargeted > 0 {
                let values = [("%tracked%", duration(untargeted))];
                let text = texts.text("weekly_targets.notify_untargeted", values)?;
                lines.push(format!("- {}", plain(&text)));
            }
            lines.push(String::new());
        }
        let customers = texts.text("weekly_targets.notify_customers", [])?;
        lines.push(format!("**{customers}**: {tracked}"));
        for row in &summary.by_customer {
            let name = plain(&row.customer.name);
            let share = share(row.actual, summary.tracked);
            let time = duration(row.actual);
            lines.push(format!("- {name}: {time} ({share}\u{a0}%)"));
        }
        // 28 December is always in the last week of the year.
        let last = format!("{}-12-28", begin.format("o"));
        let last = DateTimeImmutable::new(&last, None).map_err(|error| thrown(&error))?;
        let values = [("%number%", number), ("%weeks%", last.format("W"))];
        let week = texts.text("weekly_targets.notify_week", values)?;
        let (begin, end) = (format.date(begin), format.date(end));
        lines.push(String::new());
        lines.push(format!("**{week}**: {begin} – {end}"));
        lines.push(String::new());
        lines.push(format!("🕒 {}", format.date_time(now)));
        Ok(Self {
            title,
            // Two spaces at the end of a line keep the next line apart.
            text: lines.join("  \n"),
            targets: targets.len(),
            met,
        })
    }

    /// The JSON for ntfy.
    fn payload(&self, topic: &str, language: &str, begin: &DateTimeImmutable) -> PhpArray {
        let is_met = self.met == self.targets;
        let tag = if is_met {
            "white_check_mark"
        } else {
            "warning"
        };
        let mut payload = php_array![
            "topic" => topic,
            "title" => self.title.clone(),
            "message" => self.text.clone(),
            "markdown" => true,
            "tags" => php_array![tag],
            "priority" => 3,
        ];
        let icon = variable("WEEKLY_TARGETS_NTFY_ICON");
        if !icon.is_empty() {
            payload.insert("icon", icon.into());
        }
        let address = variable("WEEKLY_TARGETS_KIMAI_URL");
        let address = address.trim_end_matches('/');
        if !address.is_empty() {
            let day = begin.format("Y-m-d");
            let page = format!("{address}/{language}/reporting/weekly_targets?date={day}");
            payload.insert("click", page.into());
        }
        payload
    }
}

/// The first and the last moment of a week.
struct Week {
    begin: DateTimeImmutable,
    end: DateTimeImmutable,
    now: DateTimeImmutable,
}

impl Week {
    /// The week with a day, or the last week. No result says that the day is
    /// not valid.
    fn new(user: &User, day: Option<&str>) -> Outcome<Option<Self>> {
        let dates = DateTimeFactory::for_user(user)?;
        let now = dates.date("now")?;
        let date = match day {
            None => modify(&dates.start_of_week(&now)?, "-1 week").ok(),
            Some(day) => {
                let zone = now.get_timezone();
                DateTimeImmutable::create_from_format("!Y-m-d", day, Some(&zone)).ok()
            }
        };
        let week = date.map(|date| {
            Ok(Self {
                begin: dates.start_of_week(&date)?,
                end: dates.end_of_week(&date)?,
                now,
            })
        });
        week.transpose()
    }
}

/// `findByUsername($username)`.
fn find_user(services: &Services, name: &str) -> Outcome<Option<User>> {
    let user = find_by_identifier(services.database.manager()?, name)?;
    let user = user.as_ref().map(User::from_entity).transpose()?;
    // An e-mail address finds a user too.
    Ok(user.filter(|user| user.username().to_lowercase() == name.to_lowercase()))
}

/// The text of an error in the request.
fn failed(error: impl Display) -> String {
    format!("ntfy notification failed: {error}")
}

/// Sends the message. An error is the text for the console.
fn send(url: &str, payload: PhpArray) -> std::result::Result<(), String> {
    let mut headers = php_array!["Content-Type" => "application/json"];
    let token = variable("WEEKLY_TARGETS_NTFY_TOKEN");
    if !token.is_empty() {
        headers.insert("Authorization", format!("Bearer {token}").into());
    }
    let options = php_array!["headers" => headers, "json" => payload, "timeout" => TIMEOUT];
    let response = HttpClient::create(PhpArray::new(), MAX_CONNECTIONS, MAX_PUSHES)
        .and_then(|client| client.request("POST", url.as_bytes(), options))
        .map_err(failed)?;
    let status = response.get_status_code().map_err(failed)?;
    if status >= 300 {
        let body = response.get_content(false).map_err(failed)?;
        let body = String::from_utf8_lossy(&body);
        return Err(format!("ntfy answered {status}: {body}"));
    }
    Ok(())
}

/// Shows an error of the command.
fn error(output: &mut dyn OutputInterface, text: &str, code: i64) -> Result<i64> {
    output.writeln(&format!("<error>{text}</error>"))?;
    Ok(code)
}

impl ConsoleCommand for Notify {
    fn definition(&self) -> Definition {
        Definition::new(
            "weekly-targets:notify",
            "Push the weekly targets of a week (default: the previous one) to ntfy",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        value(
            command,
            "user",
            VALUE_REQUIRED,
            "Username whose tracked time is compared with the targets",
        )?;
        value(
            command,
            "week",
            VALUE_REQUIRED,
            "Any day of the week to report, YYYY-MM-DD (default: the previous week)",
        )?;
        let text = "Print the notification instead of sending it";
        flag(command, "dry-run", text)?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let environment = Environment::new()?;
        let services = &environment.services;
        let name = option(input, "user")?.unwrap_or_default();
        let user = find_user(services, &name).map_err(ConsoleError::Thrown)?;
        let Some(user) = user else {
            return error(output, "Unknown or missing --user", INVALID);
        };
        let week = option(input, "week")?;
        let week = Week::new(&user, week.as_deref()).map_err(ConsoleError::Thrown)?;
        let Some(week) = week else {
            return error(output, "--week must be a date as YYYY-MM-DD", INVALID);
        };
        let Week { begin, end, .. } = &week;
        let summary = Summary::load(&services.database, user.id(), begin, end);
        let summary = summary.map_err(ConsoleError::Thrown)?;
        if targets(&summary).is_empty() && summary.tracked <= 0 {
            output.writeln("No weekly targets and no time tracked: nothing to send.")?;
            return Ok(SUCCESS);
        }
        let texts = Texts(RequestTranslator::new(user.language().to_owned()));
        let format = DateFormat::of(&services.configuration);
        let message = Message::new(&texts, &summary, &week, format);
        let message = message.map_err(ConsoleError::Thrown)?;
        let topic = variable("WEEKLY_TARGETS_NTFY_TOPIC");
        let topic = Some(topic).filter(|topic| !topic.is_empty());
        let topic = topic.unwrap_or_else(|| DEFAULT_TOPIC.to_owned());
        let payload = message.payload(&topic, user.language(), begin);
        if has_flag(input, "dry-run")? {
            let flags = JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES;
            let json = json::encode(&payload.into(), flags, DEPTH).ok();
            let json = json.and_then(|encoded| encoded.json);
            output.writeln(&json.unwrap_or_default())?;
            return Ok(SUCCESS);
        }
        let url = variable("WEEKLY_TARGETS_NTFY_URL");
        let url = url.trim_end_matches('/');
        if url.is_empty() {
            return error(output, "WEEKLY_TARGETS_NTFY_URL is not set", FAILURE);
        }
        if let Err(text) = send(url, payload) {
            return error(output, &text, FAILURE);
        }
        let Message {
            title,
            targets,
            met,
            ..
        } = message;
        output.writeln(&format!(
            "Sent \"{title}\" to topic {topic} ({met} of {targets} targets met)."
        ))?;
        Ok(SUCCESS)
    }
}
