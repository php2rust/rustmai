//! Compiles the templates and lists the translations.

use plugin_build::{BuildResult, Parameter, TwigCallable, plugin_with_functions};

fn main() -> BuildResult<()> {
    let parameters = ["user", "year"].map(Parameter::required);
    let locks = TwigCallable::function("holiday_month_locks", None);
    let locks = locks.rust("crate::locks::months", parameters.into());
    plugin_with_functions("Holiday", vec![locks])
}
