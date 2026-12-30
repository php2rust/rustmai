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
        TwigCallable::function("tabler_locale", None)
            .rust("crate::twig::functions::tabler_locale", vec![]),
        TwigCallable::function("tabler_theme", None)
            .rust("crate::twig::functions::tabler_theme", vec![]),
    ]
}

/// The filters.
pub fn filters() -> Vec<TwigCallable> {
    vec![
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
