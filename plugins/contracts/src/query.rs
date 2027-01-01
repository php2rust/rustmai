//! `Repository/Query/ContractQuery.php` and `Repository/Query/LicenseQuery.php`.

use kimai_rs::repository::query::{BaseQuery, Order, Visibility};
use php2rs_compatibility_tools::date::DateTimeImmutable;

/// When the next invoice of a contract is due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Due {
    /// Before today.
    Open,
    ThisMonth,
    NextMonth,
}

impl Due {
    /// The names of the search form with their values.
    pub(crate) const CHOICES: [(&str, &str); 3] = [
        ("contracts.due_open", "open"),
        ("contracts.due_this_month", "this_month"),
        ("contracts.due_next_month", "next_month"),
    ];

    /// The choice of the search form.
    pub(crate) fn from_value(value: &str) -> Option<Self> {
        match value {
            "open" => Some(Self::Open),
            "this_month" => Some(Self::ThisMonth),
            "next_month" => Some(Self::NextMonth),
            _ => None,
        }
    }

    /// The first day on which the invoice is not due.
    pub(crate) const fn end(self) -> &'static str {
        match self {
            Self::Open => "today",
            Self::ThisMonth => "first day of next month",
            Self::NextMonth => "first day of +2 months",
        }
    }
}

/// `ContractQuery`.
#[derive(Debug, Clone)]
pub(crate) struct ContractQuery {
    pub(crate) base: BaseQuery,
    pub(crate) visibility: Visibility,
    /// The ids of the only customer and of the only licence.
    pub(crate) customer: Option<i64>,
    pub(crate) license: Option<i64>,
    /// The last day on which the invoice is due.
    pub(crate) due_until: Option<DateTimeImmutable>,
    pub(crate) due: Option<Due>,
    pub(crate) term_months: Option<i64>,
    pub(crate) external_id: Option<String>,
}

impl Default for ContractQuery {
    fn default() -> Self {
        Self {
            base: Self::default_base(),
            visibility: Visibility::default(),
            customer: None,
            license: None,
            due_until: None,
            due: None,
            term_months: None,
            external_id: None,
        }
    }
}

impl ContractQuery {
    fn default_base() -> BaseQuery {
        BaseQuery::new("customer", Order::Ascending)
    }

    /// `countFilter()`.
    pub(crate) fn count_filter(&self) -> i64 {
        let changes = [
            self.visibility != Visibility::default(),
            self.customer.is_some(),
            self.license.is_some(),
            self.due_until.is_some(),
            self.due.is_some(),
            self.term_months.is_some(),
            self.external_id.is_some(),
        ];
        let changes: i64 = changes.into_iter().map(i64::from).sum();
        self.base.count_filter(&Self::default_base()) + changes
    }
}

/// `new LicenseQuery()`.
pub(crate) fn license_query() -> BaseQuery {
    BaseQuery::new("name", Order::Ascending)
}
