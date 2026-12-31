//! A port of [`WeekendTrackingBundle`](https://github.com/Wolfimschafspelz/WeekendTrackingBundle).
//!
//! A box of the dashboard shows the hours of work at weekends. The PHP plugin is
//! for an old Kimai, so this port uses the boxes of Kimai 2.

use std::sync::Arc;

use kimai_rs::doctrine::entity::read_text;
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::repository::query::TimesheetQuery;
use kimai_rs::repository::timesheet::find_all;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::widget::dashboard::Usual;
use kimai_rs::widget::{Context, Widget};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};

/// `WeekendHourWidget`: the hours of the user at weekends, without the time
/// off for them (the category `flextime`).
struct WeekendHours;

impl Widget for WeekendHours {
    fn id(&self) -> &'static str {
        "weekendHours"
    }

    fn title(&self) -> &'static str {
        "Weekend Hours to spare"
    }

    fn width(&self) -> i64 {
        1
    }

    fn permissions(&self) -> &'static [&'static str] {
        &[]
    }

    fn template(&self) -> &'static str {
        "widget/widget-counter.html.twig"
    }

    fn options(&self, _: &Context<'_>, options: &PhpArray) -> Result<PhpArray, Thrown> {
        let mut all = php_array!["icon" => "duration", "dataType" => "duration"];
        for (name, value) in options {
            all.insert(name.clone(), value.clone());
        }
        Ok(all)
    }

    fn data(&self, context: &Context<'_>, _: &PhpArray) -> Result<Value, Thrown> {
        let mut query = TimesheetQuery::new(None);
        query.users = vec![context.user.id()];
        let mut seconds = 0;
        for record in find_all(context.database, &query)? {
            let is_time_off = read_text(&record, "category")? == "flextime";
            let record = Timesheet::from_object(record);
            let day = record.begin()?.map(|begin| begin.format("w"));
            let duration = record.duration()?.unwrap_or_default();
            if is_time_off {
                seconds -= duration;
            } else if day.is_some_and(|day| day == "0" || day == "6") {
                seconds += duration;
            }
        }
        Ok(seconds.into())
    }
}

/// The plugin.
pub struct WeekendTracking;

impl Plugin for WeekendTracking {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "WeekendTrackingBundle",
            name: "Weekend Time Tracking",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn widgets(&self) -> Vec<Arc<dyn Widget>> {
        vec![Arc::new(WeekendHours)]
    }

    fn change_dashboard(&self, _: i64, boxes: &mut Usual) {
        boxes.add("weekendHours", Some(20));
    }
}
