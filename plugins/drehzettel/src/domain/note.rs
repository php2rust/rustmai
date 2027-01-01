//! `Domain/DayNote.php`: one note for the descriptions of the entries of a day.

/// The longest note, in characters.
pub(crate) const MAX_LENGTH: usize = 500;

/// What PHP's `trim()` removes.
const BLANK: [char; 6] = [' ', '\t', '\n', '\r', '\0', '\x0B'];

fn lines(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    text.trim_matches(BLANK).to_owned()
}

/// `join($descriptions)`.
pub(crate) fn join<'a>(descriptions: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let parts = descriptions.into_iter().map(lines);
    let parts: Vec<_> = parts.filter(|text| !text.is_empty()).collect();
    (!parts.is_empty()).then(|| parts.join("\n"))
}

/// `assign($descriptions, $note)`: the new description of each entry, if the
/// note is another one.
pub(crate) fn assign(descriptions: &[String], note: Option<&str>) -> Option<Vec<Option<String>>> {
    let joined = join(descriptions.iter().map(String::as_str)).unwrap_or_default();
    if descriptions.is_empty() || lines(note.unwrap_or_default()) == joined {
        return None;
    }
    let mut assigned = vec![None; descriptions.len()];
    if let Some(first) = assigned.first_mut() {
        *first = clean(note);
    }
    Some(assigned)
}

/// `clean($note)`.
pub(crate) fn clean(note: Option<&str>) -> Option<String> {
    let text = lines(note.unwrap_or_default());
    (!text.is_empty()).then(|| text.chars().take(MAX_LENGTH).collect())
}

/// `length($note)`.
pub(crate) fn length(note: &str) -> usize {
    lines(note).chars().count()
}
