//! `Configuration/RetainerBalanceFields.php`,
//! `EventSubscriber/ProjectMetaSubscriber.php` and
//! `EventSubscriber/RetainerBalanceMetaSubscriber.php`: the own fields of a
//! project.

use std::sync::Arc;

use kimai_rs::own_field::OwnField;
use php2rs_compatibility_tools::value::{PhpArray, php_array};
use symfony_form::extension::core::types::{checkbox_type, number_type, text_type, textarea_type};
use symfony_validator::constraints::regex::{Regex, RegexOptions};
use symfony_validator::exception::Error;

use crate::DOMAIN;
use crate::settings::Settings;

/// `META_FIELD`: the plugin books hours for this project each month.
pub(crate) const PLANNING: &str = "happiness_monthly_planning";
/// The project has a number of hours for each month.
pub(crate) const RETAINER: &str = "happiness_retainer";
pub(crate) const HOURS: &str = "happiness_retainer_hours";
/// The first month with a balance.
pub(crate) const START: &str = "happiness_retainer_start";
/// The text for the time report.
pub(crate) const TEXT: &str = "happiness_retainer_text";
const START_PATTERN: &str = r"/^\d{4}-(0[1-9]|1[0-2])$/";

/// The attribute by which `retainer.js` finds the fields.
const ATTRIBUTE: &str = "data-happiness-retainer";

/// `formatHours($hours)`.
fn hours(hours: f64) -> String {
    let text = format!("{hours:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A field with more options than those that each field has.
fn field(
    name: &'static str,
    class: &'static str,
    label: &str,
    more: impl IntoIterator<Item = (&'static str, PhpArray)>,
) -> OwnField {
    let mut options = php_array!["required" => false, "translation_domain" => DOMAIN];
    for (name, values) in more {
        options.insert(name, values.into());
    }
    OwnField {
        label: Some(label.to_owned()),
        options,
        ..OwnField::new(name, class)
    }
}

/// `loadMeta($event)` of both classes.
pub(crate) fn of_project(settings: Settings<'_>) -> Result<Vec<OwnField>, Error> {
    let planning = php_array!["%hours%" => hours(settings.hours())];
    let is_month = Regex::new(RegexOptions {
        pattern: Some(START_PATTERN.to_owned()),
        message: Some("Use the format YYYY-MM, for example 2026-10.".into()),
        ..RegexOptions::default()
    })?;
    let mut amount = field(
        HOURS,
        number_type::CLASS,
        "happiness.retainer_balance.hours",
        [("attr", php_array![ATTRIBUTE => "hours", "step" => 0.25])],
    );
    amount.options.insert("scale", 2.into());
    amount.options.insert("html5", true.into());
    let attributes = php_array![ATTRIBUTE => "start", "placeholder" => "YYYY-MM", "maxlength" => 7];
    let mut start = field(
        START,
        text_type::CLASS,
        "happiness.retainer_balance.start",
        [("attr", attributes)],
    );
    let help = "happiness.retainer_balance.start_help";
    start.options.insert("help", help.into());
    start.constraints.push(Arc::new(is_month));
    let mut text = field(
        TEXT,
        textarea_type::CLASS,
        "happiness.retainer_balance.text",
        [("attr", php_array![ATTRIBUTE => "text", "rows" => 4])],
    );
    let help = "happiness.retainer_balance.text_help";
    text.options.insert("help", help.into());
    Ok(vec![
        field(
            PLANNING,
            checkbox_type::CLASS,
            "happiness.monthly_planning",
            [("label_translation_parameters", planning)],
        ),
        field(
            RETAINER,
            checkbox_type::CLASS,
            "happiness.retainer_balance.enabled",
            [("attr", php_array![ATTRIBUTE => "enabled"])],
        ),
        amount,
        start,
        text,
    ])
}
