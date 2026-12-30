//! Ports `src/Constants.php`, `src/Event/ThemeEvent.php` and the constants
//! of `src/Utils/ProfileManager.php`.

/// The name of the product. "Kimai" is a trademark, so this independent port
/// has a name of its own. Change it only here.
pub const SOFTWARE: &str = "Rustmai";
/// The version of Kimai that this port follows.
pub const VERSION: &str = "2.78.0";
/// `Constants::VERSION_ID`.
pub const VERSION_ID: i64 = 27_800;
/// The notice about the authors in the answer with the version.
pub const COPYRIGHT: &str = "Rustmai, based on Kimai 2.78.0 by Kevin Papst.";

/// The site of Kimai, with the documentation.
pub const HOMEPAGE: &str = "https://www.kimai.org";
/// The repository of Kimai.
pub const GITHUB: &str = "https://github.com/kimai/kimai/";
/// The source code of this program. Section 13 of the licence says that each
/// user of a server gets it, so change it if you run a changed version.
pub const SOURCE_CODE: &str = "https://github.com/php2rust/rustmai";

/// `ProfileManager::PROFILE_DESKTOP`: the usual display.
pub const PROFILE_DESKTOP: &str = "desktop";
/// `ProfileManager::PROFILE_MOBILE`: the display of a mobile telephone.
pub const PROFILE_MOBILE: &str = "mobile";
/// `ProfileManager::SESSION_PROFILE`: where the session has the display.
pub const SESSION_PROFILE: &str = "datatable_profile";
/// `ProfileManager::COOKIE_PROFILE`: the cookie with the display.
pub const COOKIE_PROFILE: &str = "K2P";
/// `BookmarkController::DATATABLE_TOKEN`: the token to store the columns.
pub const DATATABLE_TOKEN: &str = "datatable_update";

/// `BaseApiController::MAX_PAGE_SIZE`: the most entities in one answer.
pub const MAX_PAGE_SIZE: i64 = 500;

/// The constants that the templates read, by their PHP names.
pub const TEMPLATE_CONSTANTS: [(&str, &str); 19] = [
    ("App\\Constants::SOFTWARE", SOFTWARE),
    ("App\\Constants::VERSION", VERSION),
    ("App\\Constants::HOMEPAGE", HOMEPAGE),
    ("App\\Constants::GITHUB", GITHUB),
    ("App\\Constants::SOURCE_CODE", SOURCE_CODE),
    (
        "App\\Event\\ThemeEvent::CONTENT_BEFORE",
        "app.theme.content_before",
    ),
    (
        "App\\Event\\ThemeEvent::CONTENT_START",
        "app.theme.content_start",
    ),
    (
        "App\\Event\\ThemeEvent::CONTENT_END",
        "app.theme.content_end",
    ),
    (
        "App\\Event\\ThemeEvent::CONTENT_AFTER",
        "app.theme.content_after",
    ),
    ("App\\Event\\ThemeEvent::TOOLBAR", "app.theme.toolbar"),
    ("DATE_ISO8601", "Y-m-d\\TH:i:sO"),
    ("App\\Event\\ThemeEvent::JAVASCRIPT", "app.theme.javascript"),
    ("App\\Event\\ThemeEvent::STYLESHEET", "app.theme.css"),
    ("App\\Event\\ThemeEvent::HTML_HEAD", "app.theme.html_head"),
    (
        "App\\Utils\\ProfileManager::PROFILE_DESKTOP",
        PROFILE_DESKTOP,
    ),
    ("App\\Utils\\ProfileManager::PROFILE_MOBILE", PROFILE_MOBILE),
    (
        "App\\Utils\\ProfileManager::SESSION_PROFILE",
        SESSION_PROFILE,
    ),
    (
        "App\\Controller\\BookmarkController::DATATABLE_TOKEN",
        DATATABLE_TOKEN,
    ),
    ("App\\Utils\\ProfileManager::COOKIE_PROFILE", COOKIE_PROFILE),
];
