//! The Twig functions and filters of the application
//! (`src/Twig/Runtime/*.php`), of the theme (`TablerExtension`) and of
//! Webpack Encore, as the template compiler sees them. `build.rs` includes
//! this file too.

use twig::TwigCallable;
use twig::node::Attr;
use twig::util::callable_arguments::Parameter;

/// The name of the extension that has these callables.
pub const EXTENSION: &str = "App\\Twig\\Extensions";

/// The functions.
pub fn functions() -> Vec<TwigCallable> {
    vec![
        TwigCallable::function("config", None).rust(
            "crate::twig::functions::config",
            vec![Parameter::required("name")],
        ),
        TwigCallable::function("get_title", None).rust("crate::twig::functions::get_title", vec![]),
        TwigCallable::function("trigger", None).rust(
            "crate::twig::functions::trigger",
            vec![Parameter::required("eventName")],
        ),
        TwigCallable::function("encore_entry_link_tags", None)
            .rust(
                "crate::twig::functions::encore_entry_link_tags",
                vec![Parameter::required("entryName")],
            )
            .safe(&["html"]),
        TwigCallable::function("encore_entry_script_tags", None)
            .rust(
                "crate::twig::functions::encore_entry_script_tags",
                vec![Parameter::required("entryName")],
            )
            .safe(&["html"]),
        TwigCallable::function("tabler_icon", None)
            .rust("crate::twig::functions::tabler_icon", icon_parameters())
            .safe(&["html"]),
        TwigCallable::function("active_timesheets", None).rust(
            "crate::twig::functions::active_timesheets",
            vec![Parameter::required("user")],
        ),
        TwigCallable::function("user_shortcuts", None).rust(
            "crate::twig::functions::user_shortcuts",
            vec![Parameter::required("user")],
        ),
        TwigCallable::function("actions", None).rust(
            "crate::twig::functions::actions",
            vec![
                Parameter::required("user"),
                Parameter::required("action"),
                Parameter::required("view"),
                Parameter::with_default("payload", Attr::Array(Vec::new())),
            ],
        ),
        TwigCallable::function("theme_event", None)
            .rust(
                "crate::twig::functions::theme_event",
                vec![Parameter::required("eventName")],
            )
            .safe(&["html"]),
        TwigCallable::function("javascript_configurations", None).rust(
            "crate::twig::functions::javascript_configurations",
            vec![
                Parameter::optional_null("user"),
                Parameter::optional_null("language"),
            ],
        ),
        TwigCallable::function("javascript_translations", None)
            .rust("crate::twig::functions::javascript_translations", vec![]),
        TwigCallable::function("iso_day_by_name", None).rust(
            "crate::twig::functions::iso_day_by_name",
            vec![Parameter::required("weekDay")],
        ),
        TwigCallable::function("icon", None)
            .rust("crate::twig::functions::tabler_icon", icon_parameters())
            .safe(&["html"]),
        TwigCallable::function("tabler_menu", None)
            .rust("crate::twig::functions::tabler_menu", vec![]),
        TwigCallable::function("tabler_user", None)
            .rust("crate::twig::functions::tabler_user", vec![]),
        TwigCallable::function("tabler_notifications", None)
            .rust("crate::twig::functions::tabler_notifications", vec![]),
        TwigCallable::function("tabler_unique_id", None).rust(
            "crate::twig::functions::tabler_unique_id",
            vec![Parameter::with_default("prefix", Attr::Str(Vec::new()))],
        ),
        TwigCallable::function("tabler_locale", None)
            .rust("crate::twig::functions::tabler_locale", vec![]),
        TwigCallable::function("tabler_theme", None)
            .rust("crate::twig::functions::tabler_theme", vec![]),
    ]
}

/// The filters.
pub fn filters() -> Vec<TwigCallable> {
    vec![
        TwigCallable::filter("icon", None).rust(
            "crate::twig::functions::tabler_icon_class",
            icon_parameters(),
        ),
        TwigCallable::filter("tabler_container", None).rust(
            "crate::twig::functions::tabler_container",
            vec![Parameter::required("class")],
        ),
        TwigCallable::filter("colorize", None).rust(
            "crate::twig::functions::colorize",
            vec![
                Parameter::required("color"),
                Parameter::optional_null("identifier"),
            ],
        ),
        TwigCallable::filter("font_contrast", None).rust(
            "crate::twig::functions::font_contrast",
            vec![Parameter::required("color")],
        ),
        TwigCallable::filter("date_format", None).rust(
            "crate::twig::functions::date_format",
            vec![Parameter::required("date"), Parameter::required("format")],
        ),
        TwigCallable::filter("duration", None).rust(
            "crate::twig::functions::duration",
            vec![
                Parameter::required("duration"),
                Parameter::with_default("decimal", Attr::Bool(false)),
            ],
        ),
        TwigCallable::filter("docu_link", None).rust(
            "crate::twig::functions::docu_link",
            vec![
                Parameter::optional_null("url"),
                Parameter::with_default("medium", Attr::Str(b"app".to_vec())),
            ],
        ),
        TwigCallable::filter("tabler_route", None).rust(
            "crate::twig::functions::tabler_route",
            vec![Parameter::required("routeName")],
        ),
        TwigCallable::filter("tabler_icon", None).rust(
            "crate::twig::functions::tabler_icon_class",
            icon_parameters(),
        ),
        TwigCallable::filter("tabler_body", None).rust(
            "crate::twig::functions::tabler_body",
            vec![Parameter::required("class")],
        ),
    ]
}

/// `string $name, bool $withIconClass = false, ?string $default = null`.
fn icon_parameters() -> Vec<Parameter> {
    vec![
        Parameter::required("name"),
        Parameter::with_default("withIconClass", Attr::Bool(false)),
        Parameter::optional_null("default"),
    ]
}
