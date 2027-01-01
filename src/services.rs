//! The services of the application and of one request: what the container of
//! Symfony builds.

use std::fs;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_form::form_factory::FormFactory;
use symfony_http_foundation::request_stack::{RequestHandle, RequestStack};
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::fragment::{FragmentHandler, InlineFragmentRenderer};
use symfony_security_core::authentication::token::storage::usage_tracking_token_storage::UsageTrackingTokenStorage;
use symfony_security_core::authentication::token::storage::{
    TokenStorage, TokenStorageInterface as _,
};
use symfony_security_core::authorization::access_decision_manager::AccessDecisionManager;
use symfony_security_core::authorization::{
    AuthorizationChecker, AuthorizationCheckerInterface as _,
};
use symfony_security_core::user::UserRef;
use symfony_security_csrf::CsrfTokenManagerRef;
use symfony_security_csrf::csrf_token_manager::{CsrfTokenManager, Namespace};
use symfony_security_csrf::token_storage::session_token_storage::SessionTokenStorage;
use symfony_security_http::http_utils::HttpUtils;
use symfony_twig_bridge::app_variable::AppVariable;
use symfony_validator::validator::recursive_validator::RecursiveValidator;

use crate::activity::service::ActivityService;
use crate::config::Config;
use crate::configuration::SystemConfiguration;
use crate::controller::locale as request_locale;
use crate::customer::service::CustomerService;
use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::mapping::USER;
use crate::doctrine::{Database, RequestDatabase};
use crate::error::{message, throwable};
use crate::form::label::Labels;
use crate::form::{self, FormContext, PERMISSIONS};
use crate::kernel::LateKernel;
use crate::mail::KimaiMailer;
use crate::mail::notification::SecurityNotificationMailer;
use crate::own_field::{self, FieldContext, Location};
use crate::project::duplication::ProjectDuplicationService;
use crate::project::service::ProjectService;
use crate::repository::query::Viewer;
use crate::routing::{self, RouteMatcher, Router};
use crate::security::api::TOKEN_ATTRIBUTE;
use crate::security::permissions::RolePermissionManager;
use crate::team::service::TeamService;
use crate::timesheet::service::TimesheetService;
use crate::trusted_hosts::trust;
use crate::twig::Renderer;
use crate::twig::encore::Entrypoints;
use crate::twig::translator::RequestTranslator;
use crate::user::service::{UserService, add_default_preferences, show_rates};
use crate::user::{User, preference};
use crate::validator::RuleContext;
use crate::validator::meta_field::MetaFieldValidator;
use crate::{json, security, settings, validator};

/// The entry points of the assets, below the static directory.
const ENTRYPOINTS: &str = "build/entrypoints.json";

/// What all requests share.
pub struct Application {
    config: Config,
    database: Arc<Database>,
    entrypoints: Arc<Entrypoints>,
}

impl Application {
    /// The application with these settings.
    ///
    /// # Errors
    ///
    /// The database URL, the routes or the settings of the installation are not
    /// valid, or the file with the entry points of the assets cannot be read.
    pub fn new(config: Config) -> Result<Self, Box<dyn std::error::Error>> {
        routing::routes()?;
        settings::load(config.settings_file.as_deref())?;
        // A wrong pattern stops the program here, and not at the first request.
        trust(&config)?;
        let path = config.static_dir.join(ENTRYPOINTS);
        let content =
            fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(Self {
            database: Arc::new(Database::new(&config.database_url)?),
            entrypoints: Arc::new(Entrypoints::new(
                json::object(&content)?,
                config.static_dir.clone(),
            )),
            config,
        })
    }

    /// The settings of the process.
    pub const fn config(&self) -> &Config {
        &self.config
    }

    /// The database.
    pub fn database(&self) -> &Database {
        &self.database
    }
}

/// The services of one request.
pub struct Services {
    pub application: Arc<Application>,
    pub request_stack: RequestStack,
    /// `http_kernel`.
    pub kernel: Arc<LateKernel>,
    pub router: Arc<Router>,
    pub http_utils: Arc<HttpUtils>,
    pub database: Arc<RequestDatabase>,
    /// `security.untracked_token_storage`.
    pub untracked_token_storage: Arc<TokenStorage>,
    /// `security.token_storage`: to read the token is to use the session.
    pub token_storage: Arc<UsageTrackingTokenStorage>,
    pub permissions: Arc<RolePermissionManager>,
    pub access_decision_manager: Arc<AccessDecisionManager>,
    pub checker: Arc<AuthorizationChecker>,
    pub csrf_storage: Arc<SessionTokenStorage>,
    pub csrf_tokens: CsrfTokenManagerRef,
    pub configuration: SystemConfiguration,
    pub renderer: Arc<Renderer>,
    /// The mails to the users.
    pub notifications: Arc<SecurityNotificationMailer>,
}

impl Services {
    /// Builds the services for a new request.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn new(application: Arc<Application>) -> Result<Self, Throwable> {
        let request_stack = RequestStack::default();
        let router = Arc::new(Router::new().map_err(message)?);
        let matcher = &routing::routes().map_err(message)?.matcher;
        let http_utils = HttpUtils::new(
            Some(Arc::clone(&router) as _),
            Some(Arc::new(RouteMatcher(Arc::clone(matcher)))),
            None,
            None,
        );
        let database = Arc::new(RequestDatabase::new(Arc::clone(&application.database)));
        let stored = database
            .key_value("SELECT name, value FROM kimai2_configuration")
            .map_err(throwable)?;
        let configuration = SystemConfiguration::new(&stored).map_err(message)?;
        database.listen(&configuration).map_err(throwable)?;

        let untracked_token_storage = Arc::new(TokenStorage::new());
        let token_storage = Arc::new(UsageTrackingTokenStorage::new(
            Arc::clone(&untracked_token_storage) as _,
            request_stack.clone(),
        ));
        let permissions = Arc::new(RolePermissionManager::new(Arc::clone(&database)));
        let access_decision_manager = Arc::new(security::access_decision_manager(
            &permissions,
            &configuration,
        ));
        let checker = Arc::new(AuthorizationChecker::new(
            Arc::clone(&token_storage) as _,
            Arc::clone(&access_decision_manager) as _,
        ));
        let csrf_storage = Arc::new(SessionTokenStorage::new(request_stack.clone(), None));
        let csrf_tokens: CsrfTokenManagerRef = Arc::new(CsrfTokenManager::new(
            None,
            Some(Arc::clone(&csrf_storage) as _),
            Namespace::RequestStack(request_stack.clone()),
        ));
        let app = AppVariable::new();
        app.set_token_storage(Arc::clone(&token_storage) as _);
        app.set_request_stack(request_stack.clone());
        let logout_urls = security::logout_urls(
            request_stack.clone(),
            Arc::clone(&router),
            Arc::clone(&token_storage) as _,
        );
        let kernel = Arc::new(LateKernel::default());
        let inline = InlineFragmentRenderer::new(Arc::clone(&kernel) as _, None);
        let fragments = FragmentHandler::new(request_stack.clone(), vec![Arc::new(inline)], false);
        let renderer = Arc::new(Renderer {
            configuration: configuration.clone(),
            database: Arc::clone(&database),
            permissions: Arc::clone(&permissions),
            data: application.config.data_dir.clone(),
            app: Arc::new(app),
            logout_urls: Arc::new(logout_urls),
            entrypoints: Arc::clone(&application.entrypoints),
            router: Arc::clone(&router),
            csrf_tokens: Arc::clone(&csrf_tokens),
            checker: Arc::clone(&checker),
            fragments: Arc::new(fragments),
        });
        let config = &application.config;
        let mailer = KimaiMailer::new(
            Arc::clone(&renderer),
            config.mailer_url.clone(),
            config.mailer_from.clone(),
        );
        let notifications =
            SecurityNotificationMailer::new(mailer, Arc::clone(&router), config.has_known_host());
        let notifications = Arc::new(notifications);
        database
            .listen_for_accounts(&notifications)
            .map_err(throwable)?;
        Ok(Self {
            application,
            request_stack,
            kernel,
            router,
            http_utils: Arc::new(http_utils),
            database,
            untracked_token_storage,
            token_storage,
            permissions,
            access_decision_manager,
            checker,
            csrf_storage,
            csrf_tokens,
            configuration,
            renderer,
            notifications,
        })
    }

    /// The settings of the process.
    pub fn config(&self) -> &Config {
        self.application.config()
    }

    /// `kernel.secret`.
    pub fn secret(&self) -> &str {
        &self.application.config.secret
    }

    /// The user of the token, if there is one.
    ///
    /// # Errors
    ///
    /// What the token storage reports.
    pub fn user(&self) -> Result<Option<UserRef>, Throwable> {
        let token = self.token_storage.get_token().map_err(throwable)?;
        Ok(token.and_then(|token| token.get_user()))
    }

    /// The user of the token, for a token of this application.
    ///
    /// # Errors
    ///
    /// See [`Self::user`].
    pub fn current_user(&self) -> Result<Option<User>, Throwable> {
        Ok(self.user()?.as_ref().and_then(User::of).cloned())
    }

    /// The pages and the session get the changed values of the signed-in user.
    ///
    /// # Errors
    ///
    /// What the token storage or the database reports.
    pub fn update_user(&self, entity: &Object) -> Result<(), Throwable> {
        let user = User::from_entity(entity).map_err(throwable)?;
        let user = user.with_default_preferences(&self.configuration);
        match self.token_storage.get_token().map_err(throwable)? {
            Some(token) => token.set_user(Arc::new(user)).map_err(throwable),
            None => Ok(()),
        }
    }

    /// `PrepareUserEvent` for the user of the request: a list with the
    /// preferences of plugins also shows the values that are not stored yet.
    /// Kimai prepares only this user, so the others have no such value.
    ///
    /// # Errors
    ///
    /// What the database or a plugin reports.
    pub fn prepare_preferences(&self, user: &User, place: Location) -> Result<(), Throwable> {
        let columns = preference::columns(place).map_err(throwable)?;
        if columns.is_empty() {
            return Ok(());
        }
        let manager = self.database.manager().map_err(throwable)?;
        let entity = run_now(manager.find(USER, Value::Int(user.id()))).map_err(throwable)?;
        entity.map_or(Ok(()), |entity| {
            add_default_preferences(&self.configuration, &entity)
                .and_then(|()| preference::add_types(&entity, &columns))
                .map_err(throwable)
        })
    }

    /// `PrepareUserEvent` for the user of the request: the entity gets the
    /// preferences that are not stored. It does not show those with the rates
    /// if the user cannot change them.
    ///
    /// # Errors
    ///
    /// What the database or a voter reports.
    pub fn prepare_user(&self) -> Result<(), Throwable> {
        let Some(user) = self.current_user()? else {
            return Ok(());
        };
        let manager = self.database.manager().map_err(throwable)?;
        let entity = run_now(manager.find(USER, Value::Int(user.id()))).map_err(throwable)?;
        let Some(entity) = entity else {
            return Ok(());
        };
        let has_rates = self.is_granted_on("hourly-rate", &Value::Object(entity.clone()))?;
        add_default_preferences(&self.configuration, &entity)
            .and_then(|()| show_rates(&entity, has_rates))
            .map_err(throwable)
    }

    /// The user with the teams.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn viewer(&self, user: &User) -> Result<Viewer, Throwable> {
        let viewer = self.permissions.viewer(user).map_err(throwable)?;
        Ok(Viewer::clone(&viewer))
    }

    /// `form.factory`, for the forms of a user.
    ///
    /// # Errors
    ///
    /// The database does not answer, or the time zone of the user does not
    /// exist.
    pub fn form_factory(
        &self,
        request: &RequestHandle,
        user: &User,
    ) -> Result<Arc<FormFactory>, Throwable> {
        let (locale, timezone) = (user.locale(), user.request_timezone());
        let translator = RequestTranslator::new(request_locale(request));
        let rules = self.rules(user)?;
        let mut permissions = Vec::new();
        for permission in PERMISSIONS {
            if self.is_granted(permission)? {
                permissions.push(permission);
            }
        }
        let context = FormContext {
            configuration: self.configuration.clone(),
            data: self.config().data_dir.clone(),
            invoice_documents: self.config().invoice_document_dir.clone(),
            validator: validator::validator(&rules, Arc::new(translator.clone()))
                .map_err(throwable)?,
            database: Arc::clone(&self.database),
            router: Arc::clone(&self.router),
            viewer: rules.viewer.clone(),
            labels: Labels::new(&self.configuration, locale, timezone, translator.clone()),
            dates: DateTimeFactory::for_user(user).map_err(throwable)?,
            locale: locale.to_owned(),
            timezone: timezone.to_owned(),
            translator,
            csrf_tokens: Arc::clone(&self.csrf_tokens),
            permissions,
            rules,
        };
        form::factory(&Arc::new(context)).map_err(throwable)
    }

    /// The validator with these rules, for the locale of a request.
    fn validator(
        request: &RequestHandle,
        rules: &Arc<RuleContext>,
    ) -> Result<Arc<RecursiveValidator>, Throwable> {
        let translator = RequestTranslator::new(request_locale(request));
        validator::validator(rules, Arc::new(translator)).map_err(throwable)
    }

    /// The validator for the entities of a plugin, for the signed-in user.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn entity_validator(
        &self,
        request: &RequestHandle,
        user: &User,
    ) -> Result<Arc<RecursiveValidator>, Throwable> {
        Self::validator(request, &self.rules(user)?)
    }

    /// What the rules for the records of a user need.
    fn rules(&self, user: &User) -> Result<Arc<RuleContext>, Throwable> {
        Ok(Arc::new(RuleContext {
            configuration: self.configuration.clone(),
            database: Arc::clone(&self.database),
            checker: Arc::clone(&self.checker),
            tokens: Arc::clone(&self.token_storage) as _,
            user: user.clone(),
            viewer: self.viewer(user)?,
        }))
    }

    /// `TimesheetService`, for the signed-in user.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn timesheet_service(
        &self,
        request: &RequestHandle,
        user: &User,
    ) -> Result<TimesheetService, Throwable> {
        let rules = self.rules(user)?;
        let validator = Self::validator(request, &rules)?;
        Ok(TimesheetService::new(rules, validator))
    }

    /// `CustomerService` for the user of a request.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn customer_service(
        &self,
        request: &RequestHandle,
        user: &User,
    ) -> Result<CustomerService, Throwable> {
        let rules = self.rules(user)?;
        let validator = Self::validator(request, &rules)?;
        Ok(CustomerService::new(rules, validator))
    }

    /// `ProjectService` for the user of a request.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn project_service(
        &self,
        request: &RequestHandle,
        user: &User,
    ) -> Result<ProjectService, Throwable> {
        let rules = self.rules(user)?;
        let validator = Self::validator(request, &rules)?;
        Ok(ProjectService::new(rules, validator))
    }

    /// `ProjectDuplicationService` for the user of a request.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn project_duplication(
        &self,
        request: &RequestHandle,
        user: &User,
    ) -> Result<ProjectDuplicationService, Throwable> {
        Ok(ProjectDuplicationService {
            database: Arc::clone(&self.database),
            projects: self.project_service(request, user)?,
            activities: self.activity_service(request, user)?,
        })
    }

    /// `ActivityService` for the user of a request.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn activity_service(
        &self,
        request: &RequestHandle,
        user: &User,
    ) -> Result<ActivityService, Throwable> {
        let rules = self.rules(user)?;
        let validator = Self::validator(request, &rules)?;
        Ok(ActivityService::new(rules, validator))
    }

    /// `TeamService`, for the signed-in user.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn team_service(
        &self,
        request: &RequestHandle,
        user: &User,
    ) -> Result<TeamService, Throwable> {
        let validator = Self::validator(request, &self.rules(user)?)?;
        Ok(TeamService::new(Arc::clone(&self.database), validator))
    }

    /// `UserService`, for the signed-in user.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn user_service(
        &self,
        request: &RequestHandle,
        user: &User,
    ) -> Result<UserService, Throwable> {
        let validator = Self::validator(request, &self.rules(user)?)?;
        let (database, configuration) = (Arc::clone(&self.database), self.configuration.clone());
        let notifications = Arc::clone(&self.notifications);
        Ok(UserService::new(
            database,
            validator,
            configuration,
            notifications,
        ))
    }

    /// `MetaFieldValidator`, for the signed-in user.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn meta_field_validator(
        &self,
        request: &RequestHandle,
        user: &User,
    ) -> Result<MetaFieldValidator, Throwable> {
        let validator = Self::validator(request, &self.rules(user)?)?;
        Ok(MetaFieldValidator::new(validator))
    }

    /// If the client of the API is signed in with an access token.
    ///
    /// # Errors
    ///
    /// What the token storage reports.
    pub fn uses_access_token(&self) -> Result<bool, Throwable> {
        let token = self.token_storage.get_token().map_err(throwable)?;
        Ok(token.is_some_and(|token| token.has_attribute(TOKEN_ATTRIBUTE)))
    }

    /// `isGranted($attribute)`.
    ///
    /// # Errors
    ///
    /// What a voter reports.
    pub fn is_granted(&self, attribute: &str) -> Result<bool, Throwable> {
        self.is_granted_on(attribute, &Value::Null)
    }

    /// `isGranted($attribute, $subject)`.
    ///
    /// # Errors
    ///
    /// What a voter reports.
    pub fn is_granted_on(&self, attribute: &str, subject: &Value) -> Result<bool, Throwable> {
        self.checker
            .is_granted(&Value::from(attribute), subject, None)
            .map_err(throwable)
    }

    /// `loadMetaFields($entity)`: gives an entity the fields of the plugins.
    ///
    /// # Errors
    ///
    /// What a plugin or the database reports.
    pub fn load_own_fields(&self, entity: &Object) -> Result<(), Throwable> {
        let is_granted = |attribute: &str, subject: &Value| {
            let answer = self
                .checker
                .is_granted(&Value::from(attribute), subject, None);
            answer.map_err(|error| error.to_thrown())
        };
        let context = FieldContext {
            configuration: &self.configuration,
            is_granted: &is_granted,
        };
        own_field::load(&context, entity).map_err(throwable)
    }
}

/// `framework.session`, as the storage and the session listener read it.
pub fn session_options() -> PhpArray {
    php_array![
        // No header from PHP: the session listener sets `Cache-Control`.
        "cache_limiter" => "0",
        "name" => "KIMAI_SESSION",
        "cookie_samesite" => "lax",
        "cookie_httponly" => true,
        "gc_probability" => 1,
        // The value that Kimai's container image gives to PHP: a week.
        "gc_maxlifetime" => 604_800,
    ]
}
