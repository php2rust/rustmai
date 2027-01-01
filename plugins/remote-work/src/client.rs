//! `CalDav/CalDavService.php`: stores the days in a calendar on a server.

use kimai_rs::doctrine::entity::{read_text, related};
use kimai_rs::http_client;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, php_array};
use symfony_http_client::contracts::HttpClientInterface as _;
use symfony_http_client::exception::Exception;

use crate::calendar::{Calendar, name_of};
use crate::settings::Settings;

/// In seconds.
const TIMEOUT: i64 = 30;
const USER_NAME: &str = "{username}";

/// The calendar of the settings.
pub(crate) struct Client<'a> {
    settings: Settings<'a>,
    calendar: Calendar,
}

/// `getMessage()` of an exception of the client.
#[expect(
    clippy::needless_pass_by_value,
    reason = "`map_err` gives the error by value"
)]
fn message_of(error: Exception) -> String {
    error.message().to_string_lossy().into_owned()
}

impl<'a> Client<'a> {
    /// The client, if a user can store days in a calendar.
    pub(crate) fn new(services: &'a Services, locale: String) -> Option<Self> {
        let settings = Settings(&services.configuration);
        settings.has_calendar().then(|| Self {
            settings,
            calendar: Calendar::new(locale, settings.domain()),
        })
    }

    /// `getEventUrl($entry)`.
    fn address(&self, work: &Object) -> Result<Option<String>, Thrown> {
        let (Some(user), Some(name)) = (related(work, "user")?, name_of(work)?) else {
            return Ok(None);
        };
        let calendar = self.settings.url();
        let mut address = calendar.replace(USER_NAME, &read_text(&user, "username")?);
        if !address.ends_with('/') {
            address.push('/');
        }
        Ok(Some(format!("{address}{name}.ics")))
    }

    /// Sends a request. An error is only in the log.
    fn send(&self, method: &str, address: &str, message: &PhpArray, accepted: &[i64]) -> bool {
        let [name, password] = self.settings.account();
        let mut options = php_array![
            "auth_basic" => php_array![name, password],
            "timeout" => TIMEOUT,
        ];
        for (name, value) in message.iter() {
            options.insert(name.clone(), value.clone());
        }
        let status = http_client::create()
            .and_then(|client| client.request(method, address.as_bytes(), options))
            .and_then(|response| response.get_status_code())
            .map_err(message_of);
        match status {
            Ok(status) if accepted.contains(&status) => true,
            Ok(status) => {
                tracing::error!("CalDAV {method} failed with HTTP {status}: {address}");
                false
            }
            Err(message) => {
                tracing::error!("CalDAV {method} exception: {message}: {address}");
                false
            }
        }
    }

    /// `createOrUpdateEvent($entry)`: true for an event that is stored.
    pub(crate) fn store(&self, work: &Object) -> Result<bool, Thrown> {
        let Some(address) = self.address(work)? else {
            return Ok(false);
        };
        let kind = php_array!["Content-Type" => "text/calendar; charset=utf-8"];
        let message = php_array![
            "body" => self.calendar.of_event(work)?,
            "headers" => kind,
        ];
        Ok(self.send("PUT", &address, &message, &[201, 204]))
    }

    /// `deleteEvent($entry)`.
    pub(crate) fn delete(&self, work: &Object) -> Result<(), Thrown> {
        if let Some(address) = self.address(work)? {
            self.send("DELETE", &address, &PhpArray::new(), &[204, 200, 404]);
        }
        Ok(())
    }
}
