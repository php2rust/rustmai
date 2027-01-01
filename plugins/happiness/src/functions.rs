//! `Twig/HappinessTwigExtension.php`, `Twig/TimesheetSuggestionExtension.php`
//! and `Service/CommonCombinationService.php`: the functions of the templates.

use kimai_rs::date_time_factory::{DateTimeFactory, modify};
use kimai_rs::doctrine::entity::read;
use kimai_rs::doctrine::mapping::{ACTIVITY, PROJECT};
use kimai_rs::project::is_visible_at;
use kimai_rs::repository::find_by_ids;
use kimai_rs::services::Services;
use kimai_rs::twig::functions::services;
use kimai_rs::user::User;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::query::context::HYDRATE_ARRAY;
use php2rs_doctrine_orm::run_now::run_now;
use twig::Error;
use twig::runtime::Call;

/// `AMOUNT`: the most combinations that a form shows.
const AMOUNT: usize = 10;
/// The query gives more than the form needs, because some of them are hidden.
const FOUND: i64 = 30;
/// `Extensions::REPORT_DATE`.
const DAY: &str = "Y-m-d";
/// A begin that each record has.
const FIRST: &str = "0001-01-01 00:00:00";

/// The user, who can be an entity.
fn user_of(arguments: &[Value]) -> Result<Option<User>, Thrown> {
    let Some(Value::Object(user)) = arguments.first() else {
        return Ok(None);
    };
    if let Some(user) = user.downcast_ref::<User>() {
        return Ok(Some(user.clone()));
    }
    User::from_entity(user).map(Some)
}

/// `happiness_this_week_range($user)`: this week, as a link has it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Twig calls each function like this"
)]
pub(crate) fn this_week(_: &Call<'_>, arguments: Vec<Value>) -> Result<Value, Error> {
    let user = user_of(&arguments)?.ok_or_else(|| Error::logic("There is no user."))?;
    let dates = DateTimeFactory::for_user(&user)?;
    let now = dates.date("now")?;
    let (start, end) = (dates.start_of_week(&now)?, dates.end_of_week(&now)?);
    Ok(format!("{} - {}", start.format(DAY), end.format(DAY)).into())
}

/// `getCombinations($user)`: the projects and the activities of most records
/// of a user in the last weeks.
fn find(services: &Services, user: &User) -> Result<Vec<Value>, Thrown> {
    let now = DateTimeFactory::for_user(user)?.date("now")?;
    let weeks = services
        .configuration
        .find("quick_entry.recent_activity_weeks");
    let weeks = to_int(&weeks);
    let begin = if weeks > 0 {
        modify(&now, &format!("-{weeks} weeks"))?
    } else {
        modify(&now, FIRST)?
    };
    let manager = services.database.manager()?;
    let query = manager.create_query(include_str!("combinations.dql"));
    query.set_parameter("user", user.id(), None);
    query.set_parameter("begin", DateTime::object(begin), None);
    query.set_max_results(Some(FOUND));
    let rows = run_now(query.get_result(HYDRATE_ARRAY))?;
    let rows = rows.as_array().into_iter().flat_map(PhpArray::values);
    let rows: Vec<_> = rows
        .filter_map(Value::as_array)
        .map(|row| {
            let number = |name: &str| row.get(&Key::from(name)).map_or(0, to_int);
            [number("projectId"), number("activityId"), number("cnt")]
        })
        .collect();
    let load = |class: &str, place: usize| {
        let mut ids: Vec<_> = rows.iter().map(|row| row[place]).collect();
        ids.sort_unstable();
        ids.dedup();
        find_by_ids(manager, class, &ids, &[])
    };
    let (projects, activities) = (load(PROJECT, 0)?, load(ACTIVITY, 1)?);
    let mut combinations = Vec::new();
    for [project, activity, count] in rows {
        let (Some(project), Some(activity)) = (
            with_id(&projects, project)?,
            with_id(&activities, activity)?,
        ) else {
            continue;
        };
        if !is_visible_at(project, &now)? || !read(activity, "visible")?.is_truthy() {
            continue;
        }
        combinations.push(Value::from(php_array![
            "project" => Value::Object(project.clone()),
            "activity" => Value::Object(activity.clone()),
            "count" => count,
        ]));
        if combinations.len() == AMOUNT {
            break;
        }
    }
    Ok(combinations)
}

fn with_id(entities: &[Object], wanted: i64) -> Result<Option<&Object>, Thrown> {
    for entity in entities {
        if to_int(&read(entity, "id")?) == wanted {
            return Ok(Some(entity));
        }
    }
    Ok(None)
}

/// `happiness_common_combinations($user)`.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Twig calls each function like this"
)]
pub(crate) fn combinations(call: &Call<'_>, arguments: Vec<Value>) -> Result<Value, Error> {
    let combinations = match user_of(&arguments)? {
        Some(user) => find(services(call)?.as_ref(), &user)?,
        None => Vec::new(),
    };
    Ok(PhpArray::list(combinations).into())
}
