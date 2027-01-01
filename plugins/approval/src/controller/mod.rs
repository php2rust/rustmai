//! `Controller/`: the pages.

mod approval;
mod history;
mod overtime;
mod settings;
mod to_approve;
mod week;

use std::sync::Arc;

use kimai_rs::controller::{deny_access_unless_granted, signed_in};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::error::throwable;
use kimai_rs::repository::find_by_ids;
use kimai_rs::services::Services;
use kimai_rs::user::{ROLE_SUPER_ADMIN, User};
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use crate::people::{self, Scope};
use crate::settings::Settings;

pub(crate) fn classes(services: &Arc<Services>) -> Vec<Class> {
    vec![
        approval::class(services),
        week::class(services),
        overtime::class(services),
        overtime::all_class(services),
        history::class(services),
    ]
}

/// A link that changes something has no token, so another website could open
/// it. The original has no such check.
fn refuse_other_site(request: &RequestHandle) -> Result<(), Throwable> {
    let site = request.with(|request| request.headers().get("Sec-Fetch-Site", None));
    if site.is_some_and(|site| site.to_string_lossy() == "cross-site") {
        let message = HttpArgs::message("The request comes from another website.");
        return Err(throwable(HttpException::access_denied(message)));
    }
    Ok(())
}

/// The user of the address.
fn user_of(services: &Services, user: i64) -> Result<User, Throwable> {
    let user = people::find(services, user).map_err(throwable)?;
    let user = user.ok_or_else(|| not_found("The user does not exist."))?;
    User::from_entity(&user).map_err(throwable)
}

fn not_found(message: &str) -> Throwable {
    throwable(HttpException::not_found(HttpArgs::message(message)))
}

/// The pages that change the settings and the history are in the menu of a
/// super administrator only. The original does not check that.
fn check_admin(services: &Services) -> Result<(), Throwable> {
    deny_access_unless_granted(services, ROLE_SUPER_ADMIN)
}

/// The user must see the weeks of a team or of all users.
fn check_lead(services: &Services) -> Result<(), Throwable> {
    if Scope::of(services)? == Scope::Own {
        deny_access_unless_granted(services, crate::VIEW_TEAM)?;
    }
    Ok(())
}

/// `getDefaultTemplateParams()` with the values of a page.
fn with_tabs(
    services: &Services,
    settings: &Settings,
    mut parameters: PhpArray,
) -> Result<PhpArray, Throwable> {
    let is_admin = services.is_granted(ROLE_SUPER_ADMIN)?;
    let shows_overtime = settings.shows_overtime();
    for (name, value) in [
        ("showToApproveTab", Scope::of(services)? != Scope::Own),
        ("showSettings", is_admin),
        ("showSettingsWorkdays", is_admin && shows_overtime),
        ("showOvertime", shows_overtime),
    ] {
        parameters.insert(name, value.into());
    }
    Ok(parameters)
}

/// The entities of these users in the same order.
fn entities(services: &Services, users: &[User]) -> Result<Vec<Value>, Thrown> {
    let ids: Vec<i64> = users.iter().map(User::id).collect();
    let found = find_by_ids(services.database.manager()?, USER, &ids, &[])?;
    let mut entities = Vec::new();
    for id in ids {
        for user in &found {
            if kimai_rs::doctrine::entity::id(user)? == id {
                entities.push(Value::Object(user.clone()));
            }
        }
    }
    Ok(entities)
}

/// `createFormForGetRequest($type, $values, $options)` with the query of the
/// address.
fn sent_form(
    services: &Services,
    request: &RequestHandle,
    class: &str,
    values: &Value,
    options: PhpArray,
) -> Result<FormRef, Throwable> {
    let factory = services.form_factory(request, &signed_in(services)?)?;
    let form = factory.create_named("", class, values.clone(), options);
    let form = form.map_err(throwable)?;
    let query = request.with(|request| request.query().all().clone());
    form.submit(query.into(), false).map_err(throwable)?;
    Ok(form)
}

/// A property of the data of a form.
fn property(values: &Value, name: &str) -> Value {
    let values = values.as_object().map(|values| values.properties());
    let value = values.and_then(|values| values.get(&Key::from(name)).cloned());
    value.unwrap_or_default()
}

/// `createView()`.
fn view_of(form: &FormRef) -> Result<Value, Throwable> {
    Ok(view_object(&form.create_view(None).map_err(throwable)?))
}
