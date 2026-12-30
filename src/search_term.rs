//! `src/Utils/SearchTerm.php` and `src/Utils/SearchTermPart.php`: what a user
//! writes in a search field.

/// The value that searches for an empty custom field.
const EMPTY_VALUE: &str = "\"\"";

/// One word of a search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchTermPart {
    /// The name of the custom field in `name:value`.
    pub field: Option<String>,
    pub term: String,
    /// The word starts with `!`.
    pub is_excluded: bool,
}

impl SearchTermPart {
    fn new(word: &str) -> Self {
        // A word like "name:" is not a field search, but a word with a colon.
        let (field, term) = match word.split_once(':') {
            Some((field, value)) if !value.is_empty() => {
                let value = if value == EMPTY_VALUE { "" } else { value };
                (Some(field.to_owned()), value)
            }
            _ => (None, word),
        };
        let excluded = term.strip_prefix('!').filter(|rest| !rest.is_empty());
        Self {
            field,
            term: excluded.unwrap_or(term).to_owned(),
            is_excluded: excluded.is_some(),
        }
    }
}

/// The names that start with "_" are internal and may never be searched.
/// Other than ASCII letters are refused, because the database takes some of
/// them as equal to ASCII letters.
fn is_allowed_field_name(name: &str) -> bool {
    let is_allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte);
    !name.is_empty() && !name.starts_with('_') && name.bytes().all(is_allowed)
}

/// The search of a user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchTerm {
    original: String,
    parts: Vec<SearchTermPart>,
}

impl SearchTerm {
    /// `new SearchTerm($searchTerm)`.
    pub fn new(search: &str) -> Self {
        let trimmed = search.trim_matches([' ', '\t', '\n', '\r', '\0', '\u{b}']);
        let parts = trimmed
            .split([' ', '\t', '\n', '\r', '\u{b}', '\u{c}'])
            .filter(|word| !word.is_empty())
            .map(SearchTermPart::new)
            .filter(|part| part.field.as_deref().is_none_or(is_allowed_field_name))
            .collect();
        Self {
            original: search.to_owned(),
            parts,
        }
    }

    /// `getParts()`.
    pub fn parts(&self) -> &[SearchTermPart] {
        &self.parts
    }

    /// `getOriginalSearch()`.
    pub fn original(&self) -> &str {
        &self.original
    }

    /// `hasSearchTerm()`: there is a word that is not for a custom field.
    pub fn has_words(&self) -> bool {
        self.parts.iter().any(|part| part.field.is_none())
    }
}
