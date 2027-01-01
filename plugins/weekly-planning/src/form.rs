//! `Service/PlanValidator.php`: checks the rows that a planner sent.

use kimai_rs::doctrine::entity::text;
use php2rs_compatibility_tools::value::numeric::is_numeric;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};

use crate::hours::{nullable, plain, round, sum};
use crate::page::Texts;
use crate::plan::{Allocation, Row};
use crate::scope::Scope;

/// The characters that `trim()` removes.
pub(crate) const BLANKS: [char; 6] = [' ', '\n', '\r', '\t', '\u{b}', '\0'];
const MAX_NOTES: usize = 2000;

/// A row of the form as the planner wrote it.
#[derive(Clone, Default)]
pub(crate) struct Draft {
    pub(crate) project: Option<i64>,
    pub(crate) hours: String,
    pub(crate) notes: String,
}

impl Draft {
    pub(crate) fn new(project: i64, hours: f64, notes: &str) -> Self {
        Self {
            project: Some(project),
            hours: plain(hours),
            notes: notes.to_owned(),
        }
    }

    pub(crate) fn of(allocation: &Allocation) -> Self {
        let notes = allocation.notes.as_deref().unwrap_or_default();
        Self::new(allocation.project, allocation.hours, notes)
    }

    pub(crate) fn value(&self) -> Value {
        php_array![
            "project" => nullable(self.project),
            "hours" => self.hours.as_str(),
            "notes" => self.notes.as_str(),
        ]
        .into()
    }

    /// `(float) $hours`, and 0 for a text that is no number.
    fn number(&self) -> f64 {
        if is_numeric(self.hours.as_bytes()) {
            to_float(&self.hours.as_str().into())
        } else {
            0.0
        }
    }
}

/// `total($rows)` of a draft.
pub(crate) fn total(rows: &[Draft]) -> f64 {
    round(sum(rows.iter().map(Draft::number)))
}

/// What the planner sent. The errors are translated.
#[derive(Default)]
pub(crate) struct Sent {
    pub(crate) rows: Vec<Row>,
    pub(crate) errors: Vec<String>,
    pub(crate) draft: Vec<Draft>,
}

/// The name of an error without the prefix, or a valid row. An empty row has
/// neither.
fn check(
    draft: &Draft,
    project: &str,
    sent: &Sent,
    scope: &Scope,
) -> Result<Option<Row>, &'static str> {
    if !draft.hours.is_empty() && !is_numeric(draft.hours.as_bytes()) {
        return Err("invalid_hours");
    }
    let hours = round(draft.number());
    if project.is_empty() {
        let is_empty = hours <= 0.0 && draft.notes.is_empty();
        return if is_empty {
            Ok(None)
        } else {
            Err("missing_project")
        };
    }
    let id = draft.project.filter(|id| scope.has_project(*id));
    let id = id.ok_or("project_out_of_scope")?;
    if hours <= 0.0 {
        return Err("hours_not_positive");
    }
    if sent.rows.iter().any(|(known, ..)| *known == id) {
        return Err("duplicate_project");
    }
    let notes = draft.notes.chars().take(MAX_NOTES).collect::<String>();
    Ok(Some((id, hours, notes.trim_matches(BLANKS).to_owned())))
}

impl Sent {
    /// `normalize($posted, $scope)`.
    pub(crate) fn new(posted: &PhpArray, scope: &Scope, texts: &Texts) -> Result<Self, Thrown> {
        let mut sent = Self::default();
        for (number, row) in (1..).zip(posted.values().filter_map(Value::as_array)) {
            let field = |name: &str| {
                let value = row.get(&Key::from(name)).and_then(text);
                value.unwrap_or_default()
            };
            let trimmed = |text: &str| text.trim_matches(BLANKS).to_owned();
            let project = trimmed(&field("project"));
            let is_id = !project.is_empty() && project.bytes().all(|byte| byte.is_ascii_digit());
            let draft = Draft {
                project: is_id.then(|| to_int(&project.as_str().into())),
                hours: trimmed(&field("hours").replace(',', ".")),
                notes: trimmed(&field("notes")),
            };
            match check(&draft, &project, &sent, scope) {
                Ok(row) => sent.rows.extend(row),
                Err(error) => {
                    let key = format!("weekly_planning.error.{error}");
                    let values = php_array!["%row%" => i64::to_string(&number)];
                    sent.errors.push(texts.text_with(&key, &values)?);
                }
            }
            sent.draft.push(draft);
        }
        Ok(sent)
    }

    /// `total($rows)` of the valid rows.
    pub(crate) fn total(&self) -> f64 {
        round(sum(self.rows.iter().map(|(_, hours, _)| *hours)))
    }

    /// `checkTotals($rows, $capacity)`: a translation key.
    pub(crate) fn error_of_total(&self, capacity: f64) -> Option<&'static str> {
        if self.rows.is_empty() {
            Some("weekly_planning.error.empty_plan")
        } else if capacity <= 0.0 {
            Some("weekly_planning.error.zero_capacity")
        } else if self.total() > capacity {
            Some("weekly_planning.error.over_capacity")
        } else {
            None
        }
    }
}
