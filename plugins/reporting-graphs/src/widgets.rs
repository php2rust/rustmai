//! `Widget/`: the boxes for the dashboard.

use kimai_rs::controller::locale;
use kimai_rs::date_time_factory::modify;
use kimai_rs::error::exception;
use kimai_rs::services::Services;
use kimai_rs::widget::{Context, Widget};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};

use crate::assets::asset_version;
use crate::charts::query_day;
use crate::hours::totals;
use crate::period::{DAY, Days};
use crate::summary::{Grouping, build};
use crate::work::rows;
use crate::{DOMAIN, SEE_OTHERS, SEE_OWN};

/// `WEEK_PARAMETER`: the week in the address of the dashboard.
const WEEK: &str = "working_time_week";

/// `isGranted($attribute)`.
fn is_granted(services: Option<&Services>, permission: &str) -> Result<bool, Thrown> {
    let granted = services.map(|services| services.is_granted(permission));
    let granted = granted.transpose().map_err(|error| exception(&error));
    Ok(granted?.unwrap_or(false))
}

/// The hours of today, this week, this month and this year, for the user and
/// for all users.
pub(crate) struct HoursOverview;

impl Widget for HoursOverview {
    fn id(&self) -> &'static str {
        "ReportingGraphsHoursOverview"
    }

    fn title(&self) -> &'static str {
        "widget.hours_overview"
    }

    fn domain(&self) -> &'static str {
        DOMAIN
    }

    fn width(&self) -> i64 {
        4
    }

    fn height(&self) -> i64 {
        2
    }

    fn permissions(&self) -> &'static [&'static str] {
        &["view_own_timesheet"]
    }

    fn template(&self) -> &'static str {
        "@ReportingGraphs/widget_hours_overview.html.twig"
    }

    fn options(&self, _: &Context<'_>, options: &PhpArray) -> Result<PhpArray, Thrown> {
        Ok(options.clone())
    }

    fn data(&self, context: &Context<'_>, _: &PhpArray) -> Result<Value, Thrown> {
        let services = context.database.services();
        let is_granted = |permission| is_granted(services.as_deref(), permission);
        let totals = |user| totals(context.database, &context.dates, user, None);
        let all = if is_granted("view_other_timesheet")? {
            totals(None)?.into()
        } else {
            Value::Null
        };
        Ok(php_array![
            "own" => totals(Some(context.user.id()))?,
            "all" => all,
            "ownLinks" => is_granted(SEE_OWN)?,
            "allLinks" => is_granted(SEE_OTHERS)?,
        ]
        .into())
    }
}

/// The own hours of a week, by project.
pub(crate) struct WorkingTime;

impl Widget for WorkingTime {
    fn id(&self) -> &'static str {
        "ReportingGraphsWorkingTime"
    }

    fn title(&self) -> &'static str {
        "widget.working_time"
    }

    fn domain(&self) -> &'static str {
        DOMAIN
    }

    fn width(&self) -> i64 {
        4
    }

    fn height(&self) -> i64 {
        6
    }

    fn permissions(&self) -> &'static [&'static str] {
        &["view_own_timesheet"]
    }

    fn template(&self) -> &'static str {
        "@ReportingGraphs/widget_working_time.html.twig"
    }

    fn options(&self, _: &Context<'_>, options: &PhpArray) -> Result<PhpArray, Thrown> {
        Ok(options.clone())
    }

    fn data(&self, context: &Context<'_>, _: &PhpArray) -> Result<Value, Thrown> {
        let Context {
            database,
            user,
            dates,
            ..
        } = context;
        let services = database.services();
        let request = services
            .as_ref()
            .and_then(|services| services.request_stack.get_main_request());
        let requested = match &request {
            Some(request) => query_day(request, WEEK, user)?,
            None => None,
        };
        let requested = requested.map_or_else(|| dates.date("now"), Ok)?;
        let week = dates.start_of_week(&requested)?;
        let days = Days::of(dates, &week, &dates.end_of_week(&week)?)?;
        let rows = rows(database, &days, &[user.id()], false)?;
        let locale = request.as_ref().map_or_else(|| "en".to_owned(), locale);
        let summary = build(&rows, &days, Grouping::Project, &locale)?;
        let mut data = totals(database, dates, Some(user.id()), Some(&week))?;
        for (name, value) in [
            ("summary", summary.into()),
            ("begin", Value::new_object(days.begin)),
            ("end", Value::new_object(days.end)),
            ("previous", modify(&week, "-7 days")?.format(DAY).into()),
            ("next", modify(&week, "+7 days")?.format(DAY).into()),
            (
                "canViewReports",
                is_granted(services.as_deref(), SEE_OWN)?.into(),
            ),
            ("assetVersion", asset_version().into()),
        ] {
            data.insert(name, value);
        }
        Ok(data.into())
    }
}
