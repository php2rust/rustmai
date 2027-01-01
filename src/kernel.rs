//! `src/Kernel.php`: the kernel of one request, with its listeners.

use std::sync::{Arc, OnceLock, Weak};

use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_clock::NativeClock;
use symfony_event_dispatcher::{
    EventDispatcher, EventDispatcherInterface, EventSubscriber, Listener,
};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::session::session_factory::SessionFactory;
use symfony_http_foundation::session::session_factory_interface::SessionFactoryInterface as _;
use symfony_http_foundation::session::storage::handler::pdo_session_handler::{
    LOCK_ADVISORY, Options as SessionHandlerOptions, PdoOrDsn, PdoSessionHandler,
};
use symfony_http_foundation::session::storage::native_session_storage::SaveHandler;
use symfony_http_foundation::session::storage::native_session_storage_factory::NativeSessionStorageFactory;
use symfony_http_kernel::argument_resolver::{ArgumentResolver, ValueResolverInterface};
use symfony_http_kernel::controller::{ControllerResolverInterface, ResponseHandle};
use symfony_http_kernel::controller_resolver::{ClassRegistry, ControllerResolver};
use symfony_http_kernel::date_time_value_resolver::DateTimeValueResolver;
use symfony_http_kernel::debug_handlers_listener::{DebugHandlersListener, WebMode};
use symfony_http_kernel::disallow_robots_indexing_listener::DisallowRobotsIndexingListener;
use symfony_http_kernel::error_listener::ErrorListener;
use symfony_http_kernel::event::RequestEvent;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_http_kernel::http_kernel::{
    HttpKernel, HttpKernelInterface, KernelEvents, Options as KernelOptions, TerminableInterface,
};
use symfony_http_kernel::locale_listener::LocaleListener;
use symfony_http_kernel::response_listener::ResponseListener;
use symfony_http_kernel::router_listener::{Matcher, Options as RouterOptions, RouterListener};
use symfony_http_kernel::session_listener::{
    AbstractSessionListener, SessionResult, SessionSource,
};
use symfony_http_kernel::validate_request_listener::ValidateRequestListener;
use symfony_runtime::http_kernel_runner::RunnableKernel;

use crate::error::{message, throwable};
use crate::routing::ConditionalMatcher;
use crate::security::session_handler::SessionHandler;
use crate::services::{Application, Services, session_options};
use crate::trusted_hosts::trust;
use crate::{controller, event_subscriber, locales, routing, security};

/// The resolvers of Symfony, and the one for the dates in an address.
fn argument_resolver() -> Result<ArgumentResolver, Throwable> {
    let clock = NativeClock::new(None).map_err(|error| throwable(thrown(&error)))?;
    let dates = DateTimeValueResolver::new(Some(Arc::new(clock)));
    let dates: Arc<dyn ValueResolverInterface> = Arc::new(dates);
    let defaults = ArgumentResolver::get_default_argument_value_resolvers();
    let all = std::iter::once(dates).chain(defaults);
    let all = all.map(|resolver| (None, resolver)).collect();
    Ok(ArgumentResolver::new(None, all, None))
}

/// Runs after all other listeners of `kernel.request`.
const NOT_PORTED_PRIORITY: i64 = -40;

/// The kernel for the services that exist before it. It holds the kernel
/// weakly, because the kernel holds these services.
#[derive(Default)]
pub struct LateKernel(OnceLock<Weak<HttpKernel>>);

impl LateKernel {
    /// Names the kernel of the request. Only the first call counts.
    fn set(&self, kernel: &Arc<HttpKernel>) {
        self.0.get_or_init(|| Arc::downgrade(kernel));
    }
}

impl HttpKernelInterface for LateKernel {
    fn handle(
        &self,
        request: &RequestHandle,
        request_type: i64,
        catch: bool,
    ) -> Result<ResponseHandle, Throwable> {
        self.0
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| message("the kernel does not exist"))?
            .handle(request, request_type, catch)
    }
}

/// The kernel of one request.
pub struct Kernel {
    kernel: Arc<HttpKernel>,
    dispatcher: Arc<dyn EventDispatcherInterface>,
}

impl Kernel {
    /// Boots the kernel for a new request.
    ///
    /// # Errors
    ///
    /// The database does not answer, or a listener is not valid.
    pub fn boot(application: &Arc<Application>) -> Result<Arc<dyn RunnableKernel>, Throwable> {
        trust(application.config()).map_err(throwable)?;
        let services = Arc::new(Services::new(Arc::clone(application))?);
        services.database.set_services(&services);
        let dispatcher: Arc<dyn EventDispatcherInterface> = Arc::new(EventDispatcher::new());
        let controllers = controller::registry(&services)?;
        let kernel = HttpKernel::new(
            Arc::clone(&dispatcher) as _,
            Arc::new(ControllerResolver::new(Arc::clone(&controllers), None)),
            KernelOptions {
                request_stack: Some(services.request_stack.clone()),
                argument_resolver: Arc::new(argument_resolver()?),
                handle_all_throwables: true,
            },
        );
        // From here, `Drop` takes the listeners away also after an error.
        let kernel = Arc::new(Self { kernel, dispatcher });
        kernel.listeners(&services)?;
        kernel.refuse_missing_controllers(controllers)?;
        Ok(kernel)
    }

    fn listeners(&self, services: &Arc<Services>) -> Result<(), Throwable> {
        let stack = &services.request_stack;
        let matcher = ConditionalMatcher {
            matcher: Arc::clone(&routing::routes().map_err(message)?.matcher),
            has_login_form: services.configuration.is_login_form_active(),
        };
        let router = RouterListener::new(
            Matcher::Request(Arc::new(matcher)),
            stack.clone(),
            RouterOptions {
                context: Some(services.router.context()),
                debug: false,
                ..RouterOptions::default()
            },
        )?;
        let locale = LocaleListener::new(
            stack.clone(),
            locales::DEFAULT,
            Some(Arc::clone(&services.router) as _),
            false,
            &PhpArray::default(),
        );
        let error_controller = format!(
            "{}::{}",
            controller::error::CLASS,
            controller::error::METHOD
        );
        let error = ErrorListener::new(
            Value::from(error_controller),
            None,
            false,
            Vec::new(),
            Vec::new(),
        );
        let subscribers: [Arc<dyn EventSubscriber>; 8] = [
            Arc::new(DebugHandlersListener::new(None, Some(WebMode::Bool(true)))),
            Arc::new(ValidateRequestListener),
            Arc::new(session_listener(services)?),
            Arc::new(router),
            Arc::new(locale),
            Arc::new(ResponseListener::new("UTF-8", true)),
            Arc::new(DisallowRobotsIndexingListener),
            Arc::new(error),
        ];
        for subscriber in subscribers {
            self.dispatcher
                .add_subscriber(subscriber)
                .map_err(throwable)?;
        }

        services.kernel.set(&self.kernel);
        security::register(
            services,
            &self.dispatcher,
            Arc::clone(&services.kernel) as _,
        )?;
        event_subscriber::register(services, &*self.dispatcher)
    }

    /// Answers `501 Not Implemented` for the routes whose controller is not
    /// ported.
    fn refuse_missing_controllers(&self, controllers: Arc<ClassRegistry>) -> Result<(), Throwable> {
        let resolver = ControllerResolver::new(controllers, None);
        let listener = Listener::closure(move |event, _, _| {
            let Some(event) = event.downcast_mut::<RequestEvent>() else {
                return Ok(());
            };
            if resolver.get_controller(event.get_request()).is_ok() {
                return Ok(());
            }
            let arguments = HttpArgs::message("This page is not ported yet.");
            Err(Box::new(HttpException::new(501, arguments).throwable()) as _)
        });
        self.dispatcher
            .add_listener(KernelEvents::REQUEST, listener, NOT_PORTED_PRIORITY)
            .map_err(throwable)
    }
}

impl Drop for Kernel {
    /// The listeners of the firewall hold the dispatcher that holds them.
    fn drop(&mut self) {
        for (name, listeners) in self.dispatcher.get_all_listeners() {
            for listener in listeners {
                // A listener that is not there needs no removal.
                let _ = self.dispatcher.remove_listener(&name, &listener);
            }
        }
    }
}

impl HttpKernelInterface for Kernel {
    fn handle(
        &self,
        request: &RequestHandle,
        request_type: i64,
        catch: bool,
    ) -> Result<ResponseHandle, Throwable> {
        self.kernel.handle(request, request_type, catch)
    }

    fn as_terminable_kernel(&self) -> Option<&dyn TerminableInterface> {
        self.kernel.as_terminable_kernel()
    }

    fn as_http_kernel(&self) -> Option<&HttpKernel> {
        Some(&self.kernel)
    }
}

impl RunnableKernel for Kernel {
    fn as_terminable(&self) -> Option<&dyn TerminableInterface> {
        self.kernel.as_terminable_kernel()
    }
}

/// The sessions in the table `kimai2_sessions`.
struct Sessions(SessionFactory);

impl SessionSource for Sessions {
    fn get_session(&self, _: Option<&Arc<dyn psr_container::ContainerInterface>>) -> SessionResult {
        self.0.create_session().map(Some).map_err(throwable)
    }
}

fn session_listener(services: &Services) -> Result<AbstractSessionListener<Sessions>, Throwable> {
    let (dsn, user, password) = services.application.database().pdo();
    let handler = PdoSessionHandler::new(
        PdoOrDsn::Dsn(dsn),
        SessionHandlerOptions {
            db_table: "kimai2_sessions".to_owned(),
            db_id_col: "id".to_owned(),
            db_data_col: "data".to_owned(),
            db_lifetime_col: "lifetime".to_owned(),
            db_time_col: "time".to_owned(),
            db_username: user,
            db_password: password,
            lock_mode: LOCK_ADVISORY,
            ..SessionHandlerOptions::default()
        },
    )
    .map_err(throwable)?;
    let handler = SessionHandler {
        parent: handler,
        data: services.config().data_dir.clone(),
        request_stack: services.request_stack.clone(),
    };
    let storage = NativeSessionStorageFactory::new(
        session_options(),
        Some(SaveHandler::Handler(Arc::new(handler))),
        None,
        true,
    );
    let factory = SessionFactory::new(
        services.request_stack.clone(),
        Arc::new(storage),
        None,
        None,
    );
    Ok(AbstractSessionListener::with_source(
        Sessions(factory),
        None,
        false,
        session_options(),
    ))
}
