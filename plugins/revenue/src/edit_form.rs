//! `Form/InvoiceEditFormExtension.php`: the form of an invoice gets the
//! status "partial payment" and the payments.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::doctrine::entity::{read, text};
use kimai_rs::form::invoice::INVOICE_EDIT_FORM;
use kimai_rs::form::{FormContext, option};
use kimai_rs::format::money;
use kimai_rs::invoice::archive::Archive;
use kimai_rs::invoice::entity::{CANCELED, NEW, PAID, PENDING, created_at};
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::intl_format::IntlDateFormatter;
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, numeric, php_array};
use symfony_form::callable::Callable;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, date_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_error::FormError;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_extension_interface::FormTypeExtensionInterface;
use symfony_form::form_view::FormViewRef;
use symfony_form::{form_event, form_events};
use symfony_translation_contracts::TranslatorInterface as _;

use crate::account::{Payment, sum};
use crate::correction::{is_correction, is_credit, original_id};
use crate::field::WRITE_OFF_DATE;
use crate::form::{DOWNLOAD_TYPE, PAYMENT_LIST_TYPE};
use crate::invoice::{Cents, DAY, Invoice, amount, cents, date};
use crate::is_automatic;
use crate::ledger::{
    Ledger, PARTIAL, WRITTEN_OFF, form_status, history, set_history, set_write_off_day,
};

/// Fills the open rest with the day of today when the user selects "paid", and
/// removes it again with another status.
const STATUS_SCRIPT: &str = include_str!("status.js");
/// The choice for a credit note in the list of the originals.
const CREDIT: &str = "credit";

pub(crate) struct InvoiceEdit(pub(crate) Arc<FormContext>);

/// The invoice before the user changes it.
struct Before {
    comment: String,
    paid: Cents,
    status: String,
    /// The day of a payment that the list does not have. It is empty if the
    /// day is not known.
    prefilled: Option<String>,
}

fn currency(invoice: &Invoice) -> Result<String, Thrown> {
    let currency = invoice.currency()?;
    Ok(if currency.is_empty() {
        "EUR".to_owned()
    } else {
        currency
    })
}

fn is_closed(status: &str) -> bool {
    [PAID, CANCELED].contains(&status)
}

/// The value of a date field.
fn day_of(field: &FormRef) -> Result<Option<String>, Error> {
    Ok(date_of(&field.get_data()?).map(|date| date.format(DAY)))
}

/// The value of an amount field.
fn amount_of(field: &FormRef) -> Result<Option<Cents>, Error> {
    let value = field.get_data()?;
    let is_number = match &value {
        Value::Int(_) | Value::Float(_) => true,
        Value::String(text) => numeric::is_numeric(text.as_bytes()),
        _ => false,
    };
    Ok(is_number.then(|| cents(to_float(&value))))
}

fn today() -> Result<String, Thrown> {
    Ok(date("today")?.format(DAY))
}

/// `isUndatedPayment($list, $total)`: the list still has only the payment
/// without a day.
fn is_undated(list: &FormRef, total: Cents) -> Result<bool, Error> {
    let rows = list.all();
    let [(_, row)] = rows.as_slice() else {
        return Ok(false);
    };
    let date = row.get("date")?;
    Ok(list.is_synchronized()
        && date.is_synchronized()
        && date.get_data()?.is_null()
        && amount_of(&row.get("amount")?)? == Some(total))
}

/// `applyPayments(…)`: the date of Kimai is enough for one payment of all.
fn apply(
    ledger: &Ledger<'_>,
    invoice: &Invoice,
    payments: &[Payment],
    day: Option<&str>,
) -> Result<(), Thrown> {
    let total = invoice.total()?;
    let is_single = matches!(payments, [payment] if payment.amount == total)
        && ledger.required(invoice)? == total;
    invoice.set_payment_day(day)?;
    set_history(invoice, if is_single { &[] } else { payments })
}

impl InvoiceEdit {
    fn ledger(&self) -> Ledger<'_> {
        Ledger::new(&self.0.database, &self.0.configuration)
    }

    /// An amount in the locale of the user.
    fn money(&self, value: f64, currency: &str) -> Result<String, Thrown> {
        let text = money(&self.0.locale, value, Some(currency), true)?;
        Ok(text.unwrap_or_default())
    }

    fn add_error(&self, form: &FormRef, key: &str, values: &PhpArray) -> Result<(), Error> {
        let translator = &self.0.translator;
        let text = translator.trans(Some(key.as_bytes()), values, None, None)?;
        let text = text.to_string_lossy();
        form.add_error(FormError::new(
            text,
            None,
            PhpArray::new(),
            None,
            Value::Null,
        ))
    }

    /// The link to the file needs the permission for the list of the invoices.
    fn has_file(&self, invoice: &Invoice) -> Result<bool, Error> {
        let Some(services) = self.0.database.services() else {
            return Ok(false);
        };
        if invoice.id()? == 0 {
            return Ok(false);
        }
        let is_granted = services.is_granted_on("view_invoice", &invoice.value());
        // The checker reports the user who is not signed in.
        if !is_granted.unwrap_or_default() {
            return Ok(false);
        }
        let name = text(&read(&invoice.0, "invoiceFilename")?).unwrap_or_default();
        Ok(Archive::new(&self.0.data).find(&name).is_some())
    }

    /// The number, the date and the amount of an invoice.
    fn label(&self, invoice: &Object) -> Result<String, Thrown> {
        let invoice = Invoice(invoice.clone());
        let created = created_at(&invoice.0)?;
        let created = created.map(|date| {
            let error = |error: php2rs_compatibility_tools::intl_format::Error| {
                Thrown::new("IntlException", error.to_string(), 0)
            };
            let formatter = IntlDateFormatter::new(
                Some(&self.0.locale),
                IntlDateFormatter::MEDIUM,
                IntlDateFormatter::NONE,
                Some(&self.0.timezone),
                None,
                None,
            );
            formatter
                .map_err(error)?
                .format_datetime(&date)
                .map_err(error)
        });
        Ok(format!(
            "{}, {}, {}",
            invoice.number()?,
            created.transpose()?.unwrap_or_default(),
            self.money(invoice.exact_total()?, &currency(&invoice)?)?,
        ))
    }

    /// `addCorrectionField($builder, $invoice)`: the original of a correction.
    fn add_correction(
        &self,
        builder: &dyn FormBuilderInterface,
        invoice: &Invoice,
    ) -> Result<(), Error> {
        let ledger = self.ledger();
        let (mut same, mut others) = (Vec::new(), Vec::new());
        let mut current = if is_credit(invoice)? {
            Value::from(CREDIT)
        } else {
            Value::Null
        };
        let current_id = original_id(invoice)?;
        for original in ledger.possible_originals(invoice)? {
            if Some(original.id()?) == current_id {
                current = original.value();
            }
            // The best result is at the top.
            if cents(original.exact_total()? + invoice.exact_total()?) == 0 {
                same.push(original.value());
            } else {
                others.push(original.value());
            }
        }
        let mut choices = php_array!["invoice_payment.credit" => CREDIT];
        for (label, group) in [
            ("invoice_payment.correction_same_amount", same),
            ("invoice_payment.correction_others", others),
        ] {
            if !group.is_empty() {
                choices.insert(label, PhpArray::list(group).into());
            }
        }
        let value = Callable::new(|arguments| match arguments.first() {
            Some(Value::Object(invoice)) => Ok(Invoice(invoice.clone()).id()?.into()),
            other => Ok(other.cloned().unwrap_or_default()),
        });
        let context = Arc::clone(&self.0);
        let label = Callable::new(move |arguments| match arguments {
            [Value::Object(invoice), ..] => Ok(Self(Arc::clone(&context)).label(invoice)?.into()),
            [_, key, ..] => Ok(key.clone()),
            _ => Ok(Value::Null),
        });
        let field = php_array![
            "label" => "invoice_payment.correction_of",
            "help" => "invoice_payment.correction_of_help",
            "mapped" => false,
            "required" => false,
            "placeholder" => "invoice_payment.correction_none",
            "data" => current,
            "choices" => choices,
            "choice_value" => value.to_value(),
            "choice_label" => label.to_value(),
        ];
        builder.add("correctionOf".into(), Some(choice_type::CLASS), field)?;

        let context = Arc::clone(&self.0);
        let invoice = invoice.clone();
        let listener = form_event::listener(move |event| {
            let form = event.get_form();
            if !form.is_synchronized() {
                return Ok(());
            }
            let extension = Self(Arc::clone(&context));
            let ledger = extension.ledger();
            let original = form.get_data()?;
            // First the credit note, so that a new link keeps its note.
            let is_credit = original == Value::from(CREDIT);
            if !is_credit {
                ledger.set_credit(&invoice, false)?;
            }
            ledger.set_original(&invoice, Invoice::of(&original).as_ref())?;
            if is_credit {
                ledger.set_credit(&invoice, true)?;
            }
            Ok(())
        });
        let field = builder.get("correctionOf")?;
        field.add_event_listener(form_events::POST_SUBMIT, listener, 0)
    }

    /// `readPayments($list)`, or `None` if a value is not valid.
    fn read(&self, list: &FormRef) -> Result<Option<Vec<Payment>>, Error> {
        let mut payments = Vec::new();
        let mut is_valid = list.is_synchronized();
        for (_, row) in list.all() {
            let (date, field) = (row.get("date")?, row.get("amount")?);
            if !date.is_synchronized() || !field.is_synchronized() {
                // The form has the message.
                is_valid = false;
                continue;
            }
            let value = amount_of(&field)?.filter(|value| *value > 0);
            if value.is_none() {
                let error = "invoice_payment.error.amount_required";
                self.add_error(&field, error, &PhpArray::new())?;
            }
            let day = day_of(&date)?;
            if day.is_none() {
                let error = "invoice_payment.error.date_required";
                self.add_error(&date, error, &PhpArray::new())?;
            }
            match (value, day) {
                (Some(amount), Some(day)) => payments.push(Payment {
                    day: Some(day),
                    amount,
                }),
                _ => is_valid = false,
            }
        }
        Ok(is_valid.then_some(payments))
    }

    /// `checkReason(…)`: an overpayment and a write-off need a reason in the
    /// description.
    fn has_reason(
        &self,
        form: &FormRef,
        invoice: &Invoice,
        (error, value): (&str, Cents),
        // The old description, if the reason is new.
        old: Option<&str>,
    ) -> Result<bool, Error> {
        let comment = invoice.comment()?;
        if !comment.is_empty() && old != Some(comment.as_str()) {
            return Ok(true);
        }
        let value = self.money(amount(value), &currency(invoice)?)?;
        let values = php_array!["%amount%" => value];
        self.add_error(&form.get("comment")?, error, &values)?;
        Ok(false)
    }

    /// `writeOff(…)`: the customer will not pay the rest. The invoice is
    /// canceled, or paid after a partial payment.
    fn write_off(
        &self,
        form: &FormRef,
        invoice: &Invoice,
        payments: &[Payment],
        before: &Before,
    ) -> Result<(), Error> {
        let none = PhpArray::new();
        let rest = self.ledger().claim(invoice)? - sum(payments);
        if rest <= 0 {
            let error = "invoice_payment.error.nothing_to_write_off";
            return self.add_error(&form.get("payments")?, error, &none);
        }
        let field = form.get("writeOffDate")?;
        let day = if field.is_synchronized() {
            let day = day_of(&field)?;
            if day.is_none() {
                let error = "invoice_payment.error.write_off_date_required";
                self.add_error(&field, error, &none)?;
            }
            day
        } else {
            None
        };
        let old = (before.status != WRITTEN_OFF).then_some(before.comment.as_str());
        let reason = ("invoice_payment.error.write_off_reason", rest);
        if !self.has_reason(form, invoice, reason, old)? || day.is_none() {
            return Ok(());
        }
        let selected = form.get("writeOffStatus")?.get_data()?;
        let is_paid = !payments.is_empty() && selected != Value::from(CANCELED);
        invoice.set_status(if is_paid { PAID } else { CANCELED })?;
        set_history(invoice, payments)?;
        Ok(set_write_off_day(invoice, day.as_deref())?)
    }

    /// `onPostSubmit(…)`.
    fn submit(&self, form: &FormRef, before: &Before) -> Result<(), Error> {
        let invoice = Invoice::of(&form.get_data()?);
        let selected = text(&form.get("status")?.get_data()?);
        let (Some(invoice), Some(selected)) = (invoice, selected) else {
            return Ok(());
        };
        let selected = selected.as_str();
        if !form.has("payments") {
            return Ok(invoice.set_status(selected)?);
        }
        let ledger = self.ledger();
        let list = form.get("payments")?;
        let total = invoice.total()?;
        // Without the corrections.
        let required = ledger.required(&invoice)?;
        let is_open = [NEW, PENDING].contains(&selected);

        // An old invoice can have no day. This must not prevent other changes.
        let prefilled = before.prefilled.as_deref();
        let is_undated = prefilled == Some("") && is_undated(&list, total)?;
        if is_undated && is_closed(selected) {
            set_write_off_day(&invoice, None)?;
            return Ok(invoice.set_status(selected)?);
        }
        let payments = if is_undated && is_open {
            Some(Vec::new())
        } else {
            self.read(&list)?
        };
        let Some(mut payments) = payments else {
            return Ok(());
        };
        let paid = sum(&payments);
        let days = payments.iter().filter_map(|payment| payment.day.clone());
        let latest = days.max();
        // The same payment with an open status was a mistake.
        if payments.len() == 1
            && [total, required].contains(&paid)
            && latest.as_deref() == prefilled
            && is_open
        {
            payments.clear();
        }
        let has_payments = !payments.is_empty();
        if has_payments && paid > total && is_closed(selected) {
            let old = (before.paid <= total).then_some(before.comment.as_str());
            let reason = ("invoice_payment.error.overpaid", paid - total);
            if !self.has_reason(form, &invoice, reason, old)? {
                return Ok(());
            }
        }
        if selected == WRITTEN_OFF {
            return self.write_off(form, &invoice, &payments, before);
        }
        set_write_off_day(&invoice, None)?;

        let error = match selected {
            PARTIAL if !has_payments => "payment_required",
            PARTIAL if paid >= required => "fully_paid",
            PAID if paid < required && has_payments => "rest_required",
            PAID if paid < required => "payment_required",
            // The form does not delete payments without a message.
            NEW | PENDING if has_payments => "payments_exist",
            _ => "",
        };
        if !error.is_empty() {
            let error = format!("invoice_payment.error.{error}");
            return self.add_error(&list, &error, &PhpArray::new());
        }
        match selected {
            PARTIAL => {
                // For Kimai, this invoice is pending.
                invoice.set_status(PENDING)?;
                invoice.set_payment_day(None)?;
                set_history(&invoice, &payments)?;
            }
            PAID => {
                invoice.set_status(selected)?;
                let day = match latest {
                    Some(day) => day,
                    None => invoice.payment_day()?.map_or_else(today, Ok)?,
                };
                apply(&ledger, &invoice, &payments, Some(&day))?;
            }
            CANCELED => {
                // Without a payment in the list, no one paid the invoice.
                if !has_payments {
                    ledger.reset(&invoice)?;
                }
                invoice.set_status(selected)?;
                let day = latest.filter(|_| has_payments && paid >= total);
                apply(&ledger, &invoice, &payments, day.as_deref())?;
            }
            _ => {
                invoice.set_status(selected)?;
                invoice.set_payment_day(None)?;
                ledger.reset(&invoice)?;
            }
        }
        Ok(())
    }
}

/// The states in the form.
fn states(is_correction: bool) -> PhpArray {
    let states = [
        ("status.new", NEW),
        ("status.pending", PENDING),
        ("invoice_payment.status.partial", PARTIAL),
        ("status.paid", PAID),
        ("invoice_payment.status.written_off", WRITTEN_OFF),
        ("status.canceled", CANCELED),
    ];
    let mut choices = PhpArray::new();
    for (label, status) in states {
        // There is no partial payment of a correction.
        if !is_correction || ![PARTIAL, WRITTEN_OFF].contains(&status) {
            choices.insert(label, status.into());
        }
    }
    choices
}

/// The fields for the payments and for the write-off.
fn add_payments(
    builder: &dyn FormBuilderInterface,
    invoice: Option<&Invoice>,
    status: &str,
    rows: &[Payment],
    has_payments: bool,
) -> Result<(), Error> {
    let day = |day: Option<&str>| {
        let date = day.map(date).transpose()?;
        Ok::<_, Thrown>(date.map_or(Value::Null, Value::new_object))
    };
    let mut values = Vec::new();
    for row in rows {
        values.push(Value::from(php_array![
            "date" => day(row.day.as_deref())?,
            "amount" => if has_payments { amount(row.amount).into() } else { Value::Null },
        ]));
    }
    let currency = invoice.map_or_else(|| Ok("EUR".to_owned()), currency)?;
    let payments = php_array![
        "label" => "invoice_payment.payments",
        "help" => "invoice_payment.payments_help",
        "mapped" => false,
        "currency" => currency.as_str(),
        "entry_options" => php_array!["currency" => currency],
        "invoice_total" => amount(invoice.map_or(Ok(0), Invoice::total)?),
        "data" => PhpArray::list(values),
    ];
    builder.add("payments".into(), Some(PAYMENT_LIST_TYPE), payments)?;
    let written_off = invoice.map_or(Ok(None), |invoice| invoice.field(WRITE_OFF_DATE))?;
    let write_off = php_array![
        "label" => "invoice_payment.write_off_date",
        "widget" => "single_text",
        "input" => "datetime_immutable",
        "mapped" => false,
        "required" => false,
        "block_prefix" => "invoice_write_off",
        "data" => day(Some(&written_off.map_or_else(today, Ok)?))?,
    ];
    builder.add("writeOffDate".into(), Some(date_type::CLASS), write_off)?;
    // Without a payment, the invoice is always canceled.
    let data = match invoice {
        Some(invoice) if status == WRITTEN_OFF && has_payments => invoice.status()?,
        _ => PAID.to_owned(),
    };
    let after = php_array![
        "label" => "invoice_payment.write_off_status",
        "help" => "invoice_payment.write_off_status_help",
        "mapped" => false,
        "choices" => php_array!["status.paid" => PAID, "status.canceled" => CANCELED],
        "data" => data,
    ];
    builder.add("writeOffStatus".into(), Some(choice_type::CLASS), after)?;
    // Each payment has its day in the list.
    builder.remove("paymentDate")
}

impl FormTypeExtensionInterface for InvoiceEdit {
    fn get_extended_types(&self) -> Vec<String> {
        vec![INVOICE_EDIT_FORM.to_owned()]
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let ledger = self.ledger();
        let invoice = Invoice::of(&option(options, "data"));
        let mut before = Before {
            comment: String::new(),
            paid: 0,
            status: NEW.to_owned(),
            prefilled: None,
        };
        let mut rows = Vec::new();
        let mut is_open = true;
        let mut corrects = false;
        if let Some(invoice) = &invoice {
            rows = ledger.editable_payments(invoice)?;
            let history = history(invoice)?;
            before.comment = invoice.comment()?;
            before.paid = sum(&history);
            before.status = form_status(invoice)?;
            is_open = invoice.is(&[NEW, PENDING])?;
            corrects = is_correction(invoice)?;
            // The status of an invoice that was paid at once can go back.
            if let [row] = rows.as_slice()
                && (invoice.is(&[PAID])? || before.status == CANCELED)
                && (history.is_empty() || row.amount == ledger.required(invoice)?)
            {
                before.prefilled = Some(row.day.clone().unwrap_or_default());
            }
        }
        // A row for the first payment. A day without an amount is from an
        // incorrect entry.
        let has_payments = !rows.is_empty();
        if !has_payments && is_open {
            let invoice = invoice.as_ref();
            rows.push(Payment {
                day: invoice.map_or(Ok(None), Invoice::payment_day)?,
                amount: 0,
            });
        }

        // An invoice has only the four states of Kimai.
        let status = php_array![
            "choices" => states(corrects),
            "label" => "status",
            "required" => true,
            "mapped" => false,
            "data" => before.status.as_str(),
            "attr" => php_array!["onchange" => STATUS_SCRIPT.trim_end()],
        ];
        builder.add("status".into(), Some(choice_type::CLASS), status)?;
        match &invoice {
            Some(invoice) if corrects => self.add_correction(builder, invoice)?,
            invoice => {
                let status = &before.status;
                add_payments(builder, invoice.as_ref(), status, &rows, has_payments)?;
            }
        }
        // The other fields are after the new ones.
        for name in ["paymentDate", "metaFields"] {
            if builder.has(name)? {
                let child = builder.get(name)?;
                builder.remove(name)?;
                builder.add(child.into(), None, PhpArray::new())?;
            }
        }
        if let Some(invoice) = &invoice
            && self.has_file(invoice)?
        {
            let download = php_array!["invoice" => invoice.value(), "priority" => 100];
            builder.add("download".into(), Some(DOWNLOAD_TYPE), download)?;
        }

        let context = Arc::clone(&self.0);
        let listener = form_event::listener(move |event| {
            Self(Arc::clone(&context)).submit(event.get_form(), &before)
        });
        // It runs before the validation.
        builder.add_event_listener(form_events::POST_SUBMIT, listener, 10)
    }

    fn finish_view(&self, view: &FormViewRef, form: &FormRef, _: &PhpArray) -> Result<(), Error> {
        let Some(invoice) = Invoice::of(&form.get_data()?) else {
            return Ok(());
        };
        let ledger = self.ledger();
        let children = view.children();
        let child = |name: &str| {
            let child = children.iter().find(|(child, _)| child == name);
            child.map(|(_, child)| child)
        };
        if let Some(payments) = child("payments") {
            let corrections = ledger.corrections(&invoice)?;
            let corrections = corrections.iter().map(Invoice::number);
            let corrections = corrections.collect::<Result<Vec<_>, _>>()?;
            payments.set_var("claim", amount(ledger.required(&invoice)?).into());
            let corrections = corrections.into_iter().map(Value::from);
            payments.set_var("corrections", PhpArray::list(corrections).into());
            // "New" exists only if new invoices do not become "pending".
            let is_automatic = is_automatic(&self.0.configuration);
            let status = child("status").map(|status| status.var("value"));
            let is_new = status == Some(NEW.into()) && !is_automatic;
            payments.set_var("initial_status", if is_new { NEW } else { PENDING }.into());
        }
        if let Some(write_off) = child("writeOffDate") {
            write_off.set_var("claim", amount(ledger.claim(&invoice)?).into());
            write_off.set_var("currency", currency(&invoice)?.into());
        }
        if let Some(date) = child("paymentDate")
            && is_correction(&invoice)?
        {
            date.set_var("help", "invoice_payment.date_help_correction".into());
        }
        Ok(())
    }

    fn class(&self) -> &'static str {
        "KimaiPlugin\\RevenueBundle\\Form\\InvoiceEditFormExtension"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
