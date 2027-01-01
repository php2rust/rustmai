//! `config/packages/security.yaml`: the firewall `secured_area`. The firewall
//! for clients with an access token is in [`api`].

mod activity;
pub mod api;
mod customer;
mod external_user;
mod invoice;
pub mod login_link;
pub mod login_manager;
pub mod permissions;
mod project;
pub mod provider;
pub mod session_handler;
mod team;
pub mod teams;
pub mod timesheet;
pub mod two_factor;
pub(crate) mod voter;

use std::path::Path;
use std::sync::Arc;

use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::value::new_object;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use symfony_event_dispatcher::{EventDispatcherInterface, Listener, Object as ListenerObject};
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_matcher::path_request_matcher::PathRequestMatcher;
use symfony_http_foundation::request_stack::{RequestHandle, RequestStack};
use symfony_http_foundation::session::storage::mock_file_session_storage::register_classes;
use symfony_http_kernel::event::ResponseEvent;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::http_kernel::{HttpKernelInterface, KernelEvents};
use symfony_ldap::security::ldap_authenticator::LdapAuthenticator;
use symfony_password_hasher::hasher::password_hasher_factory::{
    HasherConfig, PasswordHasherFactory,
};
use symfony_property_access::property_accessor::{
    MAGIC_GET, MAGIC_SET, PropertyAccessor, THROW_ON_INVALID_PROPERTY_PATH,
};
use symfony_rate_limiter::limiter_interface::LimiterInterface;
use symfony_rate_limiter::rate_limiter_factory::RateLimiterFactory;
use symfony_rate_limiter::rate_limiter_factory_interface::RateLimiterFactoryInterface as _;
use symfony_security_core::authentication::token::storage::TokenStorageInterface;
use symfony_security_core::authorization::access_decision_manager::AccessDecisionManager;
use symfony_security_core::authorization::strategy::{AllAbstain, UnanimousStrategy};
use symfony_security_core::authorization::voter::RoleVoter;
use symfony_security_core::role::RoleHierarchy;
use symfony_security_core::signature::SignatureHasher;
use symfony_security_core::user::user_interface::register_user_class;
use symfony_security_core::user::user_provider_interface::UserProviderInterface;
use symfony_security_http::access_map::AccessMap;
use symfony_security_http::authentication::authenticator_manager::{
    AuthenticatorEntryPoint, AuthenticatorInterface, AuthenticatorManager, AuthenticatorObject,
};
use symfony_security_http::authentication::default_authentication_failure_handler::DefaultAuthenticationFailureHandler;
use symfony_security_http::authentication::default_authentication_success_handler::DefaultAuthenticationSuccessHandler;
use symfony_security_http::authentication::expose_security_level::ExposeSecurityLevel;
use symfony_security_http::authenticator::form_login_authenticator::FormLoginAuthenticator;
use symfony_security_http::authenticator::remember_me_authenticator::RememberMeAuthenticator;
use symfony_security_http::event::CheckPassportEvent;
use symfony_security_http::event_listener::check_credentials_listener::CheckCredentialsListener;
use symfony_security_http::event_listener::check_remember_me_conditions_listener::CheckRememberMeConditionsListener;
use symfony_security_http::event_listener::csrf_protection_listener::CsrfProtectionListener;
use symfony_security_http::event_listener::csrf_token_clearing_logout_listener::CsrfTokenClearingLogoutListener;
use symfony_security_http::event_listener::default_logout_listener::DefaultLogoutListener;
use symfony_security_http::event_listener::login_throttling_listener::LoginThrottlingListener;
use symfony_security_http::event_listener::password_migrating_listener::PasswordMigratingListener;
use symfony_security_http::event_listener::remember_me_listener::RememberMeListener;
use symfony_security_http::event_listener::session_logout_listener::SessionLogoutListener;
use symfony_security_http::event_listener::session_strategy_listener::SessionStrategyListener;
use symfony_security_http::event_listener::user_checker_listener::UserCheckerListener;
use symfony_security_http::event_listener::user_provider_listener::UserProviderListener;
use symfony_security_http::firewall::Firewall;
use symfony_security_http::firewall::access_listener::AccessListener;
use symfony_security_http::firewall::authenticator_manager_listener::AuthenticatorManagerListener;
use symfony_security_http::firewall::context_listener::ContextListener;
use symfony_security_http::firewall::exception_listener::{
    ExceptionListener, ExceptionListenerOptions,
};
use symfony_security_http::firewall::logout_listener::{LogoutListener, LogoutOptions};
use symfony_security_http::firewall::switch_user_listener::SwitchUserListener;
use symfony_security_http::firewall_map::{FirewallListeners, FirewallMap};
use symfony_security_http::logout::LogoutUrlGenerator;
use symfony_security_http::php::allow_classes;
use symfony_security_http::rate_limiter::DefaultLoginRateLimiter;
use symfony_security_http::remember_me::abstract_remember_me_handler::RememberMeOptions;
use symfony_security_http::remember_me::response_listener::ResponseListener as RememberMeResponseListener;
use symfony_security_http::remember_me::signature_remember_me_handler::SignatureRememberMeHandler;
use symfony_security_http::session::SessionAuthenticationStrategy;

use self::permissions::RolePermissionManager;
use self::provider::UserChecker;
use self::two_factor::{
    TOKEN_CLASS, TrustResolver, TwoFactor, TwoFactorInProgressVoter, authenticated_voter,
    token_from_session,
};
use crate::cache;
use crate::configuration::SystemConfiguration;
use crate::doctrine::mapping::USER;
use crate::error::throwable;
use crate::ldap::{self, LdapManager};
use crate::plugin::plugins;
use crate::routing::Router;
use crate::saml::{self, SamlAuthenticator};
use crate::services::Services;
use crate::user::User;

/// The name of the firewall and of its context in the session.
pub const FIREWALL: &str = "secured_area";
/// The route of the logout.
const LOGOUT_ROUTE: &str = "logout";
/// The name of the remember-me cookie.
const REMEMBER_ME: &str = "KIMAI_REMEMBER";
/// The lifetime of the remember-me cookie in seconds.
const REMEMBER_ME_LIFETIME: i64 = 604_800;
/// The purpose of the signature, as `RememberMeFactory` makes it from the id
/// of the user provider. With it, Kimai and this port accept each other's
/// cookies.
const REMEMBER_ME_PURPOSE: &str = "remember_me:security.user.provider.concrete.chain_provider";
/// The failed logins that a user name and an address have in five minutes.
const MAX_LOGIN_ATTEMPTS: i64 = 5;

/// `security.access_control`, in the order in which the rules match.
const ACCESS_CONTROL: [(&str, &str); 11] = [
    ("^/auth/2fa", "IS_AUTHENTICATED_2FA_IN_PROGRESS"),
    ("^/auth", "PUBLIC_ACCESS"),
    ("^/login", "PUBLIC_ACCESS"),
    ("^/logout", "PUBLIC_ACCESS"),
    ("^/api", "IS_AUTHENTICATED_REMEMBERED"),
    ("^/[a-z]{2,3}(?:_[A-Za-z]{2,4})*$", "PUBLIC_ACCESS"),
    ("^/[a-z]{2,3}(?:_[A-Za-z]{2,4})*/auth", "PUBLIC_ACCESS"),
    ("^/[a-z]{2,3}(?:_[A-Za-z]{2,4})*/login", "PUBLIC_ACCESS"),
    ("^/[a-z]{2,3}(?:_[A-Za-z]{2,4})*/register", "PUBLIC_ACCESS"),
    ("^/[a-z]{2,3}(?:_[A-Za-z]{2,4})*/resetting", "PUBLIC_ACCESS"),
    ("^/[a-z]{2,3}(?:_[A-Za-z]{2,4})*/", "ROLE_USER"),
];

/// `security.role_hierarchy`.
const ROLE_HIERARCHY: [(&str, &str); 3] = [
    ("ROLE_TEAMLEAD", "ROLE_USER"),
    ("ROLE_ADMIN", "ROLE_TEAMLEAD"),
    ("ROLE_SUPER_ADMIN", "ROLE_ADMIN"),
];

/// `security.access.decision_manager` with the strategy `unanimous`.
pub fn access_decision_manager(
    permissions: &Arc<RolePermissionManager>,
    configuration: &SystemConfiguration,
) -> AccessDecisionManager {
    let hierarchy = ROLE_HIERARCHY
        .iter()
        .map(|(role, includes)| ((*role).to_owned(), vec![(*includes).to_owned()]))
        .collect();
    let mut voters = voter::voters(permissions, configuration);
    voters.push(Box::new(TwoFactorInProgressVoter));
    voters.push(authenticated_voter());
    voters.push(Box::new(RoleVoter::with_hierarchy(
        Box::new(RoleHierarchy::new(hierarchy)),
        "ROLE_",
    )));
    AccessDecisionManager::new(
        voters,
        Some(Box::new(UnanimousStrategy::new(AllAbstain::Deny))),
    )
}

/// `security.access_map`.
fn access_map() -> AccessMap {
    let mut map = AccessMap::new();
    for (path, attribute) in ACCESS_CONTROL {
        map.add(
            Some(Arc::new(PathRequestMatcher::new(path))),
            php_array![attribute],
            None,
        );
    }
    map
}

/// `property_accessor`, for the properties of a signature.
fn property_accessor() -> PropertyAccessor {
    PropertyAccessor::new(
        MAGIC_GET | MAGIC_SET,
        THROW_ON_INVALID_PROPERTY_PATH,
        None,
        None,
        None,
    )
}

/// The signed remember-me cookies.
fn remember_me_handler(
    services: &Services,
    provider: &Arc<dyn UserProviderInterface>,
) -> Result<Arc<SignatureRememberMeHandler>, Throwable> {
    let secret = format!("{}_remember_me", services.secret());
    let hasher = SignatureHasher::new(
        Arc::new(property_accessor()),
        ["id", "email", "password", "signatureDate"]
            .map(str::to_owned)
            .into(),
        secret.as_bytes(),
        None,
        None,
    )
    .map_err(throwable)?
    .for_purpose(REMEMBER_ME_PURPOSE);
    let options = RememberMeOptions {
        name: REMEMBER_ME.to_owned(),
        lifetime: REMEMBER_ME_LIFETIME,
        // As `framework.session`: secure on HTTPS, and `lax`.
        secure: None,
        samesite: Some("lax".to_owned()),
        always_remember_me: true,
        ..RememberMeOptions::default()
    };
    Ok(Arc::new(SignatureRememberMeHandler::new(
        Arc::new(hasher),
        Arc::clone(provider),
        services.request_stack.clone(),
        options,
        None,
    )))
}

/// `login_throttling`.
fn login_throttling(services: &Services) -> Result<LoginThrottlingListener, Throwable> {
    let storage = cache::limits(&services.config().data_dir)?;
    let factory = |id: &str, limit: i64| {
        let config = php_array![
            "id" => id,
            "policy" => "sliding_window",
            "limit" => limit,
            "interval" => "5 minutes",
        ];
        RateLimiterFactory::new(&config, Arc::clone(&storage) as _)
            .map(Arc::new)
            .map_err(throwable)
    };
    let limiter = DefaultLoginRateLimiter::new(
        factory("_login_global_secured_area", 5 * MAX_LOGIN_ATTEMPTS)?,
        factory("_login_local_secured_area", MAX_LOGIN_ATTEMPTS)?,
        services.secret(),
    )
    .map_err(throwable)?;
    Ok(LoginThrottlingListener::new(
        services.request_stack.clone(),
        Arc::new(limiter),
        false,
        None,
    ))
}

/// `security.password_hashers`.
pub fn password_hashers() -> PasswordHasherFactory {
    PasswordHasherFactory::new([(
        USER,
        HasherConfig::options(php_array!["algorithm" => "auto"]),
    )])
}

/// `$limiter->create($request->getClientIp())`: a limit for the requests of one
/// address in an hour, with this name.
///
/// # Errors
///
/// The address is not valid, or the cache cannot be used.
pub fn client_limiter(
    data: &Path,
    name: &str,
    limit: i64,
    request: Option<&RequestHandle>,
) -> Result<Arc<dyn LimiterInterface>, Throwable> {
    let config = php_array![
        "id" => name,
        "policy" => "fixed_window",
        "limit" => limit,
        "interval" => "1 hour",
    ];
    let factory = RateLimiterFactory::new(&config, cache::limits(data)?).map_err(throwable)?;
    let address = request.map(|request| request.with_mut(Request::get_client_ip));
    let address = address.transpose().map_err(throwable)?.flatten();
    let address = address.map(|address| address.to_string_lossy().into_owned());
    factory.create(address.as_deref()).map_err(throwable)
}

/// Adds the listeners of a login and of a logout.
fn subscribe(
    services: &Services,
    dispatcher: &dyn EventDispatcherInterface,
    provider: &Arc<dyn UserProviderInterface>,
    remember_me: &Arc<SignatureRememberMeHandler>,
) -> Result<(), Throwable> {
    let hashers = Arc::new(password_hashers());
    let provider_listener: ListenerObject =
        Arc::new(UserProviderListener::new(Arc::clone(provider)));
    dispatcher
        .add_listener(
            CheckPassportEvent::CLASS,
            Listener::method(&provider_listener, "checkPassport"),
            2048,
        )
        .map_err(throwable)?;

    let csrf_storage = Arc::clone(&services.csrf_storage);
    let strategy = SessionAuthenticationStrategy::new(
        SessionAuthenticationStrategy::MIGRATE,
        Some(Arc::clone(&csrf_storage) as _),
    );
    let subscribers: [Arc<dyn symfony_event_dispatcher::EventSubscriber>; 12] = [
        Arc::new(CheckCredentialsListener::new(Arc::clone(&hashers) as _)),
        Arc::new(PasswordMigratingListener::new(hashers)),
        Arc::new(UserCheckerListener::new(Arc::new(UserChecker), None, false)),
        Arc::new(CsrfProtectionListener::new(Arc::clone(
            &services.csrf_tokens,
        ))),
        Arc::new(login_throttling(services)?),
        Arc::new(SessionStrategyListener::new(Arc::new(strategy))),
        Arc::new(CheckRememberMeConditionsListener::new(true, None, None)),
        Arc::new(RememberMeListener::new(Arc::clone(remember_me) as _, None)),
        Arc::new(RememberMeResponseListener),
        Arc::new(DefaultLogoutListener::new(
            Arc::clone(&services.http_utils),
            Some("homepage"),
        )),
        Arc::new(SessionLogoutListener),
        Arc::new(CsrfTokenClearingLogoutListener::new(csrf_storage)),
    ];
    for subscriber in subscribers {
        dispatcher.add_subscriber(subscriber).map_err(throwable)?;
    }
    Ok(())
}

/// The date of the signature of a user, as the session has it.
fn stored_date(properties: &PhpArray) -> Result<Object, Thrown> {
    let field = |name: &str| {
        let value = properties
            .get(&Key::from(name))
            .and_then(Value::to_php_string);
        value.map_or_else(String::new, |text| text.to_string_lossy().into_owned())
    };
    let date = DateTimeZone::new(&field("timezone"))
        .and_then(|zone| DateTimeImmutable::new(&field("date"), Some(&zone)));
    date.map(new_object).map_err(|error| thrown(&error))
}

/// The firewall's listener that keeps the token in the session.
fn context_listener(
    services: &Services,
    dispatcher: &Arc<dyn EventDispatcherInterface>,
    provider: &Arc<dyn UserProviderInterface>,
) -> Result<Arc<ContextListener>, Throwable> {
    let tracked = Arc::clone(&services.token_storage);
    let listener = ContextListener::new(
        Arc::clone(&services.untracked_token_storage) as _,
        vec![Arc::clone(provider)],
        FIREWALL,
        None,
        Some(Arc::clone(dispatcher)),
        None,
        Some(Arc::new(move || tracked.enable_usage_tracking())),
    )?
    .with_classes(|classes| {
        classes.allow_with_try(
            USER,
            Arc::new(|data: PhpArray| {
                User::from_session(&data).map(|user| Arc::new(user) as Object)
            }),
        );
        classes.allow_with_try(TOKEN_CLASS, Arc::new(|data| token_from_session(&data)));
        classes.allow_with_try("DateTimeImmutable", Arc::new(|data| stored_date(&data)));
    });
    let response_listener = Arc::clone(&listener);
    dispatcher
        .add_listener(
            KernelEvents::RESPONSE,
            Listener::closure(move |event, _, _| {
                let Some(event) = event.downcast_mut::<ResponseEvent>() else {
                    return Ok(());
                };
                response_listener
                    .on_kernel_response(event)
                    .map_err(|error| Box::new(error) as _)
            }),
            0,
        )
        .map_err(throwable)?;
    Ok(listener)
}

/// The options that `form_login` shares with its two handlers.
fn login_options() -> PhpArray {
    php_array![
        "login_path" => "login",
        "check_path" => "security_check",
        "enable_csrf" => true,
    ]
}

/// `security.logout_url_generator`.
pub fn logout_urls(
    request_stack: RequestStack,
    router: Arc<Router>,
    token_storage: Arc<dyn TokenStorageInterface>,
) -> LogoutUrlGenerator {
    let generator = LogoutUrlGenerator::new(Some(request_stack), Some(router), Some(token_storage));
    generator.register_listener(FIREWALL, LOGOUT_ROUTE, None, None, None, None);
    generator
}

/// The listener of the page that ends a session.
fn logout_listener(
    services: &Services,
    dispatcher: &Arc<dyn EventDispatcherInterface>,
) -> LogoutListener {
    LogoutListener::new(
        Arc::clone(&services.token_storage) as _,
        Arc::clone(&services.http_utils),
        Arc::clone(dispatcher),
        LogoutOptions {
            logout_path: Some(LOGOUT_ROUTE.to_owned()),
            ..LogoutOptions::default()
        },
        None,
    )
}

/// `security.authentication.switchuser_listener`, for a plugin that lets a user
/// with this role see the program as another user.
///
/// # Errors
///
/// The name of the firewall is not valid.
pub fn switch_user_listener(
    services: &Services,
    role: &str,
) -> Result<SwitchUserListener, Throwable> {
    let listener = SwitchUserListener::new(
        Arc::clone(&services.token_storage) as _,
        provider::chain(services, None),
        Arc::new(UserChecker),
        FIREWALL,
        Arc::clone(&services.access_decision_manager) as _,
    )?;
    Ok(listener.with_role(role))
}

/// The program tries the authenticators in this order.
fn authenticator_manager(
    services: &Services,
    dispatcher: &Arc<dyn EventDispatcherInterface>,
    authenticators: &[Arc<dyn AuthenticatorInterface>],
) -> AuthenticatorManager {
    AuthenticatorManager::new(
        authenticators
            .iter()
            .map(AuthenticatorObject::value)
            .collect(),
        Arc::clone(&services.token_storage) as _,
        Arc::clone(dispatcher),
        FIREWALL,
        None,
        ExposeSecurityLevel::None,
        Vec::new(),
    )
}

/// The firewalls for the API: those of the plugins come first.
fn api_firewalls(
    services: &Arc<Services>,
    provider: &Arc<dyn UserProviderInterface>,
) -> Result<FirewallMap, Throwable> {
    let mut map = FirewallMap::new();
    for plugin in plugins() {
        for firewall in plugin.api_firewalls(services)? {
            let listeners = api::listeners(services, provider, &firewall.authenticator)?;
            map.add(Some(firewall.matcher), listeners);
        }
    }
    map.add(
        Some(Arc::new(api::ApiRequestMatcher)),
        api::firewall(services, provider)?,
    );
    Ok(map)
}

/// Adds the firewall to the dispatcher of a request.
///
/// # Errors
///
/// A part of the configuration is not valid.
pub fn register(
    services: &Arc<Services>,
    dispatcher: &Arc<dyn EventDispatcherInterface>,
    kernel: Arc<dyn HttpKernelInterface>,
) -> Result<(), Throwable> {
    register_user_class::<User>();
    // A failed login keeps its exception in the session.
    register_classes(|classes| {
        allow_classes(classes);
    });
    let directory = services.configuration.is_ldap_active().then(|| {
        let database = Arc::clone(&services.database);
        Arc::new(LdapManager::new(services.configuration.clone(), database))
    });
    if let Some(directory) = &directory {
        // Before the listener that knows only the passwords of the database.
        ldap::register(services, directory, &**dispatcher)?;
    }
    saml::register(services, &**dispatcher)?;
    external_user::register(&**dispatcher)?;
    let provider = provider::chain(services, directory.clone());
    let remember_me = remember_me_handler(services, &provider)?;
    subscribe(services, &**dispatcher, &provider, &remember_me)?;

    let http_utils = &services.http_utils;
    let token_storage = &services.token_storage;
    let options = login_options();
    let success = DefaultAuthenticationSuccessHandler::new(Arc::clone(http_utils), &options, None);
    success.set_firewall_name(FIREWALL);
    let saml: Arc<dyn AuthenticatorInterface> =
        Arc::new(SamlAuthenticator::new(services, Arc::clone(&kernel)));
    let failure = DefaultAuthenticationFailureHandler::new(
        kernel,
        Arc::clone(http_utils),
        &options,
        None,
        Some(FIREWALL.to_owned()),
    );
    let failure = Arc::new(failure);
    let login_links = login_link::authenticator(services, Arc::clone(&failure) as _)?;
    let mut form_login: Arc<dyn AuthenticatorInterface> = Arc::new(FormLoginAuthenticator::new(
        Arc::clone(http_utils),
        Arc::clone(&provider),
        Arc::new(success),
        failure,
        &options,
    ));
    if directory.is_some() {
        form_login = Arc::new(LdapAuthenticator::new(form_login, "ldap"));
    }
    let remembered: Arc<dyn AuthenticatorInterface> = Arc::new(RememberMeAuthenticator::new(
        remember_me,
        Arc::clone(token_storage) as _,
        REMEMBER_ME,
        None,
    ));
    let access_map = Arc::new(access_map());
    let two_factor = Arc::new(TwoFactor::new(
        services,
        dispatcher,
        Arc::clone(&access_map) as _,
    ));
    two_factor.register(&**dispatcher)?;
    let mut authenticators = vec![
        saml,
        login_links as _,
        Arc::clone(&form_login),
        two_factor.authenticator() as _,
        remembered,
    ];
    let internal = provider::chain(services, None);
    for plugin in plugins() {
        authenticators.extend(plugin.authenticators(services, &internal)?);
    }
    let manager = authenticator_manager(services, dispatcher, &authenticators);

    let access = AccessListener::new(
        Arc::clone(token_storage) as _,
        Arc::clone(&services.access_decision_manager) as _,
        access_map,
        false,
    )?;
    let exception = ExceptionListener::new(
        Arc::clone(token_storage) as _,
        Arc::new(TrustResolver::default()),
        Arc::clone(http_utils),
        FIREWALL,
        ExceptionListenerOptions {
            authentication_entry_point: Some(Arc::new(AuthenticatorEntryPoint(form_login))),
            ..ExceptionListenerOptions::default()
        },
    );
    let mut map = api_firewalls(services, &provider)?;
    map.add(
        None,
        FirewallListeners {
            authentication: vec![
                context_listener(services, dispatcher, &provider)?,
                Arc::new(AuthenticatorManagerListener::new(Arc::new(manager))),
                two_factor.access_listener(),
                Arc::new(access),
            ],
            exception: Some(exception),
            logout: Some(Arc::new(logout_listener(services, dispatcher))),
        },
    );
    dispatcher
        .add_subscriber(Arc::new(Firewall::new(Arc::new(map))))
        .map_err(throwable)
}
