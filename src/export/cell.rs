//! The value of a cell in a file.

use php2rs_compatibility_tools::date::DateTimeImmutable;

/// What a formatter of `src/Export/Package/CellFormatter` gives.
#[derive(Debug, Clone)]
pub enum Cell {
    Empty,
    Text(String),
    Number(f64),
    Bool(bool),
    /// A day.
    Date(DateTimeImmutable),
    /// Some seconds.
    Duration {
        seconds: i64,
        shows_seconds: bool,
    },
}

impl From<String> for Cell {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl<T: Into<Self>> From<Option<T>> for Cell {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Empty, Into::into)
    }
}
