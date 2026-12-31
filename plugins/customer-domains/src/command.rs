//! `Command/CheckCommand.php`.

use std::time::Duration;

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, Result, SUCCESS, flag, has_flag};
use kimai_rs::doctrine::mapping::CUSTOMER;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{Object, Thrown, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::input::input::Input;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::controller::addresses;
use crate::notice;
use crate::watch::Watch;

/// A run that takes longer leaves the rest for the next one.
const LONGEST: Duration = Duration::from_mins(30);
const ALL: &str = "all";

/// `kimai:customer-domains:check`.
pub(crate) struct Check;

/// The customers that are visible.
fn customers(services: &Services) -> std::result::Result<Vec<Object>, Thrown> {
    let customers = services.database.manager()?.get_repository(CUSTOMER)?;
    run_now(customers.find_by(&php_array!["visible" => true], None, None, None))
}

impl ConsoleCommand for Check {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:customer-domains:check",
            "Reads when the domains and SSL certificates of your customers expire, and writes \
             an email before they do",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        let text = "Read every date again, also those that are far away";
        flag(command, ALL, text).map(drop)
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut style = SymfonyStyle::new(input, output)?;
        let services = Environment::new()?.services;
        let watch = Watch::new(&services);
        let customers = customers(&services).map_err(ConsoleError::Thrown)?;
        let addresses = addresses(&customers).map_err(ConsoleError::Thrown)?;
        let left = watch.read(addresses.clone(), LONGEST, has_flag(input, ALL)?);
        let left = left.map_err(ConsoleError::Thrown)?;
        watch.keep_only(&addresses).map_err(ConsoleError::Thrown)?;
        let count = addresses.len();
        style.writeln(format!("Read {} of {count} addresses.", count - left).as_str())?;
        if notice::recipients(&services).is_empty() {
            style.warning(
                &["No email address is set, so no one is told. See System > \
                             Settings > Customer domains."],
            )?;
            return Ok(SUCCESS);
        }
        let told = notice::send(&services, &watch, &customers);
        let told = told.map_err(ConsoleError::Thrown)?;
        style.writeln(format!("Wrote about {told} dates.").as_str())?;
        Ok(SUCCESS)
    }
}
