//! `src/Invoice/InvoiceItem.php`: a line of an invoice.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};

use crate::doctrine::entity::{read, read_text};
use crate::timesheet::record::{Timesheet, elements};
use crate::twig::object::view_object;

/// `AbstractMergedCalculator::CATEGORY_MIXED`: the records of the line have
/// different categories.
const MIXED: &str = "mixed";
/// `getType()` of a time record.
const TIMESHEET_TYPE: &str = "timesheet";

/// `InvoiceItem`: one or more time records.
#[derive(Debug, Clone, Default)]
pub struct Item {
    pub fixed_rate: Option<f64>,
    pub hourly_rate: Option<f64>,
    /// The amount of money.
    pub rate: f64,
    pub internal_rate: f64,
    /// The number of the records.
    pub amount: f64,
    pub description: Option<String>,
    /// In seconds.
    pub duration: i64,
    pub begin: Option<DateTimeImmutable>,
    pub end: Option<DateTimeImmutable>,
    pub user: Option<Object>,
    pub activity: Option<Object>,
    pub project: Option<Object>,
    /// The custom fields of the only record.
    pub fields: Vec<(String, Value)>,
    pub kind: Option<&'static str>,
    pub category: Option<String>,
    pub tags: Vec<String>,
}

impl Item {
    /// `mergeInvoiceItems($invoiceItem, $entry)`: adds a record to the line.
    /// The user and the rates are those of the last record.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn add(&mut self, record: &Timesheet) -> Result<(), Thrown> {
        let object = record.object();
        self.duration += record.duration()?.unwrap_or_default();
        self.kind = Some(TIMESHEET_TYPE);
        let category = read_text(object, "category")?;
        let is_mixed = self
            .category
            .as_ref()
            .is_some_and(|known| *known != category);
        self.category = Some(if is_mixed { MIXED.to_owned() } else { category });
        self.amount += 1.0;
        self.user = record.user()?;
        self.rate += record.rate()?;
        self.internal_rate += record.internal_rate()?.unwrap_or_default();
        self.fixed_rate = record.fixed_rate()?.or(self.fixed_rate);
        self.hourly_rate = record.hourly_rate()?.or(self.hourly_rate);
        let time = DateTimeImmutable::get_timestamp;
        if let Some(begin) = record.begin()?
            && self
                .begin
                .as_ref()
                .is_none_or(|first| time(first) > time(&begin))
        {
            self.begin = Some(begin);
        }
        if let Some(end) = record.end()?
            && self.end.as_ref().is_none_or(|last| time(last) < time(&end))
        {
            self.end = Some(end);
        }
        // `empty()` is also true for "0".
        let is_empty = |text: &str| ["", "0"].contains(&text);
        let description = record.description()?;
        if !is_empty(&description) {
            let known = self.description.take().filter(|known| !is_empty(known));
            let known = known.map_or_default(|known| known + "\n");
            self.description = Some(known + &description);
        }
        if self.activity.is_none() {
            self.activity = record.activity()?;
        }
        if self.project.is_none() {
            self.project = record.project()?;
        }
        for tag in record.tag_names()? {
            let is_same = |known: &String| known.eq_ignore_ascii_case(&tag);
            if !self.tags.iter().any(is_same) {
                self.tags.push(tag);
            }
        }
        Ok(())
    }

    /// Takes the custom fields of a record.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn add_fields(&mut self, record: &Timesheet) -> Result<(), Thrown> {
        for field in elements(&read(record.object(), "meta")?)? {
            let name = read_text(&field, "name")?;
            self.fields.push((name, read(&field, "value")?));
        }
        Ok(())
    }

    /// The object for the templates.
    pub fn value(&self) -> Value {
        let date =
            |date: &Option<DateTimeImmutable>| date.clone().map_or(Value::Null, DateTime::object);
        let entity = |entity: &Option<Object>| entity.clone().map_or(Value::Null, Value::Object);
        let rate = |rate: Option<f64>| rate.map_or(Value::Null, Value::Float);
        let text = |text: Option<&str>| text.map_or(Value::Null, Value::from);
        let applied = self.fixed_rate.or(self.hourly_rate).unwrap_or_default();
        let tags = self.tags.iter().map(|tag| Value::from(tag.as_str()));
        let fields = self.fields.iter();
        let fields = fields.map(|(name, value)| (name.as_str(), value.clone()));
        view_object(
            "App\\Invoice\\InvoiceItem",
            [
                ("getAmount", self.amount.into()),
                ("getDuration", self.duration.into()),
                ("getFixedRate", rate(self.fixed_rate)),
                ("getHourlyRate", rate(self.hourly_rate)),
                ("getRate", self.rate.into()),
                ("getBegin", date(&self.begin)),
                ("getEnd", date(&self.end)),
                ("getUser", entity(&self.user)),
                ("getActivity", entity(&self.activity)),
                ("getProject", entity(&self.project)),
                ("getDescription", text(self.description.as_deref())),
                ("getAppliedRate", applied.into()),
                ("isFixedRate", self.fixed_rate.is_some().into()),
                ("getInternalRate", self.internal_rate.into()),
                ("getType", text(self.kind)),
                ("getCategory", text(self.category.as_deref())),
                ("getTags", PhpArray::list(tags).into()),
                ("getAdditionalFields", PhpArray::from_iter(fields).into()),
            ],
        )
    }
}
