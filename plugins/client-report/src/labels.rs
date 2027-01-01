//! `Report/Labels.php`: the texts of the public page. The client does not sign
//! in, so the language is that of the link.

use php2rs_compatibility_tools::value::{PhpArray, Value};

/// The languages by their names.
pub(crate) const LANGUAGES: [(&str, &str); 2] = [("English", ENGLISH), ("Polski", "pl")];
pub(crate) const ENGLISH: &str = "en";

/// The names, and the texts in English and in Polish.
const TEXTS: [(&str, [&str; 2]); 23] = [
    ("report", ["Time report", "Raport czasu pracy"]),
    ("period", ["Period", "Okres"]),
    ("total_hours", ["Total hours", "Godziny razem"]),
    ("billable_hours", ["Billable hours", "Godziny płatne"]),
    ("not_billed", ["Not billed", "Nieobciążone"]),
    ("avg_daily", ["Average daily", "Średnio dziennie"]),
    ("entries", ["Time entries", "Wpisy"]),
    ("date", ["Date", "Data"]),
    ("time", ["Time", "Godziny"]),
    ("description", ["Description", "Opis"]),
    ("person", ["Member", "Osoba"]),
    ("work_type", ["Type of work", "Rodzaj pracy"]),
    ("duration", ["Duration", "Czas"]),
    ("no_description", ["No description", "Bez opisu"]),
    ("no_charge", ["no charge", "nieodpłatne"]),
    (
        "by_person",
        ["Billable hours by person", "Godziny płatne wg osób"],
    ),
    (
        "by_work_type",
        [
            "Billable hours by type of work",
            "Godziny płatne wg rodzaju pracy",
        ],
    ),
    ("download_pdf", ["Download PDF", "Pobierz PDF"]),
    ("generated", ["Generated", "Wygenerowano"]),
    (
        "empty",
        [
            "No time was tracked in this period.",
            "W tym okresie nie zapisano czasu pracy.",
        ],
    ),
    (
        "gone_title",
        [
            "This link is no longer active",
            "Ten link jest już nieaktywny",
        ],
    ),
    (
        "gone_body",
        [
            "The report is not available any more. Please ask for a new link.",
            "Raport nie jest dostępny. Poproś o nowy link.",
        ],
    ),
    ("days_worked", ["Days worked", "Dni pracy"]),
];

/// `Labels::for($locale)`: another language gets the English texts.
pub(crate) fn texts(locale: &str) -> PhpArray {
    let place = LANGUAGES
        .iter()
        .position(|(_, language)| *language == locale);
    let place = place.unwrap_or_default();
    let texts = TEXTS.iter();
    texts
        .map(|(name, texts)| (*name, Value::from(texts[place])))
        .collect()
}
