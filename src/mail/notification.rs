//! `src/Mail/SecurityNotificationMailer.php`: tells the users about changes
//! of their accounts.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_mime::Email;
use symfony_routing::url_generator::ReferenceType;
use symfony_translation_contracts::TranslatorInterface as _;
use symfony_twig_bridge::mime::templated_email::{TemplatedEmail, TemplatedEmailExt as _};

use super::{KimaiMailer, Mail, address_to};
use crate::doctrine::entity::{read, read_text, related};
use crate::plugin::plugins;
use crate::routing::Router;
use crate::twig::translator::RequestTranslator;
use crate::user::{display_name_of, language_of};

/// The domain of the texts of the mails.
const DOMAIN: &str = "email";

/// A change of an account.
#[derive(Clone)]
pub enum Change {
    /// The user has another address. The old one is here.
    Email(Object, String),
    /// The user has another name. The old one is here.
    Username(Object, String),
    TotpEnabled(Object),
    TotpDisabled(Object),
    /// The user has a new access token.
    TokenCreated(Object),
    TokenDeleted(Object),
    Password(Object),
}

/// The parts of a mail about a change that are different for each kind.
struct Notice {
    /// The start of the names of the texts.
    prefix: &'static str,
    template: &'static str,
    /// The page of the user that the button opens.
    route: &'static str,
}

/// `SecurityNotificationMailer`.
pub struct SecurityNotificationMailer {
    mailer: KimaiMailer,
    router: Arc<Router>,
    /// `TRUSTED_HOSTS` is set, so the host of a request can be in a link.
    has_trusted_host: bool,
}

/// `trans($id, $parameters, 'email', $language)`.
fn translate(id: &str, parameters: &PhpArray, language: &str) -> Result<String, Thrown> {
    let translator = RequestTranslator::new(language.to_owned());
    let text = translator.trans(Some(id.as_bytes()), parameters, Some(DOMAIN), None)?;
    Ok(text.to_string_lossy().into_owned())
}

/// A mail with a template. Its variables also have the user.
fn templated(
    user: &Object,
    subject: &str,
    template: &str,
    mut variables: PhpArray,
) -> Result<Email, Thrown> {
    variables.insert("user", Value::Object(Object::clone(user)));
    let mut message = TemplatedEmail::create(None, None);
    message
        .subject(subject)
        .and_then(|message| message.html_template(Some(template)))
        .and_then(|message| message.context(variables))
        .map_err(super::exception)?;
    Ok(message)
}

impl SecurityNotificationMailer {
    /// The mailer for the links of a router.
    pub const fn new(mailer: KimaiMailer, router: Arc<Router>, has_trusted_host: bool) -> Self {
        Self {
            mailer,
            router,
            has_trusted_host,
        }
    }

    /// The mailer for a mail with another content.
    pub const fn mailer(&self) -> &KimaiMailer {
        &self.mailer
    }

    /// `kernel.trusted_hosts` has a name.
    pub const fn has_trusted_host(&self) -> bool {
        self.has_trusted_host
    }

    /// Sends the mails about a change. The change is stored, so an error only
    /// goes to the log.
    pub fn notify(&self, change: &Change) {
        for result in self.send_change(change) {
            if let Err(error) = result {
                let message = error.message.to_string_lossy();
                tracing::error!("Failed sending security notification: {message}");
            }
        }
    }

    /// Sends the mails about a change.
    ///
    /// # Errors
    ///
    /// A mail cannot be made or sent.
    pub fn send(&self, change: &Change) -> Result<(), Thrown> {
        self.send_change(change).into_iter().collect()
    }

    /// One result for each mail: the server can refuse the old address of a
    /// user and take the new one.
    fn send_change(&self, change: &Change) -> Vec<Result<(), Thrown>> {
        match change {
            Change::Email(user, previous) => {
                let new = match read_text(user, "email") {
                    Ok(new) => new,
                    Err(error) => return vec![Err(error)],
                };
                [previous, &new]
                    .map(|recipient| self.send_email_changed(user, previous, recipient))
                    .into()
            }
            Change::Username(user, previous) => vec![self.send_username_changed(user, previous)],
            Change::TotpEnabled(user) => {
                let notice = Notice {
                    prefix: "totp_enabled",
                    template: "emails/totp-enabled.html.twig",
                    route: "user_profile_2fa",
                };
                vec![self.send_notice(user, &notice, PhpArray::new())]
            }
            Change::TotpDisabled(user) => {
                let notice = Notice {
                    prefix: "totp_disabled",
                    template: "emails/totp-disabled.html.twig",
                    route: "user_profile_2fa",
                };
                vec![self.send_notice(user, &notice, PhpArray::new())]
            }
            Change::TokenCreated(token) => {
                let notice = Notice {
                    prefix: "access_token_created",
                    template: "emails/access-token-created.html.twig",
                    route: "user_profile_api_token",
                };
                vec![self.send_access_token(token, &notice)]
            }
            Change::TokenDeleted(token) => {
                let notice = Notice {
                    prefix: "access_token_deleted",
                    template: "emails/access-token-deleted.html.twig",
                    route: "user_profile_api_token",
                };
                vec![self.send_access_token(token, &notice)]
            }
            Change::Password(user) => {
                let notice = Notice {
                    prefix: "password_changed",
                    template: "emails/password-changed.html.twig",
                    route: "user_profile_password",
                };
                vec![self.send_notice(user, &notice, PhpArray::new())]
            }
        }
    }

    /// `sendEmailChanged($user, $previousEmail, $recipient)`.
    ///
    /// # Errors
    ///
    /// The mail cannot be made or sent.
    pub fn send_email_changed(
        &self,
        user: &Object,
        previous: &str,
        recipient: &str,
    ) -> Result<(), Thrown> {
        let new = read_text(user, "email")?;
        if !read(user, "enabled")?.is_truthy() || previous.is_empty() || new.is_empty() {
            return Ok(());
        }
        let language = language_of(user)?;
        let variables = php_array![
            "previous_email" => previous,
            "new_email" => new,
            "button_url" => self.user_url("user_profile_edit", user)?,
        ];
        let subject = translate("email_changed.subject", &PhpArray::new(), &language)?;
        let template = "emails/email-changed.html.twig";
        let mut message = templated(user, &subject, template, variables)?;
        address_to(&mut message, recipient)?;
        self.mailer.send(message, &language)
    }

    /// `sendUsernameChanged($user, $previousUsername)`.
    fn send_username_changed(&self, user: &Object, previous: &str) -> Result<(), Thrown> {
        let notice = Notice {
            prefix: "username_changed",
            template: "emails/username-changed.html.twig",
            route: "user_profile_edit",
        };
        let variables = php_array![
            "previous_username" => previous,
            "new_username" => read_text(user, "username")?,
        ];
        self.send_notice(user, &notice, variables)
    }

    /// `sendAccessTokenEmail()`.
    fn send_access_token(&self, token: &Object, notice: &Notice) -> Result<(), Thrown> {
        let Some(user) = related(token, "user")? else {
            return Ok(());
        };
        let variables = php_array!["token_name" => read_text(token, "name")?];
        self.send_notice(&user, notice, variables)
    }

    /// `sendUserEmail()`: a mail to the user whose account has the change.
    fn send_notice(
        &self,
        user: &Object,
        notice: &Notice,
        mut variables: PhpArray,
    ) -> Result<(), Thrown> {
        variables.insert("button_url", self.user_url(notice.route, user)?);
        let language = language_of(user)?;
        let subject = format!("{}.subject", notice.prefix);
        let subject = translate(&subject, &PhpArray::new(), &language)?;
        let message = templated(user, &subject, notice.template, variables)?;
        self.mailer.send_to_user(user, message, &language)
    }

    /// `sendPasswordReset($user, $loginLink)`.
    ///
    /// # Errors
    ///
    /// The mail cannot be made or sent.
    pub fn send_password_reset(&self, user: &Object, link: &str) -> Result<(), Thrown> {
        if read_text(user, "email")?.is_empty() {
            return Ok(());
        }
        let (username, language) = (display_name_of(user)?, language_of(user)?);
        let parameters = php_array!["%username%" => username.as_str()];
        let subject = translate("reset.subject", &parameters, &language)?;
        let variables = php_array!["username" => username, "confirmationUrl" => link];
        let template = "emails/password-reset.html.twig";
        let mut message = templated(user, &subject, template, variables)?;
        address_to(&mut message, &read_text(user, "email")?)?;
        for plugin in plugins() {
            plugin.before_mail(Mail::PasswordReset(user), &mut message)?;
        }
        self.mailer.send_to_user(user, message, &language)
    }

    /// `generateConfirmationEmail()` of `SelfRegistrationController`. The
    /// subject is in the language of the user, and the text in that of the
    /// page.
    ///
    /// # Errors
    ///
    /// The mail cannot be made or sent.
    pub fn send_confirmation(&self, user: &Object, url: &str, locale: &str) -> Result<(), Thrown> {
        let (username, language) = (display_name_of(user)?, language_of(user)?);
        let parameters = php_array!["%username%" => username.as_str()];
        let subject = translate("registration.subject", &parameters, &language)?;
        let variables = php_array!["username" => username, "confirmationUrl" => url];
        let mut message = templated(user, &subject, "emails/confirmation.html.twig", variables)?;
        address_to(&mut message, &read_text(user, "email")?)?;
        for plugin in plugins() {
            plugin.before_mail(Mail::Registration(user), &mut message)?;
        }
        self.mailer.send(message, locale)
    }

    /// `generateUserUrl($route, $user)`: the address of a page of the user;
    /// `null` when the host of the request is not known to be this server.
    fn user_url(&self, route: &str, user: &Object) -> Result<Value, Thrown> {
        if !self.has_trusted_host {
            return Ok(Value::Null);
        }
        let parameters = php_array![
            "username" => read_text(user, "username")?,
            "_locale" => language_of(user)?,
        ];
        let kind = ReferenceType::AbsoluteUrl;
        let url = self.router.generate(route.as_bytes(), parameters, kind);
        Ok(url.map_or(Value::Null, Value::String))
    }
}
