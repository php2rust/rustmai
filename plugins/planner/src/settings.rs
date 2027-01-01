//! `EventSubscriber/HolidaySettingsSubscriber.php`,
//! `CalendarFeedSettingsSubscriber.php` and `HolidayPreferenceSubscriber.php`.

use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::services::Services;
use kimai_rs::system_setting::{Section, Setting};
use kimai_rs::user::preference::Field;
use php2rs_compatibility_tools::value::{Object, Value, php_array};
use symfony_form::extension::core::types::choice_type;
use symfony_http_kernel::exception::Throwable;

use crate::calendar::{COMMENTS, COMMENTS_USER_CHOICE, HASH_TOKENS, INCLUDE};
use crate::form::{CALENDAR_PREFERENCE_TYPE, CALENDAR_TYPE, OBSERVANCES_TYPE};
use crate::holidays::{PREFERENCE, SETTING_CALENDAR, SETTING_OBSERVANCES};

const SECTION: &str = "planner";
const EXCLUDE: &str = "exclude";

/// The settings of the plugin.
pub(crate) fn section() -> Section {
    let choices = php_array![
        "planner.calendar_feed.comments_exclude" => EXCLUDE,
        "planner.calendar_feed.comments_include" => INCLUDE,
    ];
    let settings = vec![
        Setting::new(SETTING_CALENDAR, CALENDAR_TYPE)
            .message("planner.holidays.calendar")
            .option("help", "planner.holidays.calendar_help")
            .optional(),
        Setting::new(SETTING_OBSERVANCES, OBSERVANCES_TYPE)
            .message("planner.holidays.observances")
            .option("help", "planner.holidays.observances_help")
            .optional(),
        Setting::new(COMMENTS, choice_type::CLASS)
            .message("planner.calendar_feed.comments")
            .default(EXCLUDE)
            .option("help", "planner.calendar_feed.comments_help")
            .option("expanded", true)
            .option("search", false)
            .option("choices", choices),
        Setting::new(COMMENTS_USER_CHOICE, YES_NO_TYPE)
            .message("planner.calendar_feed.comments_user")
            .default(false)
            .option("help", "planner.calendar_feed.comments_user_help")
            .optional(),
        Setting::new(HASH_TOKENS, YES_NO_TYPE)
            .message("planner.calendar_feed.hash")
            .default(true)
            .option("help", "planner.calendar_feed.hash_help")
            .optional(),
    ];
    Section::new(SECTION, settings).titled("planner.title")
}

/// The calendar with the public holidays of a user.
pub(crate) fn preference(services: &Services, user: &Object) -> Result<Field, Throwable> {
    Ok(Field {
        name: PREFERENCE,
        section: SECTION,
        order: 1100,
        class: CALENDAR_PREFERENCE_TYPE,
        options: php_array![
            "required" => false,
            "help" => "planner.holidays.preference_help",
        ],
        constraints: Vec::new(),
        is_enabled: services.is_granted_on("contract", &Value::Object(user.clone()))?,
    })
}
