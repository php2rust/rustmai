//! `Repository/Query/PlannerQuery.php`.

use kimai_rs::repository::query::{BaseQuery, Order};

/// The activities that the planner shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Planning {
    #[default]
    All,
    Confirmed,
    Tentative,
}

impl Planning {
    /// The names of the search form with their values.
    pub(crate) const CHOICES: [(&str, Self); 3] = [
        ("planner.planning_all", Self::All),
        ("planner.planning_confirmed", Self::Confirmed),
        ("planner.planning_tentative", Self::Tentative),
    ];

    pub(crate) const fn value(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Confirmed => "confirmed",
            Self::Tentative => "tentative",
        }
    }

    /// The choice of the search form.
    pub(crate) fn from_value(value: &str) -> Self {
        let choices = Self::CHOICES.into_iter().map(|(_, choice)| choice);
        let mut choices = choices.filter(|choice| choice.value() == value);
        choices.next().unwrap_or_default()
    }

    /// If the page shows an activity.
    pub(crate) fn shows(self, is_tentative: bool) -> bool {
        match self {
            Self::All => true,
            Self::Confirmed => !is_tentative,
            Self::Tentative => is_tentative,
        }
    }
}

/// `ORDER_BY_NAME`.
pub(crate) const BY_NAME: &str = "username";
/// `ORDER_BY_FREE_HOURS`.
pub(crate) const BY_FREE_HOURS: &str = "free";

/// `PlannerQuery`.
#[derive(Debug, Clone)]
pub(crate) struct PlannerQuery {
    pub(crate) base: BaseQuery,
    pub(crate) planning: Planning,
    /// The ids of the teams and of the users.
    pub(crate) teams: Vec<i64>,
    pub(crate) users: Vec<i64>,
}

impl PlannerQuery {
    fn default_base() -> BaseQuery {
        BaseQuery::new(BY_NAME, Order::Ascending)
    }

    pub(crate) fn new() -> Self {
        Self {
            base: Self::default_base(),
            planning: Planning::default(),
            teams: Vec::new(),
            users: Vec::new(),
        }
    }

    pub(crate) fn is_ordered_by_free_hours(&self) -> bool {
        self.base.order_by == BY_FREE_HOURS
    }

    /// `countFilter()`.
    pub(crate) fn count_filter(&self) -> i64 {
        let changes = [
            self.planning != Planning::default(),
            !self.teams.is_empty(),
            !self.users.is_empty(),
        ];
        let changes: i64 = changes.into_iter().map(i64::from).sum();
        self.base.count_filter(&Self::default_base()) + changes
    }
}
