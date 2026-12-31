//! `Notification/`: what the plugin tells a user about a break that it added.

use std::cell::RefCell;
use std::sync::{Arc, Weak};

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id_of, text};
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::intl_format::MessageFormatter;
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Thrown, php_array};
use serde::{Deserialize, Serialize};
use symfony_translation_contracts::TranslatorInterface as _;

use crate::calculator::{NOTICE, stored};
use crate::engine::{Deduction, Reason, Status};

const VERSION: i64 = 1;
const ID_BYTES: i64 = 16;
const ID_LENGTH: usize = 32;
const MINUTE: i64 = 60;
const HOUR: i64 = 3600;

/// The notice as the own field of a record has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Notice {
    version: i64,
    id: String,
    reason: Reason,
    threshold_seconds: i64,
    added_seconds: i64,
    total_break_seconds: i64,
    block_work_seconds: i64,
    workday_net_seconds: i64,
    status: String,
}

impl Notice {
    /// A new notice about a break. `total` is the complete break of the record.
    pub(crate) fn new(deduction: &Deduction, status: Status, total: i64) -> Result<Self, Thrown> {
        let id = random_bytes(ID_BYTES)?;
        let id: Vec<_> = id.iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(Self {
            version: VERSION,
            id: id.concat(),
            reason: deduction.reason,
            threshold_seconds: deduction.threshold,
            added_seconds: deduction.seconds,
            total_break_seconds: total,
            block_work_seconds: deduction.block_work,
            workday_net_seconds: deduction.workday_net,
            status: status.name().to_owned(),
        })
    }

    pub(crate) fn json(&self) -> Result<String, Thrown> {
        serde_json::to_string(self)
            .map_err(|error| Thrown::new("JsonException", error.to_string(), 0))
    }

    /// Reads a stored text. A text that is no notice gives nothing.
    fn parse(json: &str) -> Option<Self> {
        let notice: Self = serde_json::from_str(json).ok()?;
        let is_digit = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        let numbers = [
            notice.threshold_seconds,
            notice.total_break_seconds,
            notice.block_work_seconds,
            notice.workday_net_seconds,
        ];
        let statuses = [Status::Ok.name(), Status::Limited.name()];
        let is_valid = notice.version == VERSION
            && notice.id.len() == ID_LENGTH
            && notice.id.bytes().all(is_digit)
            && statuses.contains(&notice.status.as_str())
            && notice.added_seconds > 0
            && numbers.iter().all(|&number| number >= 0);
        is_valid.then_some(notice)
    }
}

/// `Receipt`: a notice with its record.
pub(crate) struct Receipt {
    notice: Notice,
    pub(crate) record: i64,
    user: i64,
    /// The present break, which a person can have changed.
    pause: i64,
}

impl Receipt {
    /// `fromTimesheet($timesheet)`.
    pub(crate) fn of(record: &Timesheet) -> Result<Option<Self>, Thrown> {
        let notice = stored(record, NOTICE)?.and_then(|json| Notice::parse(&json));
        let user = record.user()?.map(|user| id_of(&user)).transpose()?;
        let (Some(notice), Some(id), Some(user)) = (notice, record.id()?, user.flatten()) else {
            return Ok(None);
        };
        Ok(Some(Self {
            notice,
            record: id,
            user,
            pause: record.pause()?,
        }))
    }

    /// `MessageFormatter::format($receipt, $locale)`.
    pub(crate) fn message(&self, locale: &str) -> Result<PhpArray, Thrown> {
        let texts = Texts(RequestTranslator::new(locale.to_owned()), locale);
        let notice = &self.notice;
        let (key, reason) = match notice.reason {
            Reason::Rule => ("automatic_breaks.notice.rule", "rule"),
            Reason::Maximum => ("automatic_breaks.notice.maximum", "maximum"),
        };
        let values = php_array![
            "%threshold%" => texts.duration(notice.threshold_seconds)?,
            "%added%" => texts.duration(notice.added_seconds)?,
            "%total%" => texts.duration(notice.total_break_seconds)?,
            "%entry%" => self.record.to_string(),
        ];
        let mut message = texts.text(key, &values)?;
        if notice.status == Status::Limited.name() {
            message = format!("{message} {}", texts.plain("automatic_breaks.review")?);
        }
        Ok(php_array![
            "id" => notice.id.as_str(),
            "timesheetId" => self.record,
            "userId" => self.user,
            "reason" => reason,
            "thresholdSeconds" => notice.threshold_seconds,
            "addedSeconds" => notice.added_seconds,
            "totalBreakSeconds" => notice.total_break_seconds,
            "blockWorkSeconds" => notice.block_work_seconds,
            "workdayNetSeconds" => notice.workday_net_seconds,
            "status" => notice.status.as_str(),
            "currentBreakSeconds" => self.pause,
            "closeLabel" => texts.plain("action.close")?,
            "version" => VERSION,
            "title" => texts.plain("automatic_breaks.title")?,
            "message" => message,
            "locale" => locale,
        ])
    }
}

/// The texts of a language.
struct Texts<'a>(RequestTranslator, &'a str);

impl Texts<'_> {
    fn text(&self, key: &str, values: &PhpArray) -> Result<String, Thrown> {
        let text = self.0.trans(Some(key.as_bytes()), values, None, None)?;
        Ok(text.to_string_lossy().into_owned())
    }

    fn plain(&self, key: &str) -> Result<String, Thrown> {
        self.text(key, &PhpArray::new())
    }

    /// `duration($seconds, $locale)`: "1 hour and 30 minutes".
    fn duration(&self, seconds: i64) -> Result<String, Thrown> {
        let mut parts = Vec::new();
        for (unit, number) in [
            ("hours", seconds / HOUR),
            ("minutes", seconds % HOUR / MINUTE),
            ("seconds", seconds % MINUTE),
        ] {
            if number == 0 && (seconds != 0 || unit != "seconds") {
                continue;
            }
            let pattern = self.plain(&format!("automatic_breaks.duration.{unit}"))?;
            let formatter = MessageFormatter::new(Some(self.1), &pattern).ok();
            let text = formatter
                .and_then(|formatter| formatter.format(&php_array!["count" => number]).ok()?);
            // The record is stored already, so a wrong translation is no error.
            parts.push(text.unwrap_or_else(|| format!("{number} {unit}")));
        }
        Ok(parts.join(&self.plain("automatic_breaks.duration.separator")?))
    }
}

thread_local! {
    /// `PendingNotifications`: the records of this request with a new notice.
    static PENDING: RefCell<Vec<Weak<dyn PhpObject>>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn remember(record: &Timesheet) {
    PENDING.with_borrow_mut(|pending| pending.push(Arc::downgrade(record.object())));
}

/// `reset()`.
pub(crate) fn forget() {
    PENDING.take();
}

/// `takeCommitted()`: the new notices that the database has. After an error,
/// a record can have an id without a row.
pub(crate) fn take(database: &RequestDatabase) -> Result<Vec<Receipt>, Thrown> {
    let records = PENDING.take();
    let mut receipts = Vec::new();
    for record in records.iter().filter_map(Weak::upgrade) {
        let record = Timesheet::from_object(record);
        let Some(receipt) = Receipt::of(&record)? else {
            continue;
        };
        let sql = "SELECT value FROM kimai2_timesheet_meta WHERE timesheet_id = ? AND name = ?";
        let rows = database.rows(sql, &php_array![receipt.record, NOTICE])?;
        let value = rows.first().and_then(|row| text(row.values().next()?));
        if value.is_some() && value == stored(&record, NOTICE)? {
            receipts.push(receipt);
        }
    }
    Ok(receipts)
}

#[cfg(test)]
mod tests {
    use kimai_rs::plugin::install;
    use rstest::{fixture, rstest};

    use super::*;
    use crate::AutomaticBreaks;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn notice() -> Notice {
        Notice {
            version: VERSION,
            id: ID.to_owned(),
            reason: Reason::Rule,
            threshold_seconds: 21600,
            added_seconds: 1800,
            total_break_seconds: 1800,
            block_work_seconds: 28800,
            workday_net_seconds: 28800,
            status: "ok".to_owned(),
        }
    }

    #[rstest]
    #[case::valid(notice(), true)]
    #[case::other_version(Notice { version: 2, ..notice() }, false)]
    #[case::short_id(Notice { id: "abc".to_owned(), ..notice() }, false)]
    #[case::capital_id(Notice { id: ID.to_uppercase(), ..notice() }, false)]
    #[case::other_status(Notice { status: "overlap".to_owned(), ..notice() }, false)]
    #[case::nothing_added(Notice { added_seconds: 0, ..notice() }, false)]
    #[case::negative_total(Notice { total_break_seconds: -1, ..notice() }, false)]
    fn stored_notices(#[case] notice: Notice, #[case] is_valid: bool) {
        let json = notice.json().expect("JSON");
        assert_eq!(Notice::parse(&json).is_some(), is_valid);
    }

    /// The texts of the plugin are there after its installation.
    #[fixture]
    #[once]
    fn plugin() {
        install(vec![Box::new(AutomaticBreaks)]).expect("no other plugin");
    }

    #[rstest]
    #[case::hours("en", 21600, "6 hours")]
    #[case::one_hour("en", 5400, "1 hour and 30 minutes")]
    #[case::seconds("en", 61, "1 minute and 1 second")]
    #[case::nothing("en", 0, "0 seconds")]
    #[case::german("de", 5400, "1 Stunde und 30 Minuten")]
    fn durations(
        #[from(plugin)] _plugin: (),
        #[case] locale: &str,
        #[case] seconds: i64,
        #[case] expected: &str,
    ) {
        let texts = Texts(RequestTranslator::new(locale.to_owned()), locale);
        assert_eq!(texts.duration(seconds), Ok(expected.to_owned()));
    }
}
