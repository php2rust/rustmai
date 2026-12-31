//! `Service/InvoiceEmailService.php`.

use std::path::PathBuf;

use kimai_rs::controller::{locale, signed_in};
use kimai_rs::doctrine::entity::{id, read_text, related};
use kimai_rs::invoice::archive::Archive;
use kimai_rs::invoice::entity::{CANCELED, change_status, save};
use kimai_rs::mail::{address_to, exception, invalid};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use kimai_rs::{constants, locales};
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use symfony_mime::Address;
use symfony_translation_contracts::TranslatorInterface as _;
use symfony_twig_bridge::mime::templated_email::{TemplatedEmail, TemplatedEmailExt as _};

use crate::field::{is_sent, set_sent};

/// The status of the invoices that go without the button.
pub(crate) const TRIGGER_STATUS: &str = "invoice.emailer.trigger_status";
/// The status after the first mail.
pub(crate) const POST_STATUS: &str = "invoice.emailer.post_email_status";

/// The service for one request.
pub(crate) struct EmailService<'a>(&'a Services);

fn email_of(invoice: &Object) -> Result<String, Thrown> {
    let customer = related(invoice, "customer")?;
    customer.map_or(Ok(String::new()), |customer| read_text(&customer, "email"))
}

impl<'a> EmailService<'a> {
    pub(crate) const fn new(services: &'a Services) -> Self {
        Self(services)
    }

    /// A setting, if it is not empty.
    fn setting(&self, name: &str) -> Option<String> {
        let value = self.0.configuration.find(name);
        let text = value.to_php_string().filter(|_| value.is_truthy());
        text.map(|text| text.to_string_lossy().into_owned())
    }

    fn file(&self, invoice: &Object) -> Result<Option<PathBuf>, Thrown> {
        let archive = Archive::new(&self.0.config().data_dir);
        Ok(archive.find(&read_text(invoice, "invoiceFilename")?))
    }

    /// Why there can be no mail for an invoice.
    pub(crate) fn missing(&self, invoice: &Object) -> Result<Option<&'static str>, Thrown> {
        Ok(if email_of(invoice)?.is_empty() {
            Some("Customer has no email address")
        } else if self.file(invoice)?.is_none() {
            Some("Invoice file not found")
        } else {
            None
        })
    }

    /// `shouldSendEmail($invoice)`: a new invoice with this status goes to the
    /// customer.
    pub(crate) fn is_wanted(&self, invoice: &Object) -> Result<bool, Thrown> {
        let status = read_text(invoice, "status")?;
        Ok(self
            .setting(TRIGGER_STATUS)
            .is_some_and(|wanted| wanted == status))
    }

    /// `send($invoice, $isManual, $user)`: tells if the mail is sent.
    pub(crate) fn send(&self, invoice: &Object, user: Option<&User>) -> bool {
        let result = self.deliver(invoice, user);
        if let Err(error) = &result {
            let id = id(invoice).unwrap_or_default();
            tracing::error!(
                invoice = id,
                "[InvoiceEmailService]: Failed to send invoice email: {}",
                error.message
            );
        }
        result.unwrap_or(false)
    }

    fn deliver(&self, invoice: &Object, user: Option<&User>) -> Result<bool, Thrown> {
        if read_text(invoice, "status")? == CANCELED {
            return Ok(false);
        }
        if let Some(missing) = self.missing(invoice)? {
            return Err(exception(missing));
        }
        self.mail(invoice, user)?;
        let status = read_text(invoice, "status")?;
        if let Some(next) = self.setting(POST_STATUS)
            && next != status
            && !is_sent(invoice)?
        {
            change_status(invoice, &next)?;
        }
        set_sent(invoice, &self.now()?)?;
        save(&self.0.database, invoice, None)?;
        Ok(true)
    }

    /// Now in the time zone of the user who is signed in.
    fn now(&self) -> Result<DateTimeImmutable, Thrown> {
        let user = signed_in(self.0).ok();
        let zone = user.map_or_else(|| "UTC".to_owned(), |user| user.timezone().to_owned());
        let zone = DateTimeZone::new(&zone).map_err(|error| thrown(&error))?;
        Ok(DateTimeImmutable::now().set_timezone(&zone))
    }

    /// The language of the page.
    fn locale(&self) -> String {
        let request = self.0.request_stack.get_main_request();
        request.map_or_else(|| locales::DEFAULT.to_owned(), |request| locale(&request))
    }

    fn mail(&self, invoice: &Object, user: Option<&User>) -> Result<(), Thrown> {
        // Without the name of a company, the original stops with an error.
        let company = self.setting("theme.branding.company");
        let company = company.as_deref().unwrap_or(constants::SOFTWARE);
        let mailer = self.0.notifications.mailer();
        let number = read_text(invoice, "invoiceNumber")?;
        let locale = self.locale();
        let subject = RequestTranslator::new(locale.clone()).trans(
            Some(b"invoice.emailer.subject"),
            &php_array!["{company}" => company, "{number}" => number.as_str()],
            Some("system-configuration"),
            None,
        );
        let subject = subject.map_err(exception)?.to_string_lossy().into_owned();
        let file = self.file(invoice)?.unwrap_or_default();
        let extension = file
            .extension()
            .map(|extension| extension.to_string_lossy());
        let extension = extension.as_deref().unwrap_or("pdf");
        let name = format!("{company} - Invoice {number}.{extension}");
        let customer = related(invoice, "customer")?;
        let user = user.map(|user| php_array!["displayName" => user.display_name()]);
        let context = php_array![
            "invoice" => Value::Object(invoice.clone()),
            "customer" => customer.map_or(Value::Null, Value::Object),
            "user" => user.map_or(Value::Null, Value::from),
            "company" => php_array![
                "name" => company,
                "email" => mailer.sender(),
                "logo" => self.0.configuration.find("theme.branding.logo"),
            ],
        ];
        let mut message = TemplatedEmail::create(None, None);
        address_to(&mut message, &email_of(invoice)?)?;
        let sender = Address::new(mailer.sender(), company).map_err(invalid)?;
        message
            .from([sender])
            .and_then(|message| message.subject(&subject))
            .and_then(|message| message.text_template(Some("@InvoiceEmailer/send.text.twig")))
            .and_then(|message| message.html_template(Some("@InvoiceEmailer/send.html.twig")))
            .and_then(|message| message.context(context))
            .and_then(|message| {
                message.attach_from_path(
                    file.as_os_str().as_encoded_bytes(),
                    Some(name.as_bytes()),
                    None,
                )
            })
            .map_err(invalid)?;
        mailer.send(message, &locale)
    }
}
