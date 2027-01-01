//! `twig`: the environment that renders the pages.

pub mod callables;
pub mod encore;
pub mod formats;
pub mod functions;
pub mod object;
pub mod tables;
pub mod translator;

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;
#[expect(
    clippy::disallowed_types,
    reason = "Twig shares its extensions and runtimes as Rc, as PHP shares them"
)]
use std::rc::Rc;
use std::sync::{Arc, LazyLock};

use php2rs_compatibility_tools::value::{Object, PhpArray, Value};
use symfony_asset::version_strategy::EmptyVersionStrategy;
use symfony_asset::{PackageInterface, Packages, PathPackage};
use symfony_http_kernel::fragment::FragmentHandler;
use symfony_security_core::authorization::{
    AuthorizationChecker, AuthorizationCheckerInterface as _,
};
use symfony_security_core::user::UserRef;
use symfony_security_csrf::CsrfTokenManagerRef;
use symfony_security_http::logout::LogoutUrlGenerator;
use symfony_translation::locale_switcher::LocaleSwitcher;
use symfony_translation_contracts::TranslatorInterface;
use symfony_twig_bridge::app_variable::AppVariable;
use symfony_twig_bridge::extension::csrf_extension::CsrfRuntime;
use symfony_twig_bridge::extension::form_extension::{FORM_RENDERER, FormRendererRuntime};
use symfony_twig_bridge::extension::security_extension::SecurityChecker;
use symfony_twig_bridge::extension::{
    AssetExtension, CsrfExtension, FormExtension, HttpKernelExtension, HttpKernelRuntime,
    LogoutUrlExtension, RoutingExtension, SecurityExtension, TranslationExtension,
};
use symfony_twig_bridge::form::TwigRendererEngine;
use symfony_twig_bridge::form::templates::templates as form_themes;
use twig::environment::Autoescape;
use twig::extension::Extension;
use twig::loader::{CompiledArrayLoader, CompiledEntry};
use twig::runtime_loader::{FactoryRuntimeLoader, Runtime};
use twig::{Environment, EnvironmentOptions, Error, TwigCallable};
use twig_cssinliner_extra::CssInlinerExtension;
use twig_inky_extra::InkyExtension;
use twig_intl_extra::IntlExtension;
use twig_string_extra::StringExtension;

use self::encore::Entrypoints;
use self::object::view_object;
use self::tables::Tables;
use self::translator::RequestTranslator;
use crate::configuration::SystemConfiguration;
use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::RequestDatabase;
use crate::form::toolbar::timesheet::{STATE_ALL, STATE_EXPORTED};
use crate::plugin::plugins;
use crate::repository::query::Viewer;
use crate::routing::Router;
use crate::security::permissions::RolePermissionManager;
use crate::theme::Theme;
use crate::user::User;
use crate::{constants, widget};

/// The templates that `build.rs` compiled.
#[expect(clippy::all, reason = "generated code")]
#[rustfmt::skip]
mod templates {
    include!(concat!(env!("OUT_DIR"), "/templates.rs"));
}

/// `twig.form_themes`: the theme of a form that names no other one.
const FORM_THEME: &str = "form/vertical.html.twig";

/// The themes of all forms. The last one is the first to be read.
fn default_themes() -> Vec<Value> {
    let themes = plugins().iter().flat_map(|plugin| plugin.form_themes());
    let themes = themes.copied().chain([FORM_THEME]);
    themes.map(Value::from).collect()
}

/// The namespace with the templates of the application that plugins replace.
const CORE: &[u8] = b"@KimaiCore/";

/// The templates of the application and of the plugins, and the form themes of
/// Symfony. The loader takes the first one with a name, so a plugin can replace
/// a template of the application. The replaced one is still in [`CORE`], so the
/// plugin can extend it.
static TEMPLATES: LazyLock<Vec<CompiledEntry>> = LazyLock::new(|| {
    let plugins = plugins().iter().flat_map(|plugin| plugin.templates());
    let plugins: Vec<CompiledEntry> = plugins.copied().collect();
    let replaced: HashSet<&[u8]> = plugins.iter().map(|entry| entry.0).collect();
    let originals = templates::TEMPLATES.iter();
    let originals = originals.filter(|entry| replaced.contains(entry.0));
    let originals: Vec<CompiledEntry> = originals
        .map(|&(name, index, template, source)| {
            // The program has each template one time.
            let name: &'static [u8] = [CORE, name].concat().leak();
            (name, index, template, source)
        })
        .collect();
    let known = [templates::TEMPLATES, form_themes()];
    let known = known.into_iter().flatten().copied();
    plugins.into_iter().chain(known).chain(originals).collect()
});

/// The extension with the callables of `callables.rs`, and what they read.
pub struct AppExtension {
    configuration: SystemConfiguration,
    checker: Arc<AuthorizationChecker>,
    database: Arc<RequestDatabase>,
    permissions: Arc<RolePermissionManager>,
    /// `DATA_DIR`.
    data: PathBuf,
    entrypoints: Arc<Entrypoints>,
    router: Arc<Router>,
    /// The files that have a tag on the page.
    rendered: RefCell<HashSet<String>>,
    /// The tables that are on the page.
    tables: RefCell<Tables>,
    page: Page,
}

/// What asked for a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Client {
    /// The user opens an address.
    Browser,
    /// A script loads the page (`kimai_context.javascriptRequest`).
    Script,
    /// A script loads the page for a window. It is also a script request
    /// (`kimai_context.modalRequest`).
    Dialog,
}

/// What the templates read of the request.
#[derive(Clone)]
pub struct Page {
    /// The locale of the texts.
    pub locale: String,
    /// The locale of dates and numbers, if a document has its own.
    pub format_locale: Option<String>,
    pub theme: Theme,
    /// The user who is signed in.
    pub user: Option<UserRef>,
    /// The name of the route.
    pub route: Option<String>,
    pub client: Client,
    /// The page is a part of another page, which a template asks for.
    pub is_embedded: bool,
    /// The query of the main request.
    pub query: PhpArray,
}

/// The constants that a template reads with `constant()`.
fn template_constants() -> impl Iterator<Item = (Vec<u8>, Value)> {
    let texts = constants::TEMPLATE_CONSTANTS.map(|(name, value)| (name, Value::from(value)));
    let numbers = [
        (
            "App\\API\\BaseApiController::MAX_PAGE_SIZE",
            constants::MAX_PAGE_SIZE.into(),
        ),
        (
            "App\\Repository\\Query\\TimesheetQuery::STATE_ALL",
            Value::Int(STATE_ALL),
        ),
        (
            "App\\Repository\\Query\\TimesheetQuery::STATE_EXPORTED",
            Value::Int(STATE_EXPORTED),
        ),
    ];
    texts
        .into_iter()
        .chain(numbers)
        .map(|(name, value)| (name.as_bytes().to_vec(), value))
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

impl AppExtension {
    /// What the boxes of the dashboard read.
    fn widget_context(&self) -> Result<widget::Context<'_>, Error> {
        let user = self.page.user.as_ref().and_then(User::of);
        let user = user.ok_or_else(|| Error::logic("The box needs a user."))?;
        let sees_all_data =
            user.is_super_admin() || self.is_granted("view_all_data", &Value::Null)?;
        Ok(widget::Context {
            database: &self.database,
            user,
            viewer: Viewer::load(&self.database, user.id(), sees_all_data)?,
            dates: DateTimeFactory::for_user(user)?,
        })
    }

    /// The locale of dates and numbers: that of the user, not of the page.
    /// An embedded page has that of the page, because
    /// `UserEnvironmentSubscriber` ignores sub-requests.
    fn format_locale(&self) -> &str {
        let page = &self.page;
        if let Some(locale) = &page.format_locale {
            return locale;
        }
        let user = page.user.as_ref().filter(|_| !page.is_embedded);
        let user = user.and_then(User::of);
        user.map_or(page.locale.as_str(), User::locale)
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

    fn tests(&self) -> Vec<TwigCallable> {
        callables::tests()
    }

    fn as_any(&self) -> Option<&dyn Any> {
        Some(self)
    }
}

/// The services that the templates of a request use.
pub struct Renderer {
    pub configuration: SystemConfiguration,
    pub database: Arc<RequestDatabase>,
    pub permissions: Arc<RolePermissionManager>,
    /// `DATA_DIR`.
    pub data: PathBuf,
    pub entrypoints: Arc<Entrypoints>,
    /// `app` in the templates.
    pub app: Arc<AppVariable>,
    pub logout_urls: Arc<LogoutUrlGenerator>,
    pub router: Arc<Router>,
    pub csrf_tokens: CsrfTokenManagerRef,
    pub checker: Arc<AuthorizationChecker>,
    /// Renders a controller inside a page.
    pub fragments: Arc<FragmentHandler>,
}

/// The directories of the files that a page names.
fn packages() -> Packages {
    let package = |path: &[u8]| -> Arc<dyn PackageInterface> {
        Arc::new(PathPackage::new(path, Arc::new(EmptyVersionStrategy), None))
    };
    Packages::new(
        Some(package(b"/")),
        [(b"avatars".to_vec(), package(b"avatars"))],
    )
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
    /// `twig` for one page or mail.
    ///
    /// # Errors
    ///
    /// The extensions do not fit together.
    pub fn environment(&self, page: Page) -> Result<Rc<Environment>, Error> {
        let urls = self
            .router
            .snapshot()
            .map_err(|message| Error::exception("RuntimeException", message))?;
        let translator: Arc<dyn TranslatorInterface> =
            Arc::new(RequestTranslator::new(page.locale.clone()));
        let locale = LocaleSwitcher::new(&page.locale, Vec::new(), None);
        self.app.set_locale_switcher(Arc::new(locale));
        let theme = page.theme;
        let context = view_object(
            "App\\Twig\\Context",
            [
                ("isModalRequest", Value::Bool(page.client == Client::Dialog)),
                (
                    "isJavascriptRequest",
                    Value::Bool(page.client != Client::Browser),
                ),
            ],
        );
        let extensions: Vec<Rc<dyn Extension>> = vec![
            Rc::new(AppExtension {
                configuration: self.configuration.clone(),
                checker: Arc::clone(&self.checker),
                database: Arc::clone(&self.database),
                permissions: Arc::clone(&self.permissions),
                data: self.data.clone(),
                entrypoints: Arc::clone(&self.entrypoints),
                router: Arc::clone(&self.router),
                rendered: RefCell::default(),
                tables: RefCell::default(),
                page,
            }),
            Rc::new(AssetExtension::new(Arc::new(packages()))),
            Rc::new(CsrfExtension),
            Rc::new(FormExtension::new(Some(Arc::clone(&translator)))),
            Rc::new(HttpKernelExtension),
            Rc::new(CssInlinerExtension::new()),
            Rc::new(InkyExtension::new()),
            Rc::new(IntlExtension::new()),
            Rc::new(StringExtension::new()),
            Rc::new(LogoutUrlExtension::new(Arc::clone(&self.logout_urls))),
            Rc::new(RoutingExtension::new(Box::new(urls))),
            Rc::new(SecurityExtension::new(
                Some(SecurityChecker::with_user_checker(Arc::clone(
                    &self.checker,
                ))),
                None,
            )),
            Rc::new(TranslationExtension::new(Some(translator))),
        ];
        let options = EnvironmentOptions {
            autoescape: Autoescape::Name,
            ..EnvironmentOptions::default()
        };
        let environment = Rc::new(Environment::with_options(extensions, options)?);
        environment
            .core_options_mut()
            .constants
            .extend(template_constants());
        environment.set_loader(Rc::new(CompiledArrayLoader {
            templates: &TEMPLATES,
        }));
        environment.add_global("app", Value::Object(Arc::clone(&self.app) as Object))?;
        environment.add_global("kimai_context", context)?;
        environment.add_global("tabler_bundle", theme.context_helper())?;
        let tokens = self.csrf_tokens.clone();
        let form_tokens = self.csrf_tokens.clone();
        let fragments = Arc::clone(&self.fragments);
        // The environment holds its runtimes, so this one must not hold the
        // environment.
        let weak = Rc::downgrade(&environment);
        let runtimes = FactoryRuntimeLoader::default()
            .with(CsrfRuntime::CLASS, move || {
                let runtime: Runtime = Rc::new(CsrfRuntime::new(tokens.clone()));
                Ok(runtime)
            })
            .with(HttpKernelRuntime::CLASS, move || {
                let runtime = HttpKernelRuntime::new(Arc::clone(&fragments), None);
                let runtime: Runtime = Rc::new(runtime);
                Ok(runtime)
            })
            .with(FORM_RENDERER, move || {
                let environment = weak
                    .upgrade()
                    .ok_or_else(|| Error::logic("The environment does not exist any more."))?;
                let engine = TwigRendererEngine::new(default_themes(), &environment);
                let tokens = Some(form_tokens.clone());
                let runtime: Runtime =
                    Rc::new(FormRendererRuntime::with_csrf_token_manager(engine, tokens));
                Ok(runtime)
            });
        environment.add_runtime_loader(Rc::new(runtimes));
        Ok(environment)
    }
}
