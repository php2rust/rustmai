//! `src/Security/SessionHandler.php`: the sessions in the table
//! `kimai2_sessions`, with a limit for the ids that nobody has.

use std::any::Any;
use std::path::PathBuf;
use std::thread::sleep;
use std::time::Duration;

use php2rs_compatibility_tools::value::{PhpString, php_array};
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestStack;
use symfony_http_foundation::session::storage::handler::pdo_session_handler::PdoSessionHandler;
use symfony_http_foundation::session::storage::handler::{
    ClearableSessionHandlerInterface, HandlerResult, SessionHandlerInterface, SessionIdInterface,
    SessionUpdateTimestampHandlerInterface,
};
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_rate_limiter::rate_limiter_factory::RateLimiterFactory;
use symfony_rate_limiter::rate_limiter_factory_interface::RateLimiterFactoryInterface as _;

use crate::cache;
use crate::error::throwable;

/// The unknown ids that an address can send in an hour.
const MAX_UNKNOWN_IDS: i64 = 250;
/// Slows down an attack.
const DELAY: Duration = Duration::from_millis(250);

/// The handler for the sessions of a request.
#[derive(Debug)]
pub struct SessionHandler {
    /// The handler that this one extends.
    pub parent: PdoSessionHandler,
    /// `DATA_DIR`.
    pub data: PathBuf,
    /// The requests that run.
    pub request_stack: RequestStack,
}

impl SessionHandler {
    /// `sessionPredictionLimiter`: whether the address can send another
    /// unknown id.
    fn is_accepted(&self) -> Result<bool, Throwable> {
        let config = php_array![
            "id" => "session_prediction",
            "policy" => "fixed_window",
            "limit" => MAX_UNKNOWN_IDS,
            "interval" => "1 hour",
        ];
        let factory = RateLimiterFactory::new(&config, cache::limits(&self.data)?);
        let request = self.request_stack.get_main_request();
        let address = request.map(|request| request.with_mut(Request::get_client_ip));
        let address = address.transpose().map_err(throwable)?.flatten();
        let address = address.map(|address| address.to_string_lossy().into_owned());
        let limiter = factory.map_err(throwable)?.create(address.as_deref());
        let limit = limiter.map_err(throwable)?.consume(1).map_err(throwable)?;
        Ok(limit.is_accepted())
    }
}

impl SessionHandlerInterface for SessionHandler {
    fn class(&self) -> String {
        "App\\Security\\SessionHandler".to_owned()
    }

    fn write_class(&self) -> String {
        self.parent.write_class()
    }

    fn update_timestamp_class(&self) -> String {
        self.parent.update_timestamp_class()
    }

    fn open(&self, save_path: &[u8], session_name: &[u8]) -> HandlerResult<bool> {
        self.parent.open(save_path, session_name)
    }

    fn close(&self) -> HandlerResult<bool> {
        self.parent.close()
    }

    fn read(&self, session_id: &[u8]) -> HandlerResult<Option<PhpString>> {
        self.parent.read(session_id)
    }

    fn write(&self, session_id: &[u8], data: &[u8]) -> HandlerResult<bool> {
        self.parent.write(session_id, data)
    }

    fn destroy(&self, session_id: &[u8]) -> HandlerResult<bool> {
        self.parent.destroy(session_id)
    }

    fn gc(&self, max_lifetime: i64) -> HandlerResult<Option<i64>> {
        self.parent.gc(max_lifetime)
    }

    fn as_update_timestamp(&self) -> Option<&dyn SessionUpdateTimestampHandlerInterface> {
        Some(self)
    }

    fn as_session_id(&self) -> Option<&dyn SessionIdInterface> {
        self.parent.as_session_id()
    }

    fn as_clearable(&self) -> Option<&dyn ClearableSessionHandlerInterface> {
        self.parent.as_clearable()
    }

    fn as_any(&self) -> Option<&dyn Any> {
        self.parent.as_any()
    }
}

impl SessionUpdateTimestampHandlerInterface for SessionHandler {
    fn validate_id(&self, session_id: &[u8]) -> HandlerResult<bool> {
        let is_valid = self.parent.validate_id(session_id)?;
        if !is_valid {
            if !self.is_accepted()? {
                let arguments = HttpArgs::message(
                    "Too many requests with invalid Session ID. Prediction attack?",
                );
                return Err(HttpException::new(400, arguments).throwable());
            }
            sleep(DELAY);
        }
        Ok(is_valid)
    }

    fn update_timestamp(&self, session_id: &[u8], data: &[u8]) -> HandlerResult<bool> {
        self.parent.update_timestamp(session_id, data)
    }
}
