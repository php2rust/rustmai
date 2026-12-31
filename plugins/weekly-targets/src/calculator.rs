//! `Reporting/WeeklyTargetsCalculator.php`: the targets and the time of one
//! user in one week.
//!
//! - The target of a project counts the time in the project.
//! - The target of a customer counts the time in all its projects. A customer
//!   without a target has the sum of the targets of its projects, if all are of
//!   the same kind.
//! - The total has only the goals, and not the limits.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use kimai_rs::date_time_factory::in_utc;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, read, read_text, related};
use kimai_rs::doctrine::mapping::{CUSTOMER, CUSTOMER_META, PROJECT, PROJECT_META, TIMESHEET};
use kimai_rs::repository::find_by_ids;
use kimai_rs::repository::statistic::Row;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::intl::Collator;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};

use crate::{AT_LEAST, AT_MOST, KIND_FIELD, TARGET_FIELD};

/// A planned time in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) seconds: i64,
    pub(crate) is_limit: bool,
}

/// The time next to its target.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Line {
    pub(crate) target: Option<Target>,
    pub(crate) actual: i64,
}

impl Line {
    pub(crate) fn is_ok(self) -> Option<bool> {
        self.target.map(|target| {
            if target.is_limit {
                self.actual <= target.seconds
            } else {
                self.actual >= target.seconds
            }
        })
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "PHP divides the seconds as floats"
    )]
    pub(crate) fn percent(self) -> Option<f64> {
        let target = self.target?;
        Some(self.actual as f64 / target.seconds as f64 * 100.0)
    }

    pub(crate) fn difference(self) -> Option<i64> {
        self.target.map(|target| self.actual - target.seconds)
    }

    fn value(self) -> PhpArray {
        let kind = |target: Target| if target.is_limit { AT_MOST } else { AT_LEAST };
        php_array![
            "target" => optional(self.target.map(|target| target.seconds)),
            "type" => optional(self.target.map(kind)),
            "actual" => self.actual,
            "diff" => optional(self.difference()),
            "percent" => optional(self.percent()),
            "ok" => optional(self.is_ok()),
        ]
    }
}

fn optional(value: Option<impl Into<Value>>) -> Value {
    value.map_or(Value::Null, Into::into)
}

/// A project, or a customer, with its name for the order.
pub(crate) struct Named {
    pub(crate) name: String,
    object: Object,
}

impl Named {
    fn new(object: Object) -> Result<Self, Thrown> {
        Ok(Self {
            name: read_text(&object, "name")?,
            object,
        })
    }

    fn value(&self) -> Value {
        Value::Object(self.object.clone())
    }
}

/// A project with a line.
pub(crate) struct ProjectLine {
    pub(crate) project: Named,
    pub(crate) line: Line,
}

/// A customer with its projects.
pub(crate) struct Group {
    pub(crate) customer: Named,
    pub(crate) line: Line,
    /// The line has the target of the customer, and not a sum.
    pub(crate) has_own_target: bool,
    pub(crate) rows: Vec<ProjectLine>,
}

/// The time of a project without a target.
struct Untargeted {
    customer: String,
    project: Named,
    actual: i64,
}

/// The time of all projects of a customer.
pub(crate) struct CustomerTime {
    pub(crate) customer: Named,
    pub(crate) actual: i64,
}

/// The result of `calculate($user, $begin, $end)`.
pub(crate) struct Summary {
    pub(crate) groups: Vec<Group>,
    /// The sum of the goals.
    pub(crate) total: Option<Line>,
    untargeted: Vec<Untargeted>,
    pub(crate) by_customer: Vec<CustomerTime>,
    pub(crate) tracked: i64,
}

/// The projects of a customer that have a target or some time.
struct Bucket {
    customer: Named,
    target: Option<Target>,
    projects: Vec<ProjectLine>,
}

impl Bucket {
    fn actual(&self) -> i64 {
        self.projects.iter().map(|row| row.line.actual).sum()
    }

    /// The line of a customer without a target: the sum of its projects.
    fn sum(&self) -> Line {
        let lines = self.projects.iter().map(|row| row.line);
        let targets = lines.clone().filter_map(|line| line.target);
        let mut kinds = targets.clone().map(|target| target.is_limit);
        let first = kinds.next();
        let is_same = first.is_some_and(|first| kinds.all(|kind| kind == first));
        let target = first.filter(|_| is_same).map(|is_limit| Target {
            seconds: targets.map(|target| target.seconds).sum(),
            is_limit,
        });
        let lines = lines.filter(|line| line.target.is_some());
        Line {
            target,
            actual: lines.map(|line| line.actual).sum(),
        }
    }

    /// The goals that the total has.
    fn goals(&self) -> Vec<Line> {
        let own = self.target.map(|target| Line {
            target: Some(target),
            actual: self.actual(),
        });
        let lines = match own {
            Some(own) => vec![own],
            None => self.projects.iter().map(|row| row.line).collect(),
        };
        let is_goal = |line: &Line| line.target.is_some_and(|target| !target.is_limit);
        lines.into_iter().filter(is_goal).collect()
    }
}

/// `getTargets($metaClass, $relation)`: the targets by the ids of the entities.
fn targets(
    database: &RequestDatabase,
    class: &str,
    relation: &str,
) -> Result<BTreeMap<i64, Target>, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    let names = PhpArray::list([TARGET_FIELD, KIND_FIELD].map(Value::from));
    builder
        .select(vec![format!("IDENTITY(m.{relation}) AS id").into()])?
        .add_select(vec!["m.name AS name".into(), "m.value AS value".into()])?
        .from(class, "m", None)?
        .r#where(vec!["m.name IN (:names)".into()])?
        .set_parameter("names", names, None);
    let mut seconds = BTreeMap::new();
    let mut limits = Vec::new();
    for row in Row::all(&builder)? {
        let id = row.number("id");
        if row.text("name") == TARGET_FIELD {
            seconds.insert(id, row.number("value"));
        } else if row.text("value") == AT_MOST {
            limits.push(id);
        }
    }
    let targets = seconds.into_iter().filter(|(_, seconds)| *seconds > 0);
    let targets = targets.map(|(id, seconds)| {
        let is_limit = limits.contains(&id);
        (id, Target { seconds, is_limit })
    });
    Ok(targets.collect())
}

/// `getTrackedSeconds($user, $begin, $end)`: the time by the ids of the
/// projects. A record that runs counts until now.
fn tracked(
    database: &RequestDatabase,
    user: i64,
    begin: &DateTimeImmutable,
    end: &DateTimeImmutable,
) -> Result<BTreeMap<i64, i64>, Thrown> {
    let query = |value: &str, condition: &str| {
        let mut builder = database.manager()?.create_query_builder();
        builder
            .select(vec!["IDENTITY(t.project) AS project".into(), value.into()])?
            .from(TIMESHEET, "t", None)?
            .r#where(vec!["t.user = :user".into()])?
            .and_where(vec!["t.begin BETWEEN :begin AND :end".into()])?
            .and_where(vec![condition.into()])?
            .set_parameter("user", user, None)
            .set_parameter("begin", in_utc(begin)?, None)
            .set_parameter("end", in_utc(end)?, None);
        Ok::<_, Thrown>(builder)
    };
    let mut done = query("SUM(t.duration) AS duration", "t.end IS NOT NULL")?;
    done.group_by(&["t.project"])?;
    let rows = Row::all(&done)?.into_iter();
    let rows = rows.map(|row| (row.number("project"), row.number("duration")));
    let mut seconds: BTreeMap<_, _> = rows.collect();
    let now = DateTimeImmutable::now().get_timestamp();
    let now = now.min(end.get_timestamp());
    for row in Row::all(&query("t.begin AS begin", "t.end IS NULL")?)? {
        if let Some(begin) = date_of(&row.field("begin")) {
            let running = (now - begin.get_timestamp()).max(0);
            *seconds.entry(row.number("project")).or_default() += running;
        }
    }
    Ok(seconds)
}

/// The names in the order of the language of the user, or of `en_US_POSIX` in the console.
struct Names(Option<Collator>);

impl Names {
    fn new() -> Self {
        Self(Collator::new("").ok())
    }

    fn compare(&self, one: &str, other: &str) -> std::cmp::Ordering {
        let collator = self.0.as_ref();
        collator.map_or_else(|| one.cmp(other), |names| names.compare(one, other))
    }
}

impl Summary {
    /// `calculate($user, $begin, $end)`.
    pub(crate) fn load(
        database: &RequestDatabase,
        user: i64,
        begin: &DateTimeImmutable,
        end: &DateTimeImmutable,
    ) -> Result<Self, Thrown> {
        let of_projects = targets(database, PROJECT_META, "project")?;
        let of_customers = targets(database, CUSTOMER_META, "customer")?;
        let actual = tracked(database, user, begin, end)?;
        let manager = database.manager()?;
        let mut ids: Vec<_> = of_projects.keys().chain(actual.keys()).copied().collect();
        ids.sort_unstable();
        ids.dedup();
        let projects = find_by_ids(manager, PROJECT, &ids, &[])?;
        let ids: Vec<_> = of_customers.keys().copied().collect();
        let is_visible = |entity: &Object| Ok::<_, Thrown>(read(entity, "visible")?.is_truthy());

        let mut buckets: Vec<(i64, Bucket)> = Vec::new();
        let mut times: Vec<(i64, CustomerTime)> = Vec::new();
        for customer in find_by_ids(manager, CUSTOMER, &ids, &[])? {
            if is_visible(&customer)? {
                let id = id(&customer)?;
                let bucket = Bucket {
                    target: of_customers.get(&id).copied(),
                    customer: Named::new(customer)?,
                    projects: Vec::new(),
                };
                buckets.push((id, bucket));
            }
        }
        for project in projects {
            let Some(customer) = related(&project, "customer")? else {
                continue;
            };
            let customer_id = id(&customer)?;
            let project_id = id(&project)?;
            let is_shown = is_visible(&project)? && is_visible(&customer)?;
            let target = of_projects.get(&project_id).filter(|_| is_shown);
            let line = Line {
                target: target.copied(),
                actual: actual.get(&project_id).copied().unwrap_or_default(),
            };
            let known = times.iter_mut().find(|(id, _)| *id == customer_id);
            if let Some((_, time)) = known {
                time.actual += line.actual;
            } else {
                let time = CustomerTime {
                    customer: Named::new(customer.clone())?,
                    actual: line.actual,
                };
                times.push((customer_id, time));
            }
            let row = ProjectLine {
                project: Named::new(project)?,
                line,
            };
            let known = buckets.iter_mut().find(|(id, _)| *id == customer_id);
            if let Some((_, bucket)) = known {
                bucket.projects.push(row);
            } else {
                let bucket = Bucket {
                    customer: Named::new(customer)?,
                    target: None,
                    projects: vec![row],
                };
                buckets.push((customer_id, bucket));
            }
        }
        let buckets = buckets.into_iter().map(|(_, bucket)| bucket);
        let times = times.into_iter().map(|(_, time)| time);
        let times = times.filter(|time| time.actual > 0).collect();
        let tracked = actual.values().sum();
        Ok(Self::new(buckets, times, tracked))
    }

    fn new(
        buckets: impl Iterator<Item = Bucket>,
        mut by_customer: Vec<CustomerTime>,
        tracked: i64,
    ) -> Self {
        let names = Names::new();
        let mut groups = Vec::new();
        let mut untargeted = Vec::new();
        let mut goals = Vec::new();
        for bucket in buckets {
            goals.extend(bucket.goals());
            let line = bucket.target.map_or_else(
                || bucket.sum(),
                |target| Line {
                    target: Some(target),
                    actual: bucket.actual(),
                },
            );
            let has_own_target = bucket.target.is_some();
            let mut rows = Vec::new();
            for row in bucket.projects {
                // The time of the others counts for the target of the customer.
                if row.line.target.is_some() || (row.line.actual > 0 && has_own_target) {
                    rows.push(row);
                } else if row.line.actual > 0 {
                    untargeted.push(Untargeted {
                        customer: bucket.customer.name.clone(),
                        actual: row.line.actual,
                        project: row.project,
                    });
                }
            }
            if has_own_target || !rows.is_empty() {
                // The projects with a target are first.
                rows.sort_by(|one, other| {
                    let has_none = |row: &ProjectLine| row.line.target.is_none();
                    let order = has_none(one).cmp(&has_none(other));
                    order.then_with(|| names.compare(&one.project.name, &other.project.name))
                });
                groups.push(Group {
                    customer: bucket.customer,
                    line,
                    has_own_target,
                    rows,
                });
            }
        }
        groups.sort_by(|one, other| names.compare(&one.customer.name, &other.customer.name));
        untargeted.sort_by(|one, other| {
            let order = names.compare(&one.customer, &other.customer);
            order.then_with(|| names.compare(&one.project.name, &other.project.name))
        });
        by_customer.sort_by(|one, other| {
            let order = Reverse(one.actual).cmp(&Reverse(other.actual));
            order.then_with(|| names.compare(&one.customer.name, &other.customer.name))
        });
        let seconds = goals.iter().filter_map(|line| line.target);
        let total = Line {
            target: Some(Target {
                seconds: seconds.map(|target| target.seconds).sum(),
                is_limit: false,
            }),
            actual: goals.iter().map(|line| line.actual).sum(),
        };
        Self {
            groups,
            total: (!goals.is_empty()).then_some(total),
            untargeted,
            by_customer,
            tracked,
        }
    }

    /// The time of the projects without a target.
    pub(crate) fn untargeted(&self) -> i64 {
        self.untargeted.iter().map(|row| row.actual).sum()
    }

    /// The array for the template.
    pub(crate) fn value(&self) -> PhpArray {
        let groups = self.groups.iter().map(|group| {
            let rows = group.rows.iter().map(|row| {
                let row = php_array!["project" => row.project.value(), "line" => row.line.value()];
                row.into()
            });
            let group = php_array![
                "customer" => group.customer.value(),
                "line" => group.line.value(),
                "own_target" => group.has_own_target,
                "rows" => PhpArray::list(rows),
            ];
            group.into()
        });
        let untargeted = self.untargeted.iter().map(|row| {
            let row = php_array!["project" => row.project.value(), "actual" => row.actual];
            row.into()
        });
        let customers = self.by_customer.iter().map(|row| {
            let row = php_array!["customer" => row.customer.value(), "actual" => row.actual];
            row.into()
        });
        php_array![
            "groups" => PhpArray::list(groups),
            "total" => optional(self.total.map(Line::value)),
            "untargeted" => PhpArray::list(untargeted),
            "untargeted_actual" => self.untargeted(),
            "by_customer" => PhpArray::list(customers),
            "tracked_total" => self.tracked,
        ]
    }
}
