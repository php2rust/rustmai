//! `src/Invoice/InvoiceModel.php`, `src/Invoice/InvoiceFilename.php` and
//! `src/Repository/Query/InvoiceQuery.php`: all data of one invoice.

use std::cell::OnceCell;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::object::construct;

use super::entry::Entry;
use super::item::Item;
use super::number::Context;
use super::template::{Tax, taxes};
use super::{calculator, number};
use crate::configuration::SystemConfiguration;
use crate::date_time_factory::{end_of_day, modify, start_of_day};
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{read, read_text, related, text};
use crate::doctrine::mapping::{CUSTOMER, INVOICE_TEMPLATE};
use crate::export::filename::{ascii, customer_name};
use crate::plugin::plugins;
use crate::repository::query::TimesheetQuery;
use crate::timesheet::money::{RateCalculator, round_money};

/// `Customer::DEFAULT_CURRENCY`.
const DEFAULT_CURRENCY: &str = "EUR";

/// `InvoiceQuery`: the records that an invoice has.
#[derive(Debug, Clone)]
pub struct Query {
    pub records: TimesheetQuery,
    /// The template of the search.
    pub template: Option<Object>,
    /// If the template of the customer replaces that of the search.
    pub prefers_customer_template: bool,
    pub date: Option<DateTimeImmutable>,
    /// The selected projects.
    pub projects: Vec<Object>,
    /// The selected activities.
    pub activities: Vec<Object>,
}

impl Query {
    /// `getProject()`: the only selected project.
    pub fn project(&self) -> Option<&Object> {
        only(&self.projects)
    }

    /// `getActivity()`: the only selected activity.
    pub fn activity(&self) -> Option<&Object> {
        only(&self.activities)
    }
}

/// The element of a list with one element.
const fn only(objects: &[Object]) -> Option<&Object> {
    match objects {
        [object] => Some(object),
        _ => None,
    }
}

/// `TaxRow`: the amount of a tax.
#[derive(Debug, Clone, PartialEq)]
pub struct TaxRow {
    pub tax: Tax,
    /// The amount without the tax.
    pub base: f64,
    pub amount: f64,
}

/// The sums of an invoice.
#[derive(Debug, Clone, PartialEq)]
pub struct Sums {
    pub subtotal: f64,
    pub taxes: Vec<TaxRow>,
    pub tax: f64,
    pub total: f64,
    /// In seconds.
    pub time_worked: i64,
}

/// `InvoiceModel`.
pub struct Model<'a> {
    pub database: &'a RequestDatabase,
    pub configuration: &'a SystemConfiguration,
    pub customer: Object,
    pub template: Object,
    pub query: Query,
    /// The language of the dates and the amounts:
    /// `InvoiceFormatter::setLocale()`. It is that of the template, if no
    /// plugin changes it.
    pub format_language: String,
    /// The date of the invoice.
    pub date: DateTimeImmutable,
    /// Who makes the invoice.
    pub user: Option<Object>,
    pub entries: Vec<Entry>,
    /// The lines of the invoice.
    pub items: Vec<Item>,
    pub sums: Sums,
    /// If the document shows no line for a tax of zero:
    /// `InvoiceModel::setHideZeroTax()`.
    pub hides_zero_tax: bool,
    pub purpose: Purpose,
    /// What a plugin keeps for its own values: `InvoiceModel::setOption()`.
    pub options: PhpArray,
    number: OnceCell<String>,
}

/// Why the program makes the file of an invoice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Purpose {
    #[default]
    Store,
    /// `InvoiceModel::setPreview(true)`: only to show it in the browser.
    Preview,
}

/// An error in the template that the user can correct.
fn exception(message: String) -> Thrown {
    Thrown::new("Exception", message, 0)
}

/// `getCurrency()`: the currency of the customer.
fn currency_of(customer: &Object) -> Result<String, Thrown> {
    let currency = text(&read(customer, "currency")?);
    Ok(currency.unwrap_or_else(|| DEFAULT_CURRENCY.to_owned()))
}

/// `getEntries()`: rounds each line to the digits of the currency, so that
/// the sum of the lines is the total.
fn round_lines(
    items: &mut [Item],
    rates: RateCalculator,
    currency: Option<&str>,
) -> Result<(), Thrown> {
    for item in items {
        let hourly_rate = item.hourly_rate.filter(|rate| *rate > 0.0);
        if let Some(rate) = hourly_rate.filter(|_| item.fixed_rate.is_none()) {
            item.duration = rates.round_duration(item.duration);
            item.rate = rates.rate(rate, item.duration, currency)?;
        }
        item.rate = round_money(item.rate, currency)?;
    }
    Ok(())
}

impl Sums {
    /// `getSubtotal()`, `getTaxRows()`, `getTax()`, `getTotal()` and
    /// `getTimeWorked()`.
    fn new(items: &[Item], taxes: Vec<Tax>, currency: Option<&str>) -> Result<Self, Thrown> {
        let subtotal = items.iter().fold(0.0, |sum, item| sum + item.rate);
        let subtotal = round_money(subtotal, currency)?;
        let taxes = taxes.into_iter().map(|tax| {
            let amount = round_money(subtotal * (tax.rate / 100.0), currency)?;
            Ok(TaxRow {
                tax,
                base: subtotal,
                amount,
            })
        });
        let taxes = taxes.collect::<Result<Vec<_>, Thrown>>()?;
        let tax = taxes.iter().fold(0.0, |sum, row| sum + row.amount);
        let tax = round_money(tax, currency)?;
        Ok(Self {
            subtotal,
            taxes,
            tax,
            total: round_money(subtotal + tax, currency)?,
            time_worked: items.iter().map(|item| item.duration).sum(),
        })
    }
}

impl<'a> Model<'a> {
    /// `createEmptyModel($query)` with the records of the invoice.
    ///
    /// # Errors
    ///
    /// There is no template, or the template names a calculator that does not
    /// exist.
    pub fn new(
        (database, configuration): (&'a RequestDatabase, &'a SystemConfiguration),
        customer: Object,
        user: Option<Object>,
        mut query: Query,
        entries: Vec<Entry>,
    ) -> Result<Self, Thrown> {
        let own = related(&customer, "invoiceTemplate")?;
        let own = own.filter(|_| query.prefers_customer_template);
        let missing = || exception("Cannot create invoice model without template".to_owned());
        let template = own.or_else(|| query.template.clone()).ok_or_else(missing)?;
        let name = read_text(&template, "numberGenerator")?;
        if number::find(&name).is_none() {
            return Err(exception(format!(
                "Please adjust your invoice template, the number generator is invalid: {name}"
            )));
        }
        let name = read_text(&template, "calculator")?;
        let calculator = calculator::find(&name).ok_or_else(|| {
            exception(format!(
                "Please adjust your invoice template, the sum calculator is invalid: {name}"
            ))
        })?;
        let currency = currency_of(&customer)?;
        let currency = Some(currency.as_str());
        let mut items = calculator.lines(&entries)?;
        round_lines(&mut items, RateCalculator::new(configuration), currency)?;
        let sums = Sums::new(&items, taxes(&template)?, currency)?;
        complete_period(&mut query.records, &entries)?;
        let date = query.date.clone();
        let format_language = read_text(&template, "language")?;
        let mut model = Self {
            database,
            configuration,
            customer,
            template,
            query,
            format_language,
            date: date.unwrap_or_else(DateTimeImmutable::now),
            user,
            entries,
            items,
            sums,
            hides_zero_tax: false,
            purpose: Purpose::default(),
            options: PhpArray::new(),
            number: OnceCell::new(),
        };
        for plugin in plugins() {
            plugin.change_invoice_sums(&mut model)?;
        }
        Ok(model)
    }

    /// The model for a list of time records that is not an invoice. It gives the
    /// values of the records in a language.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn of_records(
        (database, configuration): (&'a RequestDatabase, &'a SystemConfiguration),
        language: &str,
        records: TimesheetQuery,
        entries: Vec<Entry>,
    ) -> Result<Self, Thrown> {
        let customer = construct(CUSTOMER, &["".into()])?;
        let query = Query {
            records,
            template: Some(construct(INVOICE_TEMPLATE, &[])?),
            prefers_customer_template: false,
            date: None,
            projects: Vec::new(),
            activities: Vec::new(),
        };
        let mut model = Self::new((database, configuration), customer, None, query, entries)?;
        language.clone_into(&mut model.format_language);
        Ok(model)
    }

    /// `getCurrency()`.
    ///
    /// # Errors
    ///
    /// The customer is no customer.
    pub fn currency(&self) -> Result<String, Thrown> {
        currency_of(&self.customer)
    }

    /// `getDueDate()`.
    ///
    /// # Errors
    ///
    /// The date is out of range.
    pub fn due_date(&self) -> Result<DateTimeImmutable, Thrown> {
        let days = to_int(&read(&self.template, "dueDays")?);
        modify(&self.date, &format!("+{days} days"))
    }

    /// `getInvoicePeriod()`: from the first to the last entry.
    pub fn period(&self) -> [DateTimeImmutable; 2] {
        let [first, last] = period_of(&self.entries);
        let first = first.or_else(|| self.query.records.begin.clone());
        let last = last.or_else(|| self.query.records.end.clone());
        [first, last].map(|date| date.unwrap_or_else(|| self.date.clone()))
    }

    /// `getInvoiceNumber()`: the number stays the same.
    ///
    /// # Errors
    ///
    /// What the generator reports.
    pub fn number(&self) -> Result<&str, Thrown> {
        if let Some(number) = self.number.get() {
            return Ok(number);
        }
        let name = read_text(&self.template, "numberGenerator")?;
        let missing = || exception(format!("Unknown number generator: {name}"));
        let generator = number::find(&name).ok_or_else(missing)?;
        let number = generator.number(&Context {
            database: self.database,
            configuration: self.configuration,
            date: &self.date,
            customer: &self.customer,
            user: self.user.as_ref(),
        })?;
        Ok(self.number.get_or_init(|| number))
    }

    /// `InvoiceFilename`: the name of the file without its extension.
    ///
    /// # Errors
    ///
    /// See [`Self::number`].
    pub fn filename(&self) -> Result<String, Thrown> {
        let mut name = self.number()?.replace(['/', '\\'], "-");
        let customer = customer_name(&self.customer)?;
        if !["", "0"].contains(&customer.as_str()) {
            name.push('-');
            name.push_str(&ascii(&customer)?);
        }
        if let Some(project) = self.query.project() {
            name.push('-');
            name.push_str(&ascii(&read_text(project, "name")?)?);
        }
        Ok(name)
    }
}

/// The first begin and the last end of the records.
fn period_of(entries: &[Entry]) -> [Option<DateTimeImmutable>; 2] {
    let (mut first, mut last) = (None::<DateTimeImmutable>, None::<DateTimeImmutable>);
    for entry in entries {
        let time = DateTimeImmutable::get_timestamp;
        if let Some(begin) = &entry.begin
            && first.as_ref().is_none_or(|first| time(begin) < time(first))
        {
            first = Some(begin.clone());
        }
        if let Some(end) = &entry.end
            && last.as_ref().is_none_or(|last| time(end) > time(last))
        {
            last = Some(end.clone());
        }
    }
    [first, last]
}

/// `prepareModelQueryDates($model)`: a search without dates gets those of the
/// records. As in all periods, the days are complete.
fn complete_period(query: &mut TimesheetQuery, entries: &[Entry]) -> Result<(), Thrown> {
    if query.begin.is_some() && query.end.is_some() {
        return Ok(());
    }
    let [first, last] = period_of(entries);
    let first = first.as_ref().map(start_of_day).transpose()?;
    let last = last.as_ref().map(end_of_day).transpose()?;
    query.begin = query.begin.take().or(first);
    query.end = query.end.take().or(last);
    Ok(())
}

/// A text, or `null`.
pub(super) fn optional(text: Option<String>) -> Value {
    text.map_or(Value::Null, Value::from)
}
