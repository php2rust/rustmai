//! `Service/SwissQrService.php` and the parts of the library
//! [`sprain/swiss-qr-bill`](https://github.com/sprain/php-swiss-qr-bill)
//! (Copyright (c) Manuel Reinhard, MIT) that it uses: the data of the payment.

use std::sync::Arc;

use kimai_rs::doctrine::entity::{read, read_text, related, text};
use kimai_rs::invoice::model::Model;
use kimai_rs::timesheet::money::round_to_decimals;
use php2rs_compatibility_tools::value::{Object, PhpString, Thrown, Value, php_array};
use symfony_validator::Error;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::choice::{Choice, ChoiceOptions};
use symfony_validator::constraints::country::{Country, CountryOptions};
use symfony_validator::constraints::iban::Iban;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::constraints::regex::{Regex, RegexOptions};
use symfony_validator::validator::ValidatorInterface as _;
use symfony_validator::validator_builder::ValidatorBuilder;

/// The digits of a QR reference without its check digit.
const REFERENCE_LENGTH: usize = 26;
/// The most digits of the number that a bank gives to its customer.
const CUSTOMER_LENGTH: usize = 11;
/// The most characters of an invoice number in a creditor reference.
const CREDITOR_LENGTH: usize = 21;
const LARGEST_AMOUNT: f64 = 999_999_999.99;
/// The letters of the SIX group that are not ASCII.
const LETTERS: &str = "`´~÷£àáâäçèéêëìíîïñòóôöùúûüýßÀÁÂÄÇÈÉÊËÌÍÎÏÒÓÔÖÙÚÛÜÑ";
/// The other characters that a payment can have.
const SIGNS: &str = ".,;:'\"+-/()?*[]{}| !^#%&<>=@_$\n";

type Rules = Vec<Arc<dyn Constraint>>;

fn invalid(message: impl Into<PhpString>) -> Thrown {
    Thrown::new("InvalidArgumentException", message, 0)
}

/// `replaceLineBreaksAndTabsWithSpaces()`, `replaceMultipleSpacesWithOne()`.
fn normalized(text: &str) -> String {
    let parts = text.split(['\r', '\n', '\t', ' ']);
    parts
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn without_spaces(text: &str) -> String {
    text.split_ascii_whitespace().collect()
}

/// `StructuredAddress`.
#[derive(Debug, PartialEq, Eq)]
struct Address {
    name: String,
    street: String,
    building_number: String,
    postal_code: String,
    city: String,
    country: String,
}

/// `extractBuildingNumber()`: a street and the number at its end, such as
/// `12`, `12-14` or `12a`.
fn street_and_number(line: &str) -> (&str, &str) {
    let Some((street, number)) = line.rsplit_once(|letter: char| letter.is_ascii_whitespace())
    else {
        return (line, "");
    };
    let digits = number.strip_suffix(|letter: char| letter.is_ascii_alphabetic());
    let digits = digits.unwrap_or(number);
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let is_building = digits.split_once('-').map_or_else(
        || is_number(digits),
        |(from, to)| is_number(from) && is_number(to),
    );
    if is_building {
        (street, number)
    } else {
        (line, "")
    }
}

impl Address {
    /// The address of a customer.
    fn of(customer: &Object) -> Result<Self, Thrown> {
        let name = read_text(customer, "name")?;
        let value = |property| Ok::<_, Thrown>(text(&read(customer, property)?));
        let mut line = None;
        for property in ["addressLine3", "addressLine2", "addressLine1"] {
            let found = value(property)?.map(|line| line.trim().to_owned());
            line = found.filter(|line| !line.is_empty());
            if line.is_some() {
                break;
            }
        }
        let missing = |part| invalid(format!("Structured {part} is missing for {name}"));
        let line = line.ok_or_else(|| missing("street address"))?;
        let (street, building_number) = street_and_number(&line);
        // The original stops with a PHP error if one of these is empty.
        let part = |property, title| {
            let value = value(property)?;
            let value = value.ok_or_else(|| missing(title))?;
            Ok::<_, Thrown>(normalized(&value))
        };
        Ok(Self {
            street: normalized(street),
            building_number: building_number.to_owned(),
            postal_code: part("postCode", "postal code")?,
            city: part("city", "city")?,
            country: part("country", "country")?.to_uppercase(),
            name: normalized(&name),
        })
    }

    /// `getQrCodeData()`.
    fn lines(&self) -> [&str; 7] {
        [
            if self.city.is_empty() { "" } else { "S" },
            &self.name,
            &self.street,
            &self.building_number,
            &self.postal_code,
            &self.city,
            &self.country,
        ]
    }

    fn fields(&self) -> Result<Vec<(&'static str, Value, Rules)>, Error> {
        Ok(vec![
            (
                "name",
                self.name.as_str().into(),
                vec![not_blank(), at_most(70)?],
            ),
            ("street", self.street.as_str().into(), vec![at_most(70)?]),
            (
                "buildingNumber",
                self.building_number.as_str().into(),
                vec![at_most(16)?],
            ),
            (
                "postalCode",
                self.postal_code.as_str().into(),
                vec![not_blank(), at_most(16)?],
            ),
            (
                "city",
                self.city.as_str().into(),
                vec![not_blank(), at_most(35)?],
            ),
            (
                "country",
                self.country.as_str().into(),
                vec![
                    not_blank(),
                    Arc::new(Country::new(CountryOptions::default())),
                ],
            ),
        ])
    }
}

fn not_blank() -> Arc<dyn Constraint> {
    Arc::new(NotBlank::new(NotBlankOptions::default()))
}

fn at_most(max: i64) -> Result<Arc<dyn Constraint>, Error> {
    Ok(Arc::new(Length::new(LengthOptions {
        max: Some(max),
        ..LengthOptions::default()
    })?))
}

/// The kind of a reference and its text.
#[derive(Debug, PartialEq, Eq)]
enum Reference {
    /// For an IBAN of the QR system.
    Qr(String),
    /// ISO 11649, for all other IBANs.
    Creditor(String),
}

/// `QrPaymentReferenceGenerator`: the number of the customer at the bank, zeros,
/// the number of the invoice and a check digit.
fn qr_reference(customer: &str, invoice: &str) -> Option<String> {
    let (customer, invoice) = (without_spaces(customer), without_spaces(invoice));
    let is_number = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    let is_zero = |text: &str| text.bytes().all(|byte| byte == b'0');
    // For PHP, the text "0" is empty.
    let length = if customer == "0" { 0 } else { customer.len() };
    let is_valid = is_number(&customer)
        && is_number(&invoice)
        && !invoice.is_empty()
        && customer.len() <= CUSTOMER_LENGTH
        && length + invoice.len() <= REFERENCE_LENGTH
        && !(is_zero(&customer) && is_zero(&invoice));
    is_valid.then(|| {
        let width = REFERENCE_LENGTH - length;
        let number = format!("{customer}{invoice:0>width$}");
        let digit = check_digit(&number);
        format!("{number}{digit}")
    })
}

/// `modulo10()`.
fn check_digit(number: &str) -> usize {
    const TABLE: [usize; 10] = [0, 9, 4, 6, 8, 2, 7, 1, 3, 5];
    let digits = number.bytes().map(|digit| usize::from(digit - b'0'));
    let next = digits.fold(0, |next, digit| TABLE[(next + digit) % 10]);
    (10 - next) % 10
}

/// `RfCreditorReferenceGenerator`.
fn creditor_reference(invoice: &str) -> Option<String> {
    let invoice = without_spaces(invoice);
    let is_valid = (1..=CREDITOR_LENGTH).contains(&invoice.len())
        && invoice.bytes().all(|byte| byte.is_ascii_alphanumeric());
    is_valid.then(|| {
        let invoice = invoice.to_ascii_uppercase();
        let digits = format!("{invoice}RF00");
        let digits = digits.chars().filter_map(|letter| letter.to_digit(36));
        // A letter is a number with two digits.
        let rest = digits.fold(0, |rest, digit| {
            (rest * if digit > 9 { 100 } else { 10 } + digit) % 97
        });
        format!("RF{:02}{invoice}", 98 - rest)
    })
}

/// `QrBill`: the data of a payment.
#[derive(Debug)]
pub struct Bill {
    /// The IBAN as the template has it.
    pub iban: String,
    creditor: Address,
    debtor: Address,
    amount: f64,
    currency: String,
    reference: Reference,
}

impl Bill {
    /// `createQrCode()`: the payment of an invoice.
    ///
    /// # Errors
    ///
    /// The invoice or its template does not have the data for a payment. The
    /// user sees the error.
    pub fn of(model: &Model<'_>) -> Result<Self, Thrown> {
        let number = model.number()?;
        if number.contains('/') {
            return Err(invalid(
                "There are invalid characters in your invoice number",
            ));
        }
        let number = number.replace('-', "");
        let details = text(&read(&model.template, "paymentDetails")?).unwrap_or_default();
        let country = details.as_bytes().first_chunk::<2>();
        if !country.is_some_and(|country| country.iter().all(u8::is_ascii_alphabetic)) {
            return Err(invalid("Payment details is not a valid IBAN number"));
        }
        let company = related(&model.template, "customer")?;
        let company = company
            .ok_or_else(|| invalid("Invoice template has no linked company/customer (creditor)"))?;
        let creditor = Address::of(&company)?;
        let debtor = Address::of(&model.customer)?;
        let (iban, reference) = if let Some((iban, customer)) = details.split_once('/') {
            let reference = qr_reference(customer, &number).ok_or_else(|| {
                invalid("The provided data is not valid to generate a qr payment reference number.")
            })?;
            (iban, Reference::Qr(reference))
        } else {
            let reference = creditor_reference(&number).ok_or_else(|| {
                invalid("The provided data is not valid to generate a creditor reference.")
            })?;
            (&*details, Reference::Creditor(reference))
        };
        let bill = Self {
            iban: iban.to_owned(),
            creditor,
            debtor,
            amount: model.sums.total,
            currency: model.currency()?.to_uppercase(),
            reference,
        };
        let problems = bill.problems().map_err(|error| error.to_thrown())?;
        if problems.is_empty() {
            Ok(bill)
        } else {
            Err(Thrown::new("RuntimeException", problems.join("; "), 0))
        }
    }

    /// `getReference()`.
    pub fn reference(&self) -> &str {
        match &self.reference {
            Reference::Qr(text) | Reference::Creditor(text) => text,
        }
    }

    /// The word for the kind of the reference.
    const fn kind(&self) -> &'static str {
        match self.reference {
            Reference::Qr(_) => "QRR",
            Reference::Creditor(_) => "SCOR",
        }
    }

    /// `getViolations()`: what is wrong in the data, for the user.
    fn problems(&self) -> Result<Vec<String>, Error> {
        let iban = without_spaces(&self.iban);
        let validator = ValidatorBuilder::new().get_validator();
        let check = |path: &str, value: &Value, rules: Rules| {
            let violations = validator.validate(value, Some(rules.into()), None)?;
            let messages = violations.iter().map(|violation| {
                let message = violation.get_message().to_php_string().to_string();
                format!("{path}: {message}")
            });
            Ok::<Vec<_>, Error>(messages.collect())
        };
        let country = Regex::new(RegexOptions {
            pattern: Some("/^(CH|LI)/".to_owned()),
            ..RegexOptions::default()
        })?;
        let rules: Rules = vec![
            not_blank(),
            Arc::new(Iban::new(None, Common::default())),
            Arc::new(country),
        ];
        let account = check("creditorInformation.iban", &iban.as_str().into(), rules)?;
        // The numbers of the banks for the QR system.
        let bank = iban.get(4..9).and_then(|bank| bank.parse::<u32>().ok());
        let is_qr_account =
            account.is_empty() && bank.is_some_and(|bank| (30_000..=31_999).contains(&bank));

        let mut problems = Vec::new();
        if matches!(self.reference, Reference::Qr(_)) != is_qr_account {
            let kind = self.kind();
            problems.push(format!(
                "UnknownField: The payment reference type \"{kind}\" does not match with the iban \
                 type of \"{iban}\"."
            ));
        }
        problems.extend(account);
        for (path, value, rules) in self.creditor.fields()? {
            problems.extend(check(&format!("creditor.{path}"), &value, rules)?);
        }
        let range = Range::new(RangeOptions {
            min: 0.into(),
            max: LARGEST_AMOUNT.into(),
            ..RangeOptions::default()
        })?;
        let path = "paymentAmountInformation.amount";
        problems.extend(check(path, &self.amount.into(), vec![Arc::new(range)])?);
        let choice = Choice::new(ChoiceOptions {
            choices: Some(php_array!["CHF", "EUR"]),
            ..ChoiceOptions::default()
        });
        let path = "paymentAmountInformation.currency";
        let currency = self.currency.as_str().into();
        problems.extend(check(path, &currency, vec![Arc::new(choice)])?);
        for (path, value, rules) in self.debtor.fields()? {
            problems.extend(check(&format!("ultimateDebtor.{path}"), &value, rules)?);
        }
        if let Reference::Qr(reference) = &self.reference {
            let length = Length::new(LengthOptions {
                exactly: Some(27),
                ..LengthOptions::default()
            })?;
            let rules: Rules = vec![Arc::new(length)];
            let path = "paymentReference.reference";
            problems.extend(check(path, &reference.as_str().into(), rules)?);
        }
        Ok(problems)
    }

    /// `getQrCodeContent()`: the lines of text in the code.
    pub fn content(&self) -> String {
        let iban = without_spaces(&self.iban);
        let amount = format!("{:.2}", round_to_decimals(self.amount, 2));
        // The version of the format and the number of its character set.
        let mut lines = vec!["SPC", "0200", "1", &iban];
        lines.extend(self.creditor.lines());
        // The last creditor, which the rules do not permit at this time.
        lines.extend([""; 7]);
        lines.extend([&*amount, &*self.currency]);
        lines.extend(self.debtor.lines());
        // No message, and the end of the data.
        lines.extend([self.kind(), self.reference(), "", "EPD"]);
        let mut content = lines.join("\n");
        content.retain(|letter| {
            letter.is_ascii_alphanumeric() || SIGNS.contains(letter) || LETTERS.contains(letter)
        });
        content
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::{creditor_reference, qr_reference, street_and_number};

    #[rstest]
    #[case::number("Main Street 12", ("Main Street", "12"))]
    #[case::letter("Main Street 12a", ("Main Street", "12a"))]
    #[case::two_numbers("Main Street 12-14B", ("Main Street", "12-14B"))]
    #[case::no_number("Main Street", ("Main Street", ""))]
    #[case::two_letters("Main Street 12ab", ("Main Street 12ab", ""))]
    #[case::only_number("12", ("12", ""))]
    fn streets(#[case] line: &str, #[case] expected: (&str, &str)) {
        assert_eq!(street_and_number(line), expected);
    }

    #[rstest]
    #[case::short("2026004", Some("RF762026004"))]
    #[case::letters("ab12", Some("RF45AB12"))]
    #[case::empty("", None)]
    #[case::sign("a_b", None)]
    #[case::small_check_digits("ZZZZZZZZZZZZZZZZZZZZZ", Some("RF09ZZZZZZZZZZZZZZZZZZZZZ"))]
    #[case::long("1234567890123456789012", None)]
    fn creditor_references(#[case] number: &str, #[case] expected: Option<&str>) {
        assert_eq!(creditor_reference(number).as_deref(), expected);
    }

    #[rstest]
    #[case::customer("210000", "313947143000901", Some("210000000003139471430009017"))]
    #[case::no_customer("", "42", Some("000000000000000000000000420"))]
    #[case::customer_zero("0", "42", Some("0000000000000000000000000420"))]
    #[case::two_zeros("00", "7", Some("000000000000000000000000079"))]
    #[case::zeros("0", "0", None)]
    #[case::letter("1a", "42", None)]
    #[case::long_customer("123456789012", "42", None)]
    fn qr_references(#[case] customer: &str, #[case] number: &str, #[case] expected: Option<&str>) {
        assert_eq!(qr_reference(customer, number).as_deref(), expected);
    }
}
