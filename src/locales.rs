//! The locales of the application (`src/Configuration/LocaleService.php`).

use std::sync::LazyLock;

use serde_json::Value as Json;

use crate::json::{self, Document};
use crate::plugin::plugins;

/// `Constants::DEFAULT_LOCALE` and `framework.default_locale`.
pub const DEFAULT: &str = "en";

/// Every known locale with its formats, from the `APP_LOCALES` table that
/// Kimai's kernel creates.
static LOCALES: Document = LazyLock::new(|| {
    let mut locales = json::object(include_str!("../config/locales.json"))?;
    for settings in locales.values_mut().filter_map(Json::as_object_mut) {
        for plugin in plugins() {
            plugin.change_locale(settings);
        }
    }
    Ok(locales)
});

/// The locales with a translation, in the order of the table.
static TRANSLATED: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    LOCALES.as_ref().map_or_else(
        |_| vec![DEFAULT],
        |locales| {
            locales
                .iter()
                .filter(|(_, settings)| flag(settings, "translation"))
                .map(|(locale, _)| locale.as_str())
                .collect()
        },
    )
});

fn flag(settings: &Json, name: &str) -> bool {
    settings.get(name).and_then(Json::as_bool).unwrap_or(false)
}

fn setting(locale: &str) -> Option<&'static Json> {
    LOCALES.as_ref().ok()?.get(locale)
}

/// `getTranslatedLocales()`.
pub fn translated() -> &'static [&'static str] {
    &TRANSLATED
}

/// `getAllLocales()`.
pub fn all() -> impl Iterator<Item = &'static str> {
    LOCALES
        .as_ref()
        .into_iter()
        .flat_map(|locales| locales.iter().map(|(locale, _)| locale.as_str()))
}

/// `isKnownLocale($locale)`.
pub fn is_known(locale: &str) -> bool {
    setting(locale).is_some()
}

/// `isTranslated($locale)`.
pub fn is_translated(locale: &str) -> bool {
    setting(locale).is_some_and(|settings| flag(settings, "translation"))
}

/// `isRightToLeft($locale)`.
pub fn is_right_to_left(locale: &str) -> bool {
    setting(locale).is_some_and(|settings| flag(settings, "rtl"))
}

fn format(locale: &str, name: &str) -> &'static str {
    setting(locale)
        .and_then(|settings| settings.get(name))
        .and_then(Json::as_str)
        .unwrap_or_default()
}

/// `getDateFormat($locale)`, a pattern of ICU.
pub fn date_format(locale: &str) -> &'static str {
    format(locale, "date")
}

/// `getTimeFormat($locale)`, a pattern of ICU.
pub fn time_format(locale: &str) -> &'static str {
    format(locale, "time")
}

/// `is24Hour($locale)`.
pub fn is_24_hour(locale: &str) -> bool {
    !format(locale, "time").to_ascii_lowercase().contains('a')
}

/// The part of a locale before its first `_`.
pub fn base(locale: &str) -> &str {
    locale.split_once('_').map_or(locale, |(base, _)| base)
}

/// `getNearestTranslationLocale($locale)`: the locale if it is translated,
/// or else its language, or else English.
pub fn nearest_translation(locale: &str) -> &str {
    let language = base(locale);
    let known = if is_known(locale) {
        locale
    } else if locale.split('_').count() == 2 && language.len() == 2 && is_known(language) {
        language
    } else {
        return DEFAULT;
    };
    [known, base(known)]
        .into_iter()
        .find(|candidate| is_translated(candidate))
        .unwrap_or(DEFAULT)
}
