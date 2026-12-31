//! `Model/SummaryReport.php`: the numbers, the charts and the rankings of the
//! summary.

use kimai_rs::doctrine::entity::text;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::intl_format::Number;
use php2rs_compatibility_tools::value::ops::{compare, to_int};
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpObject, Thrown, Value, php_array};

use crate::entries::{Entry, Filter, Part};
use crate::text::{NOTHING, duration, hours, number, percent};

const PALETTE: [&str; 25] = [
    "#206bc4", "#2fb344", "#f76707", "#ae3ec9", "#d63939", "#17a2b8", "#f59f00", "#4263eb",
    "#0ca678", "#e8590c", "#d6336c", "#74b816", "#1098ad", "#7048e8", "#fab005", "#495057",
    "#3bc9db", "#ff922b", "#94d82d", "#cc5de8", "#5c7cfa", "#20c997", "#fd7e14", "#868e96",
    "#a61e4d",
];
const DAY_COLOR: &str = PALETTE[0];
const BILLABLE_COLOR: &str = PALETTE[1];
const OTHERS_COLOR: &str = "#adb5bd";
/// The methods that have arguments, and `isEmpty()`.
const METHODS: [&str; 5] = [
    "isEmpty",
    "getRanking",
    "getChart",
    "getBillableChart",
    "getWeekdayChart",
];

/// The seconds of a customer, a project, a user or an activity.
#[derive(Debug, Clone)]
struct Sum {
    id: i64,
    name: String,
    duration: i64,
}

fn add(sums: &mut Vec<Sum>, id: i64, name: String, duration: i64) {
    if let Some(sum) = sums.iter_mut().find(|sum| sum.id == id) {
        sum.duration += duration;
    } else {
        sums.push(Sum { id, name, duration });
    }
}

/// `SummaryReport`. The rankings have the largest number first.
#[derive(Debug)]
pub(crate) struct Report {
    locale: String,
    /// The calendar days of the period.
    days: i64,
    entries: usize,
    duration: i64,
    billable: i64,
    customers: Vec<Sum>,
    projects: Vec<Sum>,
    users: Vec<Sum>,
    activities: Vec<Sum>,
    /// The seconds from Monday to Sunday.
    weekdays: [i64; 7],
}

impl Report {
    pub(crate) fn new(locale: &str, filter: &Filter, entries: &[Entry]) -> Result<Self, Thrown> {
        let days = filter.from.diff(&filter.to);
        let days = days.map_err(|error| thrown(&error))?.days + 1;
        let mut report = Self {
            locale: locale.to_owned(),
            days: days.max(1),
            entries: entries.len(),
            duration: 0,
            billable: 0,
            customers: Vec::new(),
            projects: Vec::new(),
            users: Vec::new(),
            activities: Vec::new(),
            weekdays: [0; 7],
        };
        for entry in entries {
            let time = entry.duration;
            report.duration += time;
            if entry.billable {
                report.billable += time;
            }
            let project = Part {
                id: entry.project.id,
                name: entry.project_label(),
            };
            for (sums, part) in [
                (&mut report.customers, entry.customer.clone()),
                (&mut report.projects, project),
                (&mut report.users, entry.user.clone()),
                (&mut report.activities, entry.activity.clone()),
            ] {
                add(sums, part.id, part.name, time);
            }
            let day = to_int(&entry.date.format("N").into());
            if let Some(sum) = usize::try_from(day - 1)
                .ok()
                .and_then(|day| report.weekdays.get_mut(day))
            {
                *sum += time;
            }
        }
        for sums in [
            &mut report.customers,
            &mut report.projects,
            &mut report.users,
            &mut report.activities,
        ] {
            sums.sort_by(|a, b| {
                let names = compare(&a.name.as_str().into(), &b.name.as_str().into());
                b.duration.cmp(&a.duration).then(names)
            });
        }
        Ok(report)
    }

    /// `ranking($group)`.
    fn ranking(&self, group: &str) -> &[Sum] {
        match group {
            "customer" => &self.customers,
            "project" => &self.projects,
            "user" => &self.users,
            "activity" => &self.activities,
            _ => &[],
        }
    }

    /// `getKpis()`: the texts of the numbers by the names of their labels.
    #[expect(
        clippy::cast_precision_loss,
        reason = "PHP also divides the numbers as floats"
    )]
    fn numbers(&self) -> Result<PhpArray, Thrown> {
        let locale = &self.locale;
        let users = self.users.len();
        let largest = self.customers.first().map_or(0, |sum| sum.duration);
        let entries = i64::try_from(self.entries).unwrap_or(i64::MAX);
        let per_user = if users == 0 {
            NOTHING.to_owned()
        } else {
            let entries = Number::Float(self.entries as f64 / users as f64);
            number(locale, entries, 1)?
        };
        Ok(php_array![
            "management_reports.summary.kpi.hours" => duration(self.duration),
            "management_reports.summary.kpi.billable_percent" => percent(locale, self.billable, self.duration)?,
            "management_reports.summary.kpi.hours_per_day" => duration(self.duration / self.days),
            "management_reports.summary.kpi.entries" => number(locale, Number::Int(entries), 0)?,
            "management_reports.summary.kpi.active_users" => users.to_string(),
            "management_reports.summary.kpi.active_customers" => self.customers.len().to_string(),
            "management_reports.summary.kpi.active_projects" => self.projects.len().to_string(),
            "management_reports.summary.kpi.used_activities" => self.activities.len().to_string(),
            "management_reports.summary.kpi.entries_per_user" => per_user,
            "management_reports.summary.kpi.top_customer_share" => percent(locale, largest, self.duration)?,
        ])
    }

    /// `getRanking($group)`: the rows of a table.
    fn table(&self, group: &str) -> Result<PhpArray, Thrown> {
        let row = |sum: &Sum| {
            Ok(php_array![
                "name" => sum.name.as_str(),
                "duration" => duration(sum.duration),
                "hours" => hours(sum.duration),
                "percent" => percent(&self.locale, sum.duration, self.duration)?,
            ])
        };
        let rows: Result<Vec<_>, Thrown> = self.ranking(group).iter().map(row).collect();
        Ok(PhpArray::list(rows?.into_iter().map(Value::from)))
    }

    /// `getChart($group, $topN, $othersLabel)`: one slice has all that is
    /// behind the first ones.
    fn chart(&self, group: &str, top: Option<usize>, others: &str) -> PhpArray {
        let sums = self.ranking(group);
        let (first, rest) = sums.split_at(top.unwrap_or(sums.len()).min(sums.len()));
        let colors = PALETTE.iter().cycle();
        let first = first.iter().zip(colors);
        let mut slices: Vec<_> = first
            .map(|(sum, color)| (sum.name.as_str(), sum.duration, *color))
            .collect();
        if !rest.is_empty() {
            let time = rest.iter().map(|sum| sum.duration).sum();
            slices.push((others, time, OTHERS_COLOR));
        }
        chart(&slices)
    }

    /// The methods that the template calls with arguments.
    fn call(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let word = |at: usize| arguments.get(at).and_then(text).unwrap_or_default();
        Some(Ok(match name {
            "isEmpty" => (self.entries == 0).into(),
            "getRanking" => return Some(self.table(&word(0)).map(Value::from)),
            "getChart" => {
                let top = arguments.get(1).filter(|top| !top.is_null());
                let top = top.map(|top| usize::try_from(to_int(top)).unwrap_or_default());
                self.chart(&word(0), top, &word(2)).into()
            }
            "getBillableChart" => {
                let rest = self.duration - self.billable;
                let slices = [
                    (word(0), self.billable, BILLABLE_COLOR),
                    (word(1), rest, OTHERS_COLOR),
                ];
                chart(&slices).into()
            }
            "getWeekdayChart" => {
                let names = arguments.first().and_then(Value::as_array);
                let day = |(number, time): (i64, &i64)| {
                    let name = names.and_then(|names| names.get(&Key::Int(number)));
                    let name = name.and_then(text).unwrap_or_else(|| number.to_string());
                    (name, *time, DAY_COLOR)
                };
                let slices: Vec<_> = (1..).zip(&self.weekdays).map(day).collect();
                chart(&slices).into()
            }
            _ => return None,
        }))
    }
}

/// `chart($rows)`: the names, the seconds and the colors for a diagram.
fn chart<T: AsRef<str>>(slices: &[(T, i64, &str)]) -> PhpArray {
    let labels = slices.iter().map(|(name, ..)| Value::from(name.as_ref()));
    let data = slices.iter().map(|(name, time, color)| {
        Value::from(php_array![
            "value" => hours(*time),
            "label" => format!("{} h", duration(*time)),
            "name" => name.as_ref(),
            "color" => *color,
        ])
    });
    php_array!["labels" => PhpArray::list(labels), "data" => PhpArray::list(data)]
}

/// The getters without arguments.
const GETTERS: [&str; 5] = [
    "getKpis",
    "getDurationFormatted",
    "getBillableFormatted",
    "getNonBillableFormatted",
    "getTopCustomerName",
];

impl PhpObject for Report {
    fn class(&self) -> &'static str {
        "KimaiPlugin\\ManagementReportsBundle\\Model\\SummaryReport"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        let names = GETTERS.iter().chain(&METHODS);
        names.map(|&name| name.to_owned()).collect()
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let time = |seconds| Some(Ok(duration(seconds).into()));
        match name {
            "getKpis" => Some(self.numbers().map(Value::from)),
            "getDurationFormatted" => time(self.duration),
            "getBillableFormatted" => time(self.billable),
            "getNonBillableFormatted" => time(self.duration - self.billable),
            "getTopCustomerName" => {
                let name = self.customers.first().map(|sum| sum.name.as_str());
                Some(Ok(name.map_or(Value::Null, Value::from)))
            }
            _ => self.call(name, arguments),
        }
    }
}
