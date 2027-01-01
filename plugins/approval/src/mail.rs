//! `Toolbox/EmailTool.php`. As in the original, a page does not fail if the
//! server refuses a mail.

use kimai_rs::doctrine::entity::read_text;
use kimai_rs::mail::{address_to, exception, invalid};
use kimai_rs::repository::user::find_with_role;
use kimai_rs::services::Services;
use kimai_rs::user::{ROLE_SUPER_ADMIN, display_name_of};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_routing::url_generator::ReferenceType;
use symfony_twig_bridge::mime::templated_email::{TemplatedEmail, TemplatedEmailExt as _};

use crate::approval::Approval;
use crate::people::{self, Team};
use crate::settings::LINK_URL;
use crate::status::{APPROVED, DENIED};
use crate::week::Weeks;
use crate::work::date;

/// The mails of one request.
pub(crate) struct Mails<'a> {
    pub(crate) services: &'a Services,
    pub(crate) weeks: &'a Weeks<'a>,
    pub(crate) locale: &'a str,
}

impl Mails<'_> {
    /// `getUrl($user, $date)`. As in the original, the setting stands before
    /// the whole address of the page.
    pub(crate) fn link(&self, user: i64, day: &str) -> Result<String, Thrown> {
        let parameters = php_array!["user" => user, "date" => day];
        let router = &self.services.router;
        let url = router.generate(
            crate::ROUTE.as_bytes(),
            parameters,
            ReferenceType::AbsoluteUrl,
        );
        let url = url.map_err(exception)?;
        let prefix = self.weeks.settings.text(LINK_URL).trim_end_matches('/');
        Ok(format!("{prefix}{}", url.to_string_lossy()))
    }

    /// Sends a mail to a user.
    pub(crate) fn send(
        &self,
        user: &Object,
        subject: &str,
        template: &str,
        context: PhpArray,
    ) -> Result<(), Thrown> {
        let mut message = TemplatedEmail::create(None, None);
        address_to(&mut message, &read_text(user, "email")?)?;
        let template = format!("@Approval/{template}.email.twig");
        message
            .subject(subject)
            .and_then(|message| message.html_template(Some(&template)))
            .and_then(|message| message.context(context))
            .map_err(invalid)?;
        let mailer = self.services.notifications.mailer();
        mailer.send(message, self.locale)
    }

    /// Sends a mail from a page.
    fn try_send(&self, user: &Object, subject: &str, template: &str, context: PhpArray) -> bool {
        let result = self.send(user, subject, template, context);
        if let Err(error) = &result {
            tracing::error!("The mail {template} was not sent: {}", error.message);
        }
        result.is_ok()
    }

    fn label(&self, day: &str) -> Result<String, Thrown> {
        let day: DateTimeImmutable = date(day)?;
        self.weeks.label(&day)
    }

    /// `sendStatusChangedEmail()`: tells the user who submitted the week.
    pub(crate) fn changed(
        &self,
        approval: &Approval,
        approver: &str,
        status: &str,
        reason: Option<&str>,
    ) -> Result<(), Thrown> {
        let Some(user) = people::find(self.services, approval.user)? else {
            return Ok(());
        };
        let week = self.label(&approval.start)?;
        let subject = if status == APPROVED {
            "email.subjectApproved"
        } else {
            "email.subjectReject"
        };
        let subject = format!("{} ({week})", self.weeks.translated(subject)?);
        let status = if status == DENIED { "reject" } else { status };
        let context = php_array![
            "submitter" => display_name_of(&user)?,
            "approver" => approver,
            "week" => week,
            "reason" => reason.map_or(Value::Null, Value::from),
            "status" => self.weeks.translated(status)?,
            "url" => self.link(approval.user, &approval.start)?,
        ];
        self.try_send(&user, &subject, "approvedChangeStatus", context);
        Ok(())
    }

    /// `sendApproveWeekEmail()`: tells those who lead a team of the user.
    pub(crate) fn submitted(&self, approval: &Approval) -> Result<(), Thrown> {
        let Some(user) = people::find(self.services, approval.user)? else {
            return Ok(());
        };
        let submitter = display_name_of(&user)?;
        let week = self.label(&approval.start)?;
        let text = self.weeks.translated("email.subjectSubmitted")?;
        let subject = format!("{submitter} {text} ({week})");
        for team in Team::all(&user)? {
            for lead in &team.leads {
                let context = php_array![
                    "submitter" => submitter.as_str(),
                    "approver" => display_name_of(lead)?,
                    "week" => week.as_str(),
                    "url" => self.link(approval.user, &approval.start)?,
                ];
                if !self.try_send(lead, &subject, "approved", context) {
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// `sendClosedWeekEmail($month)`: all weeks of a month are approved.
    pub(crate) fn closed(&self, month: &str) -> Result<(), Thrown> {
        let subject = self.weeks.translated("email.closedMonth")?;
        let manager = self.services.database.manager()?;
        for user in find_with_role(manager, ROLE_SUPER_ADMIN)? {
            let context = php_array!["monthNames" => month];
            if !self.try_send(&user, &subject, "closedMonth", context) {
                break;
            }
        }
        Ok(())
    }
}
