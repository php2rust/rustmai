//! `Repository/Query/AbrechnungQuery.php`: what the page shows.

use kimai_rs::repository::query::{BaseQuery, Order};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};

/// `DEFAULT_ORDER_BY`.
pub(crate) const DEFAULT_ORDER: &str = "begin";
/// `ORDER_ALLOWED`.
pub(crate) const ORDERS: [&str; 5] = [DEFAULT_ORDER, "duration", "rate", "user", "description"];
const YEARS: std::ops::RangeInclusive<i64> = 1970..=2999;

/// The values of `setState()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum State {
    #[default]
    Open,
    Billed,
    All,
}

impl State {
    pub(crate) fn of(name: &str) -> Self {
        match name {
            "billed" => Self::Billed,
            "all" => Self::All,
            _ => Self::Open,
        }
    }

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Billed => "billed",
            Self::All => "all",
        }
    }

    /// The records of the list: exported, not exported, or both.
    pub(crate) const fn is_exported(self) -> Option<bool> {
        match self {
            Self::Open => Some(false),
            Self::Billed => Some(true),
            Self::All => None,
        }
    }

    /// `getExportedFilter()`: the same as the page for the export names it.
    pub(crate) const fn exported_filter(self) -> i64 {
        match self {
            Self::All => 1,
            Self::Billed => 4,
            Self::Open => 5,
        }
    }
}

/// The period of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Period {
    Month { year: i64, month: i64 },
    Year(i64),
}

/// The number, if the text has only this many digits.
fn digits(text: &str, count: usize) -> Option<i64> {
    let is_number = text.len() == count && text.bytes().all(|letter| letter.is_ascii_digit());
    is_number.then(|| text.parse().ok()).flatten()
}

impl Period {
    /// `normalizePeriod($period)`: `YYYY-MM` or `YYYY`. A line end after it is
    /// no error for `preg_match()`.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let text = text.strip_suffix('\n').unwrap_or(text);
        match text.split_once('-') {
            Some((year, month)) => Self::month(digits(year, 4)?, digits(month, 2)?),
            None => Self::year(digits(text, 4)?),
        }
    }

    pub(crate) fn month(year: i64, month: i64) -> Option<Self> {
        let is_valid = YEARS.contains(&year) && (1..=12).contains(&month);
        is_valid.then_some(Self::Month { year, month })
    }

    pub(crate) fn year(year: i64) -> Option<Self> {
        YEARS.contains(&year).then_some(Self::Year(year))
    }

    /// `getPeriodUnit()`.
    pub(crate) const fn unit(self) -> &'static str {
        match self {
            Self::Month { .. } => "month",
            Self::Year(_) => "year",
        }
    }

    pub(crate) const fn year_of(self) -> i64 {
        match self {
            Self::Month { year, .. } | Self::Year(year) => year,
        }
    }

    /// The period after this one, or with -1 the one before it.
    pub(crate) fn step(self, by: i64) -> Option<Self> {
        match self {
            Self::Year(year) => Self::year(year + by),
            Self::Month { year, month } => {
                let months = year * 12 + month - 1 + by;
                Self::month(months.div_euclid(12), months.rem_euclid(12) + 1)
            }
        }
    }

    pub(crate) fn text(self) -> String {
        match self {
            Self::Month { year, month } => format!("{year:04}-{month:02}"),
            Self::Year(year) => year.to_string(),
        }
    }
}

/// `AbrechnungQuery`.
#[derive(Debug, Clone)]
pub(crate) struct Filter {
    pub(crate) base: BaseQuery,
    pub(crate) customers: Vec<i64>,
    pub(crate) users: Vec<i64>,
    pub(crate) period: Option<Period>,
    pub(crate) state: State,
}

fn base() -> BaseQuery {
    BaseQuery::new(DEFAULT_ORDER, Order::Ascending)
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            base: base(),
            customers: Vec::new(),
            users: Vec::new(),
            period: None,
            state: State::Open,
        }
    }
}

fn ids(ids: &[i64]) -> PhpArray {
    PhpArray::list(ids.iter().map(|id| Value::from(*id)))
}

impl Filter {
    /// `countFilter()`.
    pub(crate) fn count(&self) -> i64 {
        let changes = [
            !self.customers.is_empty(),
            !self.users.is_empty(),
            self.period.is_some(),
            self.state != State::Open,
        ];
        self.base.count_filter(&base()) + changes.into_iter().map(i64::from).sum::<i64>()
    }

    /// `toParams()`: the parameters of an address, without the usual values.
    pub(crate) fn parameters(&self) -> PhpArray {
        let search = self.base.search_term.as_ref();
        let period = self.period.map(Period::text);
        clean(&php_array![
            "customers" => ids(&self.customers),
            "users" => ids(&self.users),
            "searchTerm" => search.map_or("", |search| search.original()),
            "state" => self.state.name(),
            "orderBy" => self.base.order_by.as_str(),
            "order" => self.base.order.keyword(),
            "period" => period.unwrap_or_default(),
        ])
    }
}

const fn is_scalar(value: &Value) -> bool {
    matches!(
        value,
        Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::String(_)
    )
}

/// `cleanParams($raw)`: the filter in the parameters of an address. A wrong
/// value and the usual one are left out.
pub(crate) fn clean(raw: &PhpArray) -> PhpArray {
    let get = |name: &str| raw.get(&Key::from(name));
    let text = |name: &str| {
        let value = get(name).filter(|value| is_scalar(value));
        let text = value.and_then(Value::to_php_string).unwrap_or_default();
        text.to_string_lossy().into_owned()
    };
    let mut parameters = PhpArray::new();
    for name in ["customers", "users"] {
        let numbers: Vec<_> = match get(name) {
            Some(Value::Array(values)) => values.values().collect(),
            Some(value) => vec![value],
            None => Vec::new(),
        };
        let numbers = numbers.into_iter().filter(|value| is_scalar(value));
        let numbers: Vec<_> = numbers.map(to_int).filter(|id| *id > 0).collect();
        if !numbers.is_empty() {
            parameters.insert(name, ids(&numbers).into());
        }
    }
    let search = text("searchTerm");
    if !search.is_empty() {
        parameters.insert("searchTerm", search.into());
    }
    let allowed: [(&str, &[&str]); 3] = [
        ("state", &["billed", "all"]),
        ("orderBy", &ORDERS[1..]),
        ("order", &["DESC"]),
    ];
    for (name, allowed) in allowed {
        let value = text(name);
        if allowed.contains(&value.as_str()) {
            parameters.insert(name, value.into());
        }
    }
    if let Some(period) = Period::parse(&text("period")) {
        parameters.insert("period", period.text().into());
    }
    parameters
}
