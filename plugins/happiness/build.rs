//! Compiles the templates and lists the translations.

use plugin_build::{BuildResult, Parameter, TwigCallable, plugin_with_functions};

fn main() -> BuildResult<()> {
    let functions = [
        ("happiness_this_week_range", "crate::functions::this_week"),
        (
            "happiness_common_combinations",
            "crate::functions::combinations",
        ),
    ];
    let functions = functions.map(|(name, path)| {
        TwigCallable::function(name, None).rust(path, vec![Parameter::required("user")])
    });
    plugin_with_functions("Happiness", functions.into())
}
