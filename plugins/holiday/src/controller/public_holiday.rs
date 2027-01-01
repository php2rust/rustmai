//! `Controller/PublicHolidayController.php`.

use std::sync::Arc;

use kimai_rs::controller::form_page::is_sent;
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::absence_form::day;
use super::{id, numbers, year};
use crate::access::not_found;
use crate::form::{GROUP_FORM, HOLIDAY_FORM, IMPORT_FORM, empty, property};
use crate::importer::{CUSTOM, Importer, Source};
use crate::model::{Group, Holiday, current_year, date_value, today, year_of};
use crate::page::{After, Page, RELOAD, Target, form_view, setup};
use crate::store::Store;

const CLASS: &str = "KimaiPlugin\\HolidayBundle\\Controller\\PublicHolidayController";
const PERMISSION: &str = "edit_public_holidays";
const ROUTE: &str = "holiday_public_holidays";
pub(crate) const TOKEN: &str = "holiday_public_holiday";
const HELP: &str =
    "https://github.com/shrippen/kimai-holiday-bundle/blob/main/README.md#public-holidays";
const UNPROCESSABLE: i64 = 422;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, parameters: &[&str], body| numbers(services, CLASS, name, parameters, body);
    Class::new(CLASS)
        .with_method(method("index", &["year"], index))
        .with_method(method("createGroup", &[], create_group))
        .with_method(method("editGroup", &["id"], edit_group))
        .with_method(method("deleteGroup", &["id"], delete_group))
        .with_method(method("syncGroup", &["id"], sync))
        .with_method(method("import", &["id"], import))
        .with_method(method("createHoliday", &["id"], create_holiday))
        .with_method(method("editHoliday", &["id"], edit_holiday))
        .with_method(method("deleteHoliday", &["id"], delete_holiday))
}

fn find_group(services: &Services, id: i64) -> Result<Group, Throwable> {
    let group = Store(&services.database).group(id).map_err(throwable)?;
    group.ok_or_else(|| not_found("Group not found"))
}

fn find_holiday(services: &Services, id: i64) -> Result<Holiday, Throwable> {
    let holiday = Store(&services.database).holiday(id).map_err(throwable)?;
    holiday.ok_or_else(|| not_found("Public holiday not found"))
}

/// The list of a year.
fn list(year: i64, group: i64) -> Target {
    Target::new(ROUTE, php_array!["year" => year, "group" => group])
}

fn values(items: impl IntoIterator<Item = Value>) -> PhpArray {
    PhpArray::list(items)
}

/// `index($year)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, PERMISSION)?;
    let (store, year) = (page.store(), year(arguments));
    let groups = store.groups().map_err(throwable)?;
    let wanted = page.number("group")?;
    let group = groups.iter().find(|group| group.id == wanted);
    let group = group.or_else(|| groups.first());
    let mut holidays = Vec::new();
    if let Some(group) = group {
        for holiday in store.holidays_of_year(group.id, year).map_err(throwable)? {
            holidays.push(holiday.value().map_err(throwable)?);
        }
    }
    let id = group.map_or(Value::Null, |group| group.id.into());
    let link = |year: i64| page.url(ROUTE, php_array!["year" => year, "group" => id.clone()]);
    let today = current_year();
    let group = group.map_or(Value::Null, Group::value);
    let title = page.trans(
        "holiday.page.public_holidays",
        &php_array!["%year%" => year],
    )?;
    let payload = php_array!["group" => group.clone(), "year" => year];
    let setup = PageSetup::new(title)
        .with_entity_actions(ROUTE, "index", payload)
        .with_help(HELP);
    let parameters = php_array![
        "page_setup" => setup.value(),
        "year" => year,
        "groups" => values(groups.iter().map(Group::value)),
        "group" => group,
        "holidays" => values(holidays),
        "period" => php_array![
            "prev" => link(year - 1)?,
            "next" => link(year + 1)?,
            "today" => if year == today { Value::Null } else { link(today)? },
        ],
    ];
    page.render("public_holiday/index", parameters)
}

/// The texts around a form.
struct Dialog<'a> {
    title: &'static str,
    /// The name of the group.
    context: Option<&'a str>,
    submit: &'static str,
    back: Target,
}

impl<'a> Dialog<'a> {
    const fn new(title: &'static str, context: Option<&'a str>, back: Target) -> Self {
        Self {
            title,
            context,
            submit: "action.save",
            back,
        }
    }

    /// `renderModalForm()`.
    fn show(self, page: &Page<'_>, form: &FormRef) -> Result<Response, Throwable> {
        let mut title = page.text(self.title)?;
        if let Some(context) = self.context {
            title = format!("{title} · {context}");
        }
        let parameters = php_array![
            "page_setup" => setup(self.title, HELP),
            "form" => form_view(form)?,
            "title" => title,
            "back" => page.url(self.back.route, self.back.values)?,
            "submit" => self.submit,
        ];
        page.render("public_holiday/form", parameters)
    }
}

fn group_form(page: &Page<'_>, group: &Group, action: Value) -> Result<FormRef, Throwable> {
    let or_null = |text: &Option<String>| text.as_deref().map_or(Value::Null, Value::from);
    let data = StdClass::object(php_array![
        "name" => group.name.as_str(),
        "country" => or_null(&group.country),
        "region" => or_null(&group.region),
    ]);
    page.form(GROUP_FORM, data, action)
}

/// Stores the group of a valid form.
fn save_group(page: &Page<'_>, group: &mut Group, form: &FormRef) -> Result<(), Throwable> {
    let data = form.get_data().map_err(throwable)?;
    group.name = text(&property(&data, "name")).unwrap_or_default();
    group.country = text(&property(&data, "country"));
    group.region = text(&property(&data, "region"));
    page.store().save_group(group).map_err(throwable)
}

/// `createGroup()`.
fn create_group(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, PERMISSION)?;
    let mut group = Group::default();
    let action = page.url("holiday_public_holiday_group_create", PhpArray::new())?;
    let form = group_form(&page, &group, action)?;
    if is_sent(request, &form)? {
        save_group(&page, &mut group, &form)?;
        let target = Target::new(ROUTE, php_array!["group" => group.id]);
        return page.done(target, After::Open);
    }
    let back = Target::new(ROUTE, PhpArray::new());
    Dialog::new("holiday.public_holiday.create_group", None, back).show(&page, &form)
}

/// `editGroup($group)`.
fn edit_group(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let mut group = find_group(services, id(arguments))?;
    let page = Page::new(services, request, PERMISSION)?;
    let year = page.year()?;
    let action = php_array!["id" => group.id, "year" => year];
    let action = page.url("holiday_public_holiday_group_edit", action)?;
    let form = group_form(&page, &group, action)?;
    let back = list(year, group.id);
    if is_sent(request, &form)? {
        save_group(&page, &mut group, &form)?;
        return page.done(back, After::Open);
    }
    Dialog::new("holiday.public_holiday.edit_group", None, back).show(&page, &form)
}

fn holiday_form(page: &Page<'_>, holiday: &Holiday, action: Value) -> Result<FormRef, Throwable> {
    let data = StdClass::object(php_array![
        "date" => date_value(&holiday.date).map_err(throwable)?,
        "name" => holiday.name.as_str(),
        "halfDay" => holiday.is_half_day,
    ]);
    page.form(HOLIDAY_FORM, data, action)
}

/// Stores the public holiday of a valid form, and opens its year.
fn save_holiday(
    page: &Page<'_>,
    mut holiday: Holiday,
    form: &FormRef,
) -> Result<Response, Throwable> {
    let data = form.get_data().map_err(throwable)?;
    holiday.date = day(&data, "date").unwrap_or(holiday.date);
    holiday.name = text(&property(&data, "name")).unwrap_or_default();
    holiday.is_half_day = property(&data, "halfDay").is_truthy();
    page.store().save_holiday(&holiday).map_err(throwable)?;
    page.done(list(year_of(&holiday.date), holiday.group), After::Open)
}

/// `createHoliday($group)`.
fn create_holiday(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let group = find_group(services, id(arguments))?;
    let page = Page::new(services, request, PERMISSION)?;
    let year = page.year()?;
    let holiday = Holiday {
        id: 0,
        group: group.id,
        date: if year == current_year() {
            today()
        } else {
            format!("{year}-01-01")
        },
        name: String::new(),
        is_half_day: false,
    };
    let action = php_array!["id" => group.id, "year" => year];
    let action = page.url("holiday_public_holiday_create", action)?;
    let form = holiday_form(&page, &holiday, action)?;
    if is_sent(request, &form)? {
        return save_holiday(&page, holiday, &form);
    }
    let back = list(year, group.id);
    let title = "holiday.public_holiday.create";
    Dialog::new(title, Some(&group.name), back).show(&page, &form)
}

/// `editHoliday($holiday)`.
fn edit_holiday(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let holiday = find_holiday(services, id(arguments))?;
    let page = Page::new(services, request, PERMISSION)?;
    let action = php_array!["id" => holiday.id];
    let action = page.url("holiday_public_holiday_edit", action)?;
    let form = holiday_form(&page, &holiday, action)?;
    let back = list(year_of(&holiday.date), holiday.group);
    let group = find_group(services, holiday.group)?;
    if is_sent(request, &form)? {
        return save_holiday(&page, holiday, &form);
    }
    let title = "holiday.public_holiday.edit";
    Dialog::new(title, Some(&group.name), back).show(&page, &form)
}

/// `import($group)`.
fn import(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let group = find_group(services, id(arguments))?;
    let page = Page::new(services, request, PERMISSION)?;
    let year = page.year()?;
    let action = php_array!["id" => group.id, "year" => year];
    let action = page.url("holiday_public_holiday_import", action)?;
    let form = page.form(IMPORT_FORM, empty(&["source", "customUrl", "year"]), action)?;
    if is_sent(request, &form)? {
        let data = form.get_data().map_err(throwable)?;
        let source = text(&property(&data, "source")).unwrap_or_default();
        let address = text(&property(&data, "customUrl")).unwrap_or_default();
        let from = to_int(&property(&data, "year"));
        let source = if source == CUSTOM {
            Source::Address(&address)
        } else {
            Source::Catalog(&source)
        };
        match Importer(page.store()).import(&group, from, &source) {
            Ok(count) => {
                let count = i64::try_from(count).unwrap_or(i64::MAX);
                let values = php_array!["%count%" => count, "%year%" => from];
                page.flash_result(&page.trans("holiday.import_success", &values)?)?;
                return page.done(list(from, group.id), After::Open);
            }
            Err(problem) => {
                let key = problem.key()?;
                let field = (key == "holiday.error.ics_invalid_url").then_some("customUrl");
                page.add_error(&form, field, key)?;
            }
        }
    }
    let title = "holiday.public_holiday.import";
    let dialog = Dialog::new(title, Some(&group.name), list(year, group.id));
    Dialog {
        submit: "import",
        ..dialog
    }
    .show(&page, &form)
}

/// `syncGroup($group)`.
fn sync(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let group = find_group(services, id(arguments))?;
    let page = Page::new(services, request, PERMISSION)?;
    page.check_token(TOKEN)?;
    let target = list(page.year()?, group.id);
    match Importer(page.store()).sync(&group) {
        Ok(count) => {
            let count = i64::try_from(count).unwrap_or(i64::MAX);
            let message = page.trans("holiday.sync_success", &php_array!["%count%" => count])?;
            page.success(&message, None, target)
        }
        Err(problem) => {
            let message = page.message(problem.key()?)?;
            page.answer(&message, None, target, UNPROCESSABLE)
        }
    }
}

/// `renderDelete()`.
fn show_delete(
    page: &Page<'_>,
    action: Value,
    subject: Value,
    message: &str,
    back: Target,
) -> Result<Response, Throwable> {
    let form = page.plain_form(TOKEN, action, RELOAD)?;
    let parameters = php_array![
        "page_setup" => setup("holiday.menu.public_holidays", HELP),
        "form" => form_view(&form)?,
        "subject" => subject,
        "message" => message,
        "back" => page.url(back.route, back.values)?,
    ];
    page.render("public_holiday/delete", parameters)
}

/// `deleteHoliday($holiday)`.
fn delete_holiday(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let holiday = find_holiday(services, id(arguments))?;
    let page = Page::new(services, request, PERMISSION)?;
    let back = list(year_of(&holiday.date), holiday.group);
    if page.is_post() {
        page.check_token(TOKEN)?;
        let store = page.store();
        store.delete_holiday(holiday.id).map_err(throwable)?;
        page.flash_success("action.delete.success")?;
        return page.done(back, After::Stay);
    }
    let action = php_array!["id" => holiday.id];
    let action = page.url("holiday_public_holiday_delete", action)?;
    let subject = holiday.value().map_err(throwable)?;
    let message = "holiday.public_holiday.delete_message";
    show_delete(&page, action, subject, message, back)
}

/// `deleteGroup($group)`.
fn delete_group(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let group = find_group(services, id(arguments))?;
    let page = Page::new(services, request, PERMISSION)?;
    if page.is_post() {
        page.check_token(TOKEN)?;
        page.store().delete_group(group.id).map_err(throwable)?;
        page.flash_success("action.delete.success")?;
        return page.done(Target::new(ROUTE, PhpArray::new()), After::Open);
    }
    let action = php_array!["id" => group.id];
    let action = page.url("holiday_public_holiday_group_delete", action)?;
    let back = Target::new(ROUTE, php_array!["group" => group.id]);
    let message = "holiday.public_holiday.delete_group_message";
    show_delete(&page, action, group.value(), message, back)
}
