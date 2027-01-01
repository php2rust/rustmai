//! `src/Command/ExportCreateCommand.php`: puts time records in a file, and
//! sends it by e-mail.

use std::{env, fs};

use php2rs_compatibility_tools::date::DateTimeZone;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::filter::{FILTER_VALIDATE_EMAIL, filter_var};
use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::input::SuggestedValues;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::{
    Shortcut, VALUE_IS_ARRAY, VALUE_OPTIONAL, VALUE_REQUIRED,
};
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;
use symfony_twig_bridge::mime::templated_email::{TemplatedEmail, TemplatedEmailExt as _};

use super::environment::Environment;
use super::information::cells;
use super::selection::{DefaultEnd, Directory, exported, period, unique_name};
use super::{
    ConsoleCommand, Definition, FAILURE, Result, SUCCESS, Stop, filled, flag, has_flag, option,
    options, runtime, value,
};
use crate::controller::timesheet_export::{Export, Page, query_view};
use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::entity::id;
use crate::doctrine::mapping::{CUSTOMER, PROJECT, TEAM, USER};
use crate::export::{Exporter, check_number, renderers};
use crate::form::toolbar::timesheet::selection_of;
use crate::locales;
use crate::mail::{address_to, exception};
use crate::repository::query::{Order, State, TimesheetQuery};
use crate::repository::{find_by_ids, timesheet};
use crate::user::User;

type Outcome<T> = std::result::Result<T, Stop>;

/// The mail with the file.
struct Mail {
    recipients: Vec<String>,
    subject: String,
    body: String,
}

impl Mail {
    /// The options `email`, `subject` and `body`.
    fn new(input: &Input) -> Outcome<Self> {
        let recipients = options(input, "email")?;
        for recipient in &recipients {
            let address = Value::from(recipient.as_str());
            let is_valid = filter_var(&address, FILTER_VALIDATE_EMAIL, &Value::Null);
            if !is_valid.is_ok_and(|address| address.is_truthy()) {
                return Err("Invalid \"email\" given".into());
            }
        }
        let text = |name, default: &str| {
            let text = option(input, name)?;
            Ok::<_, ConsoleError>(text.map_or_else(|| default.to_owned(), |t| t.trim().to_owned()))
        };
        Ok(Self {
            recipients,
            subject: text("subject", "Export data available")?,
            body: text(
                "body",
                "Your exported data is available, please find it attached to this email.",
            )?,
        })
    }

    /// Sends the file to one recipient.
    fn send(
        &self,
        environment: &Environment,
        recipient: &str,
        (path, locale): (&str, &str),
    ) -> std::result::Result<(), Thrown> {
        let variables = php_array![
            "subject" => self.subject.as_str(),
            "body" => self.body.as_str(),
        ];
        let mut message = TemplatedEmail::create(None, None);
        address_to(&mut message, recipient)?;
        message
            .subject(self.subject.as_str())
            .and_then(|message| message.html_template(Some("emails/default.html.twig")))
            .and_then(|message| message.context(variables))
            .and_then(|message| message.attach_from_path(path, None, None))
            .map_err(exception)?;
        environment
            .services
            .notifications
            .mailer()
            .send(message, locale)
    }
}

/// The options `customer`, `project`, `team` and `user`: the entities with
/// these ids. An option that is no number has no effect.
fn selected(environment: &Environment, input: &Input, name: &str) -> Outcome<Vec<Object>> {
    let class = match name {
        "customer" => CUSTOMER,
        "project" => PROJECT,
        "team" => TEAM,
        _ => USER,
    };
    let ids = options(input, name)?;
    let ids: Vec<i64> = ids.iter().filter_map(|id| id.trim().parse().ok()).collect();
    Ok(find_by_ids(environment.manager()?, class, &ids, &[])?)
}

/// The ids of these entities.
fn ids(entities: &[Object]) -> std::result::Result<Vec<i64>, Thrown> {
    entities.iter().map(id).collect()
}

/// The option `template`. Shows the known templates if there is no such
/// template.
fn exporter(
    environment: &Environment,
    input: &Input,
    output: &mut dyn OutputInterface,
) -> Outcome<Option<Exporter>> {
    let Some(template) = option(input, "template")? else {
        return Err("You must pass the \"template\" option".into());
    };
    let mut exporters = renderers(&environment.services.database)?;
    if let Some(index) = exporters.iter().position(|known| known.id == template) {
        return Ok(Some(exporters.swap_remove(index)));
    }
    let mut io = SymfonyStyle::new(input, output)?;
    io.error(&["Unknown export \"template\", available are:"])?;
    let rows = exporters.into_iter().map(|known| cells([known.id]));
    io.table(vec!["ID".into()], rows.collect())?;
    Ok(None)
}

/// The option `username`: the user whose permissions and settings count.
fn user(environment: &Environment, input: &Input) -> Outcome<Option<User>> {
    let Some(name) = filled(input, "username")? else {
        return Ok(None);
    };
    let user = environment.find_user(&name)?;
    let missing = || {
        Stop::Refused(format!(
            "The given username \"{name}\" could not be resolved"
        ))
    };
    Ok(Some(User::from_entity(&user.ok_or_else(missing)?)?))
}

/// `kimai:export:create`.
pub struct Create;

impl Create {
    /// `execute($input, $output)`. Gives the exit code.
    fn run(input: &Input, output: &mut dyn OutputInterface) -> Outcome<i64> {
        let is_exported = exported(input)?;
        let environment = Environment::new()?;
        let services = &environment.services;
        let locale = option(input, "locale")?.unwrap_or_else(|| locales::DEFAULT.to_owned());
        environment
            .request
            .with_mut(|request| request.set_locale(locale.as_str()));
        let nobody = User::guest(&locale);
        let zone = option(input, "timezone")?;
        let zone = zone.unwrap_or_else(|| nobody.timezone().to_owned());
        let zone = DateTimeZone::new(&zone).map_err(|error| thrown(&error))?;
        let dates = DateTimeFactory::in_zone(&zone, false);

        let mut query = TimesheetQuery::new(None);
        query.customers = ids(&selected(&environment, input, "customer")?)?;
        query.projects = ids(&selected(&environment, input, "project")?)?;
        query.teams = selection_of(&selected(&environment, input, "team")?).map_err(runtime)?;
        query.users = ids(&selected(&environment, input, "user")?)?;
        query.base.order = Order::Ascending;
        query.state = Some(State::Stopped);
        query.is_exported = is_exported;

        let Some(exporter) = exporter(&environment, input, output)? else {
            return Ok(FAILURE);
        };
        let [begin, end] = period(input, &dates, DefaultEnd::MonthOfStart)?;
        (query.begin, query.end) = (Some(begin), Some(end));
        let directory = option(input, "directory")?;
        let directory = directory.unwrap_or_else(|| env::temp_dir().to_string_lossy().into_owned());
        let directory = Directory::new(&directory);
        if !directory.is_usable() {
            let message = format!("Invalid \"directory\" given: {}", directory.path());
            return Err(Stop::Refused(message));
        }
        let mail = Mail::new(input)?;
        let user = user(&environment, input)?;
        if let Some(user) = &user {
            query.viewer = Some(services.viewer(user)?);
        }

        let records = timesheet::find_all(&services.database, &query)?;
        check_number(records.len())?;
        if records.is_empty() {
            SymfonyStyle::new(input, output)?.success(&["No entries found, skipping"])?;
            return Ok(SUCCESS);
        }
        let record_ids = ids(&records)?;
        let user = user.unwrap_or(nobody);
        let export = Export {
            view: query_view(None, &query),
            query: &query,
            // Nobody is signed in, so no permission is necessary.
            shows_rates: true,
            page: Page::Sums,
        };
        let exporter = exporter.for_user(&user);
        let document =
            export.document(services, &environment.request, &user, &exporter, records)?;
        let (name, content) = document.into_file();
        let path = directory.store(&name.unwrap_or_else(unique_name), &content)?;
        if has_flag(input, "set-exported")? {
            timesheet::set_exported(&services.database, &record_ids)?;
        }

        let mut io = SymfonyStyle::new(input, output)?;
        if mail.recipients.is_empty() {
            io.success(&[&format!("Saved export to: {path}")])?;
            return Ok(SUCCESS);
        }
        for recipient in &mail.recipients {
            mail.send(&environment, recipient, (&path, &locale))?;
            io.success(&[&format!("Send email with report to: {recipient}")])?;
        }
        fs::remove_file(&path).map_err(runtime)?;
        Ok(SUCCESS)
    }
}

/// The options that need no special default value.
const OPTIONS: [(&str, i64, &str); 13] = [
    (
        "username",
        VALUE_REQUIRED,
        "The user to be used for generating the export (e.g. used for permissions and decimal \
         setting)",
    ),
    (
        "start",
        VALUE_OPTIONAL,
        "Start date (format: 2020-01-01, default: start of the month)",
    ),
    (
        "end",
        VALUE_OPTIONAL,
        "End date (format: 2020-01-31, default: end of the month)",
    ),
    (
        "timezone",
        VALUE_OPTIONAL,
        "Timezone for start and end date query (fallback: server timezone)",
    ),
    (
        "customer",
        VALUE_REQUIRED | VALUE_IS_ARRAY,
        "Customer IDs to filter",
    ),
    (
        "project",
        VALUE_REQUIRED | VALUE_IS_ARRAY,
        "Project IDs to filter",
    ),
    (
        "team",
        VALUE_REQUIRED | VALUE_IS_ARRAY,
        "Team IDs to filter",
    ),
    (
        "user",
        VALUE_REQUIRED | VALUE_IS_ARRAY,
        "User IDs to filter",
    ),
    ("template", VALUE_REQUIRED, "Export template"),
    (
        "exported",
        VALUE_OPTIONAL,
        "Exported filter for export entries. By default only \"not exported\" items are fetched \
         (possible values: exported, all)",
    ),
    (
        "directory",
        VALUE_OPTIONAL,
        "Absolute path for the rendered export documents (uses system tmp dir by default)",
    ),
    (
        "email",
        VALUE_REQUIRED | VALUE_IS_ARRAY,
        "Email address(es) for the recipients (email will be sent out with attached file, \
         generated exports will be removed afterwards)",
    ),
    (
        "subject",
        VALUE_OPTIONAL,
        "Email subject (needs to be set if \"email\" is configured)",
    ),
];

impl ConsoleCommand for Create {
    fn definition(&self) -> Definition {
        Definition::new("kimai:export:create", "Create exports")
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        command.set_help("Create exports by several different filters and sent them via email.");
        for (name, mode, text) in OPTIONS {
            value(command, name, mode, text)?;
            if name == "timezone" {
                command.add_option(
                    "locale",
                    Shortcut::None,
                    Some(VALUE_REQUIRED),
                    "The locale to use",
                    Value::from(locales::DEFAULT),
                    SuggestedValues::default(),
                )?;
            }
            if name == "user" {
                flag(
                    command,
                    "set-exported",
                    "Whether the included items should be marked as exported (default: false)",
                )?;
            }
        }
        value(
            command,
            "body",
            VALUE_OPTIONAL,
            "Body of the email (needs to be set if \"email\" is configured)",
        )?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        Self::run(input, output).or_else(|stop| stop.report(input, output))
    }
}
