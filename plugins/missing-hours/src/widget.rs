//! `Widget/MissingHoursWidget.php`: the hours of the signed-in user.

use kimai_rs::doctrine::mapping::USER;
use kimai_rs::widget::{Context, Widget};
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;

use crate::period::Period;
use crate::row::{Row, rows};

pub(crate) const ID: &str = "MissingHoursWidget";

pub(crate) struct MissingHoursWidget;

impl Widget for MissingHoursWidget {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> &'static str {
        "missing_hours.widget.title"
    }

    fn width(&self) -> i64 {
        2
    }

    fn height(&self) -> i64 {
        2
    }

    fn permissions(&self) -> &'static [&'static str] {
        &[]
    }

    fn template(&self) -> &'static str {
        "@MissingHours/widget.html.twig"
    }

    fn options(&self, _: &Context<'_>, options: &PhpArray) -> Result<PhpArray, Thrown> {
        Ok(options.clone())
    }

    fn data(&self, context: &Context<'_>, _: &PhpArray) -> Result<Value, Thrown> {
        let today = context.dates.date("today")?;
        let periods = [
            ("last_week", Some(Period::last_week(&today)?)),
            ("this_week_to_yesterday", Period::this_week(&today)?),
            ("this_month_to_yesterday", Period::this_month(&today)?),
        ];
        let complete: Vec<_> = periods
            .iter()
            .filter_map(|(_, period)| period.as_ref())
            .collect();
        let user = context.user.id().into();
        let user = run_now(context.manager()?.find(USER, user))?;
        let found = match &user {
            Some(user) => rows(context.database, user, &complete)?,
            None => Vec::new(),
        };
        let mut found = found.iter().map(Row::value);
        let data = periods.iter().map(|(name, period)| {
            let row = period.as_ref().and_then(|_| found.next());
            php_array![
                "label" => format!("missing_hours.period.{name}"),
                "period" => period.as_ref().map_or(Value::Null, Period::value),
                "row" => row.unwrap_or_default(),
            ]
        });
        Ok(PhpArray::list(data.map(Value::from)).into())
    }
}
