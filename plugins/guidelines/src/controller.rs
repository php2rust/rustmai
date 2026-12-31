//! `Controller/GuidelinesSettingsController.php`: the page with the text and
//! the rules.

use std::sync::Arc;

use kimai_rs::controller::form_page::flash_error;
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    action, deny_access_unless_granted, flash, redirect_to_route, render, signed_in,
};
use kimai_rs::error::throwable;
use kimai_rs::repository::configuration::save as save_settings;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_csrf::CsrfToken;

use crate::settings::{
    CONTENT, DESCRIPTION_MIN_LENGTH, DESCRIPTION_REQUIRED, DESCRIPTION_REQUIRED_SINCE,
    FUTURE_MINUTES, FUTURE_MODE, MAX_CONTENT_LENGTH, MAX_FUTURE_MINUTES, MAX_MIN_LENGTH,
    MODE_KIMAI, MODES, Settings, UPDATED_AT, UPDATED_BY, is_date,
};

const CLASS: &str = "KimaiPlugin\\GuidelinesBundle\\Controller\\GuidelinesSettingsController";
pub(crate) const ROUTE: &str = "guidelines_settings";
pub(crate) const PERMISSION: &str = "guidelines_edit";
const OK: i64 = 200;
const UNPROCESSABLE: i64 = 422;
/// The characters that `trim()` removes.
const BLANKS: [char; 6] = [' ', '\n', '\r', '\t', '\u{b}', '\0'];

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "edit", vec![], edit))
        .with_method(action(services, CLASS, "save", vec![], save))
}

/// The fields of the page.
struct Fields {
    content: String,
    is_required: bool,
    min_length: i64,
    since: String,
    future_mode: String,
    future_minutes: i64,
}

impl Fields {
    fn stored(settings: &Settings<'_>) -> Self {
        Self {
            content: settings.content(),
            is_required: settings.is_description_required(),
            min_length: settings.min_length(),
            since: settings.required_since().unwrap_or_default(),
            future_mode: settings.future_mode().to_owned(),
            future_minutes: settings.future_minutes(),
        }
    }

    fn sent(request: &RequestHandle) -> Result<Self, Throwable> {
        let content = field(request, "content", "")?.replace("\r\n", "\n");
        let since = field(request, "description_required_since", "")?;
        let future_mode = field(request, "future_mode", MODE_KIMAI)?;
        request.with(|request| {
            let bag = request.request();
            let number = |name| bag.get_int(name, 0).map_err(throwable);
            let is_required = bag.get_boolean("description_required", false);
            Ok(Self {
                content: content.trim_matches(BLANKS).to_owned(),
                is_required: is_required.map_err(throwable)?,
                min_length: number("description_min_length")?,
                since: since.trim_matches(BLANKS).to_owned(),
                future_mode,
                future_minutes: number("future_minutes")?,
            })
        })
    }

    fn value(&self) -> PhpArray {
        php_array![
            "content" => self.content.as_str(),
            "description_required" => self.is_required,
            "description_min_length" => self.min_length,
            "description_required_since" => self.since.as_str(),
            "future_mode" => self.future_mode.as_str(),
            "future_minutes" => self.future_minutes,
        ]
    }

    /// The messages about the fields that are not valid.
    fn errors(&self) -> PhpArray {
        let max = |max: i64| php_array!["%max%" => max];
        let max_length = i64::try_from(MAX_CONTENT_LENGTH).unwrap_or(i64::MAX);
        let is_long = self.content.chars().count() > MAX_CONTENT_LENGTH;
        let has_mode = MODES.contains(&self.future_mode.as_str());
        let errors = [
            (is_long, "content_too_long", max(max_length)),
            (
                !(1..=MAX_MIN_LENGTH).contains(&self.min_length),
                "min_length",
                max(MAX_MIN_LENGTH),
            ),
            (
                !self.since.is_empty() && !is_date(&self.since),
                "since_invalid",
                PhpArray::new(),
            ),
            (
                self.is_required && self.since.is_empty(),
                "since_required",
                PhpArray::new(),
            ),
            (!has_mode, "future_mode_invalid", PhpArray::new()),
            (
                !(1..=MAX_FUTURE_MINUTES).contains(&self.future_minutes),
                "future_minutes",
                max(MAX_FUTURE_MINUTES),
            ),
        ];
        let errors = errors.into_iter().filter(|(is_wrong, _, _)| *is_wrong);
        PhpArray::list(errors.map(|(_, name, parameters)| {
            let key = format!("guidelines.error.{name}");
            Value::from(php_array!["key" => key, "params" => parameters])
        }))
    }
}

/// `(string) $request->request->get($name, $default)`.
fn field(request: &RequestHandle, name: &str, default: &str) -> Result<String, Throwable> {
    let value = request.with(|request| request.request().get_string(name, default));
    let value = value.map_err(throwable)?;
    Ok(value.to_string_lossy().into_owned())
}

/// `edit()`.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let fields = Fields::stored(&Settings(&services.configuration));
    page(services, request, &fields, PhpArray::new(), false)
}

/// `save($request)`.
fn save(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let token = field(request, "_token", "")?;
    let token = CsrfToken::new(ROUTE, Some(&token));
    let is_valid = services.csrf_tokens.is_token_valid(&token);
    if !is_valid.map_err(throwable)? {
        flash_error(request, "", "action.csrf.error")?;
        return redirect_to_route(services, request, ROUTE);
    }
    let fields = Fields::sent(request)?;
    if field(request, "action", "")? == "preview" {
        return page(services, request, &fields, PhpArray::new(), true);
    }
    let errors = fields.errors();
    if !errors.is_empty() {
        return page(services, request, &fields, errors, false);
    }
    store(services, &fields)?;
    flash(request, "success", "guidelines.flash.saved")?;
    redirect_to_route(services, request, ROUTE)
}

/// `GuidelinesSettings::save()`: only another text has a new date.
fn store(services: &Services, fields: &Fields) -> Result<(), Throwable> {
    let is_required = if fields.is_required { "1" } else { "0" };
    let mut values: Vec<(&str, Value)> = vec![
        (CONTENT, fields.content.as_str().into()),
        (DESCRIPTION_REQUIRED, is_required.into()),
        (DESCRIPTION_MIN_LENGTH, fields.min_length.to_string().into()),
        (DESCRIPTION_REQUIRED_SINCE, fields.since.as_str().into()),
        (FUTURE_MODE, fields.future_mode.as_str().into()),
        (FUTURE_MINUTES, fields.future_minutes.to_string().into()),
    ];
    if fields.content != Settings(&services.configuration).content() {
        let user = signed_in(services)?;
        let now = DateTimeImmutable::now().format("Y-m-d\\TH:i:sP");
        values.push((UPDATED_AT, now.into()));
        values.push((UPDATED_BY, user.display_name().into()));
    }
    let manager = services.database.manager().map_err(throwable)?;
    save_settings(manager, &values).map_err(throwable)
}

/// `renderSettings($values, $errors, $preview, $status)`.
fn page(
    services: &Services,
    request: &RequestHandle,
    fields: &Fields,
    errors: PhpArray,
    is_preview: bool,
) -> Result<Response, Throwable> {
    let settings = Settings(&services.configuration);
    let user = signed_in(services)?;
    let updated_at = settings.updated_at(user.timezone()).map_err(throwable)?;
    let status = if errors.is_empty() { OK } else { UNPROCESSABLE };
    let allows_future = services
        .configuration
        .find("timesheet.rules.allow_future_times")
        .is_truthy();
    let parameters = php_array![
        "page_setup" => PageSetup::new("guidelines.title").with_actions(ROUTE).value(),
        "values" => fields.value(),
        "errors" => errors,
        "preview" => is_preview,
        "updated_at" => updated_at,
        "updated_by" => settings.updated_by(),
        "max_length" => i64::try_from(MAX_CONTENT_LENGTH).unwrap_or(i64::MAX),
        "kimai_future_allowed" => allows_future,
    ];
    let template = "@Guidelines/settings.html.twig";
    let mut response = render(services, request, template, parameters)?;
    response.set_status_code(status, None).map_err(throwable)?;
    Ok(response)
}
