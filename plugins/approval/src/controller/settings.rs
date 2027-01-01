//! The settings of `Controller/WeekReportController.php`.

use std::sync::Arc;

use kimai_rs::controller::form_page::{UPDATE_SUCCESS, is_sent};
use kimai_rs::controller::{flash, render, signed_in};
use kimai_rs::doctrine::entity::text;
use kimai_rs::doctrine::mapping::CUSTOMER;
use kimai_rs::error::throwable;
use kimai_rs::repository::configuration;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

use super::{check_admin, property, view_of, with_tabs};
use crate::approval::stored_id;
use crate::form::{SETTINGS, SETTINGS_FORM};
use crate::people;
use crate::settings::{
    FREE_DAYS_CUSTOMER, HIDE_APPROVED, INCLUDE_ADMIN, LINK_URL, OVERTIME, SELF_APPROVE, Settings,
    WORKFLOW_START,
};

/// The data of the form.
fn values(services: &Services, settings: &Settings) -> Result<Value, Thrown> {
    let mut values = PhpArray::new();
    for (name, key) in SETTINGS {
        let value = match key {
            FREE_DAYS_CUSTOMER => {
                let id: i64 = settings.text(key).parse().unwrap_or(0);
                let customer = run_now(services.database.manager()?.find(CUSTOMER, id.into()))?;
                customer.map_or(Value::Null, Value::Object)
            }
            LINK_URL => settings.text(key).into(),
            WORKFLOW_START => match settings.text(key) {
                "" => "2000-01-01".into(),
                start => start.into(),
            },
            OVERTIME => settings.is_filled(key).into(),
            _ => {
                let is_off = [INCLUDE_ADMIN, SELF_APPROVE, HIDE_APPROVED].contains(&key);
                settings.is_on(key, !is_off).into()
            }
        };
        values.insert(name, value);
    }
    Ok(StdClass::object(values))
}

/// Stores the data of the form. An empty text stays as a setting without a
/// value.
fn store(services: &Services, values: &Value) -> Result<(), Thrown> {
    let manager = services.database.manager()?;
    for (name, key) in SETTINGS {
        let value = match property(values, name) {
            Value::Null if key == FREE_DAYS_CUSTOMER => "".into(),
            value if key == FREE_DAYS_CUSTOMER => {
                let id = stored_id(&value)?.unwrap_or_default();
                id.to_string().into()
            }
            value @ Value::Bool(_) => value,
            value => text(&value).map_or(Value::Null, Value::from),
        };
        if value.is_null() {
            let sql = "INSERT INTO kimai2_configuration (name, value) VALUES (?, NULL) \
                       ON DUPLICATE KEY UPDATE value = NULL";
            services.database.execute(sql, &php_array![key])?;
        } else {
            configuration::save(manager, &[(key, value)])?;
        }
    }
    Ok(())
}

/// `settings()`. The original also stores data that are not valid.
pub(super) fn page(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check_admin(services)?;
    let database = &services.database;
    let settings = Settings::load(database).map_err(throwable)?;
    let values = values(services, &settings).map_err(throwable)?;
    let factory = services.form_factory(request, &signed_in(services)?)?;
    let form = factory.create(SETTINGS_FORM, values.clone(), PhpArray::new());
    let form = form.map_err(throwable)?;
    if is_sent(request, &form)? {
        store(services, &values).map_err(throwable)?;
        flash(request, "success", UPDATE_SUCCESS)?;
    }
    let settings = Settings::load(database).map_err(throwable)?;
    let users = people::with_weeks(services, &settings, true)?;
    let parameters = php_array![
        "current_tab" => "settings",
        "form" => view_of(&form)?,
        "warningNoUsers" => users.is_empty(),
    ];
    let parameters = with_tabs(services, &settings, parameters)?;
    render(
        services,
        request,
        "@Approval/settings.html.twig",
        parameters,
    )
}
