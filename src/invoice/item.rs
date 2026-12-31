//! `src/Invoice/InvoiceItem.php`: a line of an invoice.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};

use super::entry::Entry;
use crate::twig::object::view_object;

/// `AbstractMergedCalculator::TYPE_MIXED` and `CATEGORY_MIXED`: the entries of
/// the line have different types or categories.
const MIXED: &str = "mixed";

/// `InvoiceItem`: one or more entries.
#[derive(Debug, Clone, Default)]
pub struct Item {
    pub fixed_rate: Option<f64>,
    pub hourly_rate: Option<f64>,
    /// The amount of money.
    pub rate: f64,
    pub internal_rate: f64,
    /// The number of the time records, or the amount of a plugin.
    pub amount: f64,
    pub description: Option<String>,
    /// In seconds.
    pub duration: i64,
    pub begin: Option<DateTimeImmutable>,
    pub end: Option<DateTimeImmutable>,
    pub user: Option<Object>,
    pub activity: Option<Object>,
    pub project: Option<Object>,
    /// The custom fields of the only entry.
    pub fields: Vec<(String, Value)>,
    pub kind: Option<&'static str>,
    pub category: Option<String>,
    pub tags: Vec<String>,
}

impl Item {
    /// `mergeInvoiceItems($invoiceItem, $entry)`: adds an entry to the line.
    /// The user and the rates are those of the last entry.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn add(&mut self, entry: &Entry) -> Result<(), Thrown> {
        self.duration += entry.duration;
        let is_mixed = self.kind.is_some_and(|known| known != entry.kind);
        self.kind = Some(if is_mixed { MIXED } else { entry.kind });
        let is_mixed = self
            .category
            .as_ref()
            .is_some_and(|known| *known != entry.category);
        let category = if is_mixed { MIXED } else { &entry.category };
        self.category = Some(category.to_owned());
        self.amount += entry.amount;
        self.user.clone_from(&entry.user);
        self.rate += entry.rate;
        self.internal_rate += entry.internal_rate.unwrap_or_default();
        self.fixed_rate = entry.fixed_rate.or(self.fixed_rate);
        self.hourly_rate = entry.hourly_rate.or(self.hourly_rate);
        let time = DateTimeImmutable::get_timestamp;
        if let Some(begin) = &entry.begin
            && self
                .begin
                .as_ref()
                .is_none_or(|first| time(first) > time(begin))
        {
            self.begin = Some(begin.clone());
        }
        if let Some(end) = &entry.end
            && self.end.as_ref().is_none_or(|last| time(last) < time(end))
        {
            self.end = Some(end.clone());
        }
        // `empty()` is also true for "0".
        let is_empty = |text: &str| ["", "0"].contains(&text);
        if !is_empty(&entry.description) {
            let known = self.description.take().filter(|known| !is_empty(known));
            let known = known.map_or_default(|known| known + "\n");
            self.description = Some(known + &entry.description);
        }
        if self.activity.is_none() {
            self.activity.clone_from(&entry.activity);
        }
        if self.project.is_none() {
            self.project.clone_from(&entry.project);
        }
        for tag in entry.tags()? {
            let is_same = |known: &String| known.eq_ignore_ascii_case(&tag);
            if !self.tags.iter().any(is_same) {
                self.tags.push(tag);
            }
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
