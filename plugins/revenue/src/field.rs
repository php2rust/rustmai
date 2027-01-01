//! The definitions of `Payment/PaymentManager.php` and
//! `Payment/CorrectionManager.php`: the own fields of an invoice.

use kimai_rs::own_field::OwnField;
use php2rs_compatibility_tools::value::{Thrown, Value, php_array};
use symfony_form::extension::core::types::{hidden_type, money_type, text_type};

use crate::invoice::Invoice;

pub(crate) const PAID: &str = "paid_amount";
pub(crate) const OPEN: &str = "open_amount";
/// The payments as JSON.
pub(crate) const HISTORY: &str = "payment_history";
pub(crate) const WRITE_OFF: &str = "write_off_amount";
pub(crate) const WRITE_OFF_DATE: &str = "write_off_date";
/// The id of the invoice that this one corrects.
pub(crate) const ORIGINAL: &str = "correction_of";
pub(crate) const NOTE: &str = "correction_note";
/// A credit note that corrects no invoice.
pub(crate) const CREDIT: &str = "credit_note";

/// The option of a field that keeps the former original until the database has
/// the new one.
pub(crate) const FORMER_ORIGINAL: &str = "former_original";

/// The program calculates all fields.
fn disabled(name: &'static str, class: &'static str) -> OwnField {
    OwnField {
        options: php_array!["disabled" => true],
        ..OwnField::new(name, class)
    }
}

/// `createDefinition($name, $currency)` of an amount. The type gives a text.
pub(crate) fn amount(name: &'static str, currency: &str) -> OwnField {
    let label = match name {
        PAID => "invoice_payment.paid_amount",
        OPEN => "invoice_payment.open_amount",
        WRITE_OFF => "invoice_payment.status.written_off",
        _ => name,
    };
    let currency = if currency.is_empty() { "EUR" } else { currency };
    OwnField {
        label: Some(label.to_owned()),
        options: php_array!["disabled" => true, "currency" => currency],
        view_template: Some("@Revenue/amount.html.twig"),
        ..disabled(name, money_type::CLASS)
    }
}

/// `createHiddenDefinition($name)`. Without a type, the form would remove the
/// field from the invoice.
pub(crate) fn hidden(name: &'static str) -> OwnField {
    OwnField {
        label: Some(name.to_owned()),
        is_visible: false,
        ..disabled(name, hidden_type::CLASS)
    }
}

/// `createOriginalDefinition()` with the link that is still in the database.
pub(crate) fn original(former: Option<i64>) -> OwnField {
    let mut field = hidden(ORIGINAL);
    let former = former.map_or(Value::Null, Value::Int);
    field.options.insert(FORMER_ORIGINAL, former);
    field
}

/// `createNoteDefinition($showInForm)`.
pub(crate) fn note(is_in_form: bool) -> OwnField {
    let class = if is_in_form {
        text_type::CLASS
    } else {
        hidden_type::CLASS
    };
    OwnField {
        label: Some("invoice_payment.correction".to_owned()),
        ..disabled(NOTE, class)
    }
}

/// The fields of an invoice.
pub(crate) fn all(invoice: &Invoice) -> Result<Vec<OwnField>, Thrown> {
    let currency = invoice.currency()?;
    let has_note = invoice.field(NOTE)?.is_some() && invoice.total()? >= 0;
    Ok(vec![
        amount(PAID, &currency),
        amount(OPEN, &currency),
        // The form shows this amount next to the date.
        OwnField {
            is_visible: true,
            ..hidden(WRITE_OFF)
        },
        hidden(HISTORY),
        hidden(WRITE_OFF_DATE),
        hidden(ORIGINAL),
        hidden(CREDIT),
        note(has_note),
    ])
}

/// The columns of the list and of the workbook.
pub(crate) fn columns() -> Vec<OwnField> {
    let amounts = [PAID, OPEN, WRITE_OFF].map(|name| amount(name, ""));
    amounts.into_iter().chain([note(true)]).collect()
}
