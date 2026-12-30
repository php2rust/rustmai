//! Ports `src/Constants.php`, `src/Event/ThemeEvent.php` and the constants
//! of `src/Utils/ProfileManager.php`.

/// The name of the product. "Kimai" is a trademark, so this independent port
/// has a name of its own. Change it only here.
pub const SOFTWARE: &str = "Rustmai";
/// The version of Kimai that this port follows.
pub const VERSION: &str = "2.78.0";

/// The constants that the templates read, by their PHP names.
pub const TEMPLATE_CONSTANTS: [(&str, &str); 7] = [
    ("App\\Constants::SOFTWARE", SOFTWARE),
    ("App\\Event\\ThemeEvent::JAVASCRIPT", "app.theme.javascript"),
    ("App\\Event\\ThemeEvent::STYLESHEET", "app.theme.css"),
    ("App\\Event\\ThemeEvent::HTML_HEAD", "app.theme.html_head"),
    ("App\\Utils\\ProfileManager::PROFILE_DESKTOP", "desktop"),
    ("App\\Utils\\ProfileManager::PROFILE_MOBILE", "mobile"),
    ("App\\Utils\\ProfileManager::COOKIE_PROFILE", "K2P"),
];
