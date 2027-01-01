//! The main menu and the menu of the user: `src/Utils/MenuItemModel.php`,
//! `src/EventSubscriber/MenuSubscriber.php`, `MenuBuilderSubscriber.php` and
//! `UserDetailsSubscriber.php`.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use twig::Error;

use crate::doctrine::RequestDatabase;
use crate::plugin::plugins;
use crate::twig::object::view_object;
use crate::user::User;

/// The identifier of the menu for the times.
const TIMES: &str = "times";

/// `MenuItemModel`.
#[derive(Debug, Clone, Default)]
pub struct MenuItem {
    identifier: &'static str,
    label: Cow<'static, str>,
    route: Option<&'static str>,
    route_arguments: PhpArray,
    icon: Option<&'static str>,
    children: Vec<Self>,
    /// The routes of pages below this item, on which it is active too.
    child_routes: &'static [&'static str],
    /// The translation domain of the label, if it is not `messages`.
    domain: Option<&'static str>,
    is_active: bool,
    badge: Option<Badge>,
}

/// `setBadge($badge)` and `setBadgeColor($color)`: a short text next to an
/// item, such as a number.
#[derive(Debug, Clone)]
pub struct Badge {
    pub text: String,
    /// The name of a colour of Tabler.
    pub color: &'static str,
}

impl MenuItem {
    /// `getIdentifier()`.
    pub const fn identifier(&self) -> &'static str {
        self.identifier
    }

    /// An item with a page.
    pub fn page(
        identifier: &'static str,
        label: impl Into<Cow<'static, str>>,
        route: &'static str,
        icon: &'static str,
    ) -> Self {
        Self {
            identifier,
            label: label.into(),
            route: Some(route),
            icon: Some(icon),
            ..Self::default()
        }
    }

    /// An item without a page, for other items.
    pub fn group(identifier: &'static str, label: &'static str, icon: &'static str) -> Self {
        Self {
            identifier,
            label: label.into(),
            icon: Some(icon),
            ..Self::default()
        }
    }

    /// The arguments of the route.
    #[must_use]
    pub fn with_route_arguments(mut self, arguments: PhpArray) -> Self {
        self.route_arguments = arguments;
        self
    }

    /// `setTranslationDomain($domain)`.
    #[must_use]
    pub const fn with_domain(mut self, domain: &'static str) -> Self {
        self.domain = Some(domain);
        self
    }

    /// `addChild($child)`.
    pub fn add(&mut self, child: Self) {
        self.children.push(child);
    }

    /// `setChildRoutes($routes)`.
    #[must_use]
    pub const fn with_child_routes(mut self, routes: &'static [&'static str]) -> Self {
        self.child_routes = routes;
        self
    }

    pub(crate) fn set_badge(&mut self, badge: Badge) {
        self.badge = Some(badge);
    }

    /// `isExpanded()`: only the menu for the times is always open.
    fn is_expanded(&self) -> bool {
        self.identifier == TIMES
    }

    /// `hasChildren()`.
    pub const fn has_children(&self) -> bool {
        !self.children.is_empty()
    }

    /// Makes the first item active that has the route, and the items above
    /// it.
    fn activate(&mut self, route: &str) -> bool {
        self.is_active = self.child_routes.contains(&route)
            || self.route == Some(route)
            || self.children.iter_mut().any(|child| child.activate(route));
        self.is_active
    }

    /// The item with an identifier, in this item or below it.
    fn find(&self, identifier: &str) -> Option<&Self> {
        if self.identifier == identifier {
            return Some(self);
        }
        self.children
            .iter()
            .find_map(|child| child.find(identifier))
    }

    /// The same for an item that changes.
    fn find_mut(&mut self, identifier: &str) -> Option<&mut Self> {
        if self.identifier == identifier {
            return Some(self);
        }
        let mut children = self.children.iter_mut();
        children.find_map(|child| child.find_mut(identifier))
    }

    /// The item for a template.
    pub fn value(&self) -> Value {
        let children = PhpArray::list(self.children.iter().map(Self::value));
        let badge = self.badge.as_ref();
        view_object(
            "App\\Utils\\MenuItemModel",
            [
                ("getIdentifier", Value::from(self.identifier)),
                ("getLabel", Value::from(&*self.label)),
                ("getRoute", self.route.map_or(Value::Null, Value::from)),
                ("getRouteArgs", Value::Array(self.route_arguments.clone())),
                ("getIcon", self.icon.map_or(Value::Null, Value::from)),
                ("getChildren", Value::Array(children)),
                ("hasChildren", Value::Bool(self.has_children())),
                ("getIsActive", Value::Bool(self.is_active)),
                ("isActive", Value::Bool(self.is_active)),
                ("isExpanded", Value::Bool(self.is_expanded())),
                ("isDivider", Value::Bool(false)),
                ("isDisabled", Value::Bool(false)),
                (
                    "getBadge",
                    badge.map_or(Value::Null, |badge| badge.text.as_str().into()),
                ),
                (
                    "getBadgeColor",
                    badge.map_or(Value::Null, |badge| badge.color.into()),
                ),
                (
                    "getTranslationDomain",
                    Value::from(self.domain.unwrap_or("messages")),
                ),
            ],
        )
    }
}

/// Answers if the user has a right: the attribute and the subject.
pub type Checker<'a, E> = &'a dyn Fn(&str, &Value) -> Result<bool, E>;

/// `ConfigureMainMenuEvent` after `MenuSubscriber`: the items that the user
/// can use. Only plugins add items to the menu `apps`. The dividers are only for the boxed layout, which Kimai does not use.
pub struct MainMenu {
    pub main: Vec<MenuItem>,
    pub apps: MenuItem,
    pub admin: MenuItem,
    pub system: MenuItem,
    /// For a plugin whose items depend on its data.
    pub database: Arc<RequestDatabase>,
}

impl MainMenu {
    /// The menu for a user, with the items of the plugins.
    ///
    /// # Errors
    ///
    /// What the checker or a plugin reports.
    pub fn new(
        user: &Value,
        database: &Arc<RequestDatabase>,
        is_granted: Checker<'_, Error>,
    ) -> Result<Self, Error> {
        let mut menu = Self::without_plugins(user, database, is_granted)?;
        let mut listeners: Vec<_> = plugins().iter().collect();
        listeners.sort_by_key(|plugin| Reverse(plugin.menu_priority()));
        for plugin in listeners {
            plugin.change_menu(&mut menu, is_granted)?;
        }
        Ok(menu)
    }

    fn without_plugins<E>(
        user: &Value,
        database: &Arc<RequestDatabase>,
        is_granted: Checker<'_, E>,
    ) -> Result<Self, E> {
        let can = |attribute: &str| is_granted(attribute, &Value::Null);
        let mut main = vec![
            MenuItem::page("dashboard", "dashboard.title", "dashboard", "dashboard"),
            MenuItem::group("favorites", "favorite_routes", "bookmarked"),
        ];
        main.extend(Some(times(can)?).filter(MenuItem::has_children));
        if is_granted("hours", user)? {
            let mut contract = MenuItem::group("contract", "work_contract", "contract");
            contract.children.push(MenuItem::page(
                "contract_status",
                "work_times",
                "user_contract",
                "work_times",
            ));
            main.push(contract);
        }
        if can("view_reporting")? {
            main.push(
                MenuItem::page("reporting", "menu.reporting", "reporting", "reporting")
                    .with_child_routes(&[
                        "report_user_week",
                        "report_user_month",
                        "report_weekly_users",
                        "report_monthly_users",
                        "report_project_view",
                        "report_project_details",
                    ]),
            );
        }
        main.push(invoices(can)?);
        Ok(Self {
            database: Arc::clone(database),
            main,
            apps: MenuItem::group("apps", "menu.apps", "applications"),
            admin: administration(is_granted)?,
            system: system(can)?,
        })
    }

    /// `findById($identifier)`.
    fn find(&self, identifier: &str) -> Option<&MenuItem> {
        self.main
            .iter()
            .chain([&self.apps, &self.admin, &self.system])
            .find_map(|item| item.find(identifier))
    }

    /// The item with an identifier, such as `reporting`.
    pub fn item(&mut self, identifier: &str) -> Option<&mut MenuItem> {
        self.main
            .iter_mut()
            .chain([&mut self.apps, &mut self.admin, &mut self.system])
            .find_map(|item| item.find_mut(identifier))
    }

    /// `getUserShortcuts($user)`: the items that a user has as favorites.
    pub fn shortcuts(&self, identifiers: &str) -> Vec<&MenuItem> {
        identifiers
            .split(',')
            .filter_map(|identifier| self.find(identifier))
            .filter(|item| !item.has_children())
            .collect()
    }

    /// `MenuChoiceType::getChoices($filter)`: the labels and the identifiers of
    /// the pages, without some items. The first of two equal labels stays.
    pub fn choices(&self, filter: &[&str]) -> PhpArray {
        let mut choices = PhpArray::new();
        let items = self.main.iter();
        let items = items.chain(&self.apps.children);
        let items = items.chain(&self.admin.children);
        for item in items.chain(&self.system.children) {
            if filter.contains(&item.identifier) {
                continue;
            }
            let pages = if item.has_children() {
                item.children.as_slice()
            } else {
                std::slice::from_ref(item)
            };
            for page in pages {
                let is_known = choices.contains_key(&(&*page.label).into());
                if page.route.is_some() && page.route_arguments.is_empty() && !is_known {
                    choices.insert(&*page.label, page.identifier.into());
                }
            }
        }
        choices
    }

    /// `getMenu()->getChild('times')`.
    pub fn times(&mut self) -> Option<&mut MenuItem> {
        self.main.iter_mut().find(|item| item.identifier == TIMES)
    }

    /// `MenuBuilderSubscriber`: the items to show, with the active one for
    /// the route of the page.
    pub fn into_items(self, route: Option<&str>) -> Vec<MenuItem> {
        let mut items: Vec<_> = self
            .main
            .into_iter()
            .filter(|item| item.route.is_some() || item.has_children())
            .chain(
                [self.apps, self.admin, self.system]
                    .into_iter()
                    .filter(MenuItem::has_children),
            )
            .collect();
        if let Some(route) = route {
            items.iter_mut().any(|item| item.activate(route));
        }
        items
    }
}

/// Adds each item for which the user has the permission.
fn add_permitted<E, const N: usize>(
    menu: &mut MenuItem,
    can: impl Fn(&str) -> Result<bool, E>,
    items: [(&str, MenuItem); N],
) -> Result<(), E> {
    for (permission, item) in items {
        if can(permission)? {
            menu.children.push(item);
        }
    }
    Ok(())
}

/// The menu for the times.
fn times<E>(can: impl Fn(&str) -> Result<bool, E>) -> Result<MenuItem, E> {
    let mut menu = MenuItem::group(TIMES, "time_tracking", "timesheet");
    if can("view_own_timesheet")? {
        menu.children.push(
            MenuItem::page("timesheet", "my_times", "timesheet", "timesheet").with_child_routes(&[
                "timesheet_export",
                "timesheet_edit",
                "timesheet_create",
                "timesheet_multi_update",
            ]),
        );
        if can("quick-entry")? {
            menu.children.push(MenuItem::page(
                "quick_entry",
                "quick_entry.title",
                "quick_entry",
                "weekly-times",
            ));
        }
        menu.children.push(MenuItem::page(
            "calendar", "calendar", "calendar", "calendar",
        ));
    }
    let all_times = MenuItem::page(
        "timesheet_admin",
        "all_times",
        "admin_timesheet",
        "timesheet-team",
    );
    add_permitted(
        &mut menu,
        can,
        [
            (
                "create_export",
                MenuItem::page("export", "export", "export", "export"),
            ),
            (
                "view_other_timesheet",
                all_times.with_child_routes(&[
                    "admin_timesheet_export",
                    "admin_timesheet_edit",
                    "admin_timesheet_create",
                    "admin_timesheet_multi_update",
                ]),
            ),
        ],
    )?;
    Ok(menu)
}

fn invoices<E>(can: impl Fn(&str) -> Result<bool, E>) -> Result<MenuItem, E> {
    let mut menu = MenuItem::group("invoices", "invoices", "invoice");
    let listing = MenuItem::page(
        "invoice_listing",
        "all_invoices",
        "admin_invoice_list",
        "list",
    );
    let template = MenuItem::page(
        "invoice-template",
        "admin_invoice_template.title",
        "admin_invoice_template",
        "invoice-template",
    );
    add_permitted(
        &mut menu,
        can,
        [
            (
                "create_invoice",
                MenuItem::page("invoice", "invoice_form.title", "invoice", "invoice"),
            ),
            (
                "view_invoice",
                listing.with_child_routes(&["admin_invoice_edit"]),
            ),
            (
                "manage_invoice_template",
                template.with_child_routes(&[
                    "admin_invoice_template_edit",
                    "admin_invoice_template_create",
                    "admin_invoice_template_copy",
                    "admin_invoice_document_upload",
                ]),
            ),
        ],
    )?;
    Ok(menu)
}

fn administration<E>(is_granted: Checker<'_, E>) -> Result<MenuItem, E> {
    let mut menu = MenuItem::group("admin", "menu.admin", "administration");
    let listings = [
        MenuItem::page("customers", "customers", "admin_customer", "customer").with_child_routes(
            &[
                "admin_customer_create",
                "admin_customer_permissions",
                "customer_details",
                "admin_customer_edit",
                "admin_customer_delete",
            ],
        ),
        MenuItem::page("projects", "projects", "admin_project", "project").with_child_routes(&[
            "admin_project_permissions",
            "admin_project_create",
            "project_details",
            "admin_project_edit",
            "admin_project_delete",
        ]),
        MenuItem::page("activities", "activities", "admin_activity", "activity").with_child_routes(
            &[
                "admin_activity_create",
                "activity_details",
                "admin_activity_edit",
                "admin_activity_delete",
            ],
        ),
    ];
    for (entity, item) in ["customer", "project", "activity"]
        .into_iter()
        .zip(listings)
    {
        if is_granted("listing", &Value::from(entity))? {
            menu.children.push(item);
        }
    }
    if is_granted("view_tag", &Value::Null)? {
        menu.children
            .push(MenuItem::page("tags", "tags", "tags", "fas fa-tags"));
    }
    Ok(menu)
}

fn system<E>(can: impl Fn(&str) -> Result<bool, E>) -> Result<MenuItem, E> {
    let mut menu = MenuItem::group("system", "menu.system", "configuration");
    let users = MenuItem::page("users", "users", "admin_user", "users").with_child_routes(&[
        "admin_user_create",
        "admin_user_delete",
        "user_profile",
        "user_profile_edit",
        "user_profile_password",
        "user_profile_api_token",
        "user_profile_roles",
        "user_profile_teams",
        "user_profile_preferences",
        "user_profile_2fa",
    ]);
    let configuration = MenuItem::page(
        "configurations",
        "menu.system_configuration",
        "system_configuration",
        "configuration",
    );
    add_permitted(
        &mut menu,
        can,
        [
            ("view_user", users),
            (
                "role_permissions",
                MenuItem::page(
                    "roles",
                    "profile.roles",
                    "admin_user_permissions",
                    "permissions",
                ),
            ),
            (
                "view_team",
                MenuItem::page("teams", "teams", "admin_team", "team")
                    .with_child_routes(&["admin_team_create", "admin_team_edit"]),
            ),
            (
                "plugins",
                MenuItem::page("plugins", "menu.plugin", "plugins", "plugin"),
            ),
            (
                "system_configuration",
                configuration.with_child_routes(&[
                    "system_configuration_update",
                    "system_configuration_section",
                ]),
            ),
            (
                "system_information",
                MenuItem::page("doctor", "Doctor", "doctor", "doctor"),
            ),
        ],
    )?;
    Ok(menu)
}

/// The rights on the own account, with the link that each one gives: label
/// and route.
const USER_LINKS: [(&str, &str, &str); 6] = [
    ("view", "user_profile", "user_profile"),
    ("edit", "edit", "user_profile_edit"),
    ("password", "profile.password", "user_profile_password"),
    ("2fa", "profile.2fa", "user_profile_2fa"),
    ("api-token", "profile.api-token", "user_profile_api_token"),
    (
        "preferences",
        "profile.preferences",
        "user_profile_preferences",
    ),
];

/// `UserDetailsEvent` after `UserDetailsSubscriber`: the links to the pages
/// of the own account.
///
/// # Errors
///
/// What the checker reports.
pub fn user_links<E>(
    user: &User,
    subject: &Value,
    is_granted: Checker<'_, E>,
) -> Result<Vec<MenuItem>, E> {
    let mut links = Vec::new();
    for (attribute, label, route) in USER_LINKS {
        if is_granted(attribute, subject)? {
            links.push(MenuItem {
                identifier: route,
                label: label.into(),
                route: Some(route),
                route_arguments: php_array!["username" => user.username()],
                ..MenuItem::default()
            });
        }
    }
    Ok(links)
}
