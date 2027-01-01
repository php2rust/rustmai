//! `Controller/ApprovalController.php`: the links that change a week.

use std::sync::Arc;

use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, locale, redirect_to, signed_in, url,
};
use kimai_rs::date_time_factory::modify;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::{check_lead, not_found, refuse_other_site, user_of};
use crate::approval::{Approval, submit};
use crate::mail::Mails;
use crate::settings::{MAIL_ACTION, MAIL_SUBMITTED, SELF_APPROVE, Settings};
use crate::status::{APPROVED, DENIED, NOT_SUBMITTED, SUBMITTED};
use crate::week::Weeks;
use crate::work::{DAY, date};
use crate::{lockdown, people};

const CLASS: &str = "KimaiPlugin\\ApprovalBundle\\Controller\\ApprovalController";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let id = || vec![Parameter::new("approveId")];
    Class::new(CLASS)
        .with_method(method("addToApprove", vec![], add_to_approve))
        .with_method(method("approveAction", id(), approve))
        .with_method(method("notApprovedAction", id(), not_approved))
        .with_method(method("deniedAction", id(), denied))
}

/// A parameter of the address.
fn parameter(request: &RequestHandle, name: &str) -> Result<Option<String>, Throwable> {
    let value = request.with(|request| request.query().get(name, Value::Null));
    Ok(kimai_rs::doctrine::entity::text(&value.map_err(throwable)?))
}

/// The day of the address. The original fails if it is not a date.
fn day(request: &RequestHandle) -> Result<DateTimeImmutable, Throwable> {
    let day = parameter(request, "date")?;
    date(day.as_deref().unwrap_or("now")).map_err(|_| not_found("The date is not valid."))
}

/// The page with the week of the address.
fn to_week(services: &Services, request: &RequestHandle) -> Result<Response, Throwable> {
    let value =
        |name| Ok::<_, Throwable>(parameter(request, name)?.map_or(Value::Null, Value::from));
    let parameters = php_array!["user" => value("user")?, "date" => value("date")?];
    let url = url(services, crate::ROUTE, parameters)?;
    redirect_to(url.to_php_string().unwrap_or_default(), 302)
}

/// What each link needs.
struct Change<'a> {
    services: &'a Services,
    settings: &'a Settings,
    locale: String,
}

impl<'a> Change<'a> {
    fn new(services: &'a Services, settings: &'a Settings, request: &RequestHandle) -> Self {
        Self {
            services,
            settings,
            locale: locale(request),
        }
    }

    fn weeks(&self) -> Weeks<'a> {
        Weeks::new(&self.services.database, self.settings, self.locale.clone())
    }

    /// The approval of the address, if the week has this status. The user
    /// must lead the team of its user, which the original does not check.
    fn approval(
        &self,
        arguments: &[Value],
        status: &str,
    ) -> Result<(User, Option<Approval>), Throwable> {
        let database = &self.services.database;
        let id = arguments.get(1).map_or(0, to_int);
        let approval = Approval::find(database, id).map_err(throwable)?;
        let approval = approval.ok_or_else(|| not_found("The approval does not exist."))?;
        let is_own = signed_in(self.services)?.id() == approval.user;
        let can_change = if is_own && self.settings.text(SELF_APPROVE) != "1" {
            self.services.is_granted(crate::VIEW_ALL)?
        } else {
            people::can_manage(self.services, approval.user)?
        };
        if !can_change {
            deny_access_unless_granted(self.services, crate::VIEW_ALL)?;
        }
        let user = user_of(self.services, approval.user)?;
        let has_status = approval.has_status(database, status).map_err(throwable)?;
        Ok((user, has_status.then_some(approval)))
    }

    /// Stores the new status, and tells the user if the setting is on.
    fn change(
        &self,
        approval: &Approval,
        status: &str,
        reason: Option<&str>,
    ) -> Result<(), Throwable> {
        let now = date("now").map_err(throwable)?;
        let changed = approval.change(self.services, status, reason, &now);
        changed.map_err(throwable)?;
        if status != NOT_SUBMITTED && self.settings.is_on(MAIL_ACTION, true) {
            let weeks = self.weeks();
            let approver = signed_in(self.services)?;
            let mails = self.mails(&weeks);
            let sent = mails.changed(approval, approver.display_name(), status, reason);
            sent.map_err(throwable)?;
        }
        Ok(())
    }

    fn mails<'b>(&'b self, weeks: &'b Weeks<'b>) -> Mails<'b> {
        Mails {
            services: self.services,
            weeks,
            locale: &self.locale,
        }
    }

    fn lock(&self, approval: &Approval) -> Result<(), Throwable> {
        lockdown::update(self.services, &self.weeks(), approval.user).map_err(throwable)
    }

    /// `emailIfClosedMonth($date)`.
    fn tell_closed_month(&self, day: &DateTimeImmutable) -> Result<(), Throwable> {
        if day.format("Y-m") >= DateTimeImmutable::now().format("Y-m") {
            return Ok(());
        }
        let weeks = self.weeks();
        let users = people::employees(self.services).map_err(throwable)?;
        if weeks.is_month_closed(day, &users).map_err(throwable)? {
            let sent = self.mails(&weeks).closed(&day.format("F"));
            sent.map_err(throwable)?;
        }
        Ok(())
    }
}

fn settings(services: &Services) -> Result<Settings, Throwable> {
    Settings::load(&services.database).map_err(throwable)
}

/// `addToApprove()`.
fn add_to_approve(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    refuse_other_site(request)?;
    let id = parameter(request, "user")?.and_then(|id| id.parse().ok());
    let user = user_of(services, id.unwrap_or_default())?;
    if !people::can_manage(services, user.id())? {
        deny_access_unless_granted(services, crate::VIEW_ALL)?;
    }
    let day = day(request)?;
    let first = day.format(DAY);
    let settings = settings(services)?;
    let change = Change::new(services, &settings, request);
    let mut approval = submit(services, &first, &user).map_err(throwable)?;
    if approval.is_none() {
        let last = modify(&day, "next sunday").map_err(throwable)?.format(DAY);
        let known = Approval::of_week(&services.database, user.id(), [&first, &last]);
        approval = known.map_err(throwable)?;
    }
    if let Some(approval) = approval {
        if settings.is_on(MAIL_SUBMITTED, true) {
            let weeks = change.weeks();
            let sent = change.mails(&weeks).submitted(&approval);
            sent.map_err(throwable)?;
        }
        change.lock(&approval)?;
    }
    to_week(services, request)
}

/// `approveAction($approveId)`.
fn approve(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    check_lead(services)?;
    refuse_other_site(request)?;
    let settings = settings(services)?;
    let change = Change::new(services, &settings, request);
    let day = day(request)?;
    if let (_, Some(approval)) = change.approval(arguments, SUBMITTED)? {
        change.change(&approval, APPROVED, None)?;
        change.lock(&approval)?;
    }
    change.tell_closed_month(&day)?;
    to_week(services, request)
}

/// `notApprovedAction($approveId)`.
fn not_approved(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, crate::VIEW_ALL)?;
    refuse_other_site(request)?;
    let settings = settings(services)?;
    let change = Change::new(services, &settings, request);
    if let (user, Some(approval)) = change.approval(arguments, APPROVED)? {
        let reset = approval.reset_later(services, &change.weeks(), &user);
        reset.map_err(throwable)?;
        change.change(&approval, NOT_SUBMITTED, None)?;
        change.lock(&approval)?;
    }
    to_week(services, request)
}

/// `deniedAction($approveId)`.
fn denied(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    check_lead(services)?;
    refuse_other_site(request)?;
    let settings = settings(services)?;
    let change = Change::new(services, &settings, request);
    if let (user, Some(approval)) = change.approval(arguments, SUBMITTED)? {
        let reason = parameter(request, "input")?;
        change.change(&approval, DENIED, reason.as_deref())?;
        let later = date("now +2 seconds").map_err(throwable)?;
        let open = approval.change(services, NOT_SUBMITTED, Some(""), &later);
        open.map_err(throwable)?;
        let reset = approval.reset_later(services, &change.weeks(), &user);
        reset.map_err(throwable)?;
        change.lock(&approval)?;
    }
    to_week(services, request)
}
