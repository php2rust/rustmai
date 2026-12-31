//! `Domain/Address.php`: the names of servers in the fields of a customer.

use kimai_rs::doctrine::entity::{read, read_text, text};
use kimai_rs::own_field;
use php2rs_compatibility_tools::intl::idn::idn_to_ascii;
use php2rs_compatibility_tools::value::url::parse_url;
use php2rs_compatibility_tools::value::{Object, Thrown};

/// The own field of a customer.
pub(crate) const FIELD: &str = "customer_domains";
/// No customer has more. It keeps a pasted text from becoming a thousand
/// questions to a registry.
const MOST: usize = 50;
const MAX_NAME: usize = 253;
const MAX_LABEL: usize = 63;
/// `IDNA_NONTRANSITIONAL_TO_ASCII`.
const TO_ASCII: i64 = 16;
/// `INTL_IDNA_VARIANT_UTS46`.
const UTS46: i64 = 1;
/// The endings of names inside a network.
const PRIVATE: [&str; 12] = [
    "local",
    "localhost",
    "test",
    "example",
    "invalid",
    "internal",
    "intranet",
    "lan",
    "home",
    "corp",
    "onion",
    "arpa",
];

/// `ofCustomer($customer)`.
pub(crate) fn of_customer(customer: &Object) -> Result<Vec<String>, Thrown> {
    let homepage = read_text(customer, "homepage")?;
    let own = match own_field::field(customer, FIELD)? {
        Some(field) => text(&read(&field, "value")?).unwrap_or_default(),
        None => String::new(),
    };
    Ok(all(&format!("{homepage} {own}")))
}

/// `all($text)`: each address one time.
fn all(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let is_separator = |c: char| c.is_whitespace() || [',', ';', '،', '؛'].contains(&c);
    for address in text.split(is_separator).filter_map(one) {
        if !found.contains(&address) {
            found.push(address);
        }
        if found.len() == MOST {
            break;
        }
    }
    found
}

/// `one($url)`: "https://Example.org/page" as "example.org". What has no
/// domain gives nothing: an IP address, "localhost" or a name inside a network.
fn one(url: &str) -> Option<String> {
    if url.is_empty() {
        return None;
    }
    let url = if url.contains("://") {
        url.to_owned()
    } else {
        format!("https://{url}")
    };
    let host = String::from_utf8(parse_url(url.as_bytes())?.host?).ok()?;
    let mut host = host.trim_end_matches('.').to_lowercase();
    if !host.bytes().all(|byte| (b' '..=b'~').contains(&byte)) {
        host = idn_to_ascii(host.as_bytes(), TO_ASCII, UTS46)
            .ok()?
            .into_domain()?;
    }
    let (names, ending) = host.rsplit_once('.')?;
    let is_public = !PRIVATE.contains(&ending);
    let is_valid = names.split('.').all(is_label) && is_ending(ending);
    (host.len() <= MAX_NAME && is_valid && is_public).then_some(host)
}

fn is_label(label: &str) -> bool {
    let is_letter = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    (1..=MAX_LABEL).contains(&label.len())
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label.bytes().all(is_letter)
}

/// Letters, or the form of an ending with other letters.
fn is_ending(ending: &str) -> bool {
    if let Some(rest) = ending.strip_prefix("xn--") {
        let is_letter =
            |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
        return (2..=59).contains(&rest.len()) && rest.bytes().all(is_letter);
    }
    (2..=MAX_LABEL).contains(&ending.len()) && ending.bytes().all(|b| b.is_ascii_lowercase())
}
