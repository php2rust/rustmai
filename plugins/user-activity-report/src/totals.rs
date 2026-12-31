//! `getData()` and `buildGroupedData()` of
//! `Controller/CustomerMonthlyActivityController.php`: the work in each
//! activity, by user.

use std::cmp::Ordering;

use kimai_rs::doctrine::entity::{id, read_text};
use kimai_rs::reporting::statistic::Amounts;
use kimai_rs::repository::statistic::Work;
use php2rs_compatibility_tools::value::ops::compare;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};

/// The activities that have one column together.
const GROUPS: [(&str, &str); 3] = [
    ("00 - Direktkontakt", EXTERNAL),
    ("10 - Fallbezogene Arbeit", EXTERNAL),
    ("20 - Fahrzeit", TRAVEL),
];
/// The first columns.
const EXTERNAL: &str = "Stundenlohn extern 62.-";
const TRAVEL: &str = "Stundenlohn extern 30.-";

fn values(amounts: Amounts) -> PhpArray {
    php_array![
        "duration" => amounts.duration,
        "rate" => amounts.rate,
        "internalRate" => amounts.internal_rate,
    ]
}

/// The work in one column.
struct Column {
    /// The id of an activity, or the name of a group.
    key: Key,
    /// The ids of the users, in the order of their work.
    users: Vec<(i64, Amounts)>,
    total: Amounts,
}

impl Column {
    fn add(&mut self, user: i64, amounts: Amounts) {
        let known = self.users.iter_mut().find(|(id, _)| *id == user);
        if let Some((_, known)) = known {
            known.add(amounts);
        } else {
            self.users.push((user, amounts));
        }
        self.total.add(amounts);
    }
}

/// The columns of the report, in the order of the work.
#[derive(Default)]
pub(crate) struct Totals(Vec<Column>);

impl Totals {
    /// The work of each user, one column for each activity.
    pub(crate) fn new(users: &[(i64, Value)], work: &[Vec<Work>]) -> Self {
        let mut totals = Self::default();
        for ((user, _), work) in users.iter().zip(work) {
            for (activity, statistic) in work.iter().flat_map(|work| &work.activities) {
                let column = totals.column(Key::Int(*activity));
                column.add(*user, statistic.sum());
            }
        }
        totals
    }

    fn column(&mut self, key: Key) -> &mut Column {
        let index = self.0.iter().position(|column| column.key == key);
        let index = index.unwrap_or_else(|| {
            self.0.push(Column {
                key,
                users: Vec::new(),
                total: Amounts::default(),
            });
            self.0.len() - 1
        });
        &mut self.0[index]
    }

    /// The ids of the activities.
    pub(crate) fn activities(&self) -> Vec<i64> {
        let ids = self.0.iter().map(|column| match &column.key {
            Key::Int(id) => Some(*id),
            Key::Str(_) => None,
        });
        ids.flatten().collect()
    }

    /// The ids of the users who worked.
    pub(crate) fn users(&self) -> Vec<i64> {
        let mut users = Vec::new();
        for (user, _) in self.0.iter().flat_map(|column| &column.users) {
            if !users.contains(user) {
                users.push(*user);
            }
        }
        users
    }

    /// One column for the activities with the same name, or in the same group.
    pub(crate) fn grouped(&self, activities: &[Object]) -> Result<Self, Thrown> {
        let mut names = Vec::new();
        for activity in activities {
            names.push((Key::Int(id(activity)?), read_text(activity, "name")?));
        }
        let mut groups = Self::default();
        for column in &self.0 {
            let name = names.iter().find(|(id, _)| *id == column.key);
            let key = name.map_or_else(
                || column.key.clone(),
                |(_, name)| {
                    let group = GROUPS.iter().find(|(activity, _)| activity == name);
                    Key::from(group.map_or(name.as_str(), |(_, group)| group))
                },
            );
            let group = groups.column(key);
            for (user, amounts) in &column.users {
                group.add(*user, *amounts);
            }
        }
        Ok(groups)
    }

    /// The names of the groups in the order of the page.
    pub(crate) fn order(&self) -> Value {
        let first = [Key::from(EXTERNAL), Key::from(TRAVEL)];
        let has = |key: &&Key| self.0.iter().any(|column| column.key == **key);
        let start = first.iter().filter(has).map(|key| Value::from(key.clone()));
        let mut order: Vec<Value> = start.collect();
        let start = order.len();
        for column in &self.0 {
            if first.contains(&column.key) {
                continue;
            }
            // The order of numbers and texts can have a circle, which the
            // functions of the standard library refuse.
            let key = Value::from(column.key.clone());
            let mut index = order.len();
            while index > start && compare(&order[index - 1], &key) == Ordering::Greater {
                index -= 1;
            }
            order.insert(index, key);
        }
        PhpArray::list(order).into()
    }

    /// The columns for the template.
    pub(crate) fn value(&self) -> Value {
        let columns = self.0.iter().map(|column| {
            let mut value = values(column.total);
            let users = column.users.iter();
            let users = users.map(|(user, amounts)| (Key::Int(*user), values(*amounts).into()));
            value.insert("perUser", Value::from(users.collect::<PhpArray>()));
            value.insert("activity", column.key.clone().into());
            (column.key.clone(), value.into())
        });
        columns.collect::<PhpArray>().into()
    }
}
