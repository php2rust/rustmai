//! `Service/InvoiceEmailService.php`.

use std::fs::File;
use std::path::PathBuf;

use kimai_rs::controller::locale;
use kimai_rs::doctrine::entity::{read_text, related};
use kimai_rs::invoice::archive::Archive;
use kimai_rs::invoice::entity::CANCELED;
use kimai_rs::locales;
use kimai_rs::mail::{exception, invalid};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_mime::Address;
use symfony_translation_contracts::TranslatorInterface as _;
use symfony_twig_bridge::mime::templated_email::{TemplatedEmail, TemplatedEmailExt as _};

/// Why there is no mail.
pub(crate) enum Refusal {
    /// `InvoiceEmailException`: the name of the text for the user.
    Reason(&'static str),
    /// Another exception.
    Failure(Thrown),
}

impl From<Thrown> for Refusal {
    fn from(error: Thrown) -> Self {
        Self::Failure(error)
    }
}

/// `InvoiceEmailPreview`, and the file.
pub(crate) struct Preview {
    pub number: String,
    pub customer: String,
    pub recipient: String,
    pub sender: String,
    pub subject: String,
    pub attachment: String,
    file: PathBuf,
}

impl Preview {
    /// The object for the template.
    pub(crate) fn to_value(&self) -> Value {
        php_array![
            "invoiceNumber" => self.number.as_str(),
            "customerName" => self.customer.as_str(),
            "recipient" => self.recipient.as_str(),
            "sender" => self.sender.as_str(),
            "subject" => self.subject.as_str(),
            "attachmentName" => self.attachment.as_str(),
        ]
        .into()
    }
}

/// The service for one request.
pub(crate) struct EmailService<'a>(pub &'a Services);

impl EmailService<'_> {
    /// The language of the page.
    fn locale(&self) -> String {
        let request = self.0.request_stack.get_main_request();
        request.map_or_else(|| locales::DEFAULT.to_owned(), |request| locale(&request))
    }

    /// `$translator->trans($id, $parameters)`.
    pub(crate) fn translate(&self, id: &str, parameters: &PhpArray) -> Result<String, Thrown> {
        let translator = RequestTranslator::new(self.locale());
        let text = translator.trans(Some(id.as_bytes()), parameters, None, None);
        Ok(text.map_err(exception)?.to_string_lossy().into_owned())
    }

    /// `preview($invoice)`: checks everything that the mail needs.
    pub(crate) fn preview(&self, invoice: &Object) -> Result<Preview, Refusal> {
        if read_text(invoice, "status")? == CANCELED {
            return Err(Refusal::Reason("invoice.emailer.error.canceled"));
        }
        let customer = related(invoice, "customer")?
            .ok_or(Refusal::Reason("invoice.emailer.error.missing_customer"))?;
        let email = read_text(&customer, "email")?;
        let email = email.trim();
        if email.is_empty() {
            return Err(Refusal::Reason("invoice.emailer.error.missing_recipient"));
        }
        let recipient = Address::new(email, "")
            .map_err(|_| Refusal::Reason("invoice.emailer.error.invalid_recipient"))?;
        let archive = Archive::new(&self.0.config().data_dir);
        let file = archive
            .find(&read_text(invoice, "invoiceFilename")?)
            .filter(|file| File::open(file).is_ok())
            .ok_or(Refusal::Reason("invoice.emailer.error.missing_file"))?;
        let sender = self.0.notifications.mailer().sender().to_owned();
        if sender.is_empty() {
            return Err(Refusal::Reason("invoice.emailer.error.missing_sender"));
        }
        let number = read_text(invoice, "invoiceNumber")?;
        let mut name = read_text(&customer, "company")?;
        if matches!(name.as_str(), "" | "0") {
            name = read_text(&customer, "name")?;
        }
        let name = match name.trim() {
            "" => self.translate("invoice.emailer.unknown_customer", &PhpArray::new())?,
            name => name.to_owned(),
        };
        let parameters = php_array!["%number%" => number.as_str()];
        Ok(Preview {
            subject: self.translate("invoice.emailer.subject", &parameters)?,
            number,
            customer: name,
            recipient: String::from_utf8_lossy(recipient.get_address()).into_owned(),
            sender,
            attachment: file
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
            file,
        })
    }

    /// `send($invoice, $user)`.
    pub(crate) fn send(&self, invoice: &Object) -> Result<(), Refusal> {
        let preview = self.preview(invoice)?;
        let mut message = TemplatedEmail::create(None, None);
        message
            .to([preview.recipient.as_str()])
            .and_then(|message| message.subject(&preview.subject))
            .and_then(|message| message.text_template(Some("@InvoiceEmailer/send.text.twig")))
            .and_then(|message| message.html_template(Some("@InvoiceEmailer/send.html.twig")))
            .and_then(|message| {
                message.context(php_array!["invoice" => Value::Object(invoice.clone())])
            })
            .and_then(|message| {
                message.attach_from_path(
                    preview.file.as_os_str().as_encoded_bytes(),
                    Some(preview.attachment.as_bytes()),
                    None,
                )
            })
            .map_err(invalid)?;
        let mailer = self.0.notifications.mailer();
        Ok(mailer.send(message, &self.locale())?)
    }
}
