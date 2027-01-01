//! `Command/BackfillCommand.php`.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, Result, SUCCESS, cells, flag, has_flag};
use kimai_rs::doctrine::mapping::INVOICE;
use kimai_rs::invoice::entity::{NEW, PENDING};
use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::input::Input;
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;

use crate::field::{OPEN, PAID};
use crate::invoice::{Invoice, plain};
use crate::ledger::{Ledger, history, is_partial, set_history};

const DRY_RUN: &str = "dry-run";

/// What happened to an invoice.
enum Change {
    None,
    Filled,
    /// The list of the payments has the partial payment of version 1 now.
    Converted(Row),
    /// The payment has no day, so the list cannot have it.
    Undated(Row),
}

/// The number, the day and the amount of a payment.
type Row = [String; 3];

fn row(invoice: &Invoice) -> std::result::Result<Row, Thrown> {
    let paid = invoice.field_amount(PAID)?.unwrap_or_default();
    let day = invoice.payment_day()?;
    Ok([
        invoice.number()?,
        day.unwrap_or_else(|| "-".to_owned()),
        plain(paid),
    ])
}

fn correct(ledger: &Ledger<'_>, invoice: &Invoice) -> std::result::Result<Change, Thrown> {
    let amounts = || {
        let paid = invoice.field_amount(PAID)?;
        Ok::<_, Thrown>((paid, invoice.field_amount(OPEN)?))
    };
    let total = invoice.exact_total()?;
    let before = amounts()?;
    let (Some(paid), Some(open)) = before else {
        ledger.synchronize(invoice)?;
        return Ok(Change::Filled);
    };
    if total < 0.0 {
        // Old versions had the full amount for a correction with an original.
        ledger.synchronize(invoice)?;
        return Ok(if before == amounts()? {
            Change::None
        } else {
            Change::Filled
        });
    }
    let change = if total > 0.0
        && invoice.is(&[NEW, PENDING])?
        && open != ledger.calculate_open(invoice, paid)?
    {
        // Old versions did not change the open amount with a correction.
        Change::Filled
    } else if is_partial(invoice)? && history(invoice)?.is_empty() {
        if invoice.payment_day()?.is_none() {
            return Ok(Change::Undated(row(invoice)?));
        }
        let row = row(invoice)?;
        set_history(invoice, &ledger.payments(invoice)?)?;
        Change::Converted(row)
    } else {
        return Ok(Change::None);
    };
    ledger.synchronize(invoice)?;
    Ok(change)
}

/// `kimai:revenue:backfill`: a second run changes nothing.
pub(crate) struct Backfill;

impl ConsoleCommand for Backfill {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:revenue:backfill",
            "Calculates paid and open amounts for invoices created before the plugin was installed",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        let text = "Only show the result, do not save anything";
        flag(command, DRY_RUN, text).map(drop)
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let mut style = SymfonyStyle::new(input, output)?;
        let services = Environment::new()?.services;
        let is_dry = has_flag(input, DRY_RUN)?;
        let ledger = Ledger::new(&services.database, &services.configuration);
        let manager = services.database.manager();
        let repository = manager.and_then(|manager| manager.get_repository(INVOICE));
        let repository = repository.map_err(ConsoleError::Thrown)?;
        let invoices = run_now(repository.find_all()).map_err(ConsoleError::Thrown)?;

        let mut filled = 0;
        let (mut converted, mut undated) = (Vec::new(), Vec::new());
        for invoice in invoices.into_iter().map(Invoice) {
            match correct(&ledger, &invoice).map_err(ConsoleError::Thrown)? {
                Change::None => continue,
                Change::Undated(row) => {
                    undated.push(row);
                    continue;
                }
                Change::Converted(row) => converted.push(row),
                Change::Filled => filled += 1,
            }
            if !is_dry {
                let stored = services.database.store(&invoice.0);
                stored.map_err(ConsoleError::Thrown)?;
            }
        }

        let state = if is_dry {
            "Dry run, nothing saved"
        } else {
            "Done"
        };
        let message = format!(
            "{state}: amounts filled: {filled}, partial payments converted: {}, without date: {}.",
            converted.len(),
            undated.len(),
        );
        for (title, rows) in [
            (
                "Added to the list of payments (as one payment, please split it in the edit dialog if there were several)",
                converted,
            ),
            (
                "Partial payments without a date, please add it in the edit dialog",
                undated,
            ),
        ] {
            if !rows.is_empty() {
                style.section(title)?;
                let header = ["Invoice", "Payment date", "Paid"].map(Cell::from);
                let rows = rows
                    .iter()
                    .map(|row| cells(row.each_ref().map(String::as_str)));
                style.table(header.into(), rows.collect())?;
            }
        }
        style.success(&[&message])?;
        Ok(SUCCESS)
    }
}
