//! `Controller/ContractController.php`: the locks of months, the corrections
//! of a balance and the report of a month.

use std::sync::Arc;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::render_view;
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::pdf;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::request_object::RequestObject;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::absence_form::{day, seconds};
use super::calendar::valid_month;
use super::{number, numbers, year};
use crate::access::require;
use crate::calculator::Calculator;
use crate::contract::Contract;
use crate::form::{BOOKING_FORM, empty, property};
use crate::model::{Amount, BOOKING_TIME, Booking, date_value, year_of};
use crate::page::{After, Page, Target, form_view, setup};
use crate::settings::Settings;

const CLASS: &str = "KimaiPlugin\\HolidayBundle\\Controller\\ContractController";
const TOKEN: &str = "holiday_month_lock";
/// The page of Kimai with the working times.
const TIMES: &str = "user_contract";
const WORKING_TIMES: &str = "holiday_working_times";
const PROFILE: &str = "hours_own_profile";
/// The event of a browser that shows the working times again.
const RELOAD: &str = "kimai.workingTimesUpdate";
const HELP_LOCK: &str =
    "https://github.com/shrippen/kimai-holiday-bundle/blob/main/README.md#month-lock";
const HELP_BOOKING: &str =
    "https://github.com/shrippen/kimai-holiday-bundle/blob/main/README.md#manual-bookings";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, parameters: &[&str], body| numbers(services, CLASS, name, parameters, body);
    let month = ["year", "month"];
    Class::new(CLASS)
        .with_method(method("workingTimes", &["year"], working_times))
        .with_method(method("editContract", &[], edit_contract))
        .with_method(method("lockMonth", &month, lock))
        .with_method(method("unlockMonth", &month, unlock))
        .with_method(method("monthPdf", &month, report))
        .with_method(method("createBooking", &[], create_booking))
}

/// `workingTimes($year)`: the page of Kimai shows them.
fn working_times(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, PROFILE)?;
    let user = request.with(|request| request.query().get("user", Value::Null));
    let user = user.map_err(throwable)?;
    let mut values = PhpArray::new();
    if text(&user).is_some_and(|user| !user.is_empty()) {
        values.insert("user", user);
    }
    if let Some(year) = number(arguments, 1) {
        values.insert("date", format!("{year}-01-01").into());
    }
    page.redirect(Target::new(TIMES, values))
}

/// `editContract()`: the profile of Kimai has the form.
fn edit_contract(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, PROFILE)?;
    let user = page.access.target(request)?;
    require(page.access.is_own(user.id()) || page.access.has("contract_other_profile")?)?;
    let values = php_array!["username" => user.username()];
    page.redirect(Target::new("user_profile_contract", values))
}

/// What the user does with the months.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Locks a month and the months before it.
    Lock,
    /// Opens a month and the months after it.
    Unlock,
}

impl Step {
    const fn permission(self) -> &'static str {
        match self {
            Self::Lock => "approve_times_contract",
            Self::Unlock => "unlock_times_contract",
        }
    }

    const fn route(self) -> &'static str {
        match self {
            Self::Lock => "holiday_month_lock",
            Self::Unlock => "holiday_month_unlock",
        }
    }

    const fn title(self) -> &'static str {
        match self {
            Self::Lock => "holiday.month_lock.lock",
            Self::Unlock => "holiday.month_lock.unlock",
        }
    }

    fn run(
        self,
        services: &Arc<Services>,
        request: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let page = Page::new(services, request, self.permission())?;
        let (year, month) = (year(arguments), valid_month(arguments)?);
        let user = page.access.target(request)?.id();
        let values = php_array!["year" => year, "user" => user];
        let back = Target::new(WORKING_TIMES, values);
        if page.is_post() {
            page.check_token(TOKEN)?;
            let result = match self {
                Self::Lock => page
                    .store()
                    .lock(user, [year, month], page.access.user.id()),
                Self::Unlock => page.store().unlock(user, [year, month]),
            };
            result.map_err(throwable)?;
            page.flash_success("action.update.success")?;
            return page.done(back, After::Stay);
        }
        let values = php_array!["year" => year, "month" => month, "user" => user];
        let form = page.plain_form(TOKEN, page.url(self.route(), values)?, RELOAD)?;
        let title = self.title();
        let first = date_value(&format!("{year:04}-{month:02}-01"));
        let parameters = php_array![
            "page_setup" => setup(title, HELP_LOCK),
            "form" => form_view(&form)?,
            "title" => title,
            "message" => format!("{title}_message"),
            "target_user" => page.access.value(user)?,
            "month" => first.map_err(throwable)?,
            "back" => page.url(back.route, back.values)?,
        ];
        page.render("contract/month_lock", parameters)
    }
}

/// `lockMonth($year, $month)`.
fn lock(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    Step::Lock.run(services, request, arguments)
}

/// `unlockMonth($year, $month)`.
fn unlock(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    Step::Unlock.run(services, request, arguments)
}

/// `monthPdf($year, $month)`.
fn report(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, "view_booking_contract")?;
    let (year, month) = (year(arguments), valid_month(arguments)?);
    let user = page.access.target(request)?;
    let values = || {
        let store = page.store();
        let settings = Settings::load(&services.database)?;
        let contract = Contract::new(store, &user)?;
        let calculator = Calculator {
            store,
            settings: &settings,
            contract: &contract,
            user: user.id(),
        };
        calculator.month(year, month)
    };
    let parameters = php_array![
        "user" => page.access.value(user.id())?,
        "year" => year,
        "month" => values().map_err(throwable)?,
    ];
    let template = "@Holiday/contract/month_pdf.html.twig";
    let html = render_view(services, request, template, parameters)?;
    let html = String::from_utf8_lossy(&html);
    let file = pdf::convert(&html, &pdf::Options::default()).map_err(throwable)?;
    let name = format!("inline; filename=working-times-{year}-{month:02}.pdf");
    let headers = [
        ("Content-Type", "application/pdf"),
        ("Content-Disposition", name.as_str()),
    ];
    let headers = ResponseHeaderBag::new(headers).map_err(throwable)?;
    Response::new(Some(file), 200, headers).map_err(throwable)
}

/// `createBooking()`.
fn create_booking(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, "create_booking_contract")?;
    let user = page.access.target(request)?.id();
    let store = page.store();
    let values = empty(&["kind", "amount", "bookingDate", "comment"]);
    let form = services
        .form_factory(request, &page.access.user)?
        .create(BOOKING_FORM, values, PhpArray::new())
        .map_err(throwable)?;
    form.handle_request(&RequestObject::value(request.clone()))
        .map_err(throwable)?;
    if form.is_submitted() {
        let values = form.get_data().map_err(throwable)?;
        let date = day(&values, "bookingDate");
        let is_locked = date.as_deref().map(|date| store.is_locked(user, date));
        if is_locked.transpose().map_err(throwable)? == Some(true) {
            page.add_error(&form, Some("bookingDate"), "holiday.error.month_locked")?;
        }
        if let Some(date) = date
            && form.is_valid().map_err(throwable)?
        {
            let amount = to_float(&property(&values, "amount"));
            let is_time = text(&property(&values, "kind")).as_deref() == Some(BOOKING_TIME);
            let target = Target::new(
                WORKING_TIMES,
                php_array!["year" => year_of(&date), "user" => user],
            );
            let booking = Booking {
                user,
                amount: if is_time {
                    Amount::Seconds(seconds(amount))
                } else {
                    Amount::Days(amount)
                },
                date,
                comment: text(&property(&values, "comment")).unwrap_or_default(),
            };
            store
                .add_booking(&booking, page.access.user.id())
                .map_err(throwable)?;
            page.flash_success("action.update.success")?;
            return page.redirect(target);
        }
    }
    let setup = PageSetup::new("holiday.booking.create")
        .with_actions("holiday_booking")
        .with_help(HELP_BOOKING);
    let back = php_array!["user" => page.access.parameter(user)];
    let parameters = php_array![
        "page_setup" => setup.value(),
        "back" => page.url(TIMES, back)?,
        "form" => form_view(&form)?,
        "target_user" => page.access.value(user)?,
    ];
    page.render("contract/booking", parameters)
}
