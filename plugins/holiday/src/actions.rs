//! `EventSubscriber/Actions/`: the buttons of the pages and of the rows.

use kimai_rs::date_time_factory::utc_date;
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::{exception, throwable};
use kimai_rs::format::month_and_year;
use kimai_rs::page_actions::{Actions, Buttons};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_translation_contracts::TranslatorInterface as _;
use twig::Error;

use crate::access::Access;
use crate::controller::{DECISION_TOKEN, HOLIDAY_TOKEN};
use crate::locks::id_of;
use crate::model::{Status, current_year};
use crate::store::Store;

const ABSENCE: &str = "absence";
const MENU: &str = "holiday";

/// Adds the buttons for a page or a row of the plugin.
pub(crate) fn change(buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
    match buttons.name {
        "holiday_absence_calendar" => calendar_page(buttons, actions),
        "holiday_absences" => absence_page(buttons, actions),
        "holiday_absence" => absence_row(buttons, actions),
        "contract_links" => contract_links(buttons, actions),
        "contract_month" => contract_month(buttons, actions),
        "holiday_public_holidays" => holiday_page(buttons, actions),
        _ => Ok(()),
    }
}

fn field(value: &PhpArray, name: &str) -> Value {
    value.get(&Key::from(name)).cloned().unwrap_or_default()
}

/// The year of the page.
fn year(buttons: &Buttons<'_>) -> i64 {
    match field(buttons.payload, "year") {
        Value::Null => current_year(),
        year => to_int(&year),
    }
}

/// A link with a title of the plugin.
fn link(url: Value, title: &str) -> PhpArray {
    php_array!["url" => url, "title" => title, "translation_domain" => "messages"]
}

/// The same for a page that opens in a dialog.
fn dialog(url: Value, title: &str) -> PhpArray {
    php_array![
        "url" => url,
        "class" => "modal-ajax-form",
        "title" => title,
        "translation_domain" => "messages",
    ]
}

/// The user for the address of a page: nothing for the signed-in user.
fn user_parameter(buttons: &Buttons<'_>, user: i64) -> Value {
    if buttons.context.user_id == Some(user) {
        Value::Null
    } else {
        user.into()
    }
}

/// What a script sends when the user presses the button.
fn post(services: &Services, url: Value, token: &str) -> Result<PhpArray, Error> {
    let token = services.csrf_tokens.get_token(token);
    let token = token.map_err(|error| exception(&throwable(error)))?;
    Ok(php_array!["data-kpu-post" => url, "data-kpu-token" => token.get_value()])
}

/// `AbsenceCalendarPageSubscriber`.
fn calendar_page(buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
    let context = buttons.context;
    if context.can(ABSENCE)? {
        let url = context.path("holiday_absence", php_array!["year" => year(buttons)])?;
        actions.add(MENU, link(url, "holiday.menu.absence"));
    }
    Ok(())
}

/// `AbsencePageSubscriber`.
fn absence_page(buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
    let (context, year) = (buttons.context, year(buttons));
    let user = user_parameter(buttons, to_int(&field(buttons.payload, "user")));
    if field(buttons.payload, "can_create").is_truthy() {
        let values = php_array!["user" => user.clone()];
        actions.add_create(context.path("holiday_absence_create", values)?);
    }
    let values = php_array!["user" => user, "year" => year];
    if field(buttons.payload, "can_ics").is_truthy() {
        let url = context.path("holiday_absence_ics", values.clone())?;
        actions.add("link", dialog(url, "holiday.absence.ics.title"));
    }
    actions.add_quick_export(context.path("holiday_absence_export", values)?);
    if context.can(ABSENCE)? {
        let url = context.path("holiday_absence_calendar", php_array!["year" => year])?;
        actions.add("calendar", link(url, "holiday.menu.absence_calendar"));
    }
    Ok(())
}

/// `AbsenceRowSubscriber`.
fn absence_row(buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
    let (context, payload) = (buttons.context, buttons.payload);
    let absence = payload
        .get(&Key::from("absence"))
        .and_then(Value::as_object);
    let id = absence.and_then(|absence| absence.properties().get(&Key::from("id")).map(to_int));
    let (Some(id), Some(services)) = (id, context.database.services()) else {
        return Ok(());
    };
    let Some(absence) = Store(context.database).absence(id)? else {
        return Ok(());
    };
    let refused = |error| exception(&error);
    let access = Access::new(&services).map_err(refused)?;
    let row = || php_array!["id" => id];
    if access.can_edit(absence.user).map_err(refused)? {
        let url = context.path("holiday_absence_edit", row())?;
        actions.add("edit", context.edit(url));
    }
    if absence.status == Status::Requested && access.can_approve(absence.user).map_err(refused)? {
        for (name, title, route) in [
            ("success", "approve", "holiday_absence_bulk_approve"),
            ("rejected", "reject", "holiday_absence_bulk_reject"),
        ] {
            let url = context.path(route, PhpArray::new())?;
            let mut attributes = post(&services, url, DECISION_TOKEN)?;
            attributes.insert("data-kpu-ids", id.to_string().into());
            let action = php_array!["url" => "#", "title" => title, "attr" => attributes];
            actions.add(name, action);
        }
    }
    if access.can_delete(&absence).map_err(refused)? {
        actions.add_delete(context.path("holiday_absence_delete", row())?);
    }
    Ok(())
}

/// `ContractLinksSubscriber`: a menu in the page with the working times.
fn contract_links(buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
    let (context, payload) = (buttons.context, buttons.payload);
    let Some(user) = payload.get(&Key::from("user")) else {
        return Ok(());
    };
    let user = user_parameter(buttons, id_of(user)?);
    let date = match field(payload, "year") {
        Value::Object(year) => match year.call_method("getYear", &[]) {
            Some(date) => date_of(&date?),
            None => date_of(&Value::Object(year)),
        },
        _ => None,
    };
    let date: Option<DateTimeImmutable> = date;
    let year = date.and_then(|date| date.format("Y").parse().ok());
    let year: i64 = year.unwrap_or_else(current_year);
    if context.can(ABSENCE)? {
        let values = php_array!["year" => year, "user" => user.clone()];
        let url = context.path("holiday_absence", values)?;
        let action = php_array!["url" => url, "title" => "holiday.menu.absence"];
        actions.add_to_submenu(MENU, "holiday_absence", action);
    }
    if context.can("create_booking_contract")? {
        let url = context.path("holiday_booking_create", php_array!["user" => user.clone()])?;
        let action = php_array!["url" => url, "title" => "holiday.booking.create"];
        actions.add_to_submenu(MENU, "holiday_booking", action);
    }
    if context.can("view_booking_contract")? {
        let locale = match (context.locale, context.database.services()) {
            (Some(locale), _) => locale.to_owned(),
            (None, Some(services)) => {
                let access = Access::new(&services).map_err(|error| exception(&error))?;
                access.user.locale().to_owned()
            }
            _ => context.texts.to_owned(),
        };
        let texts = RequestTranslator::new(locale.clone());
        for month in 1..=12 {
            let first = utc_date(&format!("{year:04}-{month:02}-01"))?;
            let label = php_array!["%month%" => month_and_year(&locale, &first)?];
            let title = texts.trans(Some(b"holiday.pdf_month"), &label, Some("messages"), None)?;
            let values = php_array!["year" => year, "month" => month, "user" => user.clone()];
            let action = php_array![
                "url" => context.path("holiday_month_pdf", values)?,
                "title" => title,
                "target" => "_blank",
            ];
            actions.add_to_submenu(MENU, &format!("holiday_pdf_{month}"), action);
        }
    }
    if let Some(menu) = actions.get(MENU).and_then(Value::as_array) {
        let mut menu = menu.clone();
        menu.insert("title", "holiday.menu.absence".into());
        actions.replace(MENU, menu);
    }
    Ok(())
}

/// `ContractMonthSubscriber`.
fn contract_month(buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
    let context = buttons.context;
    let month = field(buttons.payload, "month");
    let Some(month) = month.as_object() else {
        return Ok(());
    };
    let call = |method| month.call_method(method, &[]).transpose();
    let user = call("getUser")?.unwrap_or_default();
    let date = call("getMonth")?.as_ref().and_then(date_of);
    let Some(date) = date else {
        return Ok(());
    };
    let user = id_of(&user)?;
    let number = |format| date.format(format).parse::<i64>().unwrap_or_default();
    let (year, month) = (number("Y"), number("n"));
    let locks = Store(context.database).locks(user, year)?;
    let is_locked = locks.get(&month).copied().unwrap_or_default();
    let (name, permission) = if is_locked {
        ("unlock", "unlock_times_contract")
    } else {
        ("lock", "approve_times_contract")
    };
    if context.can(permission)? {
        let values = php_array!["year" => year, "month" => month, "user" => user];
        let url = context.path(&format!("holiday_month_{name}"), values)?;
        let action = dialog(url, &format!("holiday.month_lock.{name}"));
        actions.add(&format!("holiday_{name}"), action);
    }
    Ok(())
}

/// `PublicHolidayPageSubscriber`.
fn holiday_page(buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
    let context = buttons.context;
    if !context.can("edit_public_holidays")? {
        return Ok(());
    }
    if let Value::Array(group) = field(buttons.payload, "group") {
        let values = php_array!["id" => field(&group, "id"), "year" => year(buttons)];
        for (name, route, title) in [
            (
                "create",
                "holiday_public_holiday_create",
                "holiday.public_holiday.create",
            ),
            (
                "import",
                "holiday_public_holiday_import",
                "holiday.public_holiday.import",
            ),
        ] {
            actions.add(name, dialog(context.path(route, values.clone())?, title));
        }
        let address = text(&field(&group, "icsUrl")).filter(|url| !url.is_empty());
        if let (Some(_), Some(services)) = (address, context.database.services()) {
            let url = context.path("holiday_public_holiday_group_sync", values)?;
            let mut action = link("#".into(), "holiday.public_holiday.sync");
            action.insert("attr", post(&services, url, HOLIDAY_TOKEN)?.into());
            actions.add("repeat", action);
        }
    }
    let url = context.path("holiday_public_holiday_group_create", PhpArray::new())?;
    actions.add(
        "widget_add",
        dialog(url, "holiday.public_holiday.create_group"),
    );
    Ok(())
}
