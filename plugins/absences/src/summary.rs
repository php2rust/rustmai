//! `Service/AbsenceSummary.php`: the absences as the pages show them.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};

use crate::model::{self, KINDS, VACATION, label, style};
use crate::people::Person;
use crate::store::Absence;

const NOTHING: &str = "—";

/// `new \DateTimeImmutable($date)`.
pub(crate) fn date(day: &str) -> Result<DateTimeImmutable, Thrown> {
    DateTimeImmutable::new(day, None).map_err(|error| thrown(&error))
}

/// The date object for a template.
pub(crate) fn date_value(day: &str) -> Result<Value, Thrown> {
    date(day).map(DateTime::object)
}

/// `describe($row, $user)`: an absence with its part of the day.
pub(crate) struct Described {
    pub(crate) absence: Absence,
    pub(crate) person: String,
    day: DateTimeImmutable,
    pub(crate) hours: f64,
    pub(crate) days: f64,
}

impl Described {
    pub(crate) fn new(absence: Absence, person: &Person) -> Result<Self, Thrown> {
        let day = date(&absence.date)?;
        let contract = person.hours_on(&day);
        let (hours, days) = match absence.hours {
            None => (contract, 1.0),
            Some(hours) if contract > 0.0 => (hours, round(hours / contract, 4)),
            Some(hours) => (hours, 0.0),
        };
        Ok(Self {
            person: person.name.clone(),
            absence,
            day,
            hours,
            days,
        })
    }

    pub(crate) fn source_label(&self) -> &'static str {
        if self.absence.source == "import" {
            "absences.source.import"
        } else {
            "absences.source.manual"
        }
    }

    pub(crate) fn value(&self) -> Value {
        let absence = &self.absence;
        let comment = absence.comment.as_deref();
        let amount = absence.hours.map(model::hours);
        php_array![
            "id" => absence.id,
            "user_id" => absence.user,
            "date" => absence.date.as_str(),
            "type" => absence.kind.as_str(),
            "full_day" => absence.hours.is_none(),
            "hours" => absence.hours.map_or(Value::Null, Value::from),
            "comment" => comment.map_or(Value::Null, Value::from),
            "source" => absence.source.as_str(),
            "person" => self.person.as_str(),
            "type_label" => label(&absence.kind),
            "style" => style(&absence.kind),
            "day" => DateTime::object(self.day.clone()),
            "amount" => amount.map_or(Value::Null, Value::from),
            "hours_value" => self.hours,
            "days_value" => self.days,
            "source_label" => self.source_label(),
        ]
        .into()
    }
}

/// The absences of one person.
pub(crate) fn describe(absences: Vec<Absence>, person: &Person) -> Result<Vec<Described>, Thrown> {
    let rows = absences.into_iter();
    rows.map(|absence| Described::new(absence, person))
        .collect()
}

/// `byType($described)`: the sums of each type.
pub(crate) fn by_type<'a>(rows: impl IntoIterator<Item = &'a Described>) -> PhpArray {
    let mut sums = [(0, 0.0, 0.0); KINDS.len()];
    for row in rows {
        let kinds = KINDS.iter().zip(&mut sums);
        let own = kinds
            .into_iter()
            .find(|(kind, _)| kind.name == row.absence.kind);
        if let Some((_, (entries, days, hours))) = own {
            *entries += 1;
            *days += row.days;
            *hours += row.hours;
        }
    }
    let totals = KINDS
        .iter()
        .zip(sums)
        .map(|(kind, (entries, days, hours))| {
            let total = php_array![
                "label" => kind.label,
                "style" => kind.style,
                "entries" => entries,
                "days" => days,
                "hours" => hours,
                "days_formatted" => model::days(days),
                "hours_formatted" => model::hours(hours),
            ];
            (kind.name, Value::from(total))
        });
    totals.collect()
}

/// `vacationBalance($user, $described)`: what is left of the vacation.
pub(crate) fn balance<'a>(
    person: &Person,
    rows: impl IntoIterator<Item = &'a Described>,
) -> PhpArray {
    let vacations = rows
        .into_iter()
        .filter(|row| row.absence.kind == VACATION)
        .map(|row| row.days);
    // The sum of no number is -0.0.
    let used = vacations.fold(0.0, |sum, days| sum + days);
    let remaining = person.vacation.map(|days| days - used);
    let shown = |days: Option<f64>| days.map_or_else(|| NOTHING.to_owned(), model::days);
    php_array![
        "entitled" => shown(person.vacation),
        "used" => model::days(used),
        "remaining" => shown(remaining),
        "has_entitlement" => person.vacation.is_some(),
        "over" => remaining.is_some_and(|days| days < 0.0),
    ]
}
