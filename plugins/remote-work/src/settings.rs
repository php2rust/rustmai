//! `RemoteWorkConfiguration.php`, `CalDav/CalDavConfiguration.php` and
//! `EventSubscriber/SystemConfigurationSubscriber.php`.

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::entity::text;
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::system_setting::{Section, Setting};
use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::url::parse_url;
use symfony_form::extension::core::types::{password_type, text_type};

const APPROVAL_REQUIRED: &str = "remote_work.approval_required";
const CALDAV_ENABLED: &str = "remote_work.caldav_enabled";
const CALDAV_URL: &str = "remote_work.caldav_url";
const CALDAV_USERNAME: &str = "remote_work.caldav_username";
const CALDAV_PASSWORD: &str = "remote_work.caldav_password";

/// The domain of an event without the address of a calendar.
const DOMAIN: &str = "kimai.local";

/// The defaults of `Configuration`.
pub(crate) fn defaults() -> Vec<(&'static str, Value)> {
    vec![
        (APPROVAL_REQUIRED, false.into()),
        (CALDAV_ENABLED, false.into()),
        (CALDAV_URL, "".into()),
        (CALDAV_USERNAME, "".into()),
        (CALDAV_PASSWORD, "".into()),
    ]
}

/// The settings of the plugin.
#[derive(Clone, Copy)]
pub(crate) struct Settings<'a>(pub(crate) &'a SystemConfiguration);

impl Settings<'_> {
    fn text(self, name: &str) -> String {
        text(&self.0.find(name)).unwrap_or_default()
    }

    /// `isApprovalRequired()`.
    pub(crate) fn needs_approval(self) -> bool {
        self.0.find(APPROVAL_REQUIRED).is_truthy()
    }

    /// `isEnabled()` of the calendar.
    pub(crate) fn has_calendar(self) -> bool {
        self.0.find(CALDAV_ENABLED).is_truthy()
    }

    /// The address of the calendar.
    pub(crate) fn url(self) -> String {
        self.text(CALDAV_URL)
    }

    /// The name and the password for the calendar.
    pub(crate) fn account(self) -> [String; 2] {
        [CALDAV_USERNAME, CALDAV_PASSWORD].map(|name| self.text(name))
    }

    /// `getDomain()`.
    pub(crate) fn domain(self) -> String {
        let host = parse_url(self.url().as_bytes()).and_then(|url| url.host);
        host.map_or_else(
            || DOMAIN.to_owned(),
            |host| String::from_utf8_lossy(&host).into_owned(),
        )
    }
}

/// `onSystemConfiguration($event)`.
pub(crate) fn section() -> Section {
    let setting = |name, class| Setting::new(name, class).message(name);
    let help = |name: &str| format!("{name}.help");
    let settings = vec![
        setting(APPROVAL_REQUIRED, YES_NO_TYPE).option("help", help(APPROVAL_REQUIRED)),
        setting(CALDAV_ENABLED, YES_NO_TYPE).option("help", help(CALDAV_ENABLED)),
        setting(CALDAV_URL, text_type::CLASS)
            .option("help", help(CALDAV_URL))
            .optional(),
        setting(CALDAV_USERNAME, text_type::CLASS).optional(),
        setting(CALDAV_PASSWORD, password_type::CLASS)
            .option("always_empty", false)
            .optional(),
    ];
    Section::new("remote_work", settings).titled("remote_work")
}
