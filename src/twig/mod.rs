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

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_asset::version_strategy::EmptyVersionStrategy;
use symfony_asset::{Packages, PathPackage};
use symfony_security_core::authorization::AuthorizationChecker;
use symfony_security_csrf::CsrfTokenManagerRef;
use symfony_twig_bridge::extension::csrf_extension::CsrfRuntime;
use symfony_twig_bridge::extension::security_extension::SecurityChecker;
use symfony_twig_bridge::extension::{
    AssetExtension, CsrfExtension, RoutingExtension, SecurityExtension, TranslationExtension,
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
    entrypoints: Arc<Entrypoints>,
    /// The files that have a tag on the page.
    rendered: RefCell<HashSet<String>>,
    locale: String,
    theme: Theme,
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
    pub entrypoints: Arc<Entrypoints>,
    pub router: Arc<Router>,
    pub csrf_tokens: CsrfTokenManagerRef,
    pub checker: Arc<AuthorizationChecker>,
}

impl Renderer {
    /// `$twig->render($name, $context)` in a locale and a theme.
    ///
    /// # Errors
    ///
    /// What the template throws.
    pub fn render(
        &self,
        name: &str,
        context: PhpArray,
        locale: &str,
        theme: Theme,
    ) -> Result<Vec<u8>, Error> {
        self.environment(locale, theme)?
            .render(name.as_bytes(), context)
    }

    #[expect(clippy::disallowed_types, reason = "see the import")]
    fn environment(&self, locale: &str, theme: Theme) -> Result<Environment, Error> {
        let urls = self
            .router
            .snapshot()
            .map_err(|message| Error::exception("RuntimeException", message))?;
        let assets = PathPackage::new(b"/", Arc::new(EmptyVersionStrategy), None);
        let translator = RequestTranslator::new(locale.to_owned());
        let extensions: Vec<Rc<dyn Extension>> = vec![
            Rc::new(AppExtension {
                configuration: self.configuration.clone(),
                entrypoints: Arc::clone(&self.entrypoints),
                rendered: RefCell::default(),
                locale: locale.to_owned(),
                theme,
            }),
            Rc::new(AssetExtension::new(Arc::new(Packages::new(
                Some(Arc::new(assets)),
                [],
            )))),
            Rc::new(CsrfExtension),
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
