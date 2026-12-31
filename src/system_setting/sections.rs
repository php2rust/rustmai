//! `src/Controller/SystemConfigurationController.php`,
//! `getConfigurationTypes()`: all settings of the page.

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::extension::core::types::{
    choice_type, country_type, currency_type, integer_type, text_type,
};
use symfony_validator::constraints::abstract_comparison::ComparisonOptions;
use symfony_validator::constraints::comparisons::GreaterThanOrEqual;
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::constraints::range::{Range, RangeOptions};
use symfony_validator::constraints::regex::{Regex, RegexOptions};
use symfony_validator::exception::Error;

use super::{Section, Setting};
use crate::configuration::SystemConfiguration;
use crate::form::entity::{TIMEZONE_TYPE, USER_LANGUAGE_TYPE, USER_LOCALE_TYPE};
use crate::form::fields::YES_NO_TYPE;
use crate::form::preferences::SKIN_TYPE;
use crate::form::setting::{
    ACTIVITY_PATTERN_TYPE, ARRAY_TO_COMMA_STRING_TYPE, CALENDAR_TITLE_TYPE, CUSTOMER_PATTERN_TYPE,
    DATE_TIME_TEXT_TYPE, DAY_TIME_TYPE, MINUTE_INCREMENT_TYPE, PROJECT_PATTERN_TYPE,
    ROUNDING_MODE_TYPE, TRACKING_MODE_TYPE, WEEK_DAYS_TYPE,
};
use crate::lockdown::Lockdown;
use crate::plugin::plugins;
use crate::user::User;
use crate::validator::setting::{SettingFormat, SettingRule};

/// The help of a setting that a new customer or user starts with.
const DEFAULT_VALUE: &str = "default_value_new";

fn at_least(value: i64) -> Result<GreaterThanOrEqual, Error> {
    GreaterThanOrEqual::new(ComparisonOptions {
        value: value.into(),
        ..ComparisonOptions::default()
    })
}

fn between(min: i64, max: i64) -> Result<Range, Error> {
    Range::new(RangeOptions {
        min: min.into(),
        max: max.into(),
        ..RangeOptions::default()
    })
}

fn not_blank() -> NotBlank {
    NotBlank::new(NotBlankOptions::default())
}

fn number(name: &'static str) -> Setting {
    Setting::new(name, integer_type::CLASS)
}

fn text(name: &'static str) -> Setting {
    Setting::new(name, text_type::CLASS)
}

fn switch(name: &'static str) -> Setting {
    Setting::new(name, YES_NO_TYPE)
}

/// The format of a number, and what it can have in braces.
fn number_format(name: &'static str, places: &str) -> Setting {
    text(name).option("help", "allowed_replacer").option(
        "help_translation_parameters",
        php_array!["%replacer%" => places],
    )
}

fn timesheet() -> Result<Section, Error> {
    let settings = vec![
        Setting::new("timesheet.mode", TRACKING_MODE_TYPE),
        Setting::new("timesheet.default_begin", DATE_TIME_TEXT_TYPE)
            .rule(SettingRule::new(SettingFormat::Date))
            .rule(NotNull::default_constraint()),
        switch("timesheet.rules.allow_future_times"),
        switch("timesheet.rules.allow_zero_duration"),
        switch("timesheet.rules.allow_overlapping_records"),
        switch("timesheet.rules.allow_overbooking_budget"),
        number("timesheet.active_entries.hard_limit").rule(at_least(1)?),
        Setting::new("timesheet.time_increment", MINUTE_INCREMENT_TYPE).rule(between(0, 60)?),
        Setting::new("timesheet.duration_increment", MINUTE_INCREMENT_TYPE).rule(at_least(0)?),
        number("timesheet.rules.long_running_duration").rule(at_least(0)?),
        switch("timesheet.rules.break_time_active")
            .message("break")
            .option("help", "Beta"),
    ];
    Ok(Section::new("timesheet", settings).titled("time_tracking"))
}

fn quick_entry() -> Result<Section, Error> {
    let settings = vec![
        number("quick_entry.recent_activities")
            .optional()
            .rule(between(0, 20)?),
        number("quick_entry.recent_activity_weeks")
            .optional()
            .rule(between(0, 20)?),
        number("quick_entry.minimum_rows").rule(between(1, 5)?),
    ];
    Ok(Section::new("quick_entry", settings).titled("quick_entry.title"))
}

/// The help of the fields has the current period for the user.
fn lockdown_period(configuration: &SystemConfiguration, user: &User) -> Section {
    let [start, end, grace] = Lockdown::new(configuration).texts(user.timezone());
    let field = |name, format, help: Option<String>| {
        text(name)
            .optional()
            .option("help", help.map_or(Value::Null, Value::from))
            .rule(SettingRule::new(format))
    };
    let settings = vec![
        field(
            "timesheet.rules.lockdown_period_start",
            SettingFormat::Dates,
            start,
        ),
        field(
            "timesheet.rules.lockdown_period_end",
            SettingFormat::Dates,
            end,
        ),
        Setting::new("timesheet.rules.lockdown_period_timezone", TIMEZONE_TYPE).optional(),
        field(
            "timesheet.rules.lockdown_grace_period",
            SettingFormat::Date,
            grace,
        ),
    ];
    Section::new("lockdown_period", settings)
}

fn rounding() -> Result<Section, Error> {
    let settings = vec![
        Setting::new("timesheet.rounding.default.mode", ROUNDING_MODE_TYPE),
        number("timesheet.rounding.default.begin").rule(at_least(0)?),
        number("timesheet.rounding.default.end").rule(at_least(0)?),
        number("timesheet.rounding.default.duration").rule(at_least(0)?),
        Setting::new("timesheet.rounding.default.days", WEEK_DAYS_TYPE).optional(),
    ];
    Ok(Section::new("rounding", settings))
}

fn invoice() -> Section {
    let places = "{Y}, {y}, {M}, {m}, {D}, {d}, {date}, {cc}, {ccy}, {ccm}, {ccd}, {cu}, {cuy}, \
        {cum}, {cud}, {ustaff}, {uid}, {c}, {cy}, {cm}, {cd}, {cname}, {cnumber}";
    let settings = vec![
        number_format("invoice.number_format", places).rule(not_blank()),
        Setting::new("invoice.rounding_mode", choice_type::CLASS).option(
            "choices",
            php_array!["classic" => "classic", "decimal" => "decimal"],
        ),
    ];
    Section::new("invoice", settings).titled("invoices")
}

/// The settings for a way to sign in are off when that way is not available.
fn authentication(configuration: &SystemConfiguration) -> Result<Section, Error> {
    let can_register = configuration.find("features.user_registration");
    let can_reset = configuration.is_password_reset_active();
    let strengths = [
        "password_strength.none",
        "password_strength.normal",
        "password_strength.medium",
        "password_strength.strong",
        "password_strength.very_strong",
    ];
    let strengths: PhpArray = strengths.into_iter().zip((0..).map(Value::Int)).collect();
    let settings = vec![
        switch("user.login")
            .label("user_auth_login")
            .enabled_if(configuration.is_saml_active()),
        switch("user.registration")
            .label("user_auth_registration")
            .enabled_if(!matches!(can_register, Value::Bool(false))),
        switch("user.password_reset").label("user_auth_password_reset"),
        number("user.password_reset_retry_ttl")
            .label("user_auth_password_reset_retry_ttl")
            .rule(NotNull::default_constraint())
            .rule(at_least(60)?)
            .enabled_if(can_reset),
        number("user.password_reset_token_ttl")
            .label("user_auth_password_reset_token_ttl")
            .rule(NotNull::default_constraint())
            .rule(at_least(60)?)
            .enabled_if(can_reset),
        Setting::new("user.theme", SKIN_TYPE).message("skin"),
        Setting::new("user.password_strength", choice_type::CLASS)
            .label("user_auth_password_strength")
            .option("help", "user_auth_password_strength.help")
            .option("choices", strengths)
            .rule(NotNull::default_constraint())
            .rule(between(0, 4)?),
        switch("user.auth_change")
            .label("user_auth_change")
            .option("help", "user_auth_change.help")
            .enabled_if(configuration.is_external_login_active()),
    ];
    Ok(Section::new("authentication", settings))
}

fn customer(timezone: &str) -> Section {
    let places = "{cc}, {Y}, {y}, {M}, {m}, {D}, {d}, {YY}, {yy}, {MM}, {DD}";
    let settings = vec![
        Setting::new("defaults.customer.timezone", TIMEZONE_TYPE)
            .message("timezone")
            .default(timezone)
            .option("help", DEFAULT_VALUE),
        Setting::new("defaults.customer.country", country_type::CLASS)
            .message("country")
            .option("help", DEFAULT_VALUE),
        Setting::new("defaults.customer.language", USER_LANGUAGE_TYPE).message("language"),
        Setting::new("customer.choice_pattern", CUSTOMER_PATTERN_TYPE).message("choice_pattern"),
        number_format("customer.number_format", places),
        switch("customer.rules.allow_duplicate_number").label("allow_duplicate_number"),
    ];
    Section::new("customer", settings)
}

fn project() -> Section {
    let places = "{pc}, {Y}, {y}, {M}, {m}, {D}, {d}, {YY}, {yy}, {MM}, {DD}";
    let settings = vec![
        Setting::new("project.choice_pattern", PROJECT_PATTERN_TYPE).message("choice_pattern"),
        switch("project.copy_teams_on_create").label("copy_teams_on_create"),
        number_format("project.number_format", places).optional(),
        switch("project.allow_duplicate_number").label("allow_duplicate_number"),
    ];
    Section::new("project", settings)
}

fn activity() -> Section {
    let places = "{ac}, {Y}, {y}, {M}, {m}, {D}, {d}, {YY}, {yy}, {MM}, {DD}";
    let settings = vec![
        Setting::new("activity.choice_pattern", ACTIVITY_PATTERN_TYPE).message("choice_pattern"),
        number_format("activity.number_format", places).optional(),
        switch("activity.allow_duplicate_number").label("allow_duplicate_number"),
    ];
    Section::new("activity", settings)
}

fn user(timezone: &str) -> Section {
    let settings = vec![
        Setting::new("defaults.user.timezone", TIMEZONE_TYPE)
            .message("timezone")
            .default(timezone)
            .option("help", DEFAULT_VALUE),
        Setting::new("defaults.user.language", USER_LANGUAGE_TYPE)
            .message("language")
            .option("help", DEFAULT_VALUE),
        Setting::new("defaults.user.locale", USER_LOCALE_TYPE)
            .optional()
            .message("locale")
            .option("help", DEFAULT_VALUE),
        Setting::new("defaults.user.theme", SKIN_TYPE)
            .message("skin")
            .option("help", DEFAULT_VALUE),
        switch("theme.avatar_url"),
        switch("user.wizard").label("user_auth_wizard"),
    ];
    Section::new("user", settings)
}

fn theme() -> Section {
    let settings = vec![
        switch("timesheet.markdown_content").label("theme.markdown_content"),
        Setting::new("theme.color_choices", ARRAY_TO_COMMA_STRING_TYPE)
            .optional()
            .option("help", "help.theme.color_choices")
            .rule(SettingRule::new(SettingFormat::Colors)),
    ];
    Section::new("theme", settings)
}

fn calendar() -> Result<Section, Error> {
    let time = |name| {
        let setting = Setting::new(name, DAY_TIME_TYPE).rule(not_blank());
        Ok::<_, Error>(setting.rule(SettingRule::new(SettingFormat::Time)))
    };
    let duration = Regex::new(RegexOptions {
        pattern: Some("/[0-2]{1}[0-9]{1}:[0-9]{2}:[0-9]{2}/".to_owned()),
        ..RegexOptions::default()
    })?;
    let durations = php_array![
        "00:15" => "00:15:00",
        "00:30" => "00:30:00",
        "01:00" => "01:00:00",
    ];
    let settings = vec![
        switch("calendar.week_numbers"),
        switch("calendar.weekends"),
        time("calendar.businessHours.begin")?,
        time("calendar.businessHours.end")?,
        time("calendar.visibleHours.begin")?,
        time("calendar.visibleHours.end")?,
        Setting::new("calendar.slot_duration", choice_type::CLASS)
            .option("choices", durations)
            .rule(duration)
            .rule(NotNull::default_constraint()),
        number("calendar.dragdrop_amount")
            .rule(between(0, 20)?)
            .rule(NotNull::default_constraint()),
        switch("calendar.dragdrop_data"),
        Setting::new("calendar.title_pattern", CALENDAR_TITLE_TYPE),
    ];
    Ok(Section::new("calendar", settings).titled("calendar"))
}

fn branding() -> Section {
    let settings = vec![
        text("theme.branding.logo").optional(),
        text("theme.branding.company").optional(),
        Setting::new("defaults.customer.currency", currency_type::CLASS)
            .message("currency")
            // The ported Symfony leaves out the old currencies, but Symfony
            // 6.4 has them.
            .option("active_at", Value::Null)
            .option("legal_tender", Value::Null)
            .option("help", "Can be overwritten per customer"),
    ];
    Section::new("branding", settings)
}

/// The sections in the order of the page. The user gives the time zone of the
/// dates.
///
/// # Errors
///
/// A rule for a setting is not valid.
pub fn sections(configuration: &SystemConfiguration, user: &User) -> Result<Vec<Section>, Error> {
    let timezone = user.request_timezone();
    let mut sections = vec![
        timesheet()?,
        quick_entry()?,
        lockdown_period(configuration, user),
        rounding()?,
        invoice(),
        authentication(configuration)?,
        customer(timezone),
        project(),
        activity(),
        self::user(timezone),
        theme(),
        calendar()?,
        branding(),
    ];
    for plugin in plugins() {
        plugin.change_system_settings(&mut sections)?;
    }
    Ok(sections)
}
