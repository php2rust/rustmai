//! `Widget/MyWeeklyPlanWidget.php`: the own plan of this week beside the
//! records.

use kimai_rs::date_time_factory::modify;
use kimai_rs::doctrine::entity::id;
use kimai_rs::doctrine::mapping::PROJECT;
use kimai_rs::repository::find_by_ids;
use kimai_rs::widget::{Context, Widget};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};

use crate::form::BLANKS;
use crate::hours::{from_seconds, nullable, round, share, sum};
use crate::week::{self, Dates};
use crate::{plan, records};

pub(crate) const ID: &str = "WeeklyPlanningWidget";

pub(crate) struct WeeklyPlanWidget;

/// `duration($hours)`: as `H:MM`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "The hours of a week are a small number"
)]
fn duration(hours: f64) -> String {
    let minutes = (hours * 60.0).round() as i64;
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

/// `number_format($percent, 0)`: a whole number with a comma after thousands.
#[expect(
    clippy::cast_possible_truncation,
    reason = "The hours of a week give a small number"
)]
fn whole(percent: f64) -> String {
    let percent = percent.round() as i64;
    let (thousands, rest) = (percent / 1000, percent % 1000);
    match thousands {
        0 => rest.to_string(),
        1..1000 => format!("{thousands},{rest:03}"),
        _ => format!("{},{:03},{rest:03}", thousands / 1000, thousands % 1000),
    }
}

/// A row of the box: a project with the planned and the recorded hours.
struct Row<'a> {
    project: &'a Object,
    planned: f64,
    actual: f64,
    notes: Option<&'a str>,
}

impl Row<'_> {
    /// `row($project, $planned, $actual, $notes)`.
    fn value(&self) -> Value {
        let (planned, actual) = (round(self.planned), self.actual);
        let percent = share(actual, planned).unwrap_or_default();
        let (state, key, difference) = if planned <= 0.0 {
            let key = "weekly_planning.deviation_status.unplanned";
            ("unplanned", key, 0.0)
        } else if actual > planned {
            ("over", "weekly_planning.widget.done_over", actual - planned)
        } else if actual < planned {
            let key = "weekly_planning.widget.done_under";
            ("under", key, planned - actual)
        } else {
            ("on", "weekly_planning.widget.done", 0.0)
        };
        let values = php_array![
            "%percent%" => whole(percent),
            "%duration%" => duration(difference),
        ];
        let width = if state == "unplanned" {
            Value::Int(100)
        } else {
            percent.min(100.0).into()
        };
        let notes = self.notes.map(|notes| notes.trim_matches(BLANKS));
        php_array![
            "project" => Value::Object(self.project.clone()),
            "notes" => nullable(notes.filter(|notes| !notes.is_empty())),
            "state" => state,
            "planned" => nullable((planned > 0.0).then(|| duration(planned))),
            "actual" => duration(actual),
            "width" => width,
            "caption" => key,
            "caption_values" => values,
        ]
        .into()
    }
}

impl Widget for WeeklyPlanWidget {
    fn id(&self) -> &'static str {
        ID
    }

    fn title(&self) -> &'static str {
        "weekly_planning.widget.title"
    }

    fn width(&self) -> i64 {
        2
    }

    fn height(&self) -> i64 {
        5
    }

    fn permissions(&self) -> &'static [&'static str] {
        &[]
    }

    fn template(&self) -> &'static str {
        "@WeeklyPlanning/widget.html.twig"
    }

    fn options(&self, _: &Context<'_>, options: &PhpArray) -> Result<PhpArray, Thrown> {
        Ok(options.clone())
    }

    /// `getData($options)`.
    fn data(&self, context: &Context<'_>, _: &PhpArray) -> Result<Value, Thrown> {
        let (database, user) = (context.database, context.user);
        let monday = week::current(user)?;
        let period = plan::period(database, &monday)?;
        let plan = plan::find(database, period.as_ref(), user.id())?;
        let days = [monday.clone(), modify(&monday, "+6 days")?];
        let recorded = records::by_project(database, user.id(), &days)?;
        let allocations = plan.as_ref().map_or(&[][..], |plan| &plan.allocations);

        let mut ids: Vec<_> = allocations.iter().map(|row| row.project).collect();
        ids.extend(recorded.iter().map(|(project, _)| *project));
        let mut projects = Vec::new();
        for project in find_by_ids(database.manager()?, PROJECT, &ids, &[])? {
            projects.push((id(&project)?, project));
        }
        let hours_of = |id: i64| {
            let found = recorded.iter().find(|(project, _)| *project == id);
            from_seconds(found.map_or(0, |(_, seconds)| *seconds))
        };
        let of_plan = allocations.iter().filter_map(|allocation| {
            let found = projects.iter().find(|(id, _)| *id == allocation.project);
            found.map(|(id, project)| Row {
                project,
                planned: allocation.hours,
                actual: hours_of(*id),
                notes: allocation.notes.as_deref(),
            })
        });
        // The projects that are not in the plan come last.
        let is_planned = |id: i64| allocations.iter().any(|row| row.project == id);
        let others = projects.iter().filter(|(id, _)| !is_planned(*id));
        let others = others.map(|(id, project)| Row {
            project,
            planned: 0.0,
            actual: hours_of(*id),
            notes: None,
        });
        let rows: Vec<_> = of_plan.chain(others).collect();
        let planned = sum(allocations.iter().map(|row| row.hours));
        let capacity = plan.as_ref().map(|plan| duration(plan.capacity));
        Ok(php_array![
            "has_plan" => planned > 0.0,
            "week_label" => Dates::of(user).week(&monday)?,
            "rows" => PhpArray::list(rows.iter().map(Row::value)),
            "planned" => duration(planned),
            "actual" => duration(round(sum(rows.iter().map(|row| row.actual)))),
            "capacity" => nullable(capacity),
        ]
        .into())
    }
}
