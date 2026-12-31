//! `Reminder/Number.php`: a phone number as people write it.

/// The digits of a number.
const LENGTHS: std::ops::RangeInclusive<usize> = 8..=15;

/// The value of a digit, also of the two rows of Arabic digits.
fn digit(letter: char) -> Option<char> {
    let value = match letter {
        '0'..='9' => return Some(letter),
        '٠'..='٩' => u32::from(letter) - u32::from('٠'),
        '۰'..='۹' => u32::from(letter) - u32::from('۰'),
        _ => return None,
    };
    char::from_digit(value, 10)
}

/// `read($written)`: none when it is not a full number, such as one that
/// starts with a 0 instead of the code of the country.
pub(crate) fn read(written: &str) -> Option<String> {
    if written.chars().any(char::is_alphabetic) {
        return None;
    }
    let digits: String = written.chars().filter_map(digit).collect();
    let number = digits.strip_prefix("00").unwrap_or(&digits);
    let is_number = LENGTHS.contains(&number.len()) && !number.starts_with('0');
    is_number.then(|| number.to_owned())
}

/// `hidden($number)`: enough for the log to recognise a number, not enough to
/// use it.
pub(crate) fn hidden(number: &str) -> String {
    let start = number.get(..3).unwrap_or(number);
    let end = number.len().saturating_sub(2);
    format!("{start}…{}", number.get(end..).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::{hidden, read};

    #[rstest]
    #[case::with_signs("+49 (151) 234-567", Some("49151234567"))]
    #[case::two_zeros("0049151234567", Some("49151234567"))]
    #[case::arabic("٩٦٦٥٠١٢٣٤٥٦٧", Some("966501234567"))]
    #[case::persian("۹۸۹۱۲۳۴۵۶۷۸۹", Some("989123456789"))]
    #[case::no_country("0151 234567", None)]
    #[case::three_zeros("00049151234567", None)]
    #[case::a_word("49151234567 home", None)]
    #[case::short("4915123", None)]
    #[case::long("4915123456789012", None)]
    #[case::nothing("", None)]
    fn reads_a_number(#[case] written: &str, #[case] expected: Option<&str>) {
        assert_eq!(read(written).as_deref(), expected);
    }

    #[rstest]
    fn hides_a_number() {
        assert_eq!(hidden("49151234567"), "491…67");
    }
}
