//! `Command/`: the mails that are due, a timesheet as a PDF file, and the
//! calculated week of an engagement.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, FAILURE, Result, SUCCESS, option, value};
use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::entity::text;
use kimai_rs::doctrine::mapping::PROJECT;
use kimai_rs::error::exception;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Thrown, Value};
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::helper::table::Row;
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::SuggestedValues;
use symfony_console::input::input::Input;
use symfony_console::input::input_argument::REQUIRED;
use symfony_console::input::input_option::{Shortcut, VALUE_REQUIRED};
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::domain::day::DayResult;
use crate::domain::names::catering_name;
use crate::domain::period::{Period, monday_of};
use crate::domain::units::{hm, key};
use crate::engagements::INSTALL_COMMAND;
use crate::film::{Drafts, Film};
use crate::model::{Engagement, zone_of};
use crate::store::Store;

const USERNAME: &str = "username";
const PROJECT_ID: &str = "project-id";
const UNKNOWN: &str = "Unknown user or project.";

fn failed(error: Thrown) -> ConsoleError {
    ConsoleError::Thrown(error)
}

fn argument(command: &mut Command, name: &str, text: &str) -> Result<()> {
    let suggestions = SuggestedValues::default();
    command.add_argument(name, Some(REQUIRED), text, Value::Null, suggestions)?;
    Ok(())
}

fn refuse(style: &mut SymfonyStyle<'_>, message: &str) -> Result<i64> {
    style.error(&[message])?;
    Ok(FAILURE)
}

/// The user and the project of the arguments.
fn subject(environment: &Environment, input: &Input) -> Result<Option<(User, DateTimeZone, i64)>> {
    let name = text(&input.get_argument(USERNAME)?).unwrap_or_default();
    let project = to_int(&input.get_argument(PROJECT_ID)?);
    let store = Store(&environment.services.database);
    let Some(user) = environment.find_user(&name)? else {
        return Ok(None);
    };
    if store.entity(PROJECT, project).map_err(failed)?.is_none() {
        return Ok(None);
    }
    let user = User::from_entity(&user).map_err(failed)?;
    let zone = zone_of(&user).map_err(failed)?;
    Ok(Some((user, zone, project)))
}

/// `drehzettel:mail:due`.
pub(crate) struct SendMails;

impl ConsoleCommand for SendMails {
    fn definition(&self) -> Definition {
        Definition::new(
            "drehzettel:mail:due",
            "Send the automatic timesheet mails that are due",
        )
    }

    fn execute(&self, _: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let environment = Environment::new()?;
        let services = &environment.services;
        let film = Film::new(&services.database);
        if !film.store.is_current().map_err(failed)? {
            output.writeln(&format!(
                "Database update pending, no mails sent. Run: {INSTALL_COMMAND}"
            ))?;
            return Ok(FAILURE);
        }
        let sent = film.send_due(services, &DateTimeImmutable::now());
        let sent = sent.map_err(failed)?;
        output.writeln(&format!("{sent} mail(s) sent."))?;
        Ok(SUCCESS)
    }
}

/// `drehzettel:pdf`.
pub(crate) struct WriteSheet;

/// The numbers of a week or a month, such as `2025-21`.
fn numbers(text: &str) -> [i64; 2] {
    let mut parts = text.split('-').map(|part| to_int(&part.into()));
    [(); 2].map(|()| parts.next().unwrap_or_default())
}

/// `period($input, $zone)`.
fn period(input: &Input, zone: &DateTimeZone) -> Result<Option<Period>> {
    if let Some(week) = option(input, "week")? {
        return Period::week(numbers(&week), zone).map(Some).map_err(failed);
    }
    if let Some(month) = option(input, "month")? {
        return Period::month(numbers(&month), zone)
            .map(Some)
            .map_err(failed);
    }
    let (Some(from), Some(to)) = (option(input, "from")?, option(input, "to")?) else {
        return Ok(None);
    };
    let date = |text: &str| {
        let date = DateTimeImmutable::new(text, Some(zone));
        date.map_err(|error| failed(thrown(&error)))
    };
    Period::range(&date(&from)?, &date(&to)?)
        .map(Some)
        .map_err(failed)
}

/// `list($value)`.
fn list(input: &Input, name: &str) -> Result<Vec<String>> {
    let value = option(input, name)?.filter(|value| !value.is_empty());
    let value = value.unwrap_or_default();
    Ok(value
        .split(',')
        .map(|part| part.trim().to_owned())
        .collect())
}

impl ConsoleCommand for WriteSheet {
    fn definition(&self) -> Definition {
        Definition::new(
            "drehzettel:pdf",
            "Write the timesheet PDF of an engagement to a file",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        argument(command, USERNAME, "")?;
        argument(command, PROJECT_ID, "")?;
        for (name, text) in [
            ("week", "ISO week, e.g. 2025-21"),
            ("month", "Month, e.g. 2025-05"),
            ("from", "Start date, e.g. 2025-05-19"),
            ("to", "End date, e.g. 2025-05-23"),
            (
                "with",
                "Comma list of PDF options to switch on, e.g. pay,under",
            ),
            ("without", "Comma list of PDF options to switch off"),
            (
                "locale",
                "Document language, de or en (default: the user's language)",
            ),
        ] {
            value(command, name, VALUE_REQUIRED, text)?;
        }
        let suggestions = SuggestedValues::default();
        let text = "Directory to write into";
        let mode = Some(VALUE_REQUIRED);
        command.add_option(
            "out",
            Shortcut::One("o"),
            mode,
            text,
            ".".into(),
            suggestions,
        )?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut style = SymfonyStyle::new(input, output)?;
        let environment = Environment::new()?;
        let services = &environment.services;
        let film = Film::new(&services.database);
        let Some((user, zone, project)) = subject(&environment, input)? else {
            return refuse(&mut style, UNKNOWN);
        };
        let Some(period) = period(input, &zone)? else {
            return refuse(&mut style, "Give --week, --month or --from and --to.");
        };
        let active = |date| film.store.active(user.id(), project, &key(date));
        let mut engagement = active(&period.from).map_err(failed)?;
        if engagement.is_none() {
            engagement = active(&period.to).map_err(failed)?;
        }
        let Some(engagement) = engagement else {
            let error = "No active engagement at the start or end of the period.";
            return refuse(&mut style, error);
        };
        let (with, without) = (list(input, "with")?, list(input, "without")?);
        let options = engagement.pdf_options.changed(&with, &without);
        let locale = option(input, "locale")?;
        let sheet = film
            .sheet(services, &engagement, &period, &options, locale.as_deref())
            .map_err(|error| failed(exception(&error)))?;
        let directory = option(input, "out")?.unwrap_or_default();
        let target = format!("{}/{}", directory.trim_end_matches('/'), sheet.name);
        if let Err(error) = std::fs::write(&target, &sheet.content) {
            return refuse(&mut style, &format!("{target}: {error}"));
        }
        style.success(&[&format!("{target} ({} bytes)", sheet.content.len())])?;
        Ok(SUCCESS)
    }
}

/// `drehzettel:week`.
pub(crate) struct ShowWeek;

/// `row($day)`.
fn row(day: &DayResult) -> Row {
    let tiers = day.daily_shares.iter();
    let tiers = tiers.map(|share| format!("{}%:{}", share.basis_points / 100, hm(share.minutes)));
    let (input, cents) = (&day.input, day.amount_cents);
    let cells = [
        input.begin.format("D Y-m-d"),
        input.begin.format("H:i"),
        input.end.format("H:i"),
        hm(day.break_minutes),
        hm(day.work),
        tiers.collect::<Vec<_>>().join(" "),
        hm(day.night),
        catering_name(input.has_catering).to_owned(),
        cents.map_or_else(|| "-".to_owned(), |cents| cents.to_string()),
    ];
    Row::cells(cells)
}

/// The first engagement of the user in the week.
fn engagement_of(
    film: &Film<'_>,
    [user, project]: [i64; 2],
    monday: &DateTimeImmutable,
) -> std::result::Result<Option<Engagement>, Thrown> {
    for day in 0..7 {
        let day = key(&modify(monday, &format!("+{day} days"))?);
        if let Some(engagement) = film.store.active(user, project, &day)? {
            return Ok(Some(engagement));
        }
    }
    Ok(None)
}

impl ConsoleCommand for ShowWeek {
    fn definition(&self) -> Definition {
        Definition::new(
            "drehzettel:week",
            "Print the calculated film week of an engagement",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        argument(command, USERNAME, "")?;
        argument(command, PROJECT_ID, "")?;
        argument(command, "year", "ISO year")?;
        argument(command, "week", "ISO week")
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut style = SymfonyStyle::new(input, output)?;
        let environment = Environment::new()?;
        let film = Film::new(&environment.services.database);
        let Some((user, zone, project)) = subject(&environment, input)? else {
            return refuse(&mut style, UNKNOWN);
        };
        let number = |name| input.get_argument(name).map(|value| to_int(&value));
        let [year, week] = [number("year")?, number("week")?];
        let monday = monday_of([year, week], &zone).map_err(failed)?;
        let engagement = engagement_of(&film, [user.id(), project], &monday);
        let Some(engagement) = engagement.map_err(failed)? else {
            return refuse(&mut style, "No active engagement in this week.");
        };
        let result = film.week(&engagement, [year, week], &Drafts::new());
        let result = result.map_err(failed)?;
        let (role, rules) = (&engagement.role, &engagement.ruleset_name);
        style.title(&format!("{role}, KW {week:02}/{year} ({rules})"))?;
        let header = [
            "Date", "Begin", "End", "Break", "Work", "Tiers", "Night", "Cat.", "Cents",
        ];
        let header = header.map(Cell::from).into();
        style.table(header, result.days.iter().map(row).collect())?;
        let night = result.days.iter().map(|day| day.night).sum();
        style.writeln(&format!(
            "Work {}, night {}, weekly pool {}, weekly {}, filled {}, AZV days {}, total {}",
            hm(result.days.iter().map(|day| day.work).sum()),
            hm(night),
            hm(result.pool),
            result.weekly_cents,
            hm(result.fill),
            result.free_days.len(),
            result.total_cents(),
        ))?;
        Ok(SUCCESS)
    }
}
