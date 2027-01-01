//! `Controller/HolidayUiTrait.php`: what the pages have in common.

use kimai_rs::controller::entity_pages::redirect_after_create;
use kimai_rs::controller::form_page::empty_response;
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    access_denied, deny_access_unless_granted, flash, locale, number_of, redirect_to, render, url,
};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::intl_format::{Number, NumberFormatter};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_form::extension::core::types::form_type;
use symfony_form::form_error::FormError;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use symfony_security_csrf::CsrfToken;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::access::Access;
use crate::model::current_year;
use crate::store::Store;

/// The event of a browser that shows the page again.
pub(crate) const RELOAD: &str = "kpu.reload";
/// The kind of the message with a result.
const RESULT: &str = "kpu_result";
const FLASH_MESSAGES: &str = "flashmessages";
const FOUND: i64 = 302;
const OK: i64 = 200;
const BAD_REQUEST: i64 = 400;

/// A page of the plugin with the values that its address needs.
#[derive(Debug, Clone)]
pub(crate) struct Target {
    pub(crate) route: &'static str,
    pub(crate) values: PhpArray,
}

impl Target {
    pub(crate) const fn new(route: &'static str, values: PhpArray) -> Self {
        Self { route, values }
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

/// One request of a user.
pub(crate) struct Page<'a> {
    pub(crate) access: Access<'a>,
    pub(crate) request: &'a RequestHandle,
    texts: RequestTranslator,
}

impl<'a> Page<'a> {
    pub(crate) fn open(
        services: &'a Services,
        request: &'a RequestHandle,
    ) -> Result<Self, Throwable> {
        Ok(Self {
            access: Access::new(services)?,
            texts: RequestTranslator::new(locale(request)),
            request,
        })
    }

    /// The same for a page that needs a permission.
    pub(crate) fn new(
        services: &'a Services,
        request: &'a RequestHandle,
        permission: &str,
    ) -> Result<Self, Throwable> {
        deny_access_unless_granted(services, permission)?;
        Self::open(services, request)
    }

    pub(crate) fn services(&self) -> &'a Services {
        self.access.services
    }

    pub(crate) fn store(&self) -> Store<'a> {
        Store(&self.access.services.database)
    }

    /// `trans($key, $values)`.
    pub(crate) fn trans(&self, key: &str, values: &PhpArray) -> Result<String, Throwable> {
        self.trans_in(key, values, None)
    }

    /// `trans($key, $values, $domain)`.
    pub(crate) fn trans_in(
        &self,
        key: &str,
        values: &PhpArray,
        domain: Option<&str>,
    ) -> Result<String, Throwable> {
        let text = self.texts.trans(Some(key.as_bytes()), values, domain, None);
        Ok(text.map_err(throwable)?.to_string_lossy().into_owned())
    }

    /// The text with this key.
    pub(crate) fn text(&self, key: &str) -> Result<String, Throwable> {
        self.trans(key, &PhpArray::new())
    }

    /// A message for the next page.
    pub(crate) fn message(&self, key: &str) -> Result<String, Throwable> {
        self.trans_in(key, &PhpArray::new(), Some(FLASH_MESSAGES))
    }

    pub(crate) fn url(&self, route: &str, values: PhpArray) -> Result<Value, Throwable> {
        url(self.services(), route, values)
    }

    /// `validYear($request)`: the year of the address, or this year.
    pub(crate) fn year(&self) -> Result<i64, Throwable> {
        let year = self.number("year")?;
        let is_valid = (1000..=9999).contains(&year);
        Ok(if is_valid { year } else { current_year() })
    }

    /// `$request->query->getInt($name)`.
    pub(crate) fn number(&self, name: &str) -> Result<i64, Throwable> {
        self.request
            .with(|request| number_of(request.query(), name))
    }

    pub(crate) fn is_post(&self) -> bool {
        let is_post = self.request.with_mut(|request| request.is_method("POST"));
        is_post.unwrap_or_default()
    }

    fn header(&self, name: &str) -> String {
        let header = self
            .request
            .with(|request| request.headers().get(name, None));
        header.map_or_else(String::new, |header| header.to_string_lossy().into_owned())
    }

    /// `assertCsrf($request, $id)`.
    pub(crate) fn check_token(&self, id: &str) -> Result<(), Throwable> {
        let sent = self
            .request
            .with(|request| request.request().get("_token", Value::Null));
        let sent = sent.map_err(throwable)?;
        let sent = sent
            .to_php_string()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let token = CsrfToken::new(id, Some(&sent));
        let is_valid = self.services().csrf_tokens.is_token_valid(&token);
        if is_valid.map_err(throwable)? {
            Ok(())
        } else {
            Err(access_denied("Invalid CSRF token"))
        }
    }

    /// `createForm($class, $data, $options)` for a dialog.
    pub(crate) fn form(
        &self,
        class: &str,
        data: Value,
        action: Value,
    ) -> Result<FormRef, Throwable> {
        let options = php_array![
            "action" => action,
            "method" => "POST",
            "attr" => php_array!["data-form-event" => RELOAD],
        ];
        self.services()
            .form_factory(self.request, &self.access.user)?
            .create(class, data, options)
            .map_err(throwable)
    }

    /// `createNamed('', FormType::class, null, …)`: a form with only a button.
    pub(crate) fn plain_form(
        &self,
        token: &str,
        action: Value,
        event: &str,
    ) -> Result<FormRef, Throwable> {
        let options = php_array![
            "action" => action,
            "method" => "POST",
            "csrf_field_name" => "_token",
            "csrf_token_id" => token,
            "attr" => php_array!["data-form-event" => event],
        ];
        self.services()
            .form_factory(self.request, &self.access.user)?
            .create_named("", form_type::CLASS, Value::Null, options)
            .map_err(throwable)
    }

    /// `createFormForGetRequest()` with one list, which sends itself.
    pub(crate) fn choice_form(
        &self,
        action: Value,
        class: &str,
        field: &PhpArray,
        (name, selected): (&str, Value),
    ) -> Result<Value, Throwable> {
        let options = php_array![
            "method" => "GET",
            "action" => action,
            "csrf_protection" => false,
        ];
        let mut data = PhpArray::new();
        data.insert(name, selected);
        let form = self
            .services()
            .form_factory(self.request, &self.access.user)?
            .create_named("", form_type::CLASS, data.into(), options)
            .map_err(throwable)?;
        form.add(name.into(), Some(class), field)
            .map_err(throwable)?;
        let view = form.create_view(None).map_err(throwable)?;
        Ok(view_object(&view))
    }

    /// Shows the reason in the form, or at its field.
    pub(crate) fn add_error(
        &self,
        form: &FormRef,
        field: Option<&str>,
        key: &str,
    ) -> Result<(), Throwable> {
        let error = FormError::message(self.message(key)?);
        match field {
            Some(field) => form
                .get(field)
                .and_then(|field| field.add_error(error))
                .map_err(throwable),
            None => form.add_error(error).map_err(throwable),
        }
    }

    pub(crate) fn render(
        &self,
        template: &str,
        parameters: PhpArray,
    ) -> Result<Response, Throwable> {
        let template = format!("@Holiday/{template}.html.twig");
        render(self.services(), self.request, &template, parameters)
    }

    /// A number with at most two decimals, for a file.
    pub(crate) fn amount(&self, number: f64) -> Result<String, Throwable> {
        let amount = || {
            let locale = locale(self.request);
            let mut formatter = NumberFormatter::new(Some(&locale), NumberFormatter::DECIMAL)?;
            formatter.set_attribute(NumberFormatter::MAX_FRACTION_DIGITS, Number::Int(2))?;
            formatter.set_attribute(NumberFormatter::GROUPING_USED, Number::Int(0))?;
            formatter.format(Number::Float(number), NumberFormatter::TYPE_DEFAULT)
        };
        let amount = amount()
            .map_err(|error| Thrown::new("IntlException", error.to_string(), 0))
            .map_err(throwable)?;
        Ok(amount.unwrap_or_default())
    }

    /// `addFlash('kpu_result', $message)`.
    pub(crate) fn flash_result(&self, message: &str) -> Result<(), Throwable> {
        flash(self.request, RESULT, message)
    }

    /// `flashSuccess($message)`.
    pub(crate) fn flash_success(&self, message: &str) -> Result<(), Throwable> {
        flash(self.request, "success", message)
    }

    pub(crate) fn redirect(&self, target: Target) -> Result<Response, Throwable> {
        let url = self.url(target.route, target.values)?;
        redirect_to(url.to_php_string().unwrap_or_default(), FOUND)
    }

    /// `formSuccess($request, $route, $parameters, $keepUrl)`.
    pub(crate) fn done(&self, target: Target, after: After) -> Result<Response, Throwable> {
        let asked = self.header("X-Requested-With").to_lowercase();
        if !asked.contains("kimai-modal") {
            return self.redirect(target);
        }
        match after {
            After::Stay => empty_response(),
            After::Open => redirect_after_create(&self.url(target.route, target.values)?),
        }
    }

    /// `actionResult()`: the answer for a button of a list.
    pub(crate) fn answer(
        &self,
        message: &str,
        undo: Option<PhpArray>,
        target: Target,
        status: i64,
    ) -> Result<Response, Throwable> {
        let is_script = self.request.with(Request::is_xml_http_request);
        if is_script || self.header("Accept").contains("application/json") {
            let mut data = php_array!["message" => message];
            if let Some(undo) = undo {
                data.insert("undo", undo.into());
            }
            return json(data.into(), status);
        }
        let kind = if status >= BAD_REQUEST {
            "error"
        } else {
            RESULT
        };
        flash(self.request, kind, message)?;
        self.redirect(target)
    }

    /// The answer for a button that did its work.
    pub(crate) fn success(
        &self,
        message: &str,
        undo: Option<PhpArray>,
        target: Target,
    ) -> Result<Response, Throwable> {
        self.answer(message, undo, target, OK)
    }
}

/// `new JsonResponse($data, $status)`.
pub(crate) fn json(data: Value, status: i64) -> Result<Response, Throwable> {
    JsonResponse::new(data, status, Vec::<(&str, &str)>::new(), false)
        .map(Response::from)
        .map_err(throwable)
}

/// A form for a template.
pub(crate) fn form_view(form: &FormRef) -> Result<Value, Throwable> {
    let view = form.create_view(None).map_err(throwable)?;
    Ok(view_object(&view))
}

/// The titles of a page with its help.
pub(crate) fn setup(title: &str, help: &'static str) -> Value {
    PageSetup::new(title.to_owned()).with_help(help).value()
}
