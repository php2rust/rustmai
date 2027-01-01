//! `Service/MailComposer.php`, `Service/TimesheetMailer.php`,
//! `Service/MailHistory.php` and `Service/ScheduledMails.php`: the mails with a
//! timesheet.

use std::collections::BTreeMap;

use kimai_rs::date_time_factory::modify;
use kimai_rs::error::{exception, throwable};
use kimai_rs::format::date_formatter;
use kimai_rs::mail::{address_to, invalid};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::intl_format::IntlDateFormatter;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_http_kernel::exception::Throwable;
use symfony_mime::{Address, Email};

use crate::domain::mail::MailTemplate;
use crate::domain::names::{MailStatus, MailTrigger};
use crate::domain::period::{Period, PeriodKind};
use crate::domain::units::{key, number, refused};
use crate::film::Film;
use crate::model::{ATOM, Engagement, LoggedMail, MailSettings};
use crate::sheet::{Sheet, label, render};

const TEMPLATE: &str = "@Drehzettel/mail/timesheet.html.twig";
const CHARSET: &str = "utf-8";
const MONTH_PATTERN: &str = "MMMM y";
/// Until then, the plugin sends a failed mail again.
const RETRY_FOR: &str = "+1 day";
/// The mails that the page shows.
pub(crate) const SHOWN: usize = 10;

/// `values($engagement, $period)`.
pub(crate) fn values(
    engagement: &Engagement,
    period: &Period,
) -> Result<BTreeMap<&'static str, String>, Thrown> {
    let (user, from) = (&engagement.user, &period.from);
    let (locale, zone) = (user.language(), from.get_timezone().get_name());
    let day = IntlDateFormatter::new(
        Some(locale),
        IntlDateFormatter::MEDIUM,
        IntlDateFormatter::NONE,
        Some(&zone),
        None,
        None,
    );
    let day = day.map_err(refused)?;
    let day = |date| day.format_datetime(date).map_err(refused);
    let month = date_formatter(locale, &zone, MONTH_PATTERN)?;
    let month = month.format_datetime(from).map_err(refused)?;
    let week = number(from, "W").to_string();
    let (is_month, year) = match period.kind {
        PeriodKind::Month => (true, from.format("Y")),
        PeriodKind::Days => (false, from.format("o")),
    };
    let label = if is_month {
        month.clone()
    } else {
        let values = php_array!["%week%" => week.as_str(), "%year%" => from.format("o")];
        label(locale, "mail.period_week", &values)?
    };
    Ok(BTreeMap::from([
        ("name", user.display_name().to_owned()),
        ("project", engagement.project.name.clone()),
        ("customer", engagement.project.customer.clone()),
        ("role", engagement.role.clone()),
        ("period", label),
        ("from", day(from)?),
        ("to", day(&period.to)?),
        ("week", week),
        ("month", month),
        ("year", year),
    ]))
}

/// `defaultTemplate($engagement)`.
pub(crate) fn default_template(engagement: &Engagement) -> Result<MailTemplate, Thrown> {
    let locale = engagement.user.language();
    let text = |name| label(locale, name, &PhpArray::new());
    Ok(MailTemplate {
        subject: text("mail.default_subject")?,
        body: text("mail.default_body")?,
    })
}

/// `compose($engagement, $period, $settings)`.
pub(crate) fn compose(
    engagement: &Engagement,
    period: &Period,
    settings: &MailSettings,
) -> Result<MailTemplate, Thrown> {
    let mut template = default_template(engagement)?;
    if let Some(stored) = &settings.template {
        if !stored.subject.trim().is_empty() {
            template.subject.clone_from(&stored.subject);
        }
        if !stored.body.trim().is_empty() {
            template.body.clone_from(&stored.body);
        }
    }
    Ok(template.render(&values(engagement, period)?))
}

/// The paragraphs of a text: an empty line is between them.
fn paragraphs(body: &str) -> Vec<String> {
    let body = body.trim().replace("\r\n", "\n").replace('\r', "\n");
    let (mut paragraphs, mut current) = (Vec::new(), Vec::new());
    for line in body.split('\n') {
        if line.trim().is_empty() {
            paragraphs.push(std::mem::take(&mut current));
        } else {
            current.push(line);
        }
    }
    paragraphs.push(current);
    let paragraphs = paragraphs.iter().filter(|lines| !lines.is_empty());
    paragraphs.map(|lines| lines.join("\n")).collect()
}

/// `TimesheetMailer::send($sender, $toAddress, $mail, $document)`.
pub(crate) fn send(
    services: &Services,
    engagement: &Engagement,
    to: &str,
    mail: &MailTemplate,
    sheet: &Sheet,
) -> Result<(), Throwable> {
    let (user, mailer) = (&engagement.user, services.notifications.mailer());
    let locale = user.language();
    let paragraphs = paragraphs(&mail.body).into_iter().map(Value::from);
    let context = php_array![
        "subject" => mail.subject.as_str(),
        "paragraphs" => PhpArray::list(paragraphs),
        "attachment" => sheet.name.as_str(),
        "locale" => locale,
    ];
    let html = render(services, TEMPLATE, context, locale)?;
    let message = || {
        let mut message = Email::new(None, None);
        address_to(&mut message, to)?;
        let named = |address: &str| Address::new(address, user.display_name()).map_err(invalid);
        message
            .subject(&mail.subject)
            .and_then(|message| message.text(Some(mail.body.as_str().into()), CHARSET))
            .and_then(|message| message.html(Some(html.as_str().into()), CHARSET))
            .and_then(|message| {
                let attached = sheet.content.clone();
                message.attach(
                    attached,
                    Some(sheet.name.as_bytes()),
                    Some("application/pdf"),
                )
            })
            .map_err(invalid)?;
        if !mailer.sender().is_empty() {
            message.from([named(mailer.sender())?]).map_err(invalid)?;
        }
        if let Some(address) = Some(user.email()).filter(|address| !address.is_empty()) {
            message.reply_to([named(address)?]).map_err(invalid)?;
        }
        Ok::<_, Thrown>(message)
    };
    let message = message().map_err(throwable)?;
    mailer.send(message, locale).map_err(throwable)
}

/// What happened to a mail.
pub(crate) struct Outcome<'a> {
    pub(crate) status: MailStatus,
    pub(crate) error: Option<&'a str>,
}

impl Film<'_> {
    /// `MailHistory`: an error here is no error for the user.
    fn remember(
        &self,
        engagement: &Engagement,
        period: &Period,
        slot: Option<&str>,
        recipient: &str,
        outcome: &Outcome<'_>,
    ) {
        let write = || {
            let stored = match slot {
                Some(slot) => self.store.mail_for(engagement.id, slot)?,
                None => None,
            };
            let trigger = match slot {
                Some(_) => MailTrigger::Automatic,
                None => MailTrigger::Manual,
            };
            let mut mail = stored.map_or_else(
                || LoggedMail {
                    id: 0,
                    engagement: engagement.id,
                    attempted_at: String::new(),
                    slot: slot.map(str::to_owned),
                    trigger,
                    status: outcome.status,
                    recipient: String::new(),
                    from: key(&period.from),
                    to: key(&period.to),
                    attempts: 1,
                    error: None,
                },
                |stored| LoggedMail {
                    attempts: stored.attempts + 1,
                    ..stored
                },
            );
            mail.attempted_at = utc_now()?;
            recipient.clone_into(&mut mail.recipient);
            mail.status = outcome.status;
            mail.error = outcome.error.map(str::to_owned);
            self.store.save_mail(&mail)
        };
        if let Err(error) = write() {
            let error = error.message.to_string_lossy();
            tracing::error!("Drehzettel: mail log not written: {error}");
        }
    }

    /// `manual(…)`.
    pub(crate) fn remember_manual(
        &self,
        engagement: &Engagement,
        period: &Period,
        recipient: &str,
        outcome: &Outcome<'_>,
    ) {
        self.remember(engagement, period, None, recipient, outcome);
    }

    /// `sendDue($now)`: sends the automatic mails and counts them.
    pub(crate) fn send_due(
        &self,
        services: &Services,
        now: &DateTimeImmutable,
    ) -> Result<i64, Thrown> {
        let mut sent = 0;
        for settings in self.store.scheduled_mails()? {
            if self.send_if_due(services, &settings, now)? {
                sent += 1;
            }
        }
        Ok(sent)
    }

    /// `sendIfDue($settings, $now)`.
    fn send_if_due(
        &self,
        services: &Services,
        settings: &MailSettings,
        now: &DateTimeImmutable,
    ) -> Result<bool, Thrown> {
        let Some(engagement) = self.store.engagement(settings.engagement)? else {
            return Ok(false);
        };
        let local = now.set_timezone(&engagement.zone);
        let Some(slot) = settings.schedule.last_slot(&local)? else {
            return Ok(false);
        };
        let period = settings.schedule.period(&slot)?;
        if settings.is_handled(&slot) || engagement.ends_before(&key(&period.from)) {
            return Ok(false);
        }
        let name = slot.format(ATOM);
        if !self.store.claim(settings, &name)? {
            return Ok(false);
        }
        let (id, to) = (engagement.id, settings.email.as_str());
        let remember = |status, error| {
            let outcome = Outcome { status, error };
            self.remember(&engagement, &period, Some(&name), to, &outcome);
        };
        let (from, until) = (key(&period.from), key(&period.to));
        match self.send_automatic(services, &engagement, &period, settings) {
            Ok(true) => {
                remember(MailStatus::Sent, None);
                tracing::info!(
                    "Drehzettel: automatic mail of engagement {id} sent for {from} to {until}"
                );
                Ok(true)
            }
            Ok(false) => {
                tracing::info!(
                    "Drehzettel: automatic mail of engagement {id} skipped, no entries \
                     from {from} to {until}"
                );
                remember(MailStatus::Skipped, None);
                Ok(false)
            }
            Err(error) => {
                let error = exception(&error).message.to_string_lossy().into_owned();
                tracing::error!("Drehzettel: automatic mail of engagement {id} failed: {error}");
                if local < modify(&slot, RETRY_FOR)? {
                    self.store.release(settings)?;
                }
                remember(MailStatus::Failed, Some(&error));
                Ok(false)
            }
        }
    }

    /// Sends a mail, if the period has work or a free day.
    fn send_automatic(
        &self,
        services: &Services,
        engagement: &Engagement,
        period: &Period,
        settings: &MailSettings,
    ) -> Result<bool, Throwable> {
        let is_empty = || {
            let end = period.end()?;
            let range = (&period.from, &end);
            let has_free_days = !self.free_days(engagement, range)?.is_empty();
            Ok::<_, Thrown>(!has_free_days && self.worked(engagement, range)?.is_empty())
        };
        if is_empty().map_err(throwable)? {
            return Ok(false);
        }
        let options = &engagement.pdf_options;
        let sheet = self.sheet(services, engagement, period, options, None)?;
        let mail = compose(engagement, period, settings).map_err(throwable)?;
        send(services, engagement, &settings.email, &mail, &sheet)?;
        Ok(true)
    }
}

/// The current time as the log has it.
fn utc_now() -> Result<String, Thrown> {
    let zone = DateTimeZone::new("UTC").map_err(|error| thrown(&error))?;
    Ok(DateTimeImmutable::now()
        .set_timezone(&zone)
        .format("Y-m-d\\TH:i:s.uP"))
}
