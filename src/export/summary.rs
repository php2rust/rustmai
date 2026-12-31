//! `src/Export/Base/RendererTrait.php`: what the records of a list add up to,
//! for each project.

use std::cmp::Ordering;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::compare;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};

use crate::budget::{Budget, Owner};
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{id, read, read_text, related};
use crate::timesheet::record::Timesheet;

/// `Timesheet::getType()`.
const TYPE: &str = "timesheet";

/// The sums of some records.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Sums {
    rate: f64,
    internal_rate: f64,
    duration: i64,
}

impl Sums {
    fn of(record: &Timesheet) -> Result<Self, Thrown> {
        Ok(Self {
            rate: record.rate()?,
            internal_rate: record.internal_rate()?.unwrap_or_default(),
            duration: record.duration()?.unwrap_or_default(),
        })
    }

    fn add(&mut self, other: Self) {
        self.rate += other.rate;
        self.internal_rate += other.internal_rate;
        self.duration += other.duration;
    }

    /// The sums with other values.
    fn value(self, mut values: PhpArray) -> Value {
        values.insert("rate", self.rate.into());
        values.insert("rate_internal", self.internal_rate.into());
        values.insert("duration", self.duration.into());
        Value::from(values)
    }
}

/// Entities or names in the order of the records.
#[derive(Debug, Clone)]
struct Groups<K, T>(Vec<(K, T)>);

impl<K, T> Default for Groups<K, T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<K: PartialEq, T> Groups<K, T> {
    /// The group with this key. It is made if it is not there.
    fn get(&mut self, key: K, new: impl FnOnce() -> T) -> &mut T {
        let found = self.0.iter().position(|(known, _)| *known == key);
        let index = found.unwrap_or_else(|| {
            self.0.push((key, new()));
            self.0.len() - 1
        });
        &mut self.0[index].1
    }
}

impl<K: Into<Key> + Clone, T> Groups<K, T> {
    fn value(&self, value: impl Fn(&T) -> Value) -> Value {
        let groups = self.0.iter();
        let groups = groups.map(|(key, group)| (key.clone().into(), value(group)));
        Value::from(groups.collect::<PhpArray>())
    }
}

/// The records of a user.
type Users = Groups<i64, (Object, Sums)>;

fn users_value(users: &Users) -> Value {
    users.value(|(user, sums)| sums.value(php_array!["user" => Value::Object(user.clone())]))
}

/// The records of an activity.
#[derive(Debug, Clone)]
struct ActivitySummary {
    activity: Object,
    name: String,
    sums: Sums,
    users: Users,
}

/// The records of a project.
#[derive(Debug, Clone)]
pub struct Summary {
    customer: Object,
    project: Object,
    customer_name: String,
    project_name: String,
    ids: (i64, i64),
    currency: Value,
    sums: Sums,
    categories: Groups<String, Sums>,
    activities: Groups<i64, ActivitySummary>,
    users: Users,
}

impl Summary {
    fn new(customer: Object, project: Object) -> Result<Self, Thrown> {
        Ok(Self {
            customer_name: read_text(&customer, "name")?,
            project_name: read_text(&project, "name")?,
            ids: (id(&customer)?, id(&project)?),
            currency: read(&customer, "currency")?,
            customer,
            project,
            sums: Sums::default(),
            categories: Groups::default(),
            activities: Groups::default(),
            users: Groups::default(),
        })
    }

    /// The key of the project in the lists for a template.
    fn key(&self) -> String {
        format!("{}_{}", self.ids.0, self.ids.1)
    }

    fn add(&mut self, record: &Timesheet) -> Result<(), Thrown> {
        let sums = Sums::of(record)?;
        self.sums.add(sums);
        let category = read_text(record.object(), "category")?;
        self.categories.get(category, Sums::default).add(sums);
        let user = record.user()?;
        let user = user.map(|user| Ok::<_, Thrown>((id(&user)?, user)));
        let user = user.transpose()?;
        let add_user = |users: &mut Users| {
            if let Some((id, user)) = &user {
                let group = users.get(*id, || (user.clone(), Sums::default()));
                group.1.add(sums);
            }
        };
        add_user(&mut self.users);
        if let Some(activity) = record.activity()? {
            let name = read_text(&activity, "name")?;
            let group = self.activities.get(id(&activity)?, || ActivitySummary {
                activity,
                name,
                sums: Sums::default(),
                users: Groups::default(),
            });
            group.sums.add(sums);
            add_user(&mut group.users);
        }
        Ok(())
    }

    /// `asort()`: by the names, and by the ids if the names are the same.
    fn compare(&self, other: &Self) -> Ordering {
        let names = |first: &str, second: &str| compare(&first.into(), &second.into());
        names(&self.customer_name, &other.customer_name)
            .then(self.ids.0.cmp(&other.ids.0))
            .then_with(|| names(&self.project_name, &other.project_name))
            .then(self.ids.1.cmp(&other.ids.1))
    }

    fn value(&self) -> Value {
        let activities = self.activities.value(|group| {
            group.sums.value(php_array![
                "activity" => group.name.as_str(),
                "activity_item" => Value::Object(group.activity.clone()),
                "currency" => self.currency.clone(),
                "users" => users_value(&group.users),
            ])
        });
        let categories = self.categories.value(|sums| sums.value(PhpArray::new()));
        self.sums.value(php_array![
            "customer" => self.customer_name.as_str(),
            "customer_item" => Value::Object(self.customer.clone()),
            "project" => self.project_name.as_str(),
            "project_item" => Value::Object(self.project.clone()),
            "activities" => activities,
            "currency" => self.currency.clone(),
            "type" => php_array![TYPE => self.sums.value(PhpArray::new())],
            "types" => php_array![TYPE => categories],
            "users" => users_value(&self.users),
        ])
    }
}

/// The summaries of a list.
#[derive(Debug, Clone)]
pub struct Summaries(Vec<Summary>);

impl Summaries {
    /// `calculateSummary($exportItems)`.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn new(records: &[Timesheet]) -> Result<Self, Thrown> {
        let mut summaries = Groups::default();
        for record in records {
            let Some(project) = record.project()? else {
                continue;
            };
            let Some(customer) = related(&project, "customer")? else {
                continue;
            };
            let new = Summary::new(customer, project)?;
            summaries.get(new.ids, || new).add(record)?;
        }
        let mut summaries: Vec<_> = summaries.0.into_iter().map(|(_, group)| group).collect();
        summaries.sort_by(Summary::compare);
        Ok(Self(summaries))
    }

    /// The variable `summaries` of a template.
    pub fn value(&self) -> Value {
        let summaries = self.0.iter();
        let summaries = summaries.map(|summary| (Key::from(summary.key()), summary.value()));
        Value::from(summaries.collect::<PhpArray>())
    }

    /// `calculateProjectBudget()`: the variable `budgets`, without the sums
    /// of all records (`totals`), which no template shows.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn budgets(
        &self,
        database: &RequestDatabase,
        today: &DateTimeImmutable,
    ) -> Result<Value, Thrown> {
        let projects: Vec<_> = self
            .0
            .iter()
            .map(|summary| summary.project.clone())
            .collect();
        let budgets = Budget::load_all(database, Owner::Project, &projects, today)?;
        let budgets = self.0.iter().zip(&budgets);
        let budgets = budgets
            .map(|(summary, (_, budget))| Ok((Key::from(summary.key()), budget_value(budget)?)));
        Ok(Value::from(budgets.collect::<Result<PhpArray, Thrown>>()?))
    }

    /// `calculateActivityBudget()`: the variable `activity_budgets`. A global
    /// activity has no budget here.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn activity_budgets(
        &self,
        database: &RequestDatabase,
        today: &DateTimeImmutable,
    ) -> Result<Value, Thrown> {
        let mut values = PhpArray::new();
        for summary in &self.0 {
            let mut activities = Vec::new();
            for (_, group) in &summary.activities.0 {
                if related(&group.activity, "project")?.is_some() {
                    activities.push(group.activity.clone());
                }
            }
            let budgets = Budget::load_all(database, Owner::Activity, &activities, today)?;
            let budgets = budgets.iter();
            let budgets = budgets.map(|(id, budget)| Ok((Key::from(*id), budget_value(budget)?)));
            let budgets = budgets.collect::<Result<PhpArray, Thrown>>()?;
            values.insert(summary.key(), Value::from(budgets));
        }
        Ok(Value::from(values))
    }
}

/// What is open of a budget.
fn budget_value(budget: &Budget) -> Result<Value, Thrown> {
    let (time, money) = budget.open(budget.period)?;
    let (time_total, money_total) = budget.open(budget.used()?)?;
    Ok(Value::from(php_array![
        "time" => read(&budget.entity, "timeBudget")?,
        "money" => read(&budget.entity, "budget")?,
        "time_left" => time.map_or(Value::Null, Value::Int),
        "money_left" => money.map_or(Value::Null, Value::Float),
        "time_left_total" => time_total.map_or(Value::Null, Value::Int),
        "money_left_total" => money_total.map_or(Value::Null, Value::Float),
    ]))
}
