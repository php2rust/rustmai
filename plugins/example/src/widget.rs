//! The box with the number of the events.

use kimai_rs::widget::{Context, Widget};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};

use crate::event_log;

pub(crate) struct ExampleEvents;

impl Widget for ExampleEvents {
    fn id(&self) -> &'static str {
        "ExampleEvents"
    }

    fn title(&self) -> &'static str {
        "stats.exampleEvents"
    }

    fn width(&self) -> i64 {
        1
    }

    fn permissions(&self) -> &'static [&'static str] {
        &["view_example"]
    }

    fn template(&self) -> &'static str {
        "widget/widget-counter.html.twig"
    }

    fn options(&self, _: &Context<'_>, options: &PhpArray) -> Result<PhpArray, Thrown> {
        let mut all = php_array!["icon" => "activity", "color" => "orange"];
        for (name, value) in options {
            all.insert(name.clone(), value.clone());
        }
        Ok(all)
    }

    fn data(&self, context: &Context<'_>, _: &PhpArray) -> Result<Value, Thrown> {
        event_log::count(context.database).map(Value::Int)
    }
}
