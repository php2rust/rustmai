//! A port of [`QuickRestartBundle`](https://github.com/ChillCode/QuickRestartBundle).
//!
//! A page with one large button, which stops the active record or starts the
//! last one again.

use std::sync::Arc;

use kimai_rs::controller::entity_pages::signed_in;
use kimai_rs::controller::{action, deny_access_unless_granted, render};
use kimai_rs::doctrine::mapping::TIMESHEET;
use kimai_rs::error::throwable;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Thrown, Value, php_array};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query::context::HYDRATE_OBJECT;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use twig::Error;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

const CLASS: &str = "KimaiPlugin\\QuickRestartBundle\\Controller\\QuickStartController";
const ROUTE: &str = "quick_start";

/// The active record of a user, or the one that stopped last.
fn newest(manager: &EntityManager, user: i64, is_active: bool) -> Result<Value, Thrown> {
    let mut builder = manager.create_query_builder();
    let condition = if is_active {
        "t.end IS NULL"
    } else {
        builder.add_order_by("t.end", Some("DESC".into()))?;
        "t.end IS NOT NULL"
    };
    builder
        .select(vec!["t".into()])?
        .from(TIMESHEET, "t", None)?
        .and_where(vec!["t.user = :user".into()])?
        .and_where(vec![condition.into()])?
        .set_parameter("user", user, None)
        .set_max_results(Some(1))?;
    let query = builder.get_query()?;
    run_now(query.get_one_or_null_result(Some(HYDRATE_OBJECT)))
}

/// `index($repository)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    let user = signed_in(services)?.id();
    let manager = services.database.manager().map_err(throwable)?;
    let active = newest(manager, user, true).map_err(throwable)?;
    let last = if active.is_null() {
        newest(manager, user, false).map_err(throwable)?
    } else {
        Value::Null
    };
    let parameters = php_array!["activeTimesheet" => active, "lastTimesheet" => last];
    render(
        services,
        request,
        "@QuickRestart/quick_start.html.twig",
        parameters,
    )
}

/// The plugin.
pub struct QuickRestart;

impl Plugin for QuickRestart {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "QuickRestartBundle",
            name: "QuickRestart",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        let action = action(services, CLASS, "index", vec![], index);
        vec![Class::new(CLASS).with_method(action)]
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn change_menu(&self, menu: &mut MainMenu, _: Checker<'_, Error>) -> Result<(), Error> {
        let page = MenuItem::page("quickRestartBundle", "Quick Restart", ROUTE, "fas fa-play");
        menu.main.push(page);
        Ok(())
    }
}
