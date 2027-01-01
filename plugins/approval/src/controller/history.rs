//! The working times and the corrections of each user:
//! `Controller/SettingsOvertimeController.php` and a part of
//! `Controller/WeekReportController.php`.

use std::collections::HashMap;
use std::sync::Arc;

use kimai_rs::controller::form_page::{UPDATE_SUCCESS, is_sent};
use kimai_rs::controller::{
    Body, action, flash, locale, number_of, redirect_to_route, render, signed_in, url,
};
use kimai_rs::doctrine::entity::id;
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::error::throwable;
use kimai_rs::repository::find_by_ids;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::{DateTime, date_of};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_form::form_error::FormError;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_translation_contracts::TranslatorInterface as _;

use super::{check_admin, check_lead, property, refuse_other_site, view_of, with_tabs};
use crate::approval::{stored_id, update_days_off, update_durations};
use crate::form::{CORRECTION_FORM, HOURS_FORM, history_fields};
use crate::settings::Settings;
use crate::work::{DAY, DAYS, date, number, string};

const CLASS: &str = "KimaiPlugin\\ApprovalBundle\\Controller\\SettingsOvertimeController";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, body: Body| action(services, CLASS, name, vec![], body);
    Class::new(CLASS)
        .with_method(method("settingsOvertime", corrections))
        .with_method(method("createOvertimeHistory", create_correction))
        .with_method(method("deleteOvertimeHistoryAction", delete_correction))
}

/// One of the two lists.
struct History {
    /// The page with the list.
    route: &'static str,
    /// The page with the form.
    create_route: &'static str,
    form: &'static str,
    table: &'static str,
    /// The column with the date and its name in the template.
    date: [&'static str; 2],
    order: &'static str,
    template: &'static str,
    title: &'static str,
}

const HOURS: History = History {
    route: "approval_bundle_settings_workday",
    create_route: "approval_create_workday_history",
    form: HOURS_FORM,
    table: "kimai2_ext_approval_workday_history",
    date: ["valid_till", "validTill"],
    order: "valid_till DESC, id DESC",
    template: "@Approval/add_workday_history.html.twig",
    title: "title.add_workday_history",
};

const CORRECTIONS: History = History {
    route: "approval_settings_overtime_history",
    create_route: "approval_create_overtime_history",
    form: CORRECTION_FORM,
    table: "kimai2_ext_approval_overtime_history",
    date: ["apply_date", "applyDate"],
    order: "user_id, apply_date DESC, id DESC",
    template: "@Approval/add_overtime_history.html.twig",
    title: "title.add_overtime_history",
};

impl History {
    /// The columns with numbers.
    fn numbers(&self) -> &'static [&'static str] {
        if self.form == HOURS_FORM {
            &DAYS
        } else {
            &["duration"]
        }
    }

    /// `findAll()` with the users.
    fn all(&self, services: &Services) -> Result<PhpArray, Thrown> {
        let sql = format!("SELECT * FROM {} ORDER BY {}", self.table, self.order);
        let rows = services.database.rows(&sql, &PhpArray::new())?;
        let mut ids: Vec<i64> = rows.iter().map(|row| number(row, "user_id")).collect();
        ids.sort_unstable();
        ids.dedup();
        let users = find_by_ids(services.database.manager()?, USER, &ids, &[])?;
        let users = users.into_iter().map(|user| Ok((id(&user)?, user)));
        let users: HashMap<i64, _> = users.collect::<Result<_, Thrown>>()?;
        let [column, name] = self.date;
        let entries = rows.iter().map(|row| {
            let user = users.get(&number(row, "user_id")).cloned();
            let mut entry = php_array![
                "id" => number(row, "id"),
                "user" => user.map_or(Value::Null, Value::Object),
                name => DateTime::object(date(&string(row, column))?),
            ];
            for name in self.numbers() {
                entry.insert(*name, number(row, name).into());
            }
            Ok(entry.into())
        });
        Ok(PhpArray::list(entries.collect::<Result<Vec<_>, Thrown>>()?))
    }

    /// Stores the data of the form.
    fn store(&self, services: &Services, user: i64, values: &Value) -> Result<(), Thrown> {
        let [column, name] = self.date;
        let day = date_of(&property(values, name)).map(|day| day.format(DAY));
        let mut columns = vec!["user_id", column];
        columns.extend(self.numbers());
        let numbers = self.numbers().iter().map(|name| property(values, name));
        let first = [user.into(), day.map_or(Value::Null, Value::from)];
        let stored = PhpArray::list(first.into_iter().chain(numbers));
        let places = vec!["?"; columns.len()].join(", ");
        let columns = columns.join(", ");
        let sql = format!("INSERT INTO {} ({columns}) VALUES ({places})", self.table);
        services.database.execute(&sql, &stored).map(drop)
    }

    /// The form with a new entry.
    fn create(&self, services: &Services, request: &RequestHandle) -> Result<Response, Throwable> {
        check_admin(services)?;
        let names = history_fields(self.form);
        let values: PhpArray = names.iter().map(|name| (*name, Value::Null)).collect();
        let values = StdClass::object(values);
        let action = url(services, self.create_route, PhpArray::new())?;
        let options = php_array!["action" => action, "method" => "POST"];
        let factory = services.form_factory(request, &signed_in(services)?)?;
        let form = factory.create(self.form, values.clone(), options);
        let form = form.map_err(throwable)?;
        if is_sent(request, &form)? && is_complete(request, &form, &values, &names)? {
            let user = property(&values, "user");
            let id = stored_id(&user).map_err(throwable)?.unwrap_or_default();
            self.store(services, id, &values).map_err(throwable)?;
            if let (HOURS_FORM, Some(user)) = (self.form, user.as_object()) {
                let user = User::from_entity(user).map_err(throwable)?;
                update(services, &user).map_err(throwable)?;
            }
            flash(request, "success", UPDATE_SUCCESS)?;
            return redirect_to_route(services, request, self.route);
        }
        let parameters = php_array!["title" => self.title, "form" => view_of(&form)?];
        render(services, request, self.template, parameters)
    }

    /// Deletes the entry of the address.
    fn delete(&self, services: &Services, request: &RequestHandle) -> Result<Response, Throwable> {
        check_admin(services)?;
        refuse_other_site(request)?;
        let entry = request.with(|request| number_of(request.query(), "entryId"))?;
        let database = &services.database;
        let sql = format!("SELECT * FROM {} WHERE id = ?", self.table);
        let rows = database.rows(&sql, &php_array![entry]).map_err(throwable)?;
        if let Some(row) = rows.first() {
            let sql = format!("DELETE FROM {} WHERE id = ?", self.table);
            let deleted = database.execute(&sql, &php_array![entry]);
            deleted.map_err(throwable)?;
            if self.form == HOURS_FORM {
                let user = super::user_of(services, number(row, "user_id"))?;
                update(services, &user).map_err(throwable)?;
            }
        }
        redirect_to_route(services, request, self.route)
    }
}

/// Calculates the stored times of a user again.
fn update(services: &Services, user: &User) -> Result<(), Thrown> {
    let database = &services.database;
    update_days_off(database, &Settings::load(database)?, user)?;
    update_durations(database, user)
}

/// Each field must have a value. The original fails if one is empty.
fn is_complete(
    request: &RequestHandle,
    form: &FormRef,
    values: &Value,
    names: &[&str],
) -> Result<bool, Throwable> {
    let mut is_complete = true;
    for name in names {
        if property(values, name).is_null() {
            let translator = RequestTranslator::new(locale(request));
            let text = b"This value should not be blank.";
            let text = translator.trans(Some(text), &PhpArray::new(), Some("validators"), None);
            let text = text.map_err(throwable)?.to_string_lossy().into_owned();
            let field = form.get(name).map_err(throwable)?;
            let added = field.add_error(FormError::message(text));
            added.map_err(throwable)?;
            is_complete = false;
        }
    }
    Ok(is_complete)
}

/// `settingsWorkdayHistory()`.
pub(super) fn hours(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check_admin(services)?;
    let settings = Settings::load(&services.database).map_err(throwable)?;
    let parameters = php_array![
        "current_tab" => "settings_workday_history",
        "workdayHistory" => HOURS.all(services).map_err(throwable)?,
    ];
    let parameters = with_tabs(services, &settings, parameters)?;
    let template = "@Approval/settings_workday_history.html.twig";
    render(services, request, template, parameters)
}

/// `createWorkdayHistory()`.
pub(super) fn create_hours(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    HOURS.create(services, request)
}

/// `deleteWorkdayHistoryAction()`.
pub(super) fn delete_hours(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    HOURS.delete(services, request)
}

/// `settingsOvertime()`.
fn corrections(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    check_lead(services)?;
    let settings = Settings::load(&services.database).map_err(throwable)?;
    if !settings.shows_overtime() {
        return redirect_to_route(services, request, crate::ROUTE);
    }
    let parameters = php_array![
        "current_tab" => "settings_overtime_history",
        "overtimeHistory" => CORRECTIONS.all(services).map_err(throwable)?,
    ];
    let parameters = with_tabs(services, &settings, parameters)?;
    let template = "@Approval/settings_overtime_history.html.twig";
    render(services, request, template, parameters)
}

/// `createOvertimeHistory()`.
fn create_correction(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    CORRECTIONS.create(services, request)
}

/// `deleteOvertimeHistoryAction()`.
fn delete_correction(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    CORRECTIONS.delete(services, request)
}
