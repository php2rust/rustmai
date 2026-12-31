//! `Widget/AbsencesWidget.php`: the vacation that is left, and the next
//! holiday.

use kimai_rs::date_time_factory::modify;
use kimai_rs::widget::{Context, Widget};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};

use crate::OWN;
use crate::model::{VACATION, kind};
use crate::page::days_of;
use crate::people::Person;
use crate::store::{DAY, absences_between, holidays_between};
use crate::summary::{balance, date_value, describe};

pub(crate) const ID: &str = "AbsencesWidget";

pub(crate) struct AbsencesWidget;

impl Widget for AbsencesWidget {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> &'static str {
        "absences.widget.title"
    }

    fn width(&self) -> i64 {
        1
    }

    fn height(&self) -> i64 {
        2
    }

    fn permissions(&self) -> &'static [&'static str] {
        &[OWN]
    }

    fn template(&self) -> &'static str {
        "@Absences/widget.html.twig"
    }

    fn options(&self, _: &Context<'_>, options: &PhpArray) -> Result<PhpArray, Thrown> {
        Ok(options.clone())
    }

    fn data(&self, context: &Context<'_>, _: &PhpArray) -> Result<Value, Thrown> {
        let person = Person::find(context.database, context.user.id())?;
        let today = context.dates.date("today")?;
        let year = today.format("Y");
        let vacation: Vec<_> = kind(VACATION).into_iter().collect();
        let days = days_of(to_int(&year.as_str().into()));
        let vacations = absences_between(context.database, &days, &[person.id], &vacation)?;
        let vacations = describe(vacations, &person)?;
        let days = [today.format(DAY), modify(&today, "+2 years")?.format(DAY)];
        let next = match holidays_between(context.database, &days)?.first() {
            Some(holiday) => {
                let mut next = holiday.value();
                next.insert("day", date_value(&holiday.date)?);
                next.insert("is_today", (holiday.date == days[0]).into());
                next.into()
            }
            None => Value::Null,
        };
        Ok(php_array![
            "year" => year,
            "balance" => balance(&person, &vacations),
            "next_holiday" => next,
        ]
        .into())
    }
}
