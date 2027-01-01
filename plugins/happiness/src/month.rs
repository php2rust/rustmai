//! `Model/RetainerMonth.php`, `Service/RetainerBalanceCalculator.php` and
//! `Service/RetainerSummaryFormatter.php`: the hours of a project, month by
//! month.

use std::collections::BTreeMap;

use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::{Value, php_array};

const SECONDS: f64 = 3600.0;
/// `DEFAULT_TEXT`.
const TEXT: &str = include_str!("summary.txt");
/// The names of the months in the report, which is always in Swedish.
const NAMES: [&str; 12] = [
    "januari",
    "februari",
    "mars",
    "april",
    "maj",
    "juni",
    "juli",
    "augusti",
    "september",
    "oktober",
    "november",
    "december",
];

/// A month of a year: `YYYY-MM`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Month {
    year: u32,
    /// 1 for January.
    number: u32,
}

impl Month {
    /// The month of a text with the format `START_PATTERN`.
    pub(crate) fn read(text: &str) -> Option<Self> {
        let (year, number) = text.split_once('-')?;
        let is_number = |text: &str| text.bytes().all(|letter| letter.is_ascii_digit());
        if year.len() != 4 || number.len() != 2 || !is_number(year) || !is_number(number) {
            return None;
        }
        let month = Self {
            year: year.parse().ok()?,
            number: number.parse().ok()?,
        };
        (1..=12).contains(&month.number).then_some(month)
    }

    pub(crate) const fn next(self) -> Self {
        if self.number == 12 {
            Self {
                year: self.year + 1,
                number: 1,
            }
        } else {
            Self {
                number: self.number + 1,
                ..self
            }
        }
    }

    pub(crate) fn text(self) -> String {
        format!("{:04}-{:02}", self.year, self.number)
    }

    /// The first day.
    pub(crate) fn first_day(self) -> String {
        format!("{}-01", self.text())
    }

    fn name(self) -> &'static str {
        let index = usize::try_from(self.number).unwrap_or_default();
        NAMES
            .get(index.wrapping_sub(1))
            .copied()
            .unwrap_or_default()
    }
}

/// `RetainerMonth`: all values are hours.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Balance {
    pub(crate) month: Month,
    /// What the month before has left. It can be less than zero.
    carried: f64,
    /// What the customer pays for each month.
    retainer: f64,
    pub(crate) logged: f64,
    /// What a person wrote in place of `carried`.
    replaced: Option<f64>,
}

impl Balance {
    pub(crate) fn opening(&self) -> f64 {
        self.replaced.unwrap_or(self.carried)
    }

    fn closing(&self) -> f64 {
        self.opening() + self.retainer - self.logged
    }

    /// The object of the templates.
    pub(crate) fn value(&self) -> Value {
        php_array![
            "month" => self.month.text(),
            "carried" => self.carried,
            "retainer" => self.retainer,
            "logged" => self.logged,
            "override" => self.replaced.map_or(Value::Null, Value::from),
            "opening" => self.opening(),
            "closing" => self.closing(),
        ]
        .into()
    }

    /// `lines($months, $month, $text)`: the text for the time report.
    pub(crate) fn lines(&self, text: &str) -> Vec<String> {
        let own = text.trim_matches(crate::SPACES);
        let mut text = if own.is_empty() { TEXT } else { text }.to_owned();
        for (name, value) in [
            ("{hours}", hours(self.retainer)),
            ("{logged}", hours(self.logged)),
            ("{opening}", hours(self.opening())),
            ("{adjustment}", hours(self.opening() - self.carried)),
            ("{closing}", hours(self.closing())),
            ("{month}", self.month.name().to_owned()),
        ] {
            text = text.replace(name, &value);
        }
        let text = text.trim_matches(['\r', '\n']);
        let text = text.trim_end_matches(crate::SPACES).replace("\r\n", "\n");
        let lines = text.split(['\n', '\r', '\u{b}', '\u{c}']);
        lines.map(str::to_owned).collect()
    }
}

/// `hours($hours)`: a number in Swedish, such as `35,5`.
fn hours(hours: f64) -> String {
    // PHP writes no sign for a zero.
    let text = format!("{:.2}", round(hours, 2) + 0.0).replace('.', ",");
    text.trim_end_matches('0').trim_end_matches(',').to_owned()
}

/// `calculate(…)`: the months from the first to the last one. `logged` has
/// seconds.
pub(crate) fn balances(
    (first, last): (Month, Month),
    retainer: f64,
    logged: &BTreeMap<String, i64>,
    replaced: &BTreeMap<String, f64>,
) -> Vec<Balance> {
    let mut balances = Vec::new();
    let (mut month, mut carried) = (first, 0.0);
    while month <= last {
        let name = month.text();
        let seconds = logged.get(&name).copied().unwrap_or_default();
        let balance = Balance {
            month,
            carried,
            retainer,
            logged: to_hours(seconds),
            replaced: replaced.get(&name).copied(),
        };
        carried = balance.closing();
        balances.push(balance);
        month = month.next();
    }
    balances
}

#[expect(clippy::cast_precision_loss, reason = "PHP divides these numbers too")]
fn to_hours(seconds: i64) -> f64 {
    seconds as f64 / SECONDS
}

/// `(int) round($hours * 3600)`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a number out of the range becomes the last one"
)]
pub(crate) fn to_seconds(hours: f64) -> i64 {
    round(hours * SECONDS, 0) as i64
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use rstest::rstest;
    use serde::Deserialize;

    use super::{Month, balances};

    /// The lines that the PHP classes gave for a text.
    #[derive(Deserialize)]
    struct Case {
        name: String,
        start: String,
        until: String,
        hours: f64,
        logged: BTreeMap<String, i64>,
        replaced: BTreeMap<String, f64>,
        text: String,
        lines: Vec<String>,
    }

    #[rstest]
    fn lines_are_the_same_as_in_php(
        #[values(
            "the text of the plugin",
            "a balance of the month before",
            "a text of a person",
            "line ends around the text",
            "only spaces",
            "less than nothing",
            "a very small number",
            "a large number",
            "a name in a name",
            "month 01",
            "month 02",
            "month 03",
            "month 04",
            "month 05",
            "month 06",
            "month 07",
            "month 08",
            "month 09",
            "month 10",
            "month 11",
            "month 12"
        )]
        name: &str,
    ) {
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../tests/summary.json")).expect("the file is JSON");
        let case = cases
            .into_iter()
            .find(|case| case.name == name)
            .expect("the case is there");
        let months = [&case.start, &case.until].map(|text| Month::read(text).expect("a month"));
        let months = balances(months.into(), case.hours, &case.logged, &case.replaced);

        let lines = months.last().expect("the last month").lines(&case.text);

        assert_eq!(lines, case.lines);
    }
}
