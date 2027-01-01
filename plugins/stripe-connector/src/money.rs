//! `Common/Money/Money.php` and `Common/Money/CurrencyCode.php`.

/// The currencies with two digits after the decimal point that Stripe takes.
const CURRENCIES: [&str; 115] = [
    "aed", "afn", "all", "amd", "ang", "aoa", "ars", "aud", "awg", "azn", "bam", "bbd", "bdt",
    "bmd", "bnd", "bob", "brl", "bsd", "bwp", "byn", "bzd", "cad", "cdf", "chf", "cny", "cop",
    "crc", "cve", "czk", "dkk", "dop", "dzd", "egp", "etb", "eur", "fjd", "fkp", "gbp", "gel",
    "gip", "gmd", "gtq", "gyd", "hkd", "hnl", "htg", "idr", "ils", "inr", "jmd", "kes", "kgs",
    "khr", "kyd", "kzt", "lak", "lbp", "lkr", "lrd", "lsl", "mad", "mdl", "mkd", "mmk", "mnt",
    "mop", "mur", "mvr", "mwk", "mxn", "myr", "mzn", "nad", "ngn", "nio", "nok", "npr", "nzd",
    "pab", "pen", "pgk", "php", "pkr", "pln", "qar", "ron", "rsd", "rub", "sar", "sbd", "scr",
    "sek", "sgd", "shp", "sle", "sos", "srd", "std", "szl", "thb", "tjs", "top", "try", "ttd",
    "tzs", "uah", "usd", "uyu", "uzs", "wst", "xcd", "xcg", "yer", "zar", "zmw",
];

/// The largest amount that Stripe takes, in the smallest unit.
const MAX_UNITS: i64 = 99_999_999;
const UNITS: i64 = 100;
/// The digits after the decimal point.
const DIGITS: usize = 2;

/// An amount in the smallest unit of its currency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Money {
    pub(crate) units: i64,
    /// In small letters.
    pub(crate) currency: String,
}

impl Money {
    /// `fromMinorUnits($minorUnits, $currency)`.
    pub(crate) fn from_units(units: i64, currency: &str) -> Option<Self> {
        let currency = currency.to_ascii_lowercase();
        let is_valid = (1..=MAX_UNITS).contains(&units) && CURRENCIES.contains(&currency.as_str());
        is_valid.then_some(Self { units, currency })
    }

    /// `fromFloat($amount, $currency)`: only an amount that has two digits
    /// after the decimal point in its shortest form.
    pub(crate) fn from_float(amount: f64, currency: &str) -> Option<Self> {
        let text = amount.to_string();
        let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
        if part.len() > DIGITS || !whole.bytes().all(|digit| digit.is_ascii_digit()) {
            return None;
        }
        let whole: i64 = whole.parse().ok()?;
        let part: i64 = format!("{part:0<DIGITS$}").parse().ok()?;
        let units = whole.checked_mul(UNITS)?.checked_add(part)?;
        Self::from_units(units, currency)
    }
}
