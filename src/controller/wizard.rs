//! `src/Controller/WizardController.php`: the first steps of a new user, and
//! the new password that an administrator asks for.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_form::extension::core::types::hidden_type;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FORM_TYPE;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::entity_pages::signed_in;
use super::form_page::is_sent;
use super::timesheet_form::find;
use super::{
    Body, action, deny_access_unless_granted, locale, redirect_to, redirect_to_route, render, url,
};
use crate::doctrine::entity::text;
use crate::doctrine::mapping::USER;
use crate::error::throwable;
use crate::form::entity::{TIMEZONE_TYPE, USER_LANGUAGE_TYPE, USER_LOCALE_TYPE};
use crate::form::preferences::SKIN_TYPE;
use crate::form::user_access::USER_PASSWORD_TYPE;
use crate::services::Services;
use crate::user::entity::{set_preference, set_requires_password_reset};
use crate::user::service::add_default_preferences;
use crate::user::{User, language_of, preference_of, timezone_of};
use crate::wizard;

const CLASS: &str = "App\\Controller\\WizardController";
/// The page after the last step.
const FINISH: &str = "wizard_finish";
/// The page that sends the user to the next step.
const NEXT: &str = "wizard_next";
/// The preference with the steps that the user has seen.
const SEEN: &str = "__wizards__";
/// `User::DEFAULT_LANGUAGE`.
const DEFAULT_LANGUAGE: &str = "en";
/// The fields of the step with the profile: their preferences and types.
const FIELDS: [(&str, &str); 4] = [
    ("language", USER_LANGUAGE_TYPE),
    ("locale", USER_LOCALE_TYPE),
    ("timezone", TIMEZONE_TYPE),
    ("skin", SKIN_TYPE),
];

pub(super) fn class(services: &Arc<Services>) -> Class {
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let from = Parameter::new("from").typed("string");
    Class::new(CLASS)
        .with_method(action("next", vec![], next))
        .with_method(action("previous", vec![from], previous))
        .with_method(action("intro", vec![], intro))
        .with_method(action("profile", vec![], profile))
        .with_method(action("password", vec![], password))
        .with_method(action("finish", vec![], finish))
}

/// The signed-in user, with the entity to change.
struct Account<'a> {
    services: &'a Arc<Services>,
    request: &'a RequestHandle,
    viewer: User,
    entity: Object,
}

impl<'a> Account<'a> {
    fn new(services: &'a Arc<Services>, request: &'a RequestHandle) -> Result<Self, Throwable> {
        let viewer = viewer(services)?;
        let entity = find(services, USER, viewer.id())?;
        // `UserProfileSubscriber` prepares the signed-in user.
        add_default_preferences(&services.configuration, &entity).map_err(throwable)?;
        Ok(Self {
            services,
            request,
            viewer,
            entity,
        })
    }

    /// `setWizardAsSeen($wizard)`.
    fn see(&self, step: &str) -> Result<(), Throwable> {
        if self.viewer.has_seen_wizard(step) {
            return Ok(());
        }
        let seen = preference_of(&self.entity, SEEN).map_err(throwable)?;
        let seen = seen.unwrap_or_default();
        let known = seen.split(',').filter(|name| !matches!(*name, "" | "0"));
        let seen: Vec<_> = known.chain([step]).collect();
        set_preference(&self.entity, SEEN, Some(&seen.join(","))).map_err(throwable)
    }

    /// `saveUser($user)`.
    fn save(&self) -> Result<(), Throwable> {
        let service = self.services.user_service(self.request, &self.viewer)?;
        let saved = service.save(&self.entity);
        saved.map_err(|error| throwable(error.into_thrown()))?;
        self.services.update_user(&self.entity)
    }

    /// The form of the step with the profile.
    fn profile_form(&self) -> Result<FormRef, Throwable> {
        let mut data = PhpArray::new();
        for (name, value) in self.profile().map_err(throwable)? {
            data.insert(name, value.into());
        }
        data.insert("reload", "0".into());
        let action = url(self.services, "wizard_profile", PhpArray::new())?;
        let options = php_array!["action" => action, "method" => "POST"];
        let builder = self
            .services
            .form_factory(self.request, &self.viewer)?
            .create_builder(FORM_TYPE, data.into(), options)
            .map_err(throwable)?;
        for (name, class) in FIELDS {
            let mut options = PhpArray::new();
            if class == USER_LOCALE_TYPE {
                options.insert("help", Value::Null);
            }
            builder
                .add(name.into(), Some(class), options)
                .map_err(throwable)?;
        }
        builder
            .add("reload".into(), Some(hidden_type::CLASS), PhpArray::new())
            .and_then(|_| builder.get_form())
            .map_err(throwable)
    }

    /// The values that the form starts with.
    fn profile(&self) -> Result<[(&'static str, String); 4], Thrown> {
        let stored = |name| preference_of(&self.entity, name);
        let or_page = |value: Option<String>| value.unwrap_or_else(|| locale(self.request));
        Ok([
            ("language", or_page(stored("language")?)),
            ("locale", or_page(stored("locale")?)),
            ("timezone", timezone_of(&self.entity)?),
            ("skin", stored("skin")?.unwrap_or_else(|| "default".into())),
        ])
    }

    /// Gives the values of the form to the user.
    fn change_profile(&self, sent: &PhpArray) -> Result<(), Thrown> {
        for (name, _) in FIELDS {
            let value = sent.get(&Key::from(name)).and_then(text);
            let value = match name {
                "language" | "locale" => value.or_else(|| Some(DEFAULT_LANGUAGE.to_owned())),
                "timezone" => value.or_else(|| Some(self.viewer.request_timezone().to_owned())),
                _ => value,
            };
            set_preference(&self.entity, name, value.as_deref())?;
        }
        Ok(())
    }
}

/// The signed-in user, who must have typed the password in this session.
fn viewer(services: &Services) -> Result<User, Throwable> {
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    signed_in(services)
}

/// `next()`: the first step that the user has not seen.
fn next(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let step = wizard::first_unseen(&viewer(services)?);
    redirect_to_route(services, request, step.map_or(FINISH, |step| step.route))
}

/// `previous($from)`: the step before another one.
fn previous(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    viewer(services)?;
    let from = arguments.get(1).and_then(text).unwrap_or_default();
    let step = wizard::previous(&from);
    redirect_to_route(
        services,
        request,
        step.map_or("wizard_intro", |step| step.route),
    )
}

/// `getNavigation($user, $currentStepId)`: the routes of the buttons.
fn navigation(id: &str) -> PhpArray {
    let previous = wizard::previous(id);
    php_array![
        "previous" => previous.map_or(Value::Null, |step| step.route.into()),
        "next" => wizard::next(id).map_or(FINISH, |step| step.route),
    ]
}

/// `intro()`.
fn intro(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let account = Account::new(services, request)?;
    if !account.viewer.has_seen_wizard(wizard::INTRO) {
        account.see(wizard::INTRO)?;
        account.save()?;
    }
    render(
        services,
        request,
        "wizard/intro.html.twig",
        navigation(wizard::INTRO),
    )
}

/// `profile()`.
fn profile(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let account = Account::new(services, request)?;
    let form = account.profile_form()?;
    if is_sent(request, &form)? {
        let sent = form.get_data().map_err(throwable)?;
        let sent = sent.as_array().cloned().unwrap_or_default();
        account.change_profile(&sent).map_err(throwable)?;
        account.see(wizard::PROFILE)?;
        account.save()?;
        // A new language shows the same page again.
        let is_reload = sent.get(&Key::from("reload")).and_then(text).as_deref() == Some("1");
        let route = if is_reload { "wizard_profile" } else { NEXT };
        let language = language_of(&account.entity).map_err(throwable)?;
        let address = url(services, route, php_array!["_locale" => language])?;
        return redirect_to(address.to_php_string().unwrap_or_default(), 302);
    }
    let view = form.create_view(None).map_err(throwable)?;
    let mut parameters = navigation(wizard::PROFILE);
    parameters.insert("form", view_object(&view));
    render(services, request, "wizard/profile.html.twig", parameters)
}

/// `password()`: a new password without the old one, only while the user
/// must change it.
fn password(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let account = Account::new(services, request)?;
    if !account.viewer.requires_password_reset() {
        return redirect_to_route(services, request, "homepage");
    }
    let options = php_array![
        "action" => url(services, "wizard_password", PhpArray::new())?,
        "method" => "POST",
        "deny_current_password" => true,
    ];
    let form = services
        .form_factory(request, &account.viewer)?
        .create(
            USER_PASSWORD_TYPE,
            Value::Object(account.entity.clone()),
            options,
        )
        .map_err(throwable)?;
    if is_sent(request, &form)? {
        set_requires_password_reset(&account.entity, false).map_err(throwable)?;
        account.save()?;
        return redirect_to_route(services, request, NEXT);
    }
    let view = form.create_view(None).map_err(throwable)?;
    let parameters = php_array!["form" => view_object(&view)];
    render(services, request, "wizard/password.html.twig", parameters)
}

/// `finish()`.
fn finish(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    viewer(services)?;
    let last = wizard::STEPS.last().map(|step| step.route);
    let parameters = php_array!["previous" => last.map_or(Value::Null, Value::from)];
    render(services, request, "wizard/done.html.twig", parameters)
}
