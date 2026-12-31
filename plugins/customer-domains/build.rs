//! Compiles the templates and lists the translations.

use plugin_build::{BuildResult, Parameter, TwigCallable, plugin_with_functions};

fn main() -> BuildResult<()> {
    let days_left = TwigCallable::function("customer_domains_days_left", None).rust(
        "crate::days::days_left",
        vec![Parameter::required("expires")],
    );
    plugin_with_functions("CustomerDomains", vec![days_left])
}
