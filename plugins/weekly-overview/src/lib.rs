//! A port of [`WeeklyOverviewBundle`](https://github.com/Fave42/WeeklyOverviewBundle).
//!
//! A page with the times of each day in each week, and the overtime. The
//! records of an activity with the name `Pause` count as breaks.

use std::sync::Arc;

use kimai_rs::controller::entity_pages::signed_in;
use kimai_rs::controller::{action, render};
use kimai_rs::doctrine::entity::{read_text, related};
use kimai_rs::doctrine::mapping::TIMESHEET;
use kimai_rs::error::throwable;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::plugin::{Metadata, Plugin};
use kimai_rs::repository::user::find_by_identifier;
use kimai_rs::services::Services;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use twig::Error;
use twig::loader::CompiledEntry;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

const CLASS: &str = "KimaiPlugin\\WeeklyOverviewBundle\\Controller\\WeeklyOverviewController";
const ROUTE: &str = "weekly_overview";
/// The menu for the times.
const TIMES: &str = "times";
/// The name of the activity for breaks.
const BREAK: &str = "Pause";
const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// The seconds of a week.
struct Week {
    /// The year and the number of the week.
    number: String,
    days: [i64; DAYS.len()],
}

impl Week {
    const fn new(number: String) -> Self {
        Self {
            number,
            days: [0; DAYS.len()],
        }
    }

    fn total(&self) -> i64 {
        self.days.iter().sum()
    }

    fn value(&self) -> Value {
        let mut value = php_array![
            "weeknumber" => self.number.as_str(),
            "totalworktimes" => self.total(),
        ];
        for (name, seconds) in DAYS.into_iter().zip(self.days) {
            value.insert(name, seconds.into());
        }
        value.into()
    }
}

/// The weeks of the records, which are in the order of their begin. A week
/// without a time is not in the list, if it is not the last one.
fn weeks(records: Vec<Object>) -> Result<Vec<Week>, Thrown> {
    let mut weeks: Vec<Week> = Vec::new();
    for record in records {
        let record = Timesheet::from_object(record);
        let Some(begin) = record.begin()? else {
            continue;
        };
        let number = begin.format("o-W");
        if weeks.last().is_none_or(|week| week.number < number) {
            weeks.pop_if(|week| week.total() == 0);
            weeks.push(Week::new(number));
        }
        let seconds = record.calculated_duration()?.unwrap_or(0);
        let activity = related(record.object(), "activity")?;
        let activity = activity.map(|activity| read_text(&activity, "name"));
        let is_break = activity.transpose()?.is_some_and(|name| name == BREAK);
        let day = begin.format("l");
        let day = DAYS.iter().position(|name| *name == day);
        if let (Some(week), Some(day)) = (weeks.last_mut(), day) {
            week.days[day] += if is_break { -seconds } else { seconds };
        }
    }
    Ok(weeks)
}

/// `indexAction($timesheetRepository)`. The original has no check of a right:
/// each user can see the page with the own times.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let user = signed_in(services)?;
    let manager = services.database.manager().map_err(throwable)?;
    let entity = find_by_identifier(manager, user.username()).map_err(throwable)?;
    let repository = manager.get_repository(TIMESHEET).map_err(throwable)?;
    let order = php_array!["begin" => "ASC"];
    let own = php_array!["user" => user.id()];
    let records = repository.find_by(&own, Some(&order), None, None);
    let records = run_now(records).map_err(throwable)?;
    let weeks = weeks(records).map_err(throwable)?;
    let title = format!("This is the weekly report for {}", user.display_name());
    let parameters = php_array![
        "user" => entity.map_or(Value::Null, Value::Object),
        "pageTitle" => title,
        "week_list" => PhpArray::list(weeks.iter().map(Week::value)),
    ];
    render(
        services,
        request,
        "@WeeklyOverview/index.html.twig",
        parameters,
    )
}

/// The plugin.
pub struct WeeklyOverview;

impl Plugin for WeeklyOverview {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "WeeklyOverviewBundle",
            name: "WeeklyOverview",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        let action = action(services, CLASS, "indexAction", vec![], index);
        vec![Class::new(CLASS).with_method(action)]
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn change_menu(&self, menu: &mut MainMenu, _: Checker<'_, Error>) -> Result<(), Error> {
        let icon = "fa-solid fa-calendar-week";
        let page = MenuItem::page(ROUTE, "Weekly Overview", ROUTE, icon);
        if let Some(times) = menu.item(TIMES) {
            times.add(page);
        }
        Ok(())
    }
}
