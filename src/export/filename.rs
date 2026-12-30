//! `src/Export/ExportFilename.php` and `src/Utils/FileHelper.php`: the name
//! of a file, without its extension.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, Thrown};
use symfony_string::UnicodeString;

use crate::constants;
use crate::doctrine::entity::{read_text, related};

/// `convertToAsciiFilename($filename)`: words of ASCII letters and digits.
///
/// # Errors
///
/// What the transliteration reports.
pub fn ascii(name: &str) -> Result<String, Thrown> {
    let name = UnicodeString::new(name).ascii(&[]);
    let name = name.map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))?;
    let name = name.to_string();
    // The delete character is permitted, as in Kimai.
    let is_permitted = |letter: char| letter.is_ascii_alphanumeric() || "-\u{7f}".contains(letter);
    let words = name.split(|letter| !is_permitted(letter));
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    Ok(words.join("_"))
}

/// `getCustomerName($customer)`: the company, or else the name.
fn customer_name(customer: &Object) -> Result<String, Thrown> {
    let company = read_text(customer, "company")?;
    // `empty()` is also true for "0".
    if ["", "0"].contains(&company.as_str()) {
        return read_text(customer, "name");
    }
    Ok(company)
}

/// `getFilename()` for a list with only this customer and this project.
///
/// # Errors
///
/// What the database reports.
pub fn filename(
    today: &DateTimeImmutable,
    customer: Option<&Object>,
    project: Option<&Object>,
) -> Result<String, Thrown> {
    let mut name = today.format("Ymd");
    let mut add = |part: &str| -> Result<(), Thrown> {
        name.push('-');
        name.push_str(&ascii(part)?);
        Ok(())
    };
    match (customer, project) {
        (None, None) => add(&format!("{}-export", constants::SOFTWARE.to_lowercase()))?,
        (Some(customer), None) => add(&customer_name(customer)?)?,
        (customer, Some(project)) => {
            let owner = related(project, "customer")?;
            if let Some(customer) = customer.or(owner.as_ref()) {
                add(&customer_name(customer)?)?;
            }
            add(&read_text(project, "name")?)?;
        }
    }
    Ok(name)
}
