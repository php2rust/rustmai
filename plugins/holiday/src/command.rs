//! `Command/SyncIcsCommand.php`. `kimai:install` does the work of the other
//! command.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, FAILURE, Result, SUCCESS};
use kimai_rs::locales::DEFAULT;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::value::PhpArray;
use symfony_console::ConsoleError;
use symfony_console::input::input::Input;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::importer::Importer;
use crate::store::Store;

/// `kimai:bundle:holiday:sync-ics`.
pub(crate) struct Sync;

impl ConsoleCommand for Sync {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:bundle:holiday:sync-ics",
            "Re-sync public holidays from stored ICS subscriptions (adds newly published future dates)",
        )
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let services = Environment::new()?.services;
        let mut style = SymfonyStyle::new(input, output)?;
        let synced = match Importer(Store(&services.database)).sync_all() {
            Ok(synced) => synced,
            Err(error) => {
                style.error(&[&error.message.to_string_lossy()])?;
                return Ok(FAILURE);
            }
        };
        let texts = RequestTranslator::new(DEFAULT.to_owned());
        for (group, reason) in &synced.errors {
            let domain = Some("flashmessages");
            let reason = texts.trans(Some(reason.as_bytes()), &PhpArray::new(), domain, None);
            let reason = reason.map_err(ConsoleError::Thrown)?;
            style.error(&[&format!("{group}: {}", reason.to_string_lossy())])?;
        }
        let summary = format!(
            "Synced {} holiday group(s), added {} new holiday(s).",
            synced.groups, synced.holidays
        );
        if synced.errors.is_empty() {
            style.success(&[&summary])?;
            Ok(SUCCESS)
        } else {
            style.warning(&[&summary])?;
            Ok(FAILURE)
        }
    }
}
