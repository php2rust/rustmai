//! `Domain/PdfOptions.php`: the columns and parts of the PDF file.

use php2rs_compatibility_tools::value::{PhpArray, Value};

use super::names::PdfOption;

/// `PdfOptions`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PdfOptions(Vec<PdfOption>);

impl Default for PdfOptions {
    fn default() -> Self {
        Self(vec![
            PdfOption::Break,
            PdfOption::Tiers,
            PdfOption::Night,
            PdfOption::Catering,
            PdfOption::DayType,
            PdfOption::WeeklyOvertime,
            PdfOption::Notes,
            PdfOption::SignatureLines,
            PdfOption::SignatureImage,
            PdfOption::RoundingNote,
        ])
    }
}

impl PdfOptions {
    /// `fromKeys($keys)`.
    pub(crate) fn from_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Self {
        let mut options = Vec::new();
        for option in names.into_iter().filter_map(PdfOption::of) {
            if !options.contains(&option) {
                options.push(option);
            }
        }
        Self(options)
    }

    pub(crate) fn has(&self, option: PdfOption) -> bool {
        self.0.contains(&option)
    }

    /// The options with some more, and without others.
    pub(crate) fn changed(&self, with: &[String], without: &[String]) -> Self {
        let own = self.0.iter().map(|option| option.name());
        let names = own.chain(with.iter().map(String::as_str));
        Self::from_names(names.filter(|name| !without.iter().any(|other| other == name)))
    }
}
