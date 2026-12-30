//! The options of the theme: `config/packages/tabler.yaml` and
//! `src/EventSubscriber/ThemeOptionsSubscriber.php`.

use php2rs_compatibility_tools::value::Value;

use crate::locales;
use crate::twig::object::view_object;

/// `tabler.routes`: the names of the theme and the application's routes.
const ROUTES: [(&str, &str); 7] = [
    ("tabler_welcome", "dashboard"),
    ("tabler_login", "login"),
    ("tabler_login_check", "security_check"),
    ("tabler_registration", "registration_register"),
    ("tabler_registration_register", "registration_register"),
    ("tabler_password_reset", "resetting_request"),
    ("tabler_password_reset_sent", "resetting_send_email"),
];

/// The application's route for a name of the theme, or else the name.
pub fn route(name: &str) -> &str {
    ROUTES
        .iter()
        .find(|(alias, _)| *alias == name)
        .map_or(name, |(_, route)| route)
}

/// `ContextHelper` as a page needs it.
#[derive(Debug, Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the theme's options are independent switches"
)]
pub struct Theme {
    pub is_right_to_left: bool,
    pub is_dark: bool,
    pub is_auto: bool,
}

impl Theme {
    /// The options for a locale and a skin: `dark`, `auto` or any other
    /// value for the light theme.
    pub fn new(locale: &str, skin: &str) -> Self {
        Self {
            is_right_to_left: locales::is_right_to_left(locale),
            is_dark: skin == "dark",
            is_auto: skin == "auto",
        }
    }

    /// `tabler_bundle` in the templates.
    pub fn context_helper(self) -> Value {
        view_object(
            "KevinPapst\\TablerBundle\\Helper\\ContextHelper",
            [
                ("isRightToLeft", Value::Bool(self.is_right_to_left)),
                ("isThemeAuto", Value::Bool(self.is_auto)),
                ("isBoxedLayout", Value::Bool(false)),
                ("isCondensedNavbar", Value::Bool(false)),
                ("isCondensedUserMenu", Value::Bool(false)),
                ("isNavbarDark", Value::Bool(true)),
                ("getThemeBase", Value::from("neutral")),
                ("getThemeRadius", Value::Float(0.5)),
                ("getThemePrimary", Value::from("blue")),
                ("getLogoUrl", Value::from("logo.svg")),
            ],
        )
    }
}
