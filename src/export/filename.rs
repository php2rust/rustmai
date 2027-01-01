//! `src/Export/ExportFilename.php` and `src/Utils/FileHelper.php`: the name
//! of a file, without its extension.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, Thrown};
use symfony_string::UnicodeString;

use crate::constants;
use crate::doctrine::entity::{read_text, related};
use crate::user::display_name_of;

/// The nearest Latin letters without accents.
///
/// # Errors
///
/// What the transliteration reports.
pub fn transliterated(name: &str) -> Result<String, Thrown> {
    let name = UnicodeString::new(name).ascii(&[]);
    let name = name.map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))?;
    Ok(name.to_string())
}

/// `convertToAsciiFilename($filename)`: words of ASCII letters and digits.
///
/// # Errors
///
/// What the transliteration reports.
pub fn ascii(name: &str) -> Result<String, Thrown> {
    let name = transliterated(name)?;
    // The delete character is permitted, as in Kimai.
    let is_permitted = |letter: char| letter.is_ascii_alphanumeric() || "-\u{7f}".contains(letter);
    let words = name.split(|letter| !is_permitted(letter));
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    Ok(words.join("_"))
}

/// `getCustomerName($customer)`: the company, or else the name.
///
/// # Errors
///
/// The object is no customer.
pub fn customer_name(customer: &Object) -> Result<String, Thrown> {
    let company = read_text(customer, "company")?;
    // `empty()` is also true for "0".
    if ["", "0"].contains(&company.as_str()) {
        return read_text(customer, "name");
    }
    Ok(company)
}

/// `getFilename()` for a list with only this customer, this project and this
/// user.
///
/// # Errors
///
/// What the database reports.
pub fn filename(
    today: &DateTimeImmutable,
    customer: Option<&Object>,
    project: Option<&Object>,
    user: Option<&Object>,
) -> Result<String, Thrown> {
    let mut parts = Vec::new();
    let owner = project.map(|project| related(project, "customer"));
    let owner = owner.transpose()?.flatten();
    if let Some(customer) = customer.or(owner.as_ref()) {
        parts.push(customer_name(customer)?);
    }
    if let Some(project) = project {
        parts.push(read_text(project, "name")?);
    }
    if let Some(user) = user {
        parts.push(display_name_of(user)?);
    }
    if parts.is_empty() {
        parts.push(format!("{}-export", constants::SOFTWARE.to_lowercase()));
    }
    let mut name = today.format("Ymd");
    for part in &parts {
        name.push('-');
        name.push_str(&ascii(part)?);
    }
    Ok(name)
}
