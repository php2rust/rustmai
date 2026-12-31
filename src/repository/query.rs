//! `src/Repository/Query/BaseQuery.php` and its children: what a list shows.

use php2rs_compatibility_tools::date::DateTimeImmutable;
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
    /// The ids of the teams (`getTeams()`).
    pub fn team_ids(&self) -> Vec<i64> {
        self.teams.iter().map(|team| team.id).collect()
    }

    /// `isTeamleadOfUser($user)`: the user leads a team with this member.
    pub fn leads(&self, user_id: i64) -> bool {
        let mut led = self.teams.iter().filter(|team| team.is_led);
        led.any(|team| team.members.contains(&user_id))
    }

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

/// `BaseQuery`: the page, the order and the search of a list.
#[derive(Debug, Clone)]
pub struct BaseQuery {
    pub page: i64,
    pub page_size: i64,
    pub order_by: String,
    pub order: Order,
    pub search_term: Option<SearchTerm>,
}

impl BaseQuery {
    /// The first page of a list with its default order.
    pub fn new(order_by: &str, order: Order) -> Self {
        Self {
            page: 1,
            page_size: DEFAULT_PAGE_SIZE,
            order_by: order_by.to_owned(),
            order,
            search_term: None,
        }
    }

    /// `countFilter()` for these fields: how many have another value than in
    /// `default`. The page is no filter.
    pub(super) fn count_filter(&self, default: &Self) -> i64 {
        count([
            self.page_size != default.page_size,
            self.order_by != default.order_by,
            self.order != default.order,
            self.search_term.is_some(),
        ])
    }
}

/// How many of the conditions are true.
fn count(conditions: impl IntoIterator<Item = bool>) -> i64 {
    conditions.into_iter().map(i64::from).sum()
}

/// `TimesheetQuery`. Entities are here by their ids. `None` is the same as
/// the state "all" of Kimai.
#[derive(Debug, Clone)]
pub struct TimesheetQuery {
    pub base: BaseQuery,
    /// The user whose list it is (`getUser()`).
    pub user: Option<i64>,
    /// The users whose records are in the list. Without them, it has the
    /// records of all users that the viewer can see.
    pub users: Vec<i64>,
    /// The teams whose members are in the list too.
    pub teams: Vec<Team>,
    /// The user whose teams limit the list. The list with the own records has
    /// no such limit.
    pub viewer: Option<Viewer>,
    pub begin: Option<DateTimeImmutable>,
    pub end: Option<DateTimeImmutable>,
    /// The list has only the records that were changed at this time or later.
    pub modified_after: Option<DateTimeImmutable>,
    pub state: Option<State>,
    pub is_exported: Option<bool>,
    pub is_billable: Option<bool>,
    pub customers: Vec<i64>,
    pub projects: Vec<i64>,
    pub activities: Vec<i64>,
    pub tags: Vec<i64>,
}

impl TimesheetQuery {
    fn default_base() -> BaseQuery {
        BaseQuery::new("begin", Order::Descending)
    }

    /// `new TimesheetQuery()`, with `setCurrentUser()` for a viewer.
    pub fn new(viewer: Option<Viewer>) -> Self {
        Self {
            base: Self::default_base(),
            user: None,
            users: Vec::new(),
            teams: Vec::new(),
            viewer,
            begin: None,
            end: None,
            modified_after: None,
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
    /// than the default one.
    pub fn count_filter(&self) -> i64 {
        self.count_changes(&Self::new(None))
    }

    /// `countFilter()` of a list that starts with another search.
    pub fn count_changes(&self, default: &Self) -> i64 {
        self.base.count_filter(&default.base)
            + count([
                self.begin != default.begin || self.end != default.end,
                self.is_exported != default.is_exported,
                self.state != default.state,
                self.is_billable.is_some(),
                !self.tags.is_empty(),
                !self.activities.is_empty(),
                !self.projects.is_empty(),
                !self.customers.is_empty(),
                !self.users.is_empty(),
            ])
    }
}

/// `VisibilityInterface`: a list shows the visible entities, the hidden ones
/// or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Visibility {
    #[default]
    Visible,
    Hidden,
    Both,
}

impl Visibility {
    /// The value in the search form.
    pub const fn value(self) -> i64 {
        match self {
            Self::Visible => 1,
            Self::Hidden => 2,
            Self::Both => 3,
        }
    }

    /// The visibility for a value of the search form.
    pub const fn from_value(value: i64) -> Option<Self> {
        match value {
            1 => Some(Self::Visible),
            2 => Some(Self::Hidden),
            3 => Some(Self::Both),
            _ => None,
        }
    }

    /// The value that `visible` must have, if there is a condition.
    pub const fn condition(self) -> Option<bool> {
        match self {
            Self::Visible => Some(true),
            Self::Hidden => Some(false),
            Self::Both => None,
        }
    }
}

/// `TagQuery`.
#[derive(Debug, Clone)]
pub struct TagQuery {
    pub base: BaseQuery,
    pub visibility: Visibility,
}

impl Default for TagQuery {
    fn default() -> Self {
        Self {
            base: Self::default_base(),
            visibility: Visibility::default(),
        }
    }
}

impl TagQuery {
    fn default_base() -> BaseQuery {
        BaseQuery::new("name", Order::Ascending)
    }

    /// `countFilter()`: how many fields of the search form have another value
    /// than the default one.
    pub fn count_filter(&self) -> i64 {
        self.base.count_filter(&Self::default_base())
            + count([self.visibility != Visibility::default()])
    }
}

/// `TeamQuery`. Its other filters are not here, because no list uses them.
#[derive(Debug, Clone)]
pub struct TeamQuery {
    pub base: BaseQuery,
    /// The user who sees only the teams that this user leads.
    pub viewer: Viewer,
    /// The ids of the users, of which each team has one.
    pub users: Vec<i64>,
}

impl TeamQuery {
    fn default_base() -> BaseQuery {
        BaseQuery::new("name", Order::Ascending)
    }

    /// `new TeamQuery()` with `setCurrentUser()`.
    pub fn new(viewer: Viewer) -> Self {
        Self {
            base: Self::default_base(),
            viewer,
            users: Vec::new(),
        }
    }

    /// `countFilter()`: how many fields of the search form have another value
    /// than the default one.
    pub fn count_filter(&self) -> i64 {
        self.base.count_filter(&Self::default_base()) + count([!self.users.is_empty()])
    }
}

/// `UserQuery`. Its other filters are not here, because no list uses them.
#[derive(Debug, Clone)]
pub struct UserQuery {
    pub base: BaseQuery,
    /// The user who sees only the members of the teams that this user leads.
    pub viewer: Viewer,
    pub visibility: Visibility,
    /// The role that each user has.
    pub role: Option<String>,
    /// The ids of the teams, of which each user is a member of one.
    pub teams: Vec<i64>,
    /// `getSystemAccount()`: only the accounts of programs, or only the others.
    pub is_system_account: Option<bool>,
}

impl UserQuery {
    fn default_base() -> BaseQuery {
        BaseQuery::new("username", Order::Ascending)
    }

    /// `new UserQuery()` with `setCurrentUser()`.
    pub fn new(viewer: Viewer) -> Self {
        Self {
            base: Self::default_base(),
            viewer,
            visibility: Visibility::default(),
            role: None,
            teams: Vec::new(),
            is_system_account: None,
        }
    }

    /// `countFilter()`: how many fields of the search form have another value
    /// than the default one. The original forgets the role.
    pub fn count_filter(&self) -> i64 {
        self.base.count_filter(&Self::default_base())
            + count([
                self.visibility != Visibility::default(),
                !self.teams.is_empty(),
            ])
    }
}

/// `CustomerQuery`.
#[derive(Debug, Clone)]
pub struct CustomerQuery {
    pub base: BaseQuery,
    /// The user whose teams limit the list.
    pub viewer: Viewer,
    pub visibility: Visibility,
    /// The code of the only country in the list.
    pub country: Option<String>,
}

impl CustomerQuery {
    fn default_base() -> BaseQuery {
        BaseQuery::new("name", Order::Ascending)
    }

    /// `new CustomerQuery()` with `setCurrentUser()`.
    pub fn new(viewer: Viewer) -> Self {
        Self {
            base: Self::default_base(),
            viewer,
            visibility: Visibility::default(),
            country: None,
        }
    }

    /// `countFilter()`: how many fields of the search form have another value
    /// than the default one.
    pub fn count_filter(&self) -> i64 {
        self.base.count_filter(&Self::default_base())
            + count([
                self.visibility != Visibility::default(),
                self.country.is_some(),
            ])
    }
}

/// `ProjectQuery`.
#[derive(Debug, Clone)]
pub struct ProjectQuery {
    pub base: BaseQuery,
    /// The user whose teams limit the list.
    pub viewer: Viewer,
    pub visibility: Visibility,
    /// The ids of the only customers in the list.
    pub customers: Vec<i64>,
    /// `isGlobalActivities()` of each project in the list.
    pub global_activities: Option<bool>,
    /// The projects in the list have begun and have not ended on this day.
    pub start: Option<DateTimeImmutable>,
    /// The same for the last day of a period.
    pub end: Option<DateTimeImmutable>,
}

impl ProjectQuery {
    fn default_base() -> BaseQuery {
        BaseQuery::new("name", Order::Ascending)
    }

    /// `new ProjectQuery()` with `setCurrentUser()`.
    pub fn new(viewer: Viewer) -> Self {
        Self {
            base: Self::default_base(),
            viewer,
            visibility: Visibility::default(),
            customers: Vec::new(),
            global_activities: None,
            start: None,
            end: None,
        }
    }

    /// `countFilter()`: how many fields of the search form have another value
    /// than the default one.
    pub fn count_filter(&self) -> i64 {
        self.base.count_filter(&Self::default_base())
            + count([
                self.visibility != Visibility::default(),
                !self.customers.is_empty(),
                self.global_activities.is_some(),
                self.start.is_some(),
                self.end.is_some(),
            ])
    }
}

/// `ActivityQuery`.
#[derive(Debug, Clone)]
pub struct ActivityQuery {
    pub base: BaseQuery,
    /// The user whose teams limit the list.
    pub viewer: Viewer,
    pub visibility: Visibility,
    /// The ids of the only customers in the list. The projects are more
    /// important.
    pub customers: Vec<i64>,
    /// The ids of the only projects in the list.
    pub projects: Vec<i64>,
    /// Only the activities without a project.
    pub globals_only: bool,
}

impl ActivityQuery {
    fn default_base() -> BaseQuery {
        BaseQuery::new("name", Order::Ascending)
    }

    /// `new ActivityQuery()` with `setCurrentUser()`.
    pub fn new(viewer: Viewer) -> Self {
        Self {
            base: Self::default_base(),
            viewer,
            visibility: Visibility::default(),
            customers: Vec::new(),
            projects: Vec::new(),
            globals_only: false,
        }
    }

    /// `countFilter()`: how many fields of the search form have another value
    /// than the default one. The original does not count the visibility here.
    pub fn count_filter(&self) -> i64 {
        self.base.count_filter(&Self::default_base())
            + count([
                !self.customers.is_empty(),
                !self.projects.is_empty(),
                self.globals_only,
            ])
    }
}
