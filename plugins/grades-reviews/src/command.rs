//! `Command/ListBusinessesCommand.php`.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, FAILURE, Result, SUCCESS, cells};
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::input::Input;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::client::businesses;
use crate::settings::Settings;

/// `grades-reviews:businesses`.
pub(crate) struct ListBusinesses;

impl ConsoleCommand for ListBusinesses {
    fn definition(&self) -> Definition {
        Definition::new(
            "grades-reviews:businesses",
            "List the Grades.com businesses your API key can read, with their IDs",
        )
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut style = SymfonyStyle::new(input, output)?;
        let services = Environment::new()?.services;
        let settings = Settings::of(&services.configuration);
        if settings.key.is_empty() {
            style.error(&[
                "Save your Grades.com API key first: System > Settings > Grades.com reviews.",
            ])?;
            return Ok(FAILURE);
        }
        let businesses = match businesses(&settings.key) {
            Ok(businesses) => businesses,
            Err(error) => {
                style.error(&[&error])?;
                return Ok(FAILURE);
            }
        };
        if businesses.is_empty() {
            style.warning(&[
                "Your API key cannot read any businesses yet. Check the key in Grades.com.",
            ])?;
            return Ok(SUCCESS);
        }
        let rows = businesses.into_iter();
        let rows = rows.map(|business| cells([business.name, business.id]));
        style.table(
            ["Business", "Business ID"].map(Cell::from).into(),
            rows.collect(),
        )?;
        style.text(&[
            "Copy a business ID into System > Settings > Grades.com reviews > Grades.com business ID.",
        ])?;
        Ok(SUCCESS)
    }
}
