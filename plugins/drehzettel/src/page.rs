//! `Service/PageSetups.php`, `Service/EngagementAccess.php` and
//! `Controller/KpuFormSuccessTrait.php`: what the pages have in common.

use kimai_rs::controller::entity_pages::redirect_after_create;
use kimai_rs::controller::form_page::{empty_response, flash_error};
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    access_denied, deny_access_unless_granted, flash, locale, redirect_to, render, signed_in, url,
};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::User;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::extension::core::types::form_type;
use symfony_form::form_error::FormError;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_csrf::CsrfToken;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::film::Film;
use crate::model::Engagement;
use crate::store::Store;

pub(crate) const OWN: &str = "drehzettel";
pub(crate) const MANAGE: &str = "drehzettel_manage";
/// The event of a browser that shows the page again.
const RELOAD: &str = "kpu.reload";
/// The kind of the message with a result.
const RESULT: &str = "kpu_result";
const HELP: &str = "https://github.com/shrippen/kimai-drehzettel-bundle#readme";
const FOUND: i64 = 302;

/// A page of the plugin with the values that its address needs.
#[derive(Debug, Clone)]
pub(crate) struct Target {
    pub(crate) route: &'static str,
    pub(crate) values: PhpArray,
}

impl Target {
    pub(crate) fn new(route: &'static str, values: PhpArray) -> Self {
        Self { route, values }
    }

    /// A page without values.
    pub(crate) fn plain(route: &'static str) -> Self {
        Self::new(route, PhpArray::new())
    }

    pub(crate) fn of(route: &'static str, id: i64) -> Self {
        Self::new(route, php_array!["id" => id])
    }
}

/// What the page does after the user sent a form of a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum After {
    /// The page behind the dialog shows its data again.
    Stay,
    /// The browser opens the other page.
    Open,
}

pub(crate) fn not_found(message: &str) -> Throwable {
    HttpException::not_found(HttpArgs::message(message)).throwable()
}

/// `canManage()`.
pub(crate) fn can_manage(services: &Services) -> Result<bool, Throwable> {
    services.is_granted(MANAGE)
}

/// `canView($engagement)`.
pub(crate) fn can_view(
    services: &Services,
    user: &User,
    engagement: &Engagement,
) -> Result<bool, Throwable> {
    let is_own = engagement.user.id() == user.id();
    Ok(can_manage(services)? || (is_own && services.is_granted(OWN)?))
}

fn translated(
    texts: &RequestTranslator,
    key: &str,
    values: &PhpArray,
) -> Result<String, Throwable> {
    let text = texts.trans(Some(key.as_bytes()), values, None, None);
    Ok(text.map_err(throwable)?.to_string_lossy().into_owned())
}

/// `create($action, $part, $payload)` of `PageSetups`.
fn setup(
    texts: &RequestTranslator,
    action: &'static str,
    part: Option<&str>,
    payload: PhpArray,
) -> Result<Value, Throwable> {
    let mut title = translated(texts, "drehzettel.menu", &PhpArray::new())?;
    if let Some(part) = part.filter(|part| !part.is_empty()) {
        title = format!("{title} · {part}");
    }
    let setup = PageSetup::new(title).with_entity_actions(action, "index", payload);
    Ok(setup.with_help(HELP).value())
}

/// The title of a page without a part.
pub(crate) fn plain_setup(locale: String, action: &'static str) -> Result<Value, Throwable> {
    setup(
        &RequestTranslator::new(locale),
        action,
        None,
        PhpArray::new(),
    )
}

/// One request of a user.
pub(crate) struct Page<'a> {
    pub(crate) services: &'a Services,
    pub(crate) request: &'a RequestHandle,
    pub(crate) user: User,
    texts: RequestTranslator,
}

impl<'a> Page<'a> {
    pub(crate) fn new(
        services: &'a Services,
        request: &'a RequestHandle,
        permission: &str,
    ) -> Result<Self, Throwable> {
        deny_access_unless_granted(services, permission)?;
        Ok(Self {
            services,
            request,
            user: signed_in(services)?,
            texts: RequestTranslator::new(locale(request)),
        })
    }

    pub(crate) fn store(&self) -> Store<'a> {
        Store(&self.services.database)
    }

    pub(crate) fn film(&self) -> Film<'a> {
        Film::new(&self.services.database)
    }

    /// The engagement of the address, if the user can see it.
    pub(crate) fn engagement(&self, id: i64) -> Result<Engagement, Throwable> {
        let engagement = self.store().engagement(id).map_err(throwable)?;
        let engagement = engagement.ok_or_else(|| not_found("Unknown engagement."))?;
        if can_view(self.services, &self.user, &engagement)? {
            Ok(engagement)
        } else {
            Err(access_denied("This engagement belongs to someone else."))
        }
    }

    /// `trans($key, $values)`.
    pub(crate) fn trans(&self, key: &str, values: &PhpArray) -> Result<String, Throwable> {
        translated(&self.texts, key, values)
    }

    /// The text with this key.
    pub(crate) fn text(&self, key: &str) -> Result<String, Throwable> {
        self.trans(key, &PhpArray::new())
    }

    pub(crate) fn url(&self, target: Target) -> Result<Value, Throwable> {
        url(self.services, target.route, target.values)
    }

    /// `create($action, $part, $payload)`: the title and the buttons.
    pub(crate) fn setup(
        &self,
        action: &'static str,
        part: Option<&str>,
        payload: PhpArray,
    ) -> Result<Value, Throwable> {
        setup(&self.texts, action, part, payload)
    }

    pub(crate) fn form(
        &self,
        class: &str,
        data: Value,
        options: PhpArray,
    ) -> Result<FormRef, Throwable> {
        self.services
            .form_factory(self.request, &self.user)?
            .create(class, data, options)
            .map_err(throwable)
    }

    /// The same for a dialog: the page behind it shows its data again.
    pub(crate) fn dialog(
        &self,
        class: &str,
        data: Value,
        action: Target,
        mut options: PhpArray,
    ) -> Result<FormRef, Throwable> {
        options.insert("action", self.url(action)?);
        options.insert("attr", php_array!["data-form-event" => RELOAD].into());
        self.form(class, data, options)
    }

    /// `createFormBuilder(null, …)->getForm()`: a form with only a button.
    pub(crate) fn plain_form(&self, token: &str, action: Target) -> Result<FormRef, Throwable> {
        let options = php_array![
            "csrf_token_id" => token,
            "action" => self.url(action)?,
            "method" => "POST",
        ];
        self.form(form_type::CLASS, Value::Null, options)
    }

    /// Shows the reason in the form, or at its field.
    pub(crate) fn add_error(
        &self,
        form: &FormRef,
        field: Option<&str>,
        key: &str,
    ) -> Result<(), Throwable> {
        let error = FormError::message(self.text(key)?);
        let result = match field {
            Some(field) => form.get(field).and_then(|field| field.add_error(error)),
            None => form.add_error(error),
        };
        result.map_err(throwable)
    }

    /// `isCsrfTokenValid($id, $request->request->get('_token'))`.
    pub(crate) fn has_token(&self, id: &str) -> Result<bool, Throwable> {
        let sent = self
            .request
            .with(|request| request.request().get("_token", Value::Null));
        let sent = sent.map_err(throwable)?.to_php_string().unwrap_or_default();
        let token = CsrfToken::new(id, Some(&sent.to_string_lossy()));
        let is_valid = self.services.csrf_tokens.is_token_valid(&token);
        is_valid.map_err(throwable)
    }

    pub(crate) fn render(
        &self,
        template: &str,
        parameters: PhpArray,
    ) -> Result<Response, Throwable> {
        let template = format!("@Drehzettel/drehzettel/{template}.html.twig");
        render(self.services, self.request, &template, parameters)
    }

    pub(crate) fn flash_success(&self, message: &str) -> Result<(), Throwable> {
        flash(self.request, "success", message)
    }

    pub(crate) fn flash_error(&self, message: &str) -> Result<(), Throwable> {
        flash_error(self.request, "", message)
    }

    /// `addFlash('kpu_result', $message)`.
    pub(crate) fn flash_result(&self, message: &str) -> Result<(), Throwable> {
        flash(self.request, RESULT, message)
    }

    pub(crate) fn redirect(&self, target: Target) -> Result<Response, Throwable> {
        let url = self.url(target)?;
        redirect_to(url.to_php_string().unwrap_or_default(), FOUND)
    }

    /// `kpuFormSuccess($request, $route, $parameters, $keepUrl)`.
    pub(crate) fn done(&self, target: Target, after: After) -> Result<Response, Throwable> {
        let asked = self
            .request
            .with(|request| request.headers().get("X-Requested-With", None));
        let asked = asked.unwrap_or_default().to_string_lossy().to_lowercase();
        if !asked.contains("kimai-modal") {
            return self.redirect(target);
        }
        match after {
            After::Stay => empty_response(),
            After::Open => redirect_after_create(&self.url(target)?),
        }
    }
}

/// A form for a template.
pub(crate) fn form_view(form: &FormRef) -> Result<Value, Throwable> {
    let view = form.create_view(None).map_err(throwable)?;
    Ok(view_object(&view))
}
