//! `Command/NotifyMissingHoursCommand.php` and
//! `Command/AddWidgetToDashboardsCommand.php`.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{
    ConsoleCommand, Definition, FAILURE, Result, SUCCESS, cells, flag, has_flag, option, options,
    value,
};
use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::doctrine::entity::{id, read};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::widget::dashboard;
use php2rs_compatibility_tools::date::date_default_timezone_get;
use php2rs_compatibility_tools::value::{Thrown, Value};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::SuggestedValues;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::{Shortcut, VALUE_IS_ARRAY, VALUE_REQUIRED};
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::mail::{reminder, summaries};
use crate::period::{ORDER, Period};
use crate::row::{all_rows, duration, tracked};
use crate::widget::ID;

/// `Command::INVALID`.
const INVALID: i64 = 2;
const APPLY: &str = "apply";
const PERIOD: &str = "period";
const FROM: &str = "from";
const TO: &str = "to";
const SUPERVISOR: &str = "supervisor";
const NOTIFY_USERS: &str = "notify-users";
const SEND: &str = "send";

/// What the command does with the options for the period.
fn period(input: &Input) -> Result<std::result::Result<Period, &'static str>> {
    let zone = date_default_timezone_get();
    let dates = DateTimeFactory::in_zone(&zone, false);
    let [from, to] = [option(input, FROM)?, option(input, TO)?].map(Option::unwrap_or_default);
    if !from.is_empty() || !to.is_empty() {
        return Ok(match Period::of_texts(&from, &to, &zone) {
            Ok(Some(period)) => Ok(period),
            Ok(None) => Err(NO_PERIOD),
            Err(_) => Err(ORDER),
        });
    }
    let today = dates.date("today").map_err(ConsoleError::Thrown)?;
    let period = match option(input, PERIOD)?.as_deref() {
        Some("last-week") => Period::last_week(&today),
        Some("last-month") => Period::last_month(&today),
        _ => return Ok(Err(NO_PERIOD)),
    };
    period.map(Ok).map_err(ConsoleError::Thrown)
}

const NO_PERIOD: &str = "Use --period=last-week|last-month, or both --from and --to as YYYY-MM-DD.";

/// `kimai:missing-hours:notify`.
pub(crate) struct Notify;

impl ConsoleCommand for Notify {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:missing-hours:notify",
            "Email supervisors (and optionally each user) about missing working hours",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        command.add_option(
            PERIOD,
            Shortcut::None,
            Some(VALUE_REQUIRED),
            "last-week or last-month (ignored when --from/--to are given)",
            Value::from("last-week"),
            SuggestedValues::default(),
        )?;
        value(command, FROM, VALUE_REQUIRED, "First day, YYYY-MM-DD")?;
        value(command, TO, VALUE_REQUIRED, "Last day, YYYY-MM-DD")?;
        let text = "Supervisor email (repeatable); receives the summary";
        value(command, SUPERVISOR, VALUE_REQUIRED | VALUE_IS_ARRAY, text)?;
        let text = "Also email every user with missing hours (supervisors in BCC)";
        flag(command, NOTIFY_USERS, text)?;
        let text = "Actually send; without this flag the command only prints what it would send";
        flag(command, SEND, text)?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut style = SymfonyStyle::new(input, output)?;
        let services = Environment::new()?.services;
        let period = match period(input)? {
            Ok(period) => period,
            Err(text) => {
                style.error(&[text])?;
                return Ok(INVALID);
            }
        };
        let mut supervisors = options(input, SUPERVISOR)?;
        for address in &mut supervisors {
            *address = address
                .trim_matches([' ', '\n', '\r', '\t', '\u{b}', '\0'])
                .to_owned();
        }
        supervisors.retain(|address| !address.is_empty());
        let is_for_users = has_flag(input, NOTIFY_USERS)?;
        if supervisors.is_empty() && !is_for_users {
            let text = "Nobody to notify: pass at least one --supervisor, or --notify-users.";
            style.error(&[text])?;
            return Ok(INVALID);
        }

        let database = &services.database;
        let rows =
            tracked(database, None).and_then(|users| all_rows(database, &users, &period, true));
        let rows = rows.map_err(ConsoleError::Thrown)?;
        style.title(&format!("Missing hours {}", period.label()))?;
        let table = rows.iter().map(|row| {
            cells([
                row.name.clone(),
                row.email.clone().unwrap_or_default(),
                duration(row.expected),
                duration(row.actual),
                duration(row.difference()),
            ])
        });
        let header = ["User", "Email", "Expected", "Actual", "Difference"].map(Cell::from);
        style.table(header.into(), table.collect())?;
        if rows.is_empty() {
            style.success(&["No users with missing hours; nothing to send."])?;
            return Ok(SUCCESS);
        }

        let mails = summaries(&services, &rows, &period, &supervisors);
        let mut mails = mails.map_err(ConsoleError::Thrown)?;
        for row in rows.iter().filter(|_| is_for_users) {
            let mail = reminder(&services, row, &period, &supervisors);
            match mail.map_err(ConsoleError::Thrown)? {
                Some(mail) => mails.push(mail),
                None => {
                    let text = format!("{} has no email address; skipped.", row.name);
                    style.warning(&[&text])?;
                }
            }
        }
        let count = mails.len();
        if !has_flag(input, SEND)? {
            for mail in &mails {
                style.section(&format!("{} → {}", mail.subject, mail.to.join(", ")))?;
                style.writeln(mail.text.as_str())?;
            }
            style.note(&[&format!(
                "Dry-run: {count} email(s) would be sent. Add --send to send them."
            )])?;
            return Ok(SUCCESS);
        }
        let mut has_failed = false;
        for mail in mails {
            let sent = services
                .notifications
                .mailer()
                .send(mail.message, &mail.locale);
            if let Err(error) = sent {
                has_failed = true;
                let subject = &mail.subject;
                let text = format!("Failed to send \"{subject}\": {}", error.message);
                style.error(&[&text])?;
            }
        }
        if has_failed {
            return Ok(FAILURE);
        }
        style.success(&[&format!("Sent {count} email(s).")])?;
        Ok(SUCCESS)
    }
}

/// `kimai:missing-hours:add-widget`.
pub(crate) struct AddWidget;

/// How many users have the box.
#[derive(Default)]
struct Counts {
    usual: usize,
    present: usize,
    added: usize,
}

impl AddWidget {
    fn run(should_apply: bool) -> std::result::Result<Counts, Thrown> {
        let services = Environment::new()
            .map_err(kimai_rs::mail::exception)?
            .services;
        let database = &services.database;
        let users = run_now(database.manager()?.get_repository(USER)?.find_all())?;
        let mut counts = Counts::default();
        for user in users {
            if !read(&user, "enabled")?.is_truthy() {
                continue;
            }
            let user = id(&user)?;
            if !dashboard::has_own(database, user)? {
                counts.usual += 1;
                continue;
            }
            let boxes = dashboard::selected(database, user)?;
            if boxes.iter().any(|entry| entry.id == ID) {
                counts.present += 1;
                continue;
            }
            if should_apply {
                dashboard::add(database, user, ID)?;
            }
            counts.added += 1;
        }
        Ok(counts)
    }
}

impl ConsoleCommand for AddWidget {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:missing-hours:add-widget",
            "Add the \"My missing hours\" widget to every user dashboard that was customised",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        let text = "Save the change; without it the command only reports";
        flag(command, APPLY, text).map(drop)
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut style = SymfonyStyle::new(input, output)?;
        let should_apply = has_flag(input, APPLY)?;
        let counts = Self::run(should_apply).map_err(ConsoleError::Thrown)?;
        let added = if should_apply { "added" } else { "would add" };
        let rows = [
            ("default layout (already shown)", counts.usual),
            ("already on dashboard", counts.present),
            (added, counts.added),
        ];
        let rows = rows.map(|(label, count)| cells([label.to_owned(), count.to_string()]));
        let header = ["Enabled users", "Count"].map(Cell::from);
        style.table(header.into(), rows.into())?;
        if !should_apply {
            style.note(&["Dry-run: re-run with --apply to update the saved dashboards."])?;
        }
        Ok(SUCCESS)
    }
}
