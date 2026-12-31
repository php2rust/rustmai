//! `error_controller`: the error pages of `templates/bundles/TwigBundle`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value, php_array};
use symfony_error_handler::error_renderer::ErrorRendererInterface;
use symfony_error_handler::error_renderer::html_error_renderer::{Debug, HtmlErrorRenderer};
use symfony_error_handler::{Error, FlattenException, Throwable as ErrorThrowable};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::error_controller::ErrorController;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::throwable_object::throwable_of;

use super::{action, locale, page};
use crate::api::error::{DataErrorRenderer, Format};
use crate::api::is_api_path;
use crate::error::{message, throwable};
use crate::kernel::LateKernel;
use crate::services::Services;
use crate::theme::Theme;

/// The name of the controller in the options of the error listener.
pub const CLASS: &str = "Symfony\\Component\\HttpKernel\\Controller\\ErrorController";
/// The method of the controller.
pub const METHOD: &str = "__invoke";
/// The status codes that have a template of their own.
const TEMPLATES: [i64; 3] = [403, 404, 500];

pub(super) fn class(services: &Arc<Services>) -> Class {
    let parameters = vec![Parameter::new("exception").typed("Throwable")];
    Class::new(CLASS).with_method(action(services, CLASS, METHOD, parameters, show))
}

fn show(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let exception = arguments
        .get(1)
        .and_then(throwable_of)
        .ok_or_else(|| message("the error controller got no exception"))?;
    // `format_listener` gives JSON to all requests for the API.
    let format = if request.with_mut(is_api_path)? {
        Some(Format::Json)
    } else {
        let name = request.with_mut(|request| request.get_preferred_format(None));
        name.map_err(throwable)?
            .and_then(|name| Format::from_name(name.as_bytes()))
    };
    if let Some(format) = format {
        let user = services.current_user()?;
        let language = user.map_or_else(|| locale(request), |user| user.language().to_owned());
        return answer(
            DataErrorRenderer::new(&exception, &language, format)?,
            &exception,
        );
    }
    let renderer = ErrorRenderer {
        services: Arc::clone(services),
        locale: locale(request),
    };
    answer(renderer, &exception)
}

/// The answer that a renderer makes for an error.
fn answer(
    renderer: impl ErrorRendererInterface + Send + Sync + 'static,
    exception: &Throwable,
) -> Result<Response, Throwable> {
    // The kernel of `ErrorController` is only for `preview()`.
    let kernel = Arc::new(LateKernel::default());
    ErrorController::new(kernel, Value::Null, Arc::new(renderer)).invoke(exception)
}

/// `TwigErrorRenderer`: an error as a page of the page, or the plain page of
/// the error handler when the templates fail.
struct ErrorRenderer {
    services: Arc<Services>,
    locale: String,
}

impl ErrorRenderer {
    fn page(&self, exception: &FlattenException) -> Result<Vec<u8>, Throwable> {
        let status = exception.get_status_code();
        let template = if TEMPLATES.contains(&status) {
            format!("@Twig/Exception/error{status}.html.twig")
        } else {
            "@Twig/Exception/error.html.twig".to_owned()
        };
        let context = php_array![
            "exception" => Value::new_object(exception.clone()),
            "status_code" => status,
            "status_text" => exception.get_status_text().clone(),
        ];
        // The page of the error has no route, as the sub-request of Kimai.
        let mut page = page(&self.services, self.locale.clone(), None)?;
        // `ThemeOptionsSubscriber` reads the skin only when a controller runs.
        let main = self.services.request_stack.get_main_request();
        let has_controller =
            main.is_some_and(|main| main.with(|main| main.attributes().has("_controller")));
        if !has_controller {
            page.theme = Theme {
                is_auto: true,
                ..Theme::default()
            };
        }
        self.services
            .renderer
            .render(&template, context, page)
            .map_err(throwable)
    }
}

impl ErrorRendererInterface for ErrorRenderer {
    fn render(&self, exception: &dyn ErrorThrowable) -> Result<FlattenException, Error> {
        let mut flat = FlattenException::create_from_throwable(exception, None, PhpArray::new());
        if flat.get_status_code() >= 500 {
            tracing::error!("{}", flat.get_message());
        }
        match self.page(&flat) {
            Ok(page) => {
                flat.set_as_string(Some(PhpString::from(page)));
                Ok(flat)
            }
            Err(error) => {
                tracing::error!(%error, "the error page cannot be rendered");
                HtmlErrorRenderer::new(Debug::Bool(false)).render(exception)
            }
        }
    }
}
