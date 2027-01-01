//! `src/Controller/ProfileController.php`: the page of a user, and the forms
//! for the account, the password, the roles and the teams.

use std::cmp::Ordering;
use std::sync::Arc;

use php2rs_compatibility_tools::date::object::{DateTime, thrown};
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::intl::zend_sort;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::exception::{Class as SecurityClass, Error as SecurityError};
use twig::Error;

use super::entity_pages::signed_in;
use super::form_page::{UPDATE_SUCCESS, is_sent};
use super::page_setup::PageSetup;
use super::{
    Body, access_token, action, deny_access_unless_granted, deny_access_unless_granted_on, flash,
    locale, redirect_to, render, two_factor, url,
};
use crate::date_time_factory::{DateTimeFactory, end_of_month, start_of_month, year_of};
use crate::doctrine::entity::{id, items, read, read_text, text};
use crate::error::{message, throwable};
use crate::form::contract::{self, USER_CONTRACT_TYPE};
use crate::form::preferences::USER_PREFERENCES_FORM;
use crate::form::user_access::{USER_PASSWORD_TYPE, USER_ROLES_TYPE, USER_TEAMS_TYPE};
use crate::form::user_edit::USER_EDIT_TYPE;
use crate::menu::MainMenu;
use crate::plugin::plugins;
use crate::reporting::statistic::Unit;
use crate::repository::statistic::{StatisticQuery, by_user};
use crate::repository::timesheet_statistic::{first_date, visible_duration};
use crate::repository::user::find_by_identifier;
use crate::services::Services;
use crate::user::entity::{add_role, work_starting_day};
use crate::user::preference::{prepare, prepare_contract};
use crate::user::service::add_default_preferences;
use crate::user::{ROLE_SUPER_ADMIN, User, preference_of, stored_roles, timezone_of};

const CLASS: &str = "App\\Controller\\ProfileController";

pub(super) fn class(services: &Arc<Services>) -> Class {
    let name = || vec![Parameter::new("username").typed("string")];
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    Class::new(CLASS)
        .with_method(action("profileAction", vec![], own))
        .with_method(action("indexAction", name(), index))
        .with_method(action("editAction", name(), edit))
        .with_method(action("passwordAction", name(), password))
        .with_method(action("rolesAction", name(), roles))
        .with_method(action("preferencesAction", name(), preferences))
        .with_method(action("contractAction", name(), contract))
        .with_method(action("teamsAction", name(), teams))
        .with_method(action("createAccessToken", name(), access_token::create))
        .with_method(action("apiTokenAction", name(), access_token::list))
        .with_method(action("twoFactorAction", name(), two_factor::show))
        .with_method(action(
            "deactivateTwoFactorAction",
            name(),
            two_factor::deactivate,
        ))
}

/// The attribute `IsGranted` of the class.
fn deny_access(services: &Services) -> Result<(), Throwable> {
    if services.is_granted("view_own_profile")? || services.is_granted("view_other_profile")? {
        return Ok(());
    }
    Err(throwable(SecurityError::access_denied("Access Denied.")))
}

/// The user of a page, and the one who looks at it.
pub(super) struct Profile<'a> {
    services: &'a Arc<Services>,
    request: &'a RequestHandle,
    pub(super) user: Object,
    pub(super) viewer: User,
    pub(super) is_own: bool,
}

/// A form of a profile, with what is different in each of them.
struct Page {
    tab: &'static str,
    route: &'static str,
    template: &'static str,
    form: &'static str,
}

const EDIT: Page = Page {
    tab: "edit",
    route: "user_profile_edit",
    template: "user/profile.html.twig",
    form: USER_EDIT_TYPE,
};
const PASSWORD: Page = Page {
    tab: "password",
    route: "user_profile_password",
    template: "user/form.html.twig",
    form: USER_PASSWORD_TYPE,
};
const ROLES: Page = Page {
    tab: "roles",
    route: "user_profile_roles",
    template: "user/form.html.twig",
    form: USER_ROLES_TYPE,
};
const PREFERENCES: Page = Page {
    tab: "settings",
    route: "user_profile_preferences",
    template: "user/preferences.html.twig",
    form: USER_PREFERENCES_FORM,
};
const CONTRACT: Page = Page {
    tab: "contract",
    route: "user_profile_contract",
    template: "user/contract.html.twig",
    form: USER_CONTRACT_TYPE,
};
const TEAMS: Page = Page {
    tab: "teams",
    route: "user_profile_teams",
    template: "user/form.html.twig",
    form: USER_TEAMS_TYPE,
};

impl<'a> Profile<'a> {
    /// The user with the name in the address.
    fn find(
        services: &'a Arc<Services>,
        request: &'a RequestHandle,
        arguments: &[Value],
    ) -> Result<Self, Throwable> {
        let name = arguments.get(1).and_then(text).unwrap_or_default();
        let manager = services.database.manager().map_err(throwable)?;
        let user = find_by_identifier(manager, &name).map_err(throwable)?;
        let user = user.ok_or_else(|| {
            // The user has to sign in, because this is an authentication error.
            throwable(SecurityError::new(SecurityClass::UserNotFound(None), ""))
        })?;
        deny_access(services)?;
        let viewer = signed_in(services)?;
        let is_own = id(&user).map_err(throwable)? == viewer.id();
        if is_own {
            // `UserProfileSubscriber` prepares the signed-in user.
            add_default_preferences(&services.configuration, &user).map_err(throwable)?;
        }
        Ok(Self {
            services,
            request,
            user,
            viewer,
            is_own,
        })
    }

    /// The user of a form, for which a new login can be necessary.
    pub(super) fn for_form(
        services: &'a Arc<Services>,
        request: &'a RequestHandle,
        arguments: &[Value],
        attribute: &str,
    ) -> Result<Self, Throwable> {
        let profile = Self::find(services, request, arguments)?;
        deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
        deny_access_unless_granted_on(services, attribute, &profile.value())?;
        Ok(profile)
    }

    pub(super) fn value(&self) -> Value {
        Value::Object(self.user.clone())
    }

    /// `getPageSetup($profile, $view)`, and the variables that each template
    /// has.
    pub(super) fn parameters(&self, tab: &'static str) -> PhpArray {
        self.parameters_with_help(tab, "users.html")
    }

    /// The variables of a template with another page of the help.
    pub(super) fn parameters_with_help(&self, tab: &'static str, help: &'static str) -> PhpArray {
        let payload = php_array!["user" => self.value()];
        let page = PageSetup::new("users")
            .with_help(help)
            .with_entity_actions("user", tab, payload);
        php_array!["tab" => tab, "page_setup" => page.value(), "user" => self.value()]
    }

    /// The address of a page of this user.
    pub(super) fn url(&self, route: &str, locale: Option<String>) -> Result<Value, Throwable> {
        let name = read(&self.user, "username").map_err(throwable)?;
        let mut parameters = php_array!["username" => name];
        if let Some(locale) = locale {
            parameters.insert("_locale", locale.into());
        }
        url(self.services, route, parameters)
    }

    fn form(&self, page: &Page, options: PhpArray) -> Result<FormRef, Throwable> {
        self.form_for(page, self.value(), options)
    }

    /// A form with its own data.
    fn form_for(&self, page: &Page, data: Value, options: PhpArray) -> Result<FormRef, Throwable> {
        let mut options = options;
        options.insert("action", self.url(page.route, None)?);
        options.insert("method", "POST".into());
        self.services
            .form_factory(self.request, &self.viewer)?
            .create(page.form, data, options)
            .map_err(throwable)
    }

    /// The other parts of the page show the changes of the signed-in user too.
    pub(super) fn update_viewer(&self) -> Result<(), Throwable> {
        if self.is_own {
            self.services.update_user(&self.user)?;
        }
        Ok(())
    }

    fn show(&self, page: &Page, form: &FormRef) -> Result<Response, Throwable> {
        self.show_with(page, form, &PhpArray::new())
    }

    /// Shows a form with more variables for the template.
    fn show_with(
        &self,
        page: &Page,
        form: &FormRef,
        variables: &PhpArray,
    ) -> Result<Response, Throwable> {
        self.update_viewer()?;
        let mut parameters = self.parameters(page.tab);
        for (name, value) in variables {
            parameters.insert(name.clone(), value.clone());
        }
        let view = form.create_view(None).map_err(throwable)?;
        parameters.insert("form", view_object(&view));
        render(self.services, self.request, page.template, parameters)
    }

    /// Tells the user that the change is stored, and shows the page again.
    fn saved(&self, page: &Page, locale: Option<String>) -> Result<Response, Throwable> {
        self.update_viewer()?;
        flash(self.request, "success", UPDATE_SUCCESS)?;
        let address = self.url(page.route, locale)?;
        redirect_to(address.to_php_string().unwrap_or_default(), 302)
    }

    /// `saveUser($user)` of the service.
    pub(super) fn save(&self) -> Result<(), Throwable> {
        let service = self.services.user_service(self.request, &self.viewer)?;
        let saved = service.save(&self.user);
        saved.map_err(|error| throwable(error.into_thrown()))
    }

    /// `saveUser($user)` of the repository.
    fn store(&self) -> Result<(), Throwable> {
        self.services.database.store(&self.user).map_err(throwable)
    }

    /// The language of the next page: that of the user, if the user changed
    /// the own profile.
    fn next_locale(&self) -> Result<String, Throwable> {
        let language = if self.is_own {
            preference_of(&self.user, "language").map_err(throwable)?
        } else {
            None
        };
        Ok(language.unwrap_or_else(|| locale(self.request)))
    }
}

/// `profileAction()`: the page of the signed-in user.
fn own(services: &Arc<Services>, _: &RequestHandle, _: &[Value]) -> Result<Response, Throwable> {
    deny_access(services)?;
    let name = signed_in(services)?.username().to_owned();
    let address = url(services, "user_profile", php_array!["username" => name])?;
    redirect_to(address.to_php_string().unwrap_or_default(), 302)
}

/// The first day of the work of a user: that of the contract, or that of the
/// first record.
fn first_day(services: &Services, user: &Object) -> Result<Option<DateTimeImmutable>, Thrown> {
    if let Some(day) = work_starting_day(user)? {
        return Ok(Some(day));
    }
    let Some(day) = first_date(services.database.manager()?, id(user)?)? else {
        return Ok(None);
    };
    let zone = DateTimeZone::new(&timezone_of(user)?).map_err(|error| thrown(&error))?;
    let day = DateTimeImmutable::new(&day, Some(&zone));
    day.map(Some).map_err(|error| thrown(&error))
}

/// `getUserStatistics($user, $currentUser)`: the time of all records and of
/// this month.
fn statistics(profile: &Profile<'_>) -> Result<PhpArray, Throwable> {
    let (services, user) = (profile.services, &profile.user);
    let viewer = services.viewer(&profile.viewer)?;
    let sums = || {
        let zone = DateTimeZone::new(&timezone_of(user)?).map_err(|error| thrown(&error))?;
        let now = DateTimeImmutable::now().set_timezone(&zone);
        let month = Some((start_of_month(&now)?, end_of_month(&now)?));
        let duration = |range: &_| visible_duration(&services.database, range, id(user)?, &viewer);
        Ok::<_, Thrown>(php_array![
            "durationTotal" => duration(&None)?,
            "durationThisMonth" => duration(&month)?,
        ])
    };
    sums().map_err(throwable)
}

/// `indexAction($profile)`: the work of a user in each month.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let profile = Profile::find(services, request, arguments)?;
    deny_access_unless_granted_on(services, "view", &profile.value())?;
    let stats = statistics(&profile)?;
    let first = first_day(services, &profile.user).map_err(throwable)?;
    let viewer = services.viewer(&profile.viewer)?;
    let months = || {
        let dates = DateTimeFactory::for_user(&profile.viewer)?;
        let now = dates.date("now")?;
        // `createStartOfYear()` takes the day into the zone of the viewer.
        let begin = match &first {
            Some(day) => dates.date(&day.format("Y-m-d H:i:s"))?,
            None => start_of_month(&now)?,
        };
        // The chart always has all months of a year.
        let [begin, _] = year_of(&begin)?;
        let query = StatisticQuery {
            unit: Unit::Month,
            begin: &begin,
            end: &end_of_month(&now)?,
            users: &[(id(&profile.user)?, profile.value())],
            project: None,
            viewer: &viewer,
        };
        let statistics = by_user(&services.database, &query)?;
        Ok::<_, Thrown>(statistics.into_iter().next())
    };
    let months = months().map_err(throwable)?;
    let mut parameters = profile.parameters("charts");
    parameters.insert("stats", stats.into());
    parameters.insert("workingSince", first.map_or(Value::Null, DateTime::object));
    parameters.insert("workMonths", months.map_or(Value::Null, Value::from));
    render(services, request, "user/stats.html.twig", parameters)
}

/// `editAction($profile)`.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let profile = Profile::for_form(services, request, arguments, "edit")?;
    let is_super_admin = profile.viewer.is_super_admin();
    let is_granted = |attribute| services.is_granted_on(attribute, &profile.value());
    let options = php_array![
        "include_active_flag" => !profile.is_own,
        "include_supervisor" => is_granted("supervisor")?,
        "include_username" => is_super_admin && !profile.is_own,
        "include_password_reset" => is_granted("roles")?,
        "include_auth" => is_super_admin,
    ];
    let form = profile.form(&EDIT, options)?;
    if is_sent(request, &form)? {
        profile.store()?;
        return profile.saved(&EDIT, Some(profile.next_locale()?));
    }
    profile.show(&EDIT, &form)
}

/// `passwordAction($profile)`.
fn password(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let profile = Profile::for_form(services, request, arguments, "password")?;
    let options = php_array![
        "require_current_password" => profile.is_own,
        "deny_current_password" => profile.is_own,
    ];
    let form = profile.form(&PASSWORD, options)?;
    if is_sent(request, &form)? {
        profile.save()?;
        return profile.saved(&PASSWORD, None);
    }
    profile.show(&PASSWORD, &form)
}

/// `rolesAction($profile)`.
fn roles(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let profile = Profile::for_form(services, request, arguments, "roles")?;
    let form = profile.form(&ROLES, PhpArray::new())?;
    if is_sent(request, &form)? {
        // Super admins cannot take this role from themselves: it could be the
        // only account with it.
        let has_role = || {
            let roles = stored_roles(&profile.user)?;
            Ok::<_, Thrown>(roles.iter().any(|role| role == ROLE_SUPER_ADMIN))
        };
        let is_super_admin = profile.is_own && profile.viewer.is_super_admin();
        if is_super_admin && !has_role().map_err(throwable)? {
            add_role(&profile.user, ROLE_SUPER_ADMIN).map_err(throwable)?;
        }
        profile.store()?;
        return profile.saved(&ROLES, None);
    }
    profile.show(&ROLES, &form)
}

/// The sections with a preference that the signed-in user can change, in the
/// order of the page.
fn sections(user: &Object) -> Result<PhpArray, Thrown> {
    let mut found = Vec::new();
    for preference in items(user, "preferences")? {
        if read(&preference, "enabled")?.is_truthy() {
            let order = to_int(&read(&preference, "order")?);
            found.push((order, read_text(&preference, "section")?));
        }
    }
    // Kimai never calls two orders equal, so PHP decides on their positions.
    zend_sort(&mut found, |(left, _), (right, _)| {
        if left < right {
            Ordering::Less
        } else {
            Ordering::Greater
        }
    });
    let mut sections = PhpArray::new();
    for (_, section) in found {
        sections.insert(section.as_str(), section.as_str().into());
    }
    Ok(sections)
}

/// `PrepareUserEvent($user)`: the user gets all preferences and their fields,
/// but not those for the contract.
pub(super) fn prepare_preferences(services: &Services, user: &Object) -> Result<(), Throwable> {
    let check = |attribute: &str, subject: &Value| {
        let is_granted = services.is_granted_on(attribute, subject);
        is_granted.map_err(|error| Error::logic(error.to_string()))
    };
    let viewer = Value::new_object(signed_in(services)?);
    let menu = MainMenu::new(&viewer, &services.database, &check);
    let menu = menu.map_err(|error| message(error.to_string()))?;
    let is_granted = |attribute: &str, subject: &Value| services.is_granted_on(attribute, subject);
    let rates = is_granted("hourly-rate", &Value::Object(user.clone()))?.into();
    let configuration = &services.configuration;
    let mut added = Vec::new();
    for plugin in plugins() {
        added.extend(plugin.preferences(services, user)?);
    }
    prepare(
        configuration,
        user,
        rates,
        |filter| menu.choices(filter),
        added,
    )
    .map_err(throwable)
}

/// `preferencesAction($profile)`.
fn preferences(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let profile = Profile::find(services, request, arguments)?;
    deny_access_unless_granted_on(services, "preferences", &profile.value())?;
    let has_contract = services.is_granted_on("contract", &profile.value())?;
    prepare_contract(&profile.user, has_contract.into()).map_err(throwable)?;
    prepare_preferences(services, &profile.user)?;

    let form = profile.form(&PREFERENCES, PhpArray::new())?;
    if is_sent(request, &form)? {
        profile.store()?;
        return profile.saved(&PREFERENCES, Some(profile.next_locale()?));
    }
    let sections = sections(&profile.user).map_err(throwable)?;
    profile.show_with(&PREFERENCES, &form, &php_array!["sections" => sections])
}

/// `contractAction($profile)`.
fn contract(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let profile = Profile::for_form(services, request, arguments, "contract")?;
    let model = contract::model(&profile.user).map_err(throwable)?;
    let form = profile.form_for(&CONTRACT, model.clone(), PhpArray::new())?;
    let is_valid = is_sent(request, &form)?;
    // The page has the new kind of contract also when a field is wrong.
    if form.is_submitted() {
        contract::update(&profile.user, &model).map_err(throwable)?;
    }
    if is_valid {
        profile.store()?;
        return profile.saved(&CONTRACT, None);
    }
    profile.show(&CONTRACT, &form)
}

/// `teamsAction($profile)`.
fn teams(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let profile = Profile::for_form(services, request, arguments, "teams")?;
    let memberships = || items(&profile.user, "memberships").map_err(throwable);
    let before = memberships()?;
    let form = profile.form(&TEAMS, PhpArray::new())?;
    if is_sent(request, &form)? {
        let after = memberships()?;
        for member in before {
            if !after.iter().any(|known| Arc::ptr_eq(known, &member)) {
                services.database.remove(&member).map_err(throwable)?;
            }
        }
        profile.store()?;
        return profile.saved(&TEAMS, None);
    }
    profile.show(&TEAMS, &form)
}
