//! `Command/ExportSupportHoursCommand.php`.

use std::fs;
use std::path::Path;

use kimai_rs::command::environment::Environment;
use kimai_rs::command::{
    ConsoleCommand, Definition, FAILURE, Result, SUCCESS, cells, flag, has_flag, option, options,
    value,
};
use kimai_rs::date_time_factory::DateTimeFactory;
use kimai_rs::doctrine::entity::text;
use kimai_rs::locales;
use kimai_rs::mail::invalid;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::date_default_timezone_get;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, php_array};
use symfony_console::ConsoleError;
use symfony_console::command::command::Command;
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::{VALUE_IS_ARRAY, VALUE_REQUIRED};
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;
use symfony_mime::email::Email;
use symfony_mime::part::Body;

use crate::period::{ORDER, Period};
use crate::report::{Report, count, hours};
use crate::settings::{Settings, trim};
use crate::workbook::{CONTENT_TYPE, file, file_name, translated};

/// `Command::INVALID`.
const INVALID: i64 = 2;
const MONTH: &str = "month";
const FROM: &str = "from";
const TO: &str = "to";
const OUTPUT: &str = "output";
const EMAIL: &str = "email";
const SEND: &str = "send";

/// The period of the options, or the text of an error.
fn period(input: &Input) -> Result<std::result::Result<Period, &'static str>> {
    let zone = date_default_timezone_get();
    let get = |name| option(input, name).map(Option::unwrap_or_default);
    let (from, to, month) = (get(FROM)?, get(TO)?, get(MONTH)?);
    let period = if !from.is_empty() || !to.is_empty() {
        match Period::of_days(&from, &to, &zone) {
            Ok(period) => period,
            Err(_) => return Ok(Err(ORDER)),
        }
    } else if month.is_empty() {
        let today = DateTimeFactory::in_zone(&zone, false).date("today");
        let period = today.and_then(|today| Period::last_month(&today));
        Some(period.map_err(ConsoleError::Thrown)?)
    } else {
        Period::of_month(&month, &zone).map_err(ConsoleError::Thrown)?
    };
    Ok(period.ok_or("Use --month=YYYY-MM, or both --from and --to as YYYY-MM-DD."))
}

/// The mail with the workbook, and its subject and text.
struct Mail {
    message: Email,
    subject: String,
    text: String,
}

impl Mail {
    fn new(
        (report, period): (&Report, &Period),
        locale: &str,
        recipients: &[String],
        workbook: Vec<u8>,
    ) -> std::result::Result<Self, Thrown> {
        let get = |name: &str, values: PhpArray| {
            translated(locale, &format!("support_hours.email.{name}"), &values)
        };
        let label = period.label(locale)?;
        let subject = get("subject", php_array!["%period%" => label.as_str()])?;
        let values = php_array!["%period%" => label, "%slug%" => period.slug(locale)?];
        let customers = count(report.customers().len());
        let text = format!(
            "{}\n\n{}\n\n{}\n\n{}\n{}\n",
            get("greeting", PhpArray::new())?,
            get("intro", values)?,
            get("customers", php_array!["%count%" => customers])?,
            get("closing", PhpArray::new())?,
            get("signature", PhpArray::new())?,
        );
        let name = file_name(period, locale)?;
        let mut message = Email::new(None, None);
        let body = Some(Body::String(text.clone().into_bytes()));
        message
            .to(recipients.iter().map(String::as_str))
            .and_then(|message| message.subject(&subject))
            .and_then(|message| message.text(body, "utf-8"))
            .and_then(|message| message.attach(workbook, Some(name.as_bytes()), Some(CONTENT_TYPE)))
            .map_err(invalid)?;
        Ok(Self {
            message,
            subject,
            text,
        })
    }
}

/// `getUserDefaultLanguage()`.
fn default_language(services: &Services) -> String {
    let language = text(&services.configuration.find("defaults.user.language"));
    language.unwrap_or_else(|| locales::DEFAULT.to_owned())
}

/// `kimai:support-hours:export`.
pub(crate) struct Export;

impl ConsoleCommand for Export {
    fn definition(&self) -> Definition {
        Definition::new(
            "kimai:support-hours:export",
            "Export support hours to an Excel workbook (one sheet per customer) and optionally email it",
        )
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        let text = "Month to export, YYYY-MM (default: previous month)";
        value(command, MONTH, VALUE_REQUIRED, text)?;
        let text = "First day, YYYY-MM-DD (with --to; overrides --month)";
        value(command, FROM, VALUE_REQUIRED, text)?;
        value(command, TO, VALUE_REQUIRED, "Last day, YYYY-MM-DD")?;
        let text = "Directory to write the .xlsx into (omit to skip writing a file)";
        value(command, OUTPUT, VALUE_REQUIRED, text)?;
        let text = "Recipient (repeatable); defaults to the recipients saved on Reporting → Support hours → Settings";
        value(command, EMAIL, VALUE_REQUIRED | VALUE_IS_ARRAY, text)?;
        let text = "Actually send the email; without it the email is only previewed";
        flag(command, SEND, text).map(drop)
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
        let settings = Settings::of(&services);
        if !settings.has_criterion() {
            style.warning(&["No support criterion is configured, so nothing counts as support. Set one on Reporting → Support hours → Settings."])?;
            return Ok(SUCCESS);
        }
        let report = Report::new(&services.database, &settings, &period);
        let report = report.map_err(ConsoleError::Thrown)?;
        show(&mut style, &report, &period)?;
        if report.entries().is_empty() {
            style.warning(&[
                "No support hours found for this period; no file or email is created.",
            ])?;
            return Ok(SUCCESS);
        }

        let locale = default_language(&services);
        let workbook = file(&report, &locale).map_err(ConsoleError::Thrown)?;
        let directory = option(input, OUTPUT)?.unwrap_or_default();
        if !directory.is_empty() {
            let name = file_name(&period, &locale).map_err(ConsoleError::Thrown)?;
            let target = format!("{}/{name}", directory.trim_end_matches('/'));
            let is_written =
                Path::new(&directory).is_dir() && fs::write(&target, &workbook).is_ok();
            if !is_written {
                style.error(&[&format!("Could not write {target}")])?;
                return Ok(FAILURE);
            }
            style.success(&[&format!("Excel file written: {target}")])?;
        }

        let recipients = options(input, EMAIL)?;
        let recipients = recipients.iter().map(|address| trim(address).to_owned());
        let mut recipients: Vec<_> = recipients.filter(|address| !address.is_empty()).collect();
        if recipients.is_empty() {
            recipients = settings.recipients;
        }
        if recipients.is_empty() {
            if directory.is_empty() {
                style.note(&["Nothing to deliver: pass --output, or --email / save recipients on Reporting → Support hours → Settings."])?;
            }
            return Ok(SUCCESS);
        }
        let mail = Mail::new((&report, &period), &locale, &recipients, workbook);
        let mail = mail.map_err(ConsoleError::Thrown)?;
        let recipients = recipients.join(", ");
        if !has_flag(input, SEND)? {
            style.section(&format!("{} → {recipients}", mail.subject))?;
            style.writeln(mail.text.as_str())?;
            style.note(&["Dry-run: add --send to email the workbook."])?;
            return Ok(SUCCESS);
        }
        let mailer = services.notifications.mailer();
        if let Err(error) = mailer.send(mail.message, &locale) {
            style.error(&[&format!("Failed to send: {}", error.message)])?;
            return Ok(FAILURE);
        }
        style.success(&[&format!("Email sent to {recipients}")])?;
        Ok(SUCCESS)
    }
}

/// The hours of each customer.
fn show(style: &mut SymfonyStyle<'_>, report: &Report, period: &Period) -> Result<()> {
    let label = period.label("en").map_err(ConsoleError::Thrown)?;
    style.title(&format!("Support hours — {label}"))?;
    let customers = report.largest_customers();
    let rows = customers.iter().map(|customer| {
        cells([
            customer.name.to_owned(),
            customer.entries.len().to_string(),
            format!("{:.2}", hours(customer.duration)),
        ])
    });
    let header = ["Customer", "Entries", "Hours"].map(Cell::from);
    style.table(header.into(), rows.collect())?;
    style.writeln(
        format!(
            "Grand total: {:.2} hours in {} entries.",
            hours(report.duration()),
            report.entries().len()
        )
        .as_str(),
    )?;
    Ok(())
}
