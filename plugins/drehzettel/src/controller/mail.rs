//! `Controller/MailController.php`.

use std::sync::Arc;

use kimai_rs::controller::form_page::is_sent;
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::{exception, throwable};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::{id, numbers, period, week};
use crate::domain::mail::{MailSchedule, MailTemplate};
use crate::domain::names::{MailRhythm, MailStatus};
use crate::domain::period::Period;
use crate::domain::units::key;
use crate::form::{MAIL_FORM, MAIL_SETTINGS_FORM, property};
use crate::mail::{self, Outcome, SHOWN};
use crate::model::{ATOM, Engagement, MailSettings, now_in};
use crate::page::{After, OWN, Page, Target, form_view};

const CLASS: &str = "KimaiPlugin\\DrehzettelBundle\\Controller\\MailController";
const SETTINGS: &str = "drehzettel_mail_settings";
const ACTIONS: &str = "drehzettel_week_mail";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, parameters: &[&str], body| numbers(services, CLASS, name, parameters, body);
    Class::new(CLASS)
        .with_method(method("mail", &["id", "year", "week"], send))
        .with_method(method("settings", &["id"], settings))
}

/// Sends the mail of the form.
fn send_form(
    page: &Page<'_>,
    engagement: &Engagement,
    period: &Period,
    data: &Value,
) -> Result<String, (String, Throwable)> {
    let field = |name| text(&property(data, name)).unwrap_or_default();
    let to = field("to");
    let typed = MailTemplate {
        subject: field("subject"),
        body: field("body"),
    };
    let (film, services) = (page.film(), page.services);
    let send = || {
        let values = mail::values(engagement, period).map_err(throwable)?;
        let options = &engagement.pdf_options;
        let sheet = film.sheet(services, engagement, period, options, None)?;
        mail::send(services, engagement, &to, &typed.render(&values), &sheet)?;
        let mut settings = page
            .store()
            .mail_settings(engagement.id)
            .map_err(throwable)?;
        settings.email.clone_from(&to);
        page.store()
            .save_mail_settings(&settings)
            .map_err(throwable)
    };
    match send() {
        Ok(()) => Ok(to),
        Err(error) => Err((to, error)),
    }
}

/// `mail($id, $year, $week)`.
fn send(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, OWN)?;
    let engagement = page.engagement(id(arguments))?;
    let week = period(arguments);
    let store = page.store();
    let settings = store.mail_settings(engagement.id).map_err(throwable)?;
    let days = Period::week(week, &engagement.zone).map_err(throwable)?;
    let draft = mail::compose(&engagement, &days, &settings).map_err(throwable)?;
    let recipient = (settings.id != 0).then(|| settings.email.clone());
    let first = php_array![
        "to" => recipient.map_or(Value::Null, Value::from),
        "subject" => draft.subject,
        "body" => draft.body,
    ];
    let target = |route| Target::new(route, week::values(engagement.id, "week", week));
    let action = target(ACTIONS);
    let form = page.dialog(MAIL_FORM, first.into(), action, PhpArray::new())?;
    if is_sent(request, &form)? {
        let data = form.get_data().map_err(throwable)?;
        let film = page.film();
        match send_form(&page, &engagement, &days, &data) {
            Ok(to) => {
                let outcome = Outcome {
                    status: MailStatus::Sent,
                    error: None,
                };
                film.remember_manual(&engagement, &days, &to, &outcome);
                let values = php_array!["%address%" => to];
                page.flash_result(&page.trans("drehzettel.mail.sent", &values)?)?;
                return page.done(target(week::WEEK), After::Stay);
            }
            Err((to, error)) => {
                let error = exception(&error).message;
                let error = error.to_string_lossy();
                tracing::error!("{error}");
                let outcome = Outcome {
                    status: MailStatus::Failed,
                    error: Some(&error),
                };
                film.remember_manual(&engagement, &days, &to, &outcome);
                page.add_error(&form, None, "drehzettel.mail.failed")?;
            }
        }
    }
    let title = page.trans(week::WEEK_KEY, &php_array!["%week%" => week[1]])?;
    let parameters = php_array![
        "page_setup" => page.setup(ACTIONS, Some(&title), PhpArray::new())?,
        "form" => form_view(&form)?,
        "engagement" => engagement.value().map_err(throwable)?,
        "settings_url" => page.url(Target::of(SETTINGS, engagement.id))?,
        "back" => page.url(target(week::WEEK))?,
    ];
    page.render("mail", parameters)
}

/// `apply($settings, $data)`: it is false if the address is missing.
fn apply(
    settings: &mut MailSettings,
    data: &Value,
    now: &DateTimeImmutable,
) -> Result<bool, Thrown> {
    let field = |name| {
        let value = text(&property(data, name)).unwrap_or_default();
        value.trim().to_owned()
    };
    let email = field("to");
    let schedule = MailSchedule {
        rhythm: MailRhythm::of(&field("rhythm")).unwrap_or(MailRhythm::Off),
        weekday: to_int(&property(data, "weekday")),
        hour: to_int(&property(data, "hour")),
    };
    if schedule.rhythm != MailRhythm::Off && email.is_empty() {
        return Ok(false);
    }
    let template = MailTemplate {
        subject: field("subject"),
        body: field("body"),
    };
    let is_empty = template.subject.is_empty() && template.body.is_empty();
    settings.email = email;
    settings.template = (!is_empty).then_some(template);
    if schedule != settings.schedule {
        let slot = schedule.last_slot(now)?;
        settings.last_slot = slot.map(|slot| slot.format(ATOM));
    }
    settings.schedule = schedule;
    Ok(true)
}

/// The form with the stored settings.
fn settings_form(
    page: &Page<'_>,
    engagement: &Engagement,
    settings: &MailSettings,
) -> Result<FormRef, Throwable> {
    let default = mail::default_template(engagement).map_err(throwable)?;
    let template = settings.template.as_ref();
    let part = |part: Option<&String>| part.map_or(Value::Null, |part| part.as_str().into());
    let schedule = &settings.schedule;
    let first = php_array![
        "to" => settings.email.as_str(),
        "subject" => part(template.map(|template| &template.subject)),
        "body" => part(template.map(|template| &template.body)),
        "rhythm" => schedule.rhythm.name(),
        "weekday" => schedule.weekday,
        "hour" => schedule.hour,
    ];
    let options = php_array![
        "default_subject" => default.subject,
        "default_body" => default.body,
    ];
    let action = Target::of(SETTINGS, engagement.id);
    page.dialog(MAIL_SETTINGS_FORM, first.into(), action, options)
}

/// The next automatic mail and the name of its period.
fn next_mail(
    engagement: &Engagement,
    settings: &MailSettings,
    now: &DateTimeImmutable,
) -> Result<Option<(DateTimeImmutable, String)>, Thrown> {
    let Some(slot) = settings.schedule.next_slot(now)? else {
        return Ok(None);
    };
    let period = settings.schedule.period(&slot)?;
    if engagement.ends_before(&key(&period.from)) {
        return Ok(None);
    }
    let mut values = mail::values(engagement, &period)?;
    Ok(Some((slot, values.remove("period").unwrap_or_default())))
}

/// `settings($id)`.
fn settings(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, OWN)?;
    let engagement = page.engagement(id(arguments))?;
    let store = page.store();
    let mut settings = store.mail_settings(engagement.id).map_err(throwable)?;
    let form = settings_form(&page, &engagement, &settings)?;
    let now = now_in(&engagement.zone).map_err(throwable)?;
    let back = Target::of(week::WEEK, engagement.id);
    if is_sent(request, &form)? {
        let data = form.get_data().map_err(throwable)?;
        if apply(&mut settings, &data, &now).map_err(throwable)? {
            store.save_mail_settings(&settings).map_err(throwable)?;
            page.flash_result(&page.text("drehzettel.mail.settings_saved")?)?;
            return page.done(back, After::Stay);
        }
        page.add_error(&form, Some("to"), "drehzettel.mail.to_required")?;
    }
    let next = next_mail(&engagement, &settings, &now).map_err(throwable)?;
    let (slot, name) = next.map_or((Value::Null, Value::Null), |(slot, name)| {
        (Value::new_object(slot), name.into())
    });
    let mails = store.latest_mails(engagement.id, SHOWN);
    let mails = mails.map_err(throwable)?;
    let mails = mails.iter().map(|mail| mail.value(&engagement.zone));
    let mails = mails.collect::<Result<Vec<_>, _>>().map_err(throwable)?;
    let title = page.text("drehzettel.mail.settings")?;
    let parameters = php_array![
        "page_setup" => page.setup(ACTIONS, Some(&title), PhpArray::new())?,
        "form" => form_view(&form)?,
        "engagement" => engagement.value().map_err(throwable)?,
        "next_slot" => slot,
        "next_period" => name,
        "log" => PhpArray::list(mails),
        "back" => page.url(back)?,
    ];
    page.render("mail_settings", parameters)
}
