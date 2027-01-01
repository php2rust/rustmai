//! `Reconciliation/ReconcileCommand.php` and `Cleanup/CleanupCommand.php`.

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{ConsoleCommand, Definition, Result, flag, has_flag};
use symfony_console::command::command::Command;
use symfony_console::input::input::Input;
use symfony_console::output::output::OutputInterface;

use crate::cleanup;
use crate::configuration::{Access, Configuration};
use crate::outcome::{Outcome, Report};
use crate::reconciliation::{self, Change};
use crate::stripe::Stripe;

const DRY_RUN: &str = "dry-run";

/// `writeResult($output, $result, $message)`: the only line, and its exit code.
fn finish(output: &mut dyn OutputInterface, report: &Report) -> Result<i64> {
    output.writeln(&format!("[{}] {}", report.outcome, report.reason))?;
    Ok(report.outcome.code())
}

/// The settings, or the text if the commands are off.
fn configuration(disabled: &str) -> std::result::Result<(Access, i64), Report> {
    let configuration =
        Configuration::load().map_err(|reason| Report::new(Outcome::ConfigurationError, reason))?;
    let access = configuration.reconciliation;
    let access = access.ok_or_else(|| Report::new(Outcome::NoChange, disabled))?;
    Ok((access, configuration.grace_days))
}

/// `would_change=… changed=…`.
fn changes(change: Change) -> String {
    let word = |is_true| if is_true { "yes" } else { "no" };
    let (planned, done) = (change != Change::None, change == Change::Done);
    format!("would_change={} changed={}", word(planned), word(done))
}

/// Writes the lines. The exit code is that of the worst one.
fn write(
    output: &mut dyn OutputInterface,
    lines: std::result::Result<Vec<(Outcome, String)>, Report>,
) -> Result<i64> {
    let lines = match lines {
        Ok(lines) => lines,
        Err(report) => return finish(output, &report),
    };
    if lines.is_empty() {
        let reason =
            "No connector-managed Stripe Payment Links were found for this Kimai instance.";
        return finish(output, &Report::new(Outcome::NoChange, reason));
    }
    let mut code = 0;
    for (outcome, line) in lines {
        output.writeln(&format!("[{outcome}] {line}"))?;
        code = code.max(outcome.code());
    }
    Ok(code)
}

/// `kimai:stripe:reconcile`.
pub(crate) struct Reconcile;

impl ConsoleCommand for Reconcile {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:stripe:reconcile",
            "Reconcile proven Stripe card payments into Kimai invoice paid state.",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        let text = "Inspect reconciliation outcomes without changing Kimai invoice state.";
        flag(command, DRY_RUN, text).map(drop)
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let access = match configuration("Reconciliation is disabled by configuration.") {
            Ok((access, _)) => access,
            Err(report) => return finish(output, &report),
        };
        let environment = Environment::new()?;
        let service = reconciliation::Service {
            database: &environment.services.database,
            stripe: &Stripe::new(access.key),
            instance: &access.instance,
            is_dry: has_flag(input, DRY_RUN)?,
        };
        let lines = service.run().map(|items| {
            let line = |item: reconciliation::Item| {
                let (number, reason) = (item.number, item.report.reason);
                let line = format!("invoice={number} {} {reason}", changes(item.change));
                (item.report.outcome, line)
            };
            items.into_iter().map(line).collect()
        });
        write(output, lines)
    }
}

/// `kimai:stripe:cleanup`.
pub(crate) struct Cleanup;

impl ConsoleCommand for Cleanup {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:stripe:cleanup",
            "Deactivate only proven stale unpaid connector-managed Stripe Payment Link orphans.",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        let text = "Inspect cleanup eligibility without deactivating Stripe Payment Links.";
        flag(command, DRY_RUN, text).map(drop)
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        let disabled = "Cleanup is disabled because the reconciliation capability is disabled by configuration.";
        let (access, grace_days) = match configuration(disabled) {
            Ok(settings) => settings,
            Err(report) => return finish(output, &report),
        };
        let environment = Environment::new()?;
        let service = cleanup::Service {
            database: &environment.services.database,
            stripe: &Stripe::new(access.key),
            instance: &access.instance,
            grace_days,
            is_dry: has_flag(input, DRY_RUN)?,
        };
        let lines = service.run().map(|items| {
            let line = |item: cleanup::Item| {
                let (number, reason) = (item.number, item.report.reason);
                let target = item.link.as_deref().unwrap_or("multiple");
                let changes = changes(item.change);
                let line = format!("invoice={number} payment_link={target} {changes} {reason}");
                (item.report.outcome, line)
            };
            items.into_iter().map(line).collect()
        });
        write(output, lines)
    }
}
