//! What `src/Command/InvoiceCreateCommand.php` and
//! `src/Command/ExportCreateCommand.php` have in common: the options that
//! select time records, and the files that the commands make.

use std::fs;
use std::path::PathBuf;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use symfony_console::input::input::Input;

use super::{Result, Stop, filled, option, runtime};
use crate::date_time_factory::{
    DateTimeFactory, end_of_day, end_of_month, start_of_day, start_of_month,
};

/// The month at whose end a period without the option `end` stops.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DefaultEnd {
    ThisMonth,
    MonthOfStart,
}

/// The option `exported`: if the records must be exported, or `None` for all
/// records.
pub fn exported(input: &Input) -> std::result::Result<Option<bool>, Stop> {
    match option(input, "exported")?.as_deref() {
        None => Ok(Some(false)),
        Some("all") => Ok(None),
        Some("exported") => Ok(Some(true)),
        Some(_) => Err("Unknown \"exported\" filter given".into()),
    }
}

/// The options `start` and `end`, with complete days.
pub fn period(
    input: &Input,
    dates: &DateTimeFactory,
    default_end: DefaultEnd,
) -> std::result::Result<[DateTimeImmutable; 2], Stop> {
    let start = match filled(input, "start")? {
        Some(start) => dates
            .date(&start)
            .map_err(|_| Stop::from("Invalid start date given"))?,
        None => start_of_month(&dates.date("now")?)?,
    };
    let start = start_of_day(&start)?;
    let end = match filled(input, "end")? {
        Some(end) => dates
            .date(&end)
            .map_err(|_| Stop::from("Invalid end date given"))?,
        None if default_end == DefaultEnd::MonthOfStart => end_of_month(&start)?,
        None => end_of_month(&dates.date("now")?)?,
    };
    Ok([start, end_of_day(&end)?])
}

/// A directory for new files.
pub struct Directory {
    /// The path as the user wrote it, with one `/` at the end.
    path: String,
}

impl Directory {
    pub fn new(path: &str) -> Self {
        Self {
            path: format!("{}/", path.trim_end_matches('/')),
        }
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    /// `is_dir($path) && is_writable($path)`.
    pub fn is_usable(&self) -> bool {
        fs::metadata(&self.path)
            .is_ok_and(|directory| directory.is_dir() && !directory.permissions().readonly())
    }

    /// Stores a file, and gives its path.
    pub fn store(&self, name: &str, content: &[u8]) -> Result<String> {
        let path = format!("{}{name}", self.path);
        fs::write(PathBuf::from(&path), content)
            .map_err(|error| runtime(format!("Cannot store \"{path}\": {error}")))?;
        Ok(path)
    }
}

/// `uniqid('invoice_')`: a name from the time in microseconds.
pub fn unique_name() -> String {
    let now = DateTimeImmutable::now();
    let microseconds: i64 = now.format("u").parse().unwrap_or_default();
    format!("invoice_{:08x}{microseconds:05x}", now.get_timestamp())
}
