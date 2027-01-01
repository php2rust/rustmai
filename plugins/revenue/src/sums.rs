//! `Model/`: the results of the page as values for the template.

use std::collections::BTreeMap;

use kimai_rs::invoice::entity::created_at;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};

use crate::invoice::{Cents, Invoice, amount, cents, date};

fn nullable<T: Into<Value>>(value: Option<T>) -> Value {
    value.map_or(Value::Null, Into::into)
}

/// The start of a day for the template.
pub(crate) fn day(day: Option<&str>) -> Result<Value, Thrown> {
    let date = day.map(date).transpose()?;
    Ok(date.map_or(Value::Null, DateTime::object))
}

/// `RevenueSum`.
#[derive(Clone, Copy, Default)]
pub(crate) struct Sum {
    count: i64,
    tax: Cents,
    gross: Cents,
}

impl Sum {
    pub(crate) fn add(&mut self, gross: Cents, tax: Cents) {
        self.count += 1;
        self.gross += gross;
        self.tax += tax;
    }

    pub(crate) fn value(self) -> Value {
        php_array![
            "count" => self.count,
            "net" => amount(self.gross - self.tax),
            "tax" => amount(self.tax),
            "gross" => amount(self.gross),
        ]
        .into()
    }
}

/// What a line of the page is, besides a full payment.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    Full,
    /// The last payment, or the open rest after payments.
    Rest,
    /// A payment of an invoice that is completely paid now.
    Installment,
    /// What is more than the total. It has no tax.
    Overpayment,
}

/// The day of a line.
#[derive(Clone)]
pub(crate) enum When {
    /// The day of a payment.
    Payment(String),
    /// The day of the invoice.
    Invoice(DateTimeImmutable),
}

/// `RevenueItem`.
#[derive(Clone)]
pub(crate) struct Line {
    pub(crate) invoice: Invoice,
    pub(crate) status: String,
    pub(crate) when: Option<When>,
    pub(crate) gross: Cents,
    pub(crate) tax: Cents,
    pub(crate) part: Part,
    /// The invoice that this one corrects. Its description and its creator
    /// count for the filters.
    pub(crate) original: Option<Invoice>,
}

impl Line {
    /// The day as `Y-m-d`.
    pub(crate) fn day(&self) -> Option<String> {
        self.when.as_ref().map(|when| match when {
            When::Payment(day) => day.clone(),
            When::Invoice(date) => date.format(crate::invoice::DAY),
        })
    }

    /// `getFilterInvoice()`.
    pub(crate) fn filter_invoice(&self) -> &Invoice {
        self.original.as_ref().unwrap_or(&self.invoice)
    }

    pub(crate) fn value(&self) -> Result<Value, Thrown> {
        let date = match &self.when {
            Some(When::Payment(text)) => day(Some(text))?,
            Some(When::Invoice(date)) => DateTime::object(date.clone()),
            None => Value::Null,
        };
        let corrects = self.original.as_ref().map(Invoice::number).transpose()?;
        Ok(php_array![
            "invoice" => self.invoice.value(),
            "status" => self.status.as_str(),
            "date" => date,
            "byPayment" => matches!(self.when, Some(When::Payment(_))),
            "gross" => amount(self.gross),
            "tax" => amount(self.tax),
            "net" => amount(self.gross - self.tax),
            "isRest" => self.part == Part::Rest,
            "isInstallment" => self.part == Part::Installment,
            "isOverpayment" => self.part == Part::Overpayment,
            "correctionOf" => nullable(corrects.as_deref()),
        ]
        .into())
    }
}

/// Invoices by their ids.
#[derive(Default)]
pub(crate) struct Invoices(PhpArray);

impl Invoices {
    pub(crate) fn add(&mut self, invoice: &Invoice) -> Result<(), Thrown> {
        self.0.insert(Key::Int(invoice.id()?), invoice.value());
        Ok(())
    }

    pub(crate) fn into_value(self) -> Value {
        self.0.into()
    }
}

/// `RevenueResult`.
#[derive(Default)]
pub(crate) struct Lines {
    pub(crate) all: Vec<Line>,
    /// The invoices with a payment without a day.
    pub(crate) undated: Invoices,
    /// The numbers of the canceled invoices without a correction that have
    /// payments in the period.
    pub(crate) canceled: PhpArray,
}

/// `RevenueYear`: the months of each currency.
pub(crate) fn year(lines: &Lines, default_currency: &str) -> Result<Value, Thrown> {
    let mut currencies = BTreeMap::<String, ([Sum; 12], Sum)>::new();
    for line in &lines.all {
        let month = line.day().and_then(|day| day.get(5..7)?.parse().ok());
        let Some(month @ 1..=12usize) = month else {
            continue;
        };
        let (months, total) = currencies.entry(line.invoice.currency()?).or_default();
        months[month - 1].add(line.gross, line.tax);
        total.add(line.gross, line.tax);
    }
    // The table is also there for a year without revenue.
    if currencies.is_empty() {
        currencies.insert(default_currency.to_owned(), Default::default());
    }
    let mut values = PhpArray::new();
    for (currency, (months, total)) in currencies {
        let months = (1..).map(Key::Int).zip(months.map(Sum::value));
        let months: PhpArray = months.collect();
        let value = php_array!["months" => months, "total" => total.value()];
        values.insert(currency.as_str(), value.into());
    }
    Ok(php_array!["canceled" => lines.canceled.clone(), "currencies" => values].into())
}

/// `Cancellations`.
#[derive(Default)]
pub(crate) struct Cancellations {
    rows: Vec<Value>,
    /// The exact difference of each currency, in the order of the invoices.
    difference: PhpArray,
    /// The corrections without an original.
    pub(crate) unlinked: Invoices,
}

impl Cancellations {
    /// `add($invoice, $corrections, $isPaid, $paidAt)`.
    pub(crate) fn add(
        &mut self,
        invoice: &Invoice,
        corrections: &[Invoice],
        is_paid: bool,
        paid_at: Option<&str>,
    ) -> Result<(), Thrown> {
        let mut sum = invoice.exact_total()?;
        for correction in corrections {
            sum += correction.exact_total()?;
        }
        let sum = cents(sum);
        let row = php_array![
            "invoice" => invoice.value(),
            "corrections" => PhpArray::list(corrections.iter().map(Invoice::value)),
            "difference" => amount(sum),
            "paid" => is_paid,
            "paid_at" => day(paid_at)?,
        ];
        self.rows.push(row.into());
        let currency = invoice.currency()?;
        let before = self.difference.get(&Key::from(currency.as_str()));
        let before = before.map_or(0.0, php2rs_compatibility_tools::value::ops::to_float);
        let after = amount(cents(before) + sum);
        self.difference.insert(currency.as_str(), after.into());
        Ok(())
    }

    pub(crate) fn into_value(self) -> Value {
        php_array![
            "rows" => PhpArray::list(self.rows),
            "difference" => self.difference,
            "unlinked" => self.unlinked.into_value(),
        ]
        .into()
    }
}

/// An invoice whose rest is written off.
pub(crate) struct WriteOff {
    pub(crate) invoice: Invoice,
    pub(crate) day: String,
    pub(crate) paid: Cents,
    pub(crate) gross: Cents,
    pub(crate) tax: Cents,
}

/// `WriteOffs`.
pub(crate) fn write_offs(rows: &[WriteOff]) -> Result<Value, Thrown> {
    let mut currencies: Vec<(String, Sum)> = Vec::new();
    let mut values = Vec::new();
    for row in rows {
        let currency = row.invoice.currency()?;
        let known = currencies.iter().position(|(name, _)| *name == currency);
        let position = known.unwrap_or_else(|| {
            currencies.push((currency, Sum::default()));
            currencies.len() - 1
        });
        currencies[position].1.add(row.gross, row.tax);
        values.push(Value::from(php_array![
            "invoice" => row.invoice.value(),
            "date" => day(Some(&row.day))?,
            "paid" => amount(row.paid),
            "gross" => amount(row.gross),
            "tax" => amount(row.tax),
        ]));
    }
    let totals = currencies.iter();
    let totals: PhpArray = totals
        .map(|(currency, sum)| (Key::from(currency.as_str()), sum.value()))
        .collect();
    Ok(php_array!["rows" => PhpArray::list(values), "totals" => totals].into())
}

/// `createdAt` in the time zone of the invoice.
pub(crate) fn created(invoice: &Invoice) -> Result<Option<DateTimeImmutable>, Thrown> {
    created_at(&invoice.0)
}
