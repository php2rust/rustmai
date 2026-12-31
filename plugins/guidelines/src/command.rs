//! `Command/AddWidgetToDashboardsCommand.php`.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, Result, SUCCESS, cells};
use kimai_rs::doctrine::entity::id;
use kimai_rs::repository::user::find_enabled;
use kimai_rs::widget::dashboard;
use php2rs_compatibility_tools::value::Value;
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::SuggestedValues;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::{Shortcut, VALUE_NONE};
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::WIDGET;

const APPLY: &str = "apply";

/// `kimai:guidelines:add-widget`.
pub(crate) struct AddWidget;

impl ConsoleCommand for AddWidget {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:guidelines:add-widget",
            "Add the guidelines widget to every customised user dashboard",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        command.add_option(
            APPLY,
            Shortcut::None,
            Some(VALUE_NONE),
            "Save the change; without it the command only reports",
            Value::Null,
            SuggestedValues::default(),
        )?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut style = SymfonyStyle::new(input, output)?;
        let services = Environment::new()?.services;
        let database = &services.database;
        let applies = input.get_option(APPLY)?.is_truthy();
        let (mut usual, mut present, mut missing) = (0_i64, 0_i64, 0_i64);
        let manager = database.manager().map_err(ConsoleError::Thrown)?;
        for user in find_enabled(manager).map_err(ConsoleError::Thrown)? {
            let user = id(&user).map_err(ConsoleError::Thrown)?;
            if !dashboard::has_own(database, user).map_err(ConsoleError::Thrown)? {
                usual += 1;
                continue;
            }
            let boxes = dashboard::selected(database, user).map_err(ConsoleError::Thrown)?;
            if boxes.iter().any(|entry| entry.id == WIDGET) {
                present += 1;
                continue;
            }
            if applies {
                dashboard::add(database, user, WIDGET).map_err(ConsoleError::Thrown)?;
            }
            missing += 1;
        }
        let missing_label = if applies { "added" } else { "would add" };
        let rows = [
            ("default layout (already shown)", usual),
            ("already on dashboard", present),
            (missing_label, missing),
        ];
        let rows = rows.map(|(label, count)| cells([label.to_owned(), count.to_string()]));
        let header = ["Enabled users", "Count"].map(Cell::from);
        style.table(header.into(), rows.into())?;
        if !applies {
            style.note(&["Dry-run: re-run with --apply to update the saved dashboards."])?;
        }
        Ok(SUCCESS)
    }
}
