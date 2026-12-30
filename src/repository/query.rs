//! `src/Repository/Query/TimesheetQuery.php` and its parents: what a list of
//! timesheet records shows.

use php2rs_compatibility_tools::value::datetime::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Thrown, php_array};

use crate::doctrine::RequestDatabase;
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

impl Viewer {
    /// Reads the teams of a user.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn load(
        database: &RequestDatabase,
        user_id: i64,
        sees_all_data: bool,
    ) -> Result<Self, Thrown> {
        let rows = database.rows(
            "SELECT m.team_id, m.user_id, m.teamlead FROM kimai2_users_teams m \
             INNER JOIN kimai2_users_teams o ON o.team_id = m.team_id AND o.user_id = ? \
             ORDER BY o.id, m.id",
            &php_array![user_id],
        )?;
        let mut teams: Vec<Team> = Vec::new();
        for row in &rows {
            let field = |name: &str| row.get(&Key::from(name)).map_or(0, to_int);
            let (id, member) = (field("team_id"), field("user_id"));
            if teams.last().is_none_or(|team| team.id != id) {
                teams.push(Team {
                    id,
                    is_led: false,
                    members: Vec::new(),
                });
            }
            if let Some(team) = teams.last_mut() {
                team.members.push(member);
                team.is_led |= member == user_id && field("teamlead") != 0;
            }
        }
        Ok(Self {
            id: user_id,
            sees_all_data,
            teams,
        })
    }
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
    /// The user whose teams limit the list. The list with the own records has
    /// no such limit.
    pub viewer: Option<Viewer>,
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
    /// `new TimesheetQuery()`, with `setCurrentUser()` for a viewer.
    pub fn new(viewer: Option<Viewer>) -> Self {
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
    /// `countFilter()`: how many fields of the search form have another value
    /// than the default one. The page is no filter.
    pub fn count_filter(&self) -> i64 {
        let has_filter = [
            self.page_size != DEFAULT_PAGE_SIZE,
            self.order_by != "begin",
            self.order != Order::Descending,
            self.search_term.is_some(),
            self.begin.is_some() || self.end.is_some(),
            self.is_exported.is_some(),
            self.state.is_some(),
            self.is_billable.is_some(),
            !self.tags.is_empty(),
            !self.activities.is_empty(),
            !self.projects.is_empty(),
            !self.customers.is_empty(),
        ];
        has_filter.into_iter().map(i64::from).sum()
    }
}
