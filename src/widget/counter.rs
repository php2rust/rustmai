//! The boxes of `src/Widget/Type/` with one number: `Active*.php`,
//! `Amount*.php`, `Duration*.php`, `Totals*.php`, `UserAmount*.php` and
//! `UserDuration*.php`.

use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};

use super::{Context, Widget, merged};
use crate::plugin::plugins;
use crate::repository::query::{ActivityQuery, CustomerQuery, ProjectQuery};
use crate::repository::timesheet_statistic::{self, Range};
use crate::repository::{activity, customer, project, user};

/// The time that a box counts.
#[derive(Debug, Clone, Copy)]
enum Period {
    Today,
    Week,
    Month,
    Year,
    /// All time.
    Total,
}

impl Period {
    /// `WidgetInterface::COLOR_*`.
    const fn color(self) -> &'static str {
        match self {
            Self::Today => "green",
            Self::Week => "blue",
            Self::Month => "purple",
            Self::Year => "yellow",
            Self::Total => "red",
        }
    }

    /// The first and the last moment. A week starts with Monday for all
    /// users.
    fn range(self, context: &Context<'_>) -> Result<Range, Thrown> {
        let (begin, end) = match self {
            Self::Today => ("00:00:00", "23:59:59"),
            Self::Week => ("monday this week 00:00:00", "sunday this week 23:59:59"),
            Self::Month => (
                "first day of this month 00:00:00",
                "last day of this month 23:59:59",
            ),
            Self::Year => (
                "01 january this year 00:00:00",
                "31 december this year 23:59:59",
            ),
            Self::Total => return Ok(None),
        };
        Ok(Some((context.dates.date(begin)?, context.dates.date(end)?)))
    }
}

/// What a box counts.
#[derive(Debug, Clone, Copy)]
enum Measure {
    /// How many users have a record.
    ActiveUsers,
    /// How many records run.
    ActiveRecords,
    /// What customers pay.
    Amount,
    /// The time of the records.
    Duration,
    /// What customers pay for the records of the user.
    OwnAmount,
    /// The time of the records of the user.
    OwnDuration,
    Activities,
    Customers,
    Projects,
    Users,
}

/// The amounts of the records and of the plugins, by their currencies.
fn revenue(context: &Context<'_>, range: &Range, user: Option<i64>) -> Result<PhpArray, Thrown> {
    let manager = context.manager()?;
    let mut revenue = timesheet_statistic::revenue(&manager, range, user)?;
    for plugin in plugins() {
        for (currency, amount) in plugin.revenue(context.database, range.as_ref(), user)? {
            let sum = revenue
                .get(&Key::from(currency.as_str()))
                .map_or(0.0, to_float);
            revenue.insert(currency.as_str(), (sum + amount).into());
        }
    }
    Ok(revenue)
}

impl Measure {
    const fn icon(self) -> &'static str {
        match self {
            Self::ActiveUsers => "users",
            Self::ActiveRecords | Self::Duration | Self::OwnDuration => "duration",
            Self::Amount | Self::OwnAmount => "money",
            Self::Activities => "activity",
            Self::Customers => "customer",
            Self::Projects => "project",
            Self::Users => "user",
        }
    }

    const fn permissions(self) -> &'static [&'static str] {
        match self {
            Self::ActiveUsers => &["ROLE_TEAMLEAD"],
            Self::ActiveRecords | Self::Amount => &["view_all_data"],
            Self::Duration => &["view_other_timesheet"],
            Self::OwnAmount => &["view_rate_own_timesheet"],
            Self::OwnDuration => &["view_own_timesheet"],
            Self::Activities => &[
                "view_activity",
                "view_teamlead_activity",
                "view_team_activity",
            ],
            Self::Customers => &[
                "view_customer",
                "view_teamlead_customer",
                "view_team_customer",
            ],
            Self::Projects => &["view_project", "view_teamlead_project", "view_team_project"],
            Self::Users => &["view_user"],
        }
    }

    /// The page behind the box.
    const fn route(self) -> Option<&'static str> {
        match self {
            Self::ActiveRecords => Some("admin_timesheet"),
            Self::Activities => Some("admin_activity"),
            Self::Customers => Some("admin_customer"),
            Self::Projects => Some("admin_project"),
            Self::Users => Some("admin_user"),
            _ => None,
        }
    }

    const fn template(self) -> &'static str {
        match self {
            Self::ActiveUsers | Self::ActiveRecords => "widget/widget-counter.html.twig",
            Self::Amount | Self::OwnAmount => "widget/widget-counter-money.html.twig",
            Self::Duration | Self::OwnDuration => "widget/widget-counter-duration.html.twig",
            Self::Activities | Self::Customers | Self::Projects | Self::Users => {
                "widget/widget-more.html.twig"
            }
        }
    }

    fn value(self, context: &Context<'_>, period: Period) -> Result<Value, Thrown> {
        let manager = context.manager()?;
        let range = period.range(context)?;
        let (own, viewer) = (Some(context.user.id()), context.viewer.clone());
        Ok(match self {
            Self::ActiveUsers => timesheet_statistic::active_users(&manager, &range)?.into(),
            Self::ActiveRecords => timesheet_statistic::active_records(&manager)?.into(),
            Self::Amount => revenue(context, &range, None)?.into(),
            Self::OwnAmount => revenue(context, &range, own)?.into(),
            Self::Duration => timesheet_statistic::duration(&manager, &range, None)?.into(),
            Self::OwnDuration => timesheet_statistic::duration(&manager, &range, own)?.into(),
            Self::Activities => {
                activity::count_for_query(&manager, &ActivityQuery::new(viewer))?.into()
            }
            Self::Customers => {
                customer::count_for_query(&manager, &CustomerQuery::new(viewer))?.into()
            }
            Self::Projects => {
                project::count_for_query(&manager, &ProjectQuery::new(viewer))?.into()
            }
            Self::Users => user::count_visible(&manager, &viewer)?.into(),
        })
    }
}

/// A box with one number.
#[derive(Debug, Clone, Copy)]
pub(super) struct Counter {
    id: &'static str,
    title: &'static str,
    measure: Measure,
    period: Period,
}

const fn counter(
    id: &'static str,
    title: &'static str,
    measure: Measure,
    period: Period,
) -> Counter {
    Counter {
        id,
        title,
        measure,
        period,
    }
}

/// The names are those of the original, which start with both kinds of
/// letters. A stored dashboard has them.
pub(super) const COUNTERS: [Counter; 30] = {
    use Measure::{
        ActiveRecords, ActiveUsers, Activities, Amount, Customers, Duration, OwnAmount,
        OwnDuration, Projects, Users,
    };
    use Period::{Month, Today, Total, Week, Year};
    [
        counter(
            "activeRecordings",
            "stats.activeRecordings",
            ActiveRecords,
            Total,
        ),
        counter(
            "activeUsersMonth",
            "stats.activeUsersMonth",
            ActiveUsers,
            Month,
        ),
        counter(
            "activeUsersToday",
            "stats.activeUsersToday",
            ActiveUsers,
            Today,
        ),
        counter(
            "activeUsersTotal",
            "stats.activeUsersTotal",
            ActiveUsers,
            Total,
        ),
        counter(
            "activeUsersWeek",
            "stats.activeUsersWeek",
            ActiveUsers,
            Week,
        ),
        counter(
            "activeUsersYear",
            "stats.activeUsersYear",
            ActiveUsers,
            Year,
        ),
        counter("AmountMonth", "stats.amountMonth", Amount, Month),
        counter("AmountToday", "stats.amountToday", Amount, Today),
        counter("amountTotal", "stats.amountTotal", Amount, Total),
        counter("AmountWeek", "stats.amountWeek", Amount, Week),
        counter("AmountYear", "stats.amountYear", Amount, Year),
        counter("DurationMonth", "stats.durationMonth", Duration, Month),
        counter("DurationToday", "stats.durationToday", Duration, Today),
        counter("durationTotal", "stats.durationTotal", Duration, Total),
        counter("DurationWeek", "stats.durationWeek", Duration, Week),
        counter("DurationYear", "stats.durationYear", Duration, Year),
        counter("TotalsActivity", "stats.activityTotal", Activities, Total),
        counter("TotalsCustomer", "stats.customerTotal", Customers, Total),
        counter("TotalsProject", "stats.projectTotal", Projects, Total),
        counter("TotalsUser", "stats.userTotal", Users, Total),
        counter("UserAmountMonth", "stats.userAmountMonth", OwnAmount, Month),
        counter("UserAmountToday", "stats.userAmountToday", OwnAmount, Today),
        counter("UserAmountTotal", "stats.userAmountTotal", OwnAmount, Total),
        counter("UserAmountWeek", "stats.userAmountWeek", OwnAmount, Week),
        counter("UserAmountYear", "stats.userAmountYear", OwnAmount, Year),
        counter(
            "userDurationMonth",
            "stats.userDurationMonth",
            OwnDuration,
            Month,
        ),
        counter(
            "userDurationToday",
            "stats.userDurationToday",
            OwnDuration,
            Today,
        ),
        counter(
            "userDurationTotal",
            "stats.userDurationTotal",
            OwnDuration,
            Total,
        ),
        counter(
            "userDurationWeek",
            "stats.userDurationWeek",
            OwnDuration,
            Week,
        ),
        counter(
            "userDurationYear",
            "stats.userDurationYear",
            OwnDuration,
            Year,
        ),
    ]
};

impl Widget for Counter {
    fn id(&self) -> &'static str {
        self.id
    }

    fn title(&self) -> &'static str {
        self.title
    }

    fn permissions(&self) -> &'static [&'static str] {
        match (self.measure, self.period) {
            // The original asks for no permission here.
            (Measure::OwnDuration, Period::Year) => &[],
            (measure, _) => measure.permissions(),
        }
    }

    fn template(&self) -> &'static str {
        self.measure.template()
    }

    fn options(&self, _: &Context<'_>, options: &PhpArray) -> Result<PhpArray, Thrown> {
        let mut defaults = php_array![
            "color" => self.period.color(),
            "icon" => self.measure.icon(),
        ];
        if let Some(route) = self.measure.route() {
            defaults.insert("route", route.into());
        }
        if matches!(self.measure, Measure::ActiveRecords) {
            // `TimesheetQuery::STATE_RUNNING`.
            defaults.insert("routeOptions", php_array!["state" => 2].into());
        }
        Ok(merged(defaults, options))
    }

    fn data(&self, context: &Context<'_>, _: &PhpArray) -> Result<Value, Thrown> {
        self.measure.value(context, self.period)
    }
}
