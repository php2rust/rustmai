//! `src/Mail/KimaiMailer.php`: sends the mails of the application.

pub mod notification;

#[expect(
    clippy::disallowed_types,
    reason = "Twig shares its environment as Rc, as PHP shares it"
)]
use std::rc::Rc;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown};
use symfony_event_dispatcher::{EventDispatcher, EventDispatcherInterface as _};
use symfony_mailer::event_listener::message_listener::MessageListener;
use symfony_mailer::{Mailer, MailerInterface as _, Transport};
use symfony_mime::html_to_text_converter::DefaultHtmlToTextConverter;
use symfony_mime::{Address, Email, Error};
use symfony_twig_bridge::mime::body_renderer::{BodyRenderer, TwigEnvironment};
use twig::Environment;

use crate::constants;
use crate::doctrine::entity::{read, text};
use crate::plugin::plugins;
use crate::theme::Theme;
use crate::twig::{Client, Page, Renderer};

/// What a mail is for.
#[derive(Debug, Clone, Copy)]
pub enum Mail<'a> {
    /// `EmailSelfRegistrationEvent`: the link for a new user. The mail is also
    /// one of [`Mail::Other`] after that.
    Registration(&'a Object),
    /// `EmailPasswordResetEvent`: the link for a new password. The mail is also
    /// one of [`Mail::User`] after that.
    PasswordReset(&'a Object),
    /// `UserEmailEvent`: a mail to a user. The program sets the address later.
    User(&'a Object),
    /// `EmailEvent`.
    Other,
}

/// `KimaiMailer`.
pub struct KimaiMailer {
    renderer: Arc<Renderer>,
    /// `MAILER_URL`.
    dsn: String,
    /// `MAILER_FROM`; empty when it is not set.
    from: String,
}

/// The environment for the templates of one mail.
struct MailTwig {
    renderer: Arc<Renderer>,
    locale: String,
}

impl TwigEnvironment for MailTwig {
    #[expect(clippy::disallowed_types, reason = "see the import")]
    fn environment(&self) -> Result<Rc<Environment>, twig::Error> {
        self.renderer.environment(Page {
            theme: Theme::new(&self.locale, "auto"),
            locale: self.locale.clone(),
            route: None,
            user: None,
            client: Client::Browser,
            format_locale: None,
            is_embedded: false,
            query: PhpArray::new(),
        })
    }
}

/// An error of the mail as the exception that PHP throws.
#[expect(
    clippy::needless_pass_by_value,
    reason = "`map_err` gives the error by value"
)]
pub fn exception(error: impl ToString) -> Thrown {
    Thrown::new("RuntimeException", error.to_string(), 0)
}

/// The exception of the mailer. Its code is that of the answer of the server.
#[expect(
    clippy::needless_pass_by_value,
    reason = "`map_err` gives the error by value"
)]
fn refusal(error: symfony_mailer::exception::Error) -> Thrown {
    Thrown::new(error.class().name(), error.message(), error.code())
}

/// The exception for an address or another part of a mail that is not valid.
#[expect(
    clippy::needless_pass_by_value,
    reason = "`map_err` gives the error by value"
)]
pub fn invalid(error: Error) -> Thrown {
    Thrown::new(error.class_name(), error.message(), 0)
}

impl KimaiMailer {
    /// The mailer with the values of `MAILER_URL` and `MAILER_FROM`.
    pub const fn new(renderer: Arc<Renderer>, dsn: String, from: String) -> Self {
        Self {
            renderer,
            dsn,
            from,
        }
    }

    /// `getFromAddress()`: empty when it is not set.
    pub fn sender(&self) -> &str {
        &self.from
    }

    /// `send($message)`. The template has the texts in `locale`.
    ///
    /// # Errors
    ///
    /// There is no address that sends the mail, the template throws, or the
    /// server refuses the mail.
    pub fn send(&self, mut message: Email, locale: &str) -> Result<(), Thrown> {
        for plugin in plugins() {
            plugin.before_mail(Mail::Other, &mut message)?;
        }
        self.deliver(message, locale)
    }

    fn deliver(&self, mut message: Email, locale: &str) -> Result<(), Thrown> {
        if message.get_from().is_empty() {
            if self.from.is_empty() {
                return Err(exception("Missing email \"from\" address"));
            }
            let from = Address::new(&self.from, constants::SOFTWARE).map_err(exception)?;
            message.from([from]).map_err(exception)?;
        }
        let twig = MailTwig {
            renderer: Arc::clone(&self.renderer),
            locale: locale.to_owned(),
        };
        let converter = Arc::new(DefaultHtmlToTextConverter);
        let renderer = BodyRenderer::new(Arc::new(twig), PhpArray::new(), Some(converter), None);
        let listener = MessageListener::new(None, Some(Arc::new(renderer)), &[]);
        let dispatcher = EventDispatcher::new();
        dispatcher
            .add_subscriber(Arc::new(listener.map_err(exception)?))
            .map_err(exception)?;
        let transport = Transport::from_dsn(&self.dsn, Some(Arc::new(dispatcher)), None);
        let mailer = Mailer::new(transport.map_err(refusal)?);
        mailer.send(&message.into(), None).map_err(refusal)
    }

    /// `sendToUser($user, $message)`. A user who is not enabled gets no mail.
    ///
    /// # Errors
    ///
    /// See [`Self::send`].
    pub fn send_to_user(
        &self,
        user: &Object,
        mut message: Email,
        locale: &str,
    ) -> Result<(), Thrown> {
        for plugin in plugins() {
            plugin.before_mail(Mail::User(user), &mut message)?;
        }
        let Some(address) = text(&read(user, "email")?) else {
            return Ok(());
        };
        if !read(user, "enabled")?.is_truthy() {
            return Ok(());
        }
        address_to(&mut message, &address)?;
        self.deliver(message, locale)
    }
}

/// `$message->to(new Address($address))`.
///
/// # Errors
///
/// The address is not valid.
pub fn address_to(message: &mut Email, address: &str) -> Result<(), Thrown> {
    message.to([address]).map(drop).map_err(invalid)
}
