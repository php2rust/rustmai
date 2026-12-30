//! `twig`: the environment that renders the pages.

pub mod callables;
pub mod encore;
pub mod functions;
pub mod object;
pub mod translator;

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashSet;
#[expect(
    clippy::disallowed_types,
    reason = "Twig shares its extensions and runtimes as Rc, as PHP shares them"
)]
use std::rc::Rc;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, Value};
use symfony_asset::version_strategy::EmptyVersionStrategy;
use symfony_asset::{Packages, PathPackage};
use symfony_security_core::authorization::{
    AuthorizationChecker, AuthorizationCheckerInterface as _,
};
use symfony_security_core::user::UserRef;
use symfony_security_csrf::CsrfTokenManagerRef;
use symfony_security_http::logout::LogoutUrlGenerator;
use symfony_twig_bridge::app_variable::AppVariable;
use symfony_twig_bridge::extension::csrf_extension::CsrfRuntime;
use symfony_twig_bridge::extension::security_extension::SecurityChecker;
use symfony_twig_bridge::extension::{
    AssetExtension, CsrfExtension, LogoutUrlExtension, RoutingExtension, SecurityExtension,
    TranslationExtension,
};
use twig::environment::Autoescape;
use twig::extension::Extension;
use twig::loader::CompiledArrayLoader;
use twig::runtime_loader::{FactoryRuntimeLoader, Runtime};
use twig::{Environment, EnvironmentOptions, Error, TwigCallable};

use self::encore::Entrypoints;
use self::translator::RequestTranslator;
use crate::configuration::SystemConfiguration;
use crate::constants;
use crate::doctrine::RequestDatabase;
use crate::routing::Router;
use crate::theme::Theme;

/// The templates that `build.rs` compiled.
#[expect(clippy::all, reason = "generated code")]
#[rustfmt::skip]
mod templates {
    include!(concat!(env!("OUT_DIR"), "/templates.rs"));
}

/// The extension with the callables of `callables.rs`, and what they read.
pub struct AppExtension {
    configuration: SystemConfiguration,
    checker: Arc<AuthorizationChecker>,
    database: Arc<RequestDatabase>,
    entrypoints: Arc<Entrypoints>,
    /// The files that have a tag on the page.
    rendered: RefCell<HashSet<String>>,
    page: Page,
}

/// What the templates read of the request.
#[derive(Clone)]
pub struct Page {
    /// The locale of the texts.
    pub locale: String,
    pub theme: Theme,
    /// The user who is signed in.
    pub user: Option<UserRef>,
    /// The name of the route.
    pub route: Option<String>,
}

impl AppExtension {
    /// `isGranted($attribute, $subject)`.
    ///
    /// # Errors
    ///
    /// What a voter reports.
    fn is_granted(&self, attribute: &str, subject: &Value) -> Result<bool, Error> {
        self.checker
            .is_granted(&Value::from(attribute), subject, None)
            .map_err(|error| error.to_thrown().into())
    }
}

impl Extension for AppExtension {
    fn name(&self) -> &str {
        callables::EXTENSION
    }

    fn functions(&self) -> Vec<TwigCallable> {
        callables::functions()
    }

    fn filters(&self) -> Vec<TwigCallable> {
        callables::filters()
    }

    fn as_any(&self) -> Option<&dyn Any> {
        Some(self)
    }
}

/// The services that the templates of a request use.
pub struct Renderer {
    pub configuration: SystemConfiguration,
    pub database: Arc<RequestDatabase>,
    pub entrypoints: Arc<Entrypoints>,
    /// `app` in the templates.
    pub app: Arc<AppVariable>,
    pub logout_urls: Arc<LogoutUrlGenerator>,
    pub router: Arc<Router>,
    pub csrf_tokens: CsrfTokenManagerRef,
    pub checker: Arc<AuthorizationChecker>,
}

impl Renderer {
    /// `$twig->render($name, $context)` for a page.
    ///
    /// # Errors
    ///
    /// What the template throws.
    pub fn render(&self, name: &str, context: PhpArray, page: Page) -> Result<Vec<u8>, Error> {
        self.environment(page)?.render(name.as_bytes(), context)
    }

    #[expect(clippy::disallowed_types, reason = "see the import")]
    fn environment(&self, page: Page) -> Result<Environment, Error> {
        let urls = self
            .router
            .snapshot()
            .map_err(|message| Error::exception("RuntimeException", message))?;
        let assets = PathPackage::new(b"/", Arc::new(EmptyVersionStrategy), None);
        let translator = RequestTranslator::new(page.locale.clone());
        let theme = page.theme;
        let extensions: Vec<Rc<dyn Extension>> = vec![
            Rc::new(AppExtension {
                configuration: self.configuration.clone(),
                checker: Arc::clone(&self.checker),
                database: Arc::clone(&self.database),
                entrypoints: Arc::clone(&self.entrypoints),
                rendered: RefCell::default(),
                page,
            }),
            Rc::new(AssetExtension::new(Arc::new(Packages::new(
                Some(Arc::new(assets)),
                [],
            )))),
            Rc::new(CsrfExtension),
            Rc::new(LogoutUrlExtension::new(Arc::clone(&self.logout_urls))),
            Rc::new(RoutingExtension::new(Box::new(urls))),
            Rc::new(SecurityExtension::new(
                Some(SecurityChecker::with_user_checker(Arc::clone(
                    &self.checker,
                ))),
                None,
            )),
            Rc::new(TranslationExtension::new(Some(Arc::new(translator)))),
        ];
        let environment = Environment::with_options(
            extensions,
            EnvironmentOptions {
                autoescape: Autoescape::Name,
                ..EnvironmentOptions::default()
            },
        )?;
        environment.core_options_mut().constants.extend(
            constants::TEMPLATE_CONSTANTS
                .map(|(name, value)| (name.as_bytes().to_vec(), Value::from(value))),
        );
        environment.set_loader(Rc::new(CompiledArrayLoader {
            templates: templates::TEMPLATES,
        }));
        environment.add_global("app", Value::Object(Arc::clone(&self.app) as Object))?;
        environment.add_global("tabler_bundle", theme.context_helper())?;
        let tokens = self.csrf_tokens.clone();
        environment.add_runtime_loader(Rc::new(FactoryRuntimeLoader::default().with(
            CsrfRuntime::CLASS,
            move || {
                let runtime: Runtime = Rc::new(CsrfRuntime::new(tokens.clone()));
                Ok(runtime)
            },
        )));
        Ok(environment)
    }
}
