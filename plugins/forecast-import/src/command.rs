//! `Command/ImportCommand.php`.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{
    ConsoleCommand, Definition, FAILURE, Result, SUCCESS, cells, flag, has_flag, option, value,
};
use kimai_rs::doctrine::entity::text;
use kimai_rs::locales;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::Thrown;
use php2rs_compatibility_tools::value::numeric::round;
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::SuggestedValues;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::{Shortcut, VALUE_REQUIRED};
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::client::{Credentials, Refusal, Stop};
use crate::data::{ForecastData, Summary};
use crate::importer::{ImportResult, Importer, Status};
use crate::mapping::{Mappings, NoteOptions};
use crate::plan::{BLOCKING, Plan, build};
use crate::reservation::has_planner;
use crate::store;
use crate::suggester::CONFIDENT;

const FETCH: &str = "fetch";
const ACCOUNT: &str = "account-id";
const BEGIN: &str = "begin";
const END: &str = "end";
const ACCEPT: &str = "accept-suggestions";
const DRY_RUN: &str = "dry-run";
const ASSIGNMENT_NOTES: &str = "assignment-notes";
const PROJECT_NOTES: &str = "project-notes";
/// The variable with a token.
const VARIABLE: &str = "FORECAST_TOKEN";

/// `kimai:forecast-import`.
pub(crate) struct Import;

fn failed(stop: Stop) -> std::result::Result<Refusal, ConsoleError> {
    match stop {
        Stop::Refused(refusal) => Ok(refusal),
        Stop::Failed(error) => Err(ConsoleError::Thrown(error)),
    }
}

/// `new \DateTimeImmutable($text . ' midnight')`.
fn day(input: &Input, name: &str) -> Result<DateTimeImmutable> {
    let text = option(input, name)?.unwrap_or_default();
    let day = DateTimeImmutable::new(&format!("{text} midnight"), None);
    day.map_err(|error| ConsoleError::Thrown(thrown(&error)))
}

/// Reads the data of Forecast.
fn fetch(
    input: &Input,
    style: &mut SymfonyStyle<'_>,
    services: &Services,
) -> Result<std::result::Result<ForecastData, Refusal>> {
    let saved = store::load_token(services).map_err(ConsoleError::Thrown)?;
    let account = option(input, ACCOUNT)?;
    let account = account.or_else(|| saved.as_ref().map(|saved| saved.account.clone()));
    let account = account.unwrap_or_default();
    let variable = std::env::var(VARIABLE).unwrap_or_default();
    let credentials = match saved {
        _ if !["", "0"].contains(&variable.as_str()) => Credentials::new(&account, &variable),
        Some(saved) if saved.account == account => Ok(saved),
        _ => {
            let token = style.ask_hidden("Harvest personal access token", None)?;
            Credentials::new(&account, &text(&token).unwrap_or_default())
        }
    };
    let credentials = match credentials {
        Ok(credentials) => credentials,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let days = [day(input, BEGIN)?, day(input, END)?];
    let read = || {
        let database = &services.database;
        let previous = store::data(database)?;
        let data = credentials.fetch([&days[0], &days[1]])?;
        store::store_data(database, &data)?;
        Ok::<_, Stop>((previous, data))
    };
    let (previous, data) = match read() {
        Ok(read) => read,
        Err(stop) => return failed(stop).map(Err),
    };
    style.success(&[&summary(&Summary::new(&data, previous.as_ref()))])?;
    Ok(Ok(data))
}

/// The message after a request to Forecast.
fn summary(read: &Summary) -> String {
    let [begin, end] = &read.range;
    let changes = read.changes.as_ref().map(|changes| {
        let other = if changes.is_other_range {
            " (dates differ, only the overlap compared)"
        } else {
            ""
        };
        format!(
            " Since the previous read{other}: {} new, {} changed, {} gone.",
            changes.new, changes.changed, changes.gone
        )
    });
    format!(
        "Read {} assignments ({} of them time off) for {} people on {} projects, {begin} to {end}.{}",
        read.assignments,
        read.time_off,
        read.people,
        read.projects,
        changes.unwrap_or_default()
    )
}

/// `onOff($value, $default)`.
fn is_on(value: Option<&str>, default: bool) -> std::result::Result<bool, String> {
    match value {
        None => Ok(default),
        Some("on") => Ok(true),
        Some("off") => Ok(false),
        Some(other) => Err(format!("Use on or off, not \"{other}\".")),
    }
}

/// The options for the notes, if there is one.
fn notes(
    input: &Input,
    mappings: &Mappings<'_>,
) -> Result<std::result::Result<Option<NoteOptions>, String>> {
    let (assignment, project) = (
        option(input, ASSIGNMENT_NOTES)?,
        option(input, PROJECT_NOTES)?,
    );
    if assignment.is_none() && project.is_none() {
        return Ok(Ok(None));
    }
    let saved = mappings.note_options().map_err(ConsoleError::Thrown)?;
    let project = is_on(project.as_deref(), saved.project);
    let assignment = is_on(assignment.as_deref(), saved.assignment);
    Ok(project.and_then(|project| {
        let assignment = assignment?;
        Ok(Some(NoteOptions {
            project,
            assignment,
        }))
    }))
}

impl ConsoleCommand for Import {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:forecast-import",
            "Import planning from Harvest Forecast into the Weekly Planner",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        let text = "Read Forecast first; otherwise the last data read is used";
        flag(command, FETCH, text)?;
        let text = "Forecast account ID, with --fetch (default: the saved token's account)";
        value(command, ACCOUNT, VALUE_REQUIRED, text)?;
        for (name, text, default) in [
            (BEGIN, "First day to import, with --fetch", "today"),
            (END, "Last day to import, with --fetch", "today +12 months"),
        ] {
            command.add_option(
                name,
                Shortcut::None,
                Some(VALUE_REQUIRED),
                text,
                default.into(),
                SuggestedValues::default(),
            )?;
        }
        let text = "Map unmapped projects to their confident suggestions";
        flag(command, ACCEPT, text)?;
        let text = "Show what would happen without writing anything";
        flag(command, DRY_RUN, text)?;
        let text = "on or off: put each assignment's Forecast notes in its plannings' comments (saved, as on the import screen; default: the saved setting, on at first)";
        value(command, ASSIGNMENT_NOTES, VALUE_REQUIRED, text)?;
        let text = "on or off: put each project's own Forecast notes in its plannings' comments (saved likewise; off at first)";
        value(command, PROJECT_NOTES, VALUE_REQUIRED, text)?;
        command.set_help(include_str!("help.txt").trim_end());
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut style = SymfonyStyle::new(input, output)?;
        if !has_planner() {
            style.error(&["The Weekly Planner (PlannerBundle) is not installed."])?;
            return Ok(FAILURE);
        }
        let services = Environment::new()?.services;
        let data = if has_flag(input, FETCH)? {
            fetch(input, &mut style, &services)?
        } else {
            match store::data(&services.database) {
                Ok(Some(data)) => {
                    let time = data.fetched_at.format("Y-m-d H:i");
                    style.note(&[&format!("Using Forecast data read {time}.")])?;
                    Ok(data)
                }
                Ok(None) => {
                    let text = "Nothing has been read from Forecast yet. Run with --fetch.";
                    Err(Refusal(text.to_owned()))
                }
                Err(stop) => Err(failed(stop)?),
            }
        };
        let data = match data {
            Ok(data) => data,
            Err(refusal) => {
                style.error(&[&refusal.0])?;
                return Ok(FAILURE);
            }
        };
        let is_dry_run = has_flag(input, DRY_RUN)?;
        let mappings = Mappings::new(&services.database);
        let notes = match notes(input, &mappings)? {
            Ok(notes) => notes,
            Err(text) => {
                style.error(&[&text])?;
                return Ok(FAILURE);
            }
        };
        if let Some(notes) = notes.filter(|_| !is_dry_run) {
            let result = mappings.save_note_options(notes);
            result.map_err(ConsoleError::Thrown)?;
        }
        if has_flag(input, ACCEPT)? {
            let accepted = mappings.accept(&data, None, CONFIDENT, !is_dry_run);
            let accepted = accepted.map_err(ConsoleError::Thrown)?;
            style.note(&[&if is_dry_run {
                format!(
                    "{accepted} project suggestions would be accepted. Dry run: not saved, so the figures below leave them out."
                )
            } else {
                format!("{accepted} project suggestions accepted.")
            }])?;
        }
        let run = || {
            let decisions = mappings.decisions(&data, notes)?;
            let plan = build(&services, locales::DEFAULT, &mappings, &data, decisions)?;
            let importer = Importer {
                database: &services.database,
                reservations: &mappings.reservations,
                is_dry_run,
            };
            let result = importer.import(&plan)?;
            Ok::<_, Thrown>((plan, result))
        };
        let (plan, result) = run().map_err(ConsoleError::Thrown)?;
        show_problems(&mut style, &plan)?;
        show_result(&mut style, &result, &plan, is_dry_run)?;
        Ok(SUCCESS)
    }
}

/// `printProblems($io, $plan)`.
fn show_problems(style: &mut SymfonyStyle<'_>, plan: &Plan) -> Result<()> {
    for (problem, subjects) in &plan.problems {
        let kind = if BLOCKING.contains(problem) {
            "Left out"
        } else {
            "Note"
        };
        style.section(&format!("{kind}: {problem}"))?;
        let lines = subjects.iter();
        let lines: Vec<String> = lines
            .map(|(subject, count)| format!("{subject} ({count})"))
            .collect();
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        style.listing(&lines)?;
    }
    Ok(())
}

/// `printResult($io, $result, $plan)`.
fn show_result(
    style: &mut SymfonyStyle<'_>,
    result: &ImportResult,
    plan: &Plan,
    is_dry_run: bool,
) -> Result<()> {
    let rows = [
        ("New", Status::Created),
        ("Changed", Status::Updated),
        ("Unchanged", Status::Unchanged),
        ("Removed or skipped", Status::Removed),
    ];
    let rows =
        rows.map(|(name, status)| cells([name.to_owned(), result.count(status).to_string()]));
    let header = ["", "Assignments"].map(Cell::from);
    style.table(header.into(), rows.into())?;
    let hours = plan.total_hours().map_err(ConsoleError::Thrown)?;
    let message = format!(
        "{} {} plannings, removed {}, shortened {} ({} planned hours).",
        if is_dry_run {
            "Would create"
        } else {
            "Created"
        },
        result.plans_created,
        result.plans_removed,
        result.plans_shortened,
        round(hours, 0),
    );
    if is_dry_run {
        style.note(&[&format!("Dry run: {message}")])
    } else {
        style.success(&[&message])
    }
}
