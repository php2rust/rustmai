//! `Model/AbsenceType.php` and `Model/Fmt.php`.

use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::{PhpArray, Value};

pub(crate) const VACATION: &str = "vacation";
pub(crate) const HOLIDAY_STYLE: &str = "public-holiday";

/// A type of an absence. The texts are translation keys.
pub(crate) struct Kind {
    pub(crate) name: &'static str,
    pub(crate) label: &'static str,
    /// One or two letters for the table of a month.
    pub(crate) initials: &'static str,
    pub(crate) style: &'static str,
}

pub(crate) static KINDS: [Kind; 4] = [
    Kind {
        name: VACATION,
        label: "absences.type.vacation",
        initials: "absences.type.vacation.initial",
        style: "holiday",
    },
    Kind {
        name: "sickness",
        label: "absences.type.sickness",
        initials: "absences.type.sickness.initial",
        style: "sickness",
    },
    Kind {
        name: "study",
        label: "absences.type.study",
        initials: "absences.type.study.initial",
        style: "time-off",
    },
    OTHER,
];
const OTHER: Kind = Kind {
    name: "other",
    label: "absences.type.other",
    initials: "absences.type.other.initial",
    style: "other",
};

pub(crate) fn kind(name: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.name == name)
}

/// `label($type)`: a type that does not exist shows its name.
pub(crate) fn label(name: &str) -> &str {
    kind(name).map_or(name, |kind| kind.label)
}

pub(crate) fn style(name: &str) -> &'static str {
    kind(name).map_or(OTHER.style, |kind| kind.style)
}

pub(crate) fn initials(name: &str) -> &'static str {
    kind(name).map_or(OTHER.initials, |kind| kind.initials)
}

/// `LABELS`.
pub(crate) fn labels() -> PhpArray {
    let labels = KINDS
        .iter()
        .map(|kind| (kind.name, Value::from(kind.label)));
    labels.collect()
}

/// `Fmt::hours($hours)`.
pub(crate) fn hours(hours: f64) -> String {
    format!("{} h", plain(hours))
}

/// `Fmt::days($days)`: a whole number has no places.
pub(crate) fn days(days: f64) -> String {
    let days = round(days, 2);
    if days.fract() == 0.0 {
        // The sum removes the sign of a zero.
        format!("{} d", days + 0.0)
    } else {
        format!("{days:.2} d")
    }
}

/// `Fmt::plain($value)`: with two places.
pub(crate) fn plain(value: f64) -> String {
    format!("{:.2}", round(value, 2) + 0.0)
}
