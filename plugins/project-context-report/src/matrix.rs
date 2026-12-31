//! `buildUserActivityMatrix()` of `Controller/ProjectContextController.php`: the
//! work of each user in each activity.

use kimai_rs::color::of_entity;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, read, read_text};
use kimai_rs::doctrine::mapping::{ACTIVITY, USER};
use kimai_rs::reporting::project_details::UserWork;
use kimai_rs::repository::find_by_ids;
use kimai_rs::user::display_name_of;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};

/// The durations by ids, in the order of the work.
#[derive(Default)]
struct Durations(Vec<(i64, i64)>);

impl Durations {
    fn add(&mut self, id: i64, duration: i64) {
        if let Some((_, total)) = self.0.iter_mut().find(|(known, _)| *known == id) {
            *total += duration;
        } else {
            self.0.push((id, duration));
        }
    }

    fn ids(&self) -> Vec<i64> {
        self.0.iter().map(|(id, _)| *id).collect()
    }

    fn value(&self) -> Value {
        let durations = self.0.iter();
        let durations = durations.map(|(id, duration)| (Key::Int(*id), Value::from(*duration)));
        durations.collect::<PhpArray>().into()
    }
}

/// A user or an activity, with its name for the order.
fn sorted(
    entities: &[Object],
    describe: impl Fn(&Object) -> Result<(String, PhpArray), Thrown>,
) -> Result<Value, Thrown> {
    let mut entities = entities
        .iter()
        .map(describe)
        .collect::<Result<Vec<_>, _>>()?;
    // `strcasecmp()`.
    entities.sort_by_cached_key(|(name, _)| name.to_ascii_lowercase());
    let entities = entities.into_iter().map(|(_, values)| values.into());
    Ok(PhpArray::list(entities).into())
}

/// The table for the template.
pub(crate) fn matrix(database: &RequestDatabase, work: &[UserWork]) -> Result<Value, Thrown> {
    let mut rows: Vec<(i64, Durations)> = Vec::new();
    let [mut of_users, mut of_activities] = [Durations::default(), Durations::default()];
    for work in work.iter().filter(|work| work.duration > 0) {
        if !rows.iter().any(|(user, _)| *user == work.user) {
            rows.push((work.user, Durations::default()));
        }
        let row = rows.iter_mut().find(|(user, _)| *user == work.user);
        if let Some((_, row)) = row {
            row.add(work.activity, work.duration);
        }
        of_users.add(work.user, work.duration);
        of_activities.add(work.activity, work.duration);
    }
    let manager = database.manager()?;
    let users = find_by_ids(manager, USER, &of_users.ids(), &[])?;
    let users = sorted(&users, |user| {
        let name = display_name_of(user)?;
        let values = php_array![
            "id" => id(user)?,
            "name" => name.clone(),
            "color" => of_entity(user)?.map_or(Value::Null, Value::from),
        ];
        Ok((name, values))
    })?;
    let activities = find_by_ids(manager, ACTIVITY, &of_activities.ids(), &[])?;
    let activities = sorted(&activities, |activity| {
        let values = php_array!["id" => id(activity)?, "name" => read(activity, "name")?];
        Ok((read_text(activity, "name")?, values))
    })?;
    let total: i64 = of_users.0.iter().map(|(_, duration)| duration).sum();
    let rows = rows
        .iter()
        .map(|(user, row)| (Key::Int(*user), row.value()));
    let values = php_array![
        "hasData" => total > 0,
        "users" => users,
        "activities" => activities,
        "matrix" => rows.collect::<PhpArray>(),
        "userTotals" => of_users.value(),
        "activityTotals" => of_activities.value(),
        "totalDuration" => total,
    ];
    Ok(values.into())
}
