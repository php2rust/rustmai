//! The routes of Kimai (`bin/console debug:router`), their matcher and their
//! URL generator.

use std::fmt;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use php2rs_compatibility_tools::value::{
    Handle, Key, PhpArray, PhpObject, PhpString, Thrown, Value,
};
use serde_json::{Map, Value as Json};
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::router_listener::RequestMatcherInterface;
use symfony_routing::compiled_url_generator::{CompiledRoutes, CompiledUrlGenerator};
use symfony_routing::compiled_url_generator_dumper::CompiledUrlGeneratorDumper;
use symfony_routing::exception::{Class, Error};
use symfony_routing::redirectable_compiled_url_matcher::Redirector;
use symfony_routing::redirectable_url_matcher::RedirectableUrlMatcher;
use symfony_routing::request_context::{RequestContext, RequestContextAwareInterface};
use symfony_routing::route::Route;
use symfony_routing::route_collection::RouteCollection;
use symfony_routing::url_generator::{
    ConfigurableRequirementsInterface as _, ReferenceType, UrlGeneratorInterface,
};
use symfony_security_http::http_utils::{UrlGenerator, UrlMatcher};
use symfony_security_http::login_link::login_link_handler::LoginLinkUrlGenerator;

use crate::error::throwable;
use crate::plugin::plugins;
use crate::{json, locales};

/// The route of the login form.
const LOGIN_CHECK: &str = "security_check";

/// The matcher that all requests share. A path with a wrong final slash gets
/// a redirect.
pub type Matcher = RedirectableUrlMatcher<Redirector>;

/// The matcher and the routes for the URL generator.
pub struct Routes {
    pub matcher: Arc<Matcher>,
    compiled: CompiledRoutes,
}

static ROUTES: LazyLock<Result<Routes, String>> = LazyLock::new(|| {
    let routes = load().map_err(|error| error.to_string())?;
    let compiled = CompiledUrlGeneratorDumper::new(routes.clone())
        .compiled()
        .map_err(|error| error.to_string())?;
    let matcher = RedirectableUrlMatcher::new(routes, RequestContext::default(), Redirector);
    Ok(Routes {
        matcher: Arc::new(matcher),
        compiled,
    })
});

/// The routes, which are read when they are first used.
///
/// # Errors
///
/// `config/routes.json` has a route that is not valid.
pub fn routes() -> Result<&'static Routes, String> {
    ROUTES.as_ref().map_err(Clone::clone)
}

/// The requirement of a plugin for a locale in a path.
const LOCALES: &str = "%app_locales%";

/// The routes of `config/routes.json` and of the plugins, in the order in which
/// they match.
fn load() -> Result<RouteCollection, Box<dyn std::error::Error>> {
    let mut routes = RouteCollection::new();
    let plugins = plugins().iter().map(|plugin| plugin.routes());
    // The last route with a name replaces the others.
    for file in plugins.chain([include_str!("../config/routes.json")]) {
        for (name, definition) in &json::object(file)? {
            routes.add(name.as_str(), route(definition)?, 0);
        }
    }
    Ok(routes)
}

fn route(definition: &Json) -> Result<Route, Box<dyn std::error::Error>> {
    let path = definition
        .get("path")
        .and_then(Json::as_str)
        .ok_or("a route without a path")?;
    let mut route = Route::new(path)?;
    if let Some(Json::Array(methods)) = definition.get("methods") {
        route.set_methods(methods.iter().filter_map(Json::as_str));
    }
    if let Some(defaults) = object(definition, "defaults") {
        route.set_defaults(&json::php_array(defaults))?;
    }
    if let Some(requirements) = object(definition, "requirements") {
        let mut requirements = requirements.clone();
        for requirement in requirements.values_mut() {
            if requirement == LOCALES {
                *requirement = locales::translated().join("|").into();
            }
        }
        route.set_requirements(&json::php_array(&requirements))?;
    }
    // `ConditionalMatcher` has the only `condition`.
    Ok(route)
}

fn object<'a>(definition: &'a Json, name: &str) -> Option<&'a Map<String, Json>> {
    definition.get(name).and_then(Json::as_object)
}

/// `router` of one request: it generates URLs for the request's context,
/// which the `RouterListener` and the `LocaleListener` change.
pub struct Router {
    context: Handle<RequestContext>,
    generator: Mutex<CompiledUrlGenerator>,
}

impl Router {
    /// The router with an empty context.
    ///
    /// # Errors
    ///
    /// See [`routes`].
    pub fn new() -> Result<Self, String> {
        let generator = generator(RequestContext::default())?;
        Ok(Self {
            context: Handle::new(RequestContext::default()),
            generator: Mutex::new(generator),
        })
    }

    /// `getContext()`.
    pub fn context(&self) -> Handle<RequestContext> {
        self.context.clone()
    }

    /// `generate($name, $parameters, $referenceType)`.
    ///
    /// # Errors
    ///
    /// The route does not exist, or a parameter is missing or not valid.
    pub fn generate(
        &self,
        name: &[u8],
        parameters: PhpArray,
        reference_type: ReferenceType,
    ) -> Result<PhpString, Error> {
        self.generate_in(
            self.context.with(RequestContext::clone),
            name,
            parameters,
            reference_type,
        )
    }

    fn generate_in(
        &self,
        context: RequestContext,
        name: &[u8],
        parameters: PhpArray,
        reference_type: ReferenceType,
    ) -> Result<PhpString, Error> {
        let mut generator = self
            .generator
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        generator.set_context(context);
        generator.generate(name, parameters, reference_type)
    }

    /// The path of a route in a locale. The path of a plugin can be without a locale.
    ///
    /// # Errors
    ///
    /// See [`Self::generate`].
    pub fn localized(&self, name: &str, locale: &str) -> Result<PhpString, Error> {
        let mut context = self.context.with(RequestContext::clone);
        context.set_parameter(b"_locale", locale.into());
        let (name, path) = (name.as_bytes(), ReferenceType::AbsolutePath);
        self.generate_in(context, name, PhpArray::new(), path)
    }

    /// A generator with the context as it is now, for the templates.
    ///
    /// # Errors
    ///
    /// See [`routes`].
    pub fn snapshot(&self) -> Result<CompiledUrlGenerator, String> {
        generator(self.context.with(RequestContext::clone))
    }
}

/// `router.default.strict_requirements: null`, as in production: a parameter
/// that does not match its requirement is no error.
fn generator(context: RequestContext) -> Result<CompiledUrlGenerator, String> {
    let mut generator = CompiledUrlGenerator::new(routes()?.compiled.clone(), context, None, None);
    generator.set_strict_requirements(None);
    Ok(generator)
}

impl RequestContextAwareInterface for Router {
    fn get_context(&self) -> Handle<RequestContext> {
        self.context()
    }
}

impl UrlGenerator for Router {
    fn generate(
        &self,
        name: &[u8],
        parameters: PhpArray,
        reference_type: ReferenceType,
    ) -> Result<PhpString, Error> {
        Self::generate(self, name, parameters, reference_type)
    }

    fn context_base_url(&self) -> PhpString {
        self.context.with(|context| context.base_url().clone())
    }

    fn set_context_base_url(&self, base_url: &[u8]) {
        self.context.with_mut(|context| {
            context.set_base_url(base_url);
        });
    }
}

impl LoginLinkUrlGenerator for Router {
    fn generate(
        &self,
        name: &[u8],
        parameters: PhpArray,
        reference_type: ReferenceType,
    ) -> Result<PhpString, Error> {
        Self::generate(self, name, parameters, reference_type)
    }

    fn get_context(&self) -> RequestContext {
        self.context.with(RequestContext::clone)
    }

    fn set_context(&self, context: RequestContext) {
        self.context.with_mut(|current| *current = context);
    }
}

/// The matcher for the paths of the firewall, such as `security_check`.
pub struct RouteMatcher(pub Arc<Matcher>);

impl UrlMatcher for RouteMatcher {
    /// The matcher reads the scheme from each request.
    fn context_scheme(&self) -> PhpString {
        PhpString::from("http")
    }

    fn match_request(&self, request: &mut Request) -> Option<Result<PhpArray, Throwable>> {
        let found = self.0.match_request(request);
        Some(found.map_err(|error| Arc::new(error) as Throwable))
    }

    fn match_path(&self, path: &[u8]) -> Result<PhpArray, Throwable> {
        let found = self.0.match_path(path);
        found.map_err(|error| Arc::new(error) as Throwable)
    }
}

/// The matcher of a request. The route `security_check` has the condition
/// `service('system_configuration').isLoginFormActive()`.
pub struct ConditionalMatcher {
    pub matcher: Arc<Matcher>,
    pub has_login_form: bool,
}

impl RequestMatcherInterface for ConditionalMatcher {
    fn match_request(&self, request: &RequestHandle) -> Result<PhpArray, Throwable> {
        let found = RequestMatcherInterface::match_request(&*self.matcher, request)?;
        let route = found
            .get(&Key::from("_route"))
            .and_then(Value::to_php_string);
        let is_login = route.is_some_and(|route| route.as_bytes() == LOGIN_CHECK.as_bytes());
        if is_login && !self.has_login_form {
            let path = request
                .with_mut(Request::get_path_info)
                .map_err(throwable)?;
            let path = path.to_string_lossy();
            let message = format!("No routes found for \"{path}\".");
            return Err(Arc::new(Error::new(Class::ResourceNotFound, message)));
        }
        Ok(found)
    }
}

/// The router as the object that `RedirectController` calls.
pub struct RouterObject(pub Arc<Router>);

impl fmt::Debug for RouterObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RouterObject").finish_non_exhaustive()
    }
}

impl PhpObject for RouterObject {
    fn class(&self) -> &'static str {
        "Symfony\\Component\\Routing\\RouterInterface"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::default()
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        if !name.eq_ignore_ascii_case("generate") {
            return None;
        }
        let route = arguments.first()?.to_php_string()?;
        let parameters = match arguments.get(1) {
            Some(Value::Array(parameters)) => parameters.clone(),
            _ => PhpArray::default(),
        };
        let reference_type = match arguments.get(2) {
            Some(Value::Int(0)) => ReferenceType::AbsoluteUrl,
            Some(Value::Int(2)) => ReferenceType::RelativePath,
            Some(Value::Int(3)) => ReferenceType::NetworkPath,
            _ => ReferenceType::AbsolutePath,
        };
        let url = self
            .0
            .generate(route.as_bytes(), parameters, reference_type);
        Some(
            url.map(Value::String)
                .map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0)),
        )
    }
}
