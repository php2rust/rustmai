//! `Service/AbsenceNotifier.php`: the mails about an absence.

use kimai_rs::date_time_factory::utc_date;
use kimai_rs::doctrine::entity::related;
use kimai_rs::format::date_short;
use kimai_rs::locales::nearest_translation;
use kimai_rs::mail::{address_to, exception, invalid};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, php_array};
use symfony_mime::Email;
use symfony_mime::part::Body;
use symfony_routing::url_generator::ReferenceType;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::access::{approving_leads, entity};
use crate::model::{Absence, year_of};

/// What a mail tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Notice {
    Requested,
    Approved,
    Rejected,
}

impl Notice {
    const fn name(self) -> &'static str {
        match self {
            Self::Requested => "requested",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
        }
    }
}

/// Sends the mails.
pub(crate) struct Notifier<'a>(pub(crate) &'a Services);

impl Notifier<'_> {
    /// `notify()`: one mail to each address. An absence is stored also if the
    /// mail server does not work.
    pub(crate) fn tell(&self, absence: &Absence, notice: Notice) -> Result<(), Thrown> {
        let Some(user) = entity(self.0, absence.user)? else {
            return Ok(());
        };
        let owner = User::from_entity(&user)?;
        let mut recipients = vec![owner.clone()];
        if notice == Notice::Requested {
            match related(&user, "supervisor")? {
                Some(supervisor) => recipients.push(User::from_entity(&supervisor)?),
                None => recipients.extend(approving_leads(self.0, &user)?),
            }
        }
        let mut sent: Vec<&str> = Vec::new();
        for recipient in &recipients {
            let address = recipient.email();
            if address.is_empty() || sent.contains(&address) {
                continue;
            }
            sent.push(address);
            if let Err(error) = self.send(absence, notice, &owner, recipient) {
                tracing::warn!("HolidayBundle: failed to send absence email: {error}");
            }
        }
        Ok(())
    }

    /// `compose($absence, $key, $recipient)`.
    fn send(
        &self,
        absence: &Absence,
        notice: Notice,
        owner: &User,
        recipient: &User,
    ) -> Result<(), Thrown> {
        let language = nearest_translation(recipient.language());
        let translator = RequestTranslator::new(language.to_owned());
        let translate = |key: &str, values: &PhpArray| -> Result<String, Thrown> {
            let text = translator.trans(Some(key.as_bytes()), values, None, None)?;
            Ok(text.to_string_lossy().into_owned())
        };
        let mut link = php_array!["_locale" => language, "year" => year_of(&absence.start)];
        if recipient.id() != owner.id() {
            link.insert("user", owner.id().into());
        }
        let router = &self.0.router;
        let url = router.generate(b"holiday_absence", link, ReferenceType::AbsoluteUrl);
        let day = |day: &str| date_short(recipient.locale(), "UTC", &utc_date(day)?);
        let none = PhpArray::new();
        let values = php_array![
            "%user%" => owner.display_name(),
            "%type%" => translate(&absence.kind.label(), &none)?,
            "%start%" => day(&absence.start)?,
            "%end%" => day(&absence.end)?,
            "%comment%" => absence.comment.as_deref().unwrap_or_default(),
            "%url%" => url.map_err(exception)?,
        ];
        let key = format!("holiday.mail.{}", notice.name());
        let subject = translate(&format!("{key}.subject"), &none)?;
        let body = translate(&format!("{key}.body"), &values)?;
        let mut message = Email::new(None, None);
        address_to(&mut message, recipient.email())?;
        message
            .subject(&subject)
            .and_then(|message| message.text(Some(Body::String(body.into_bytes())), "utf-8"))
            .map_err(invalid)?;
        self.0.notifications.mailer().send(message, language)
    }
}
