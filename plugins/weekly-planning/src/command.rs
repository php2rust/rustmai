//! `Command/AddWidgetToDashboardsCommand.php`.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, Result, SUCCESS, cells, flag, has_flag};
use kimai_rs::doctrine::entity::{id, read};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::widget::dashboard;
use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::input::Input;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::widget::ID;

const APPLY: &str = "apply";

/// `kimai:weekly-planning:add-widget`: a user with an own dashboard does not get the
/// box of the usual one.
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
            "kimai:weekly-planning:add-widget",
            "Add the \"My weekly plan\" widget to every user dashboard that was customised",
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
