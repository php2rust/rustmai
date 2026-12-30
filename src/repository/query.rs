//! `src/Repository/Query/TimesheetQuery.php` and its parents: what a list of
//! timesheet records shows.

use php2rs_compatibility_tools::value::datetime::DateTimeImmutable;

use crate::search_term::SearchTerm;

/// `BaseQuery::DEFAULT_PAGESIZE`.
pub const DEFAULT_PAGE_SIZE: i64 = 50;

/// `BaseQuery::ORDER_ASC` and `BaseQuery::ORDER_DESC`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Ascending,
    Descending,
}

impl Order {
    /// The keyword of SQL, which is also the value in the search form.
    pub const fn keyword(self) -> &'static str {
        match self {
            Self::Ascending => "ASC",
            Self::Descending => "DESC",
        }
    }
}

/// `TimesheetQuery::STATE_RUNNING` and `TimesheetQuery::STATE_STOPPED`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Running,
    Stopped,
}

/// A team of the user who looks at the list.
#[derive(Debug, Clone)]
pub struct Team {
    pub id: i64,
    /// The user leads the team.
    pub is_led: bool,
    /// The ids of its members.
    pub members: Vec<i64>,
}

/// The user who looks at the list (`getCurrentUser()`).
#[derive(Debug, Clone)]
pub struct Viewer {
    pub id: i64,
    /// `canSeeAllData()`.
    pub sees_all_data: bool,
    pub teams: Vec<Team>,
}

/// `TimesheetQuery`. Entities are here by their ids. `None` is the same as
/// the state "all" of Kimai.
#[derive(Debug, Clone)]
pub struct TimesheetQuery {
    pub page: i64,
    pub page_size: i64,
    pub order_by: String,
    pub order: Order,
    pub search_term: Option<SearchTerm>,
    /// The only user whose records are in the list.
    pub user: Option<i64>,
    pub viewer: Viewer,
    pub begin: Option<DateTimeImmutable>,
    pub end: Option<DateTimeImmutable>,
    pub state: Option<State>,
    pub is_exported: Option<bool>,
    pub is_billable: Option<bool>,
    pub customers: Vec<i64>,
    pub projects: Vec<i64>,
    pub activities: Vec<i64>,
    pub tags: Vec<i64>,
}

impl TimesheetQuery {
    /// `new TimesheetQuery()` for this user.
    pub fn new(viewer: Viewer) -> Self {
        Self {
            page: 1,
            page_size: DEFAULT_PAGE_SIZE,
            order_by: "begin".to_owned(),
            order: Order::Descending,
            search_term: None,
            user: None,
            viewer,
            begin: None,
            end: None,
            state: None,
            is_exported: None,
            is_billable: None,
            customers: Vec::new(),
            projects: Vec::new(),
            activities: Vec::new(),
            tags: Vec::new(),
        }
    }
}
