//! `Service/SummaryBuilder.php`: the totals, the groups and the chart of some
//! work.

use std::collections::HashMap;

use kimai_rs::color::for_text;
use kimai_rs::date_time_factory::{end_of_day, modify, start_of_month};
use kimai_rs::format::date_formatter;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};

use crate::colors::{self, OTHER};
use crate::period::{DAY, Days};
use crate::work::{Named, Row};

/// The most days for which the chart also names the days of the week.
const MOST_WEEKDAYS: i64 = 7;
const MOST_SERIES: usize = 8;
const MOST_DESCRIPTIONS: usize = 50;

/// What a group of the summary stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Grouping {
    Project,
    Customer,
    Activity,
    User,
}

impl Grouping {
    pub(crate) const ALL: [Self; 4] = [Self::Project, Self::Customer, Self::Activity, Self::User];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Customer => "customer",
            Self::Activity => "activity",
            Self::User => "user",
        }
    }

    /// `setGroupBy($groupBy)`.
    pub(crate) fn of(name: &str) -> Self {
        let found = Self::ALL
            .into_iter()
            .find(|grouping| grouping.name() == name);
        found.unwrap_or(Self::Project)
    }

    /// `getGroupKey($row, $groupBy)`.
    fn key(self, row: &Row) -> String {
        let (letter, Named { id, .. }) = match self {
            Self::Project => ('p', &row.project),
            Self::Customer => ('c', &row.customer),
            Self::Activity => ('a', &row.activity),
            Self::User => ('u', &row.user),
        };
        format!("{letter}{id}")
    }
}

/// The work with the same description.
#[derive(Debug, Clone, Default)]
struct Description {
    text: String,
    is_hidden: bool,
    /// The number of descriptions that this one stands for.
    more: i64,
    duration: i64,
    rate: f64,
}

impl Description {
    fn value(&self) -> Value {
        php_array![
            "text" => self.text.as_str(),
            "hidden" => self.is_hidden,
            "more" => self.more,
            "duration" => self.duration,
            "rate" => self.rate,
        ]
        .into()
    }
}

/// The work of a project, a customer, an activity or a user.
#[derive(Debug, Clone)]
struct Group {
    key: String,
    name: String,
    subtitle: String,
    color: [String; 2],
    duration: i64,
    billable_duration: i64,
    rate: f64,
    per_bucket: Vec<i64>,
    descriptions: Vec<Description>,
    /// The positions of the descriptions by their texts. That of the hidden
    /// ones has no text.
    known: HashMap<Option<String>, usize>,
}

impl Group {
    /// `createGroup($row, $groupBy, $bucketCount)`.
    fn new(row: &Row, grouping: Grouping, buckets: usize) -> Self {
        let (named, subtitle) = match grouping {
            Grouping::Project => (&row.project, row.customer.name.clone()),
            Grouping::Customer => (&row.customer, String::new()),
            Grouping::Activity => (&row.activity, String::new()),
            Grouping::User => (&row.user, String::new()),
        };
        let color = if grouping == Grouping::Project && named.color.is_empty() {
            row.customer.color.as_str()
        } else {
            named.color.as_str()
        };
        let color = if color.is_empty() {
            for_text(&named.name)
        } else {
            color
        };
        Self {
            key: grouping.key(row),
            name: named.name.clone(),
            subtitle,
            color: [color.to_owned(), String::new()],
            duration: 0,
            billable_duration: 0,
            rate: 0.0,
            per_bucket: vec![0; buckets],
            descriptions: Vec::new(),
            known: HashMap::new(),
        }
    }

    fn add(&mut self, row: &Row, bucket: Option<usize>) {
        self.duration += row.duration;
        self.billable_duration += row.billable_duration;
        self.rate += row.rate;
        if let Some(bucket) = bucket {
            self.per_bucket[bucket] += row.duration;
        }
        let key = (!row.is_hidden).then(|| row.description.clone());
        let descriptions = &mut self.descriptions;
        let index = *self.known.entry(key).or_insert_with(|| {
            descriptions.push(Description {
                text: row.description.clone(),
                is_hidden: row.is_hidden,
                ..Description::default()
            });
            descriptions.len() - 1
        });
        descriptions[index].duration += row.duration;
        descriptions[index].rate += row.rate;
    }

    /// Sorts the descriptions, and keeps the longest ones
    /// (`limitDescriptions($descriptions)`).
    fn finish(&mut self) {
        let descriptions = &mut self.descriptions;
        descriptions.sort_by_key(|description| -description.duration);
        if descriptions.len() > MOST_DESCRIPTIONS {
            let rest = descriptions.split_off(MOST_DESCRIPTIONS - 1);
            descriptions.push(Description {
                more: i64::try_from(rest.len()).unwrap_or(i64::MAX),
                duration: rest.iter().map(|description| description.duration).sum(),
                rate: rest.iter().map(|description| description.rate).sum(),
                ..Description::default()
            });
        }
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "The seconds of a report are far below 2^53"
    )]
    fn value(&self, total: i64) -> Value {
        let percent = if total > 0 {
            self.duration as f64 / total as f64 * 100.0
        } else {
            0.0
        };
        php_array![
            "key" => self.key.as_str(),
            "name" => self.name.as_str(),
            "subtitle" => self.subtitle.as_str(),
            "color" => self.color[0].as_str(),
            "colorDark" => self.color[1].as_str(),
            "duration" => self.duration,
            "billableDuration" => self.billable_duration,
            "rate" => self.rate,
            "percent" => percent,
            "perBucket" => integers(&self.per_bucket),
            "descriptions" => PhpArray::list(self.descriptions.iter().map(Description::value)),
        ]
        .into()
    }

    /// The group in the chart.
    fn series(&self) -> Value {
        php_array![
            "name" => self.name.as_str(),
            "other" => false,
            "keys" => php_array![self.key.as_str()],
            "color" => self.color[0].as_str(),
            "colorDark" => self.color[1].as_str(),
            "duration" => self.duration,
            "perBucket" => integers(&self.per_bucket),
        ]
        .into()
    }
}

fn integers(values: &[i64]) -> PhpArray {
    PhpArray::list(values.iter().copied().map(Value::Int))
}

/// `createChartSeries($groups, $bucketCount)`: the chart has one part for the
/// small groups, if there are many.
fn series(groups: &[Group], buckets: usize) -> PhpArray {
    let kept = if groups.len() <= MOST_SERIES {
        groups.len()
    } else {
        MOST_SERIES - 1
    };
    let (shown, rest) = groups.split_at(kept);
    let mut series: Vec<_> = shown.iter().map(Group::series).collect();
    let duration: i64 = rest.iter().map(|group| group.duration).sum();
    if duration > 0 {
        let mut per_bucket = vec![0; buckets];
        for group in rest {
            for (all, one) in per_bucket.iter_mut().zip(&group.per_bucket) {
                *all += one;
            }
        }
        let keys = rest.iter().map(|group| Value::from(group.key.as_str()));
        let other = php_array![
            "name" => "",
            "other" => true,
            "keys" => PhpArray::list(keys),
            "color" => OTHER[0],
            "colorDark" => OTHER[1],
            "duration" => duration,
            "perBucket" => integers(&per_bucket),
        ];
        series.push(other.into());
    }
    PhpArray::list(series)
}

/// A day or a month of the chart.
struct Bucket {
    key: String,
    label: String,
    duration: i64,
}

/// `createBuckets($begin, $end, $granularity, $locale)`.
fn buckets(days: &Days, is_per_month: bool, locale: &str) -> Result<Vec<Bucket>, Thrown> {
    let (first, step, format) = if is_per_month {
        (start_of_month(&days.begin)?, "+1 month", "Y-m")
    } else {
        (days.begin.clone(), "+1 day", DAY)
    };
    let pattern = if is_per_month {
        "LLL yyyy"
    } else if days.count()? <= MOST_WEEKDAYS {
        "EEE d MMM"
    } else {
        "d MMM"
    };
    let zone = first.get_timezone().get_name();
    let formatter = date_formatter(locale, &zone, pattern)?;
    let label = |date: &DateTimeImmutable| {
        let label = formatter.format_datetime(date);
        label.map_err(|error| Thrown::new("IntlException", error.to_string(), 0))
    };
    let last = end_of_day(&days.end)?;
    let mut buckets = Vec::new();
    let mut date = first;
    while date < last {
        buckets.push(Bucket {
            key: date.format(format),
            label: label(&date)?,
            duration: 0,
        });
        date = modify(&date, step)?;
    }
    Ok(buckets)
}

/// `build($rows, $begin, $end, $groupBy, $locale)`.
pub(crate) fn build(
    rows: &[Row],
    days: &Days,
    grouping: Grouping,
    locale: &str,
) -> Result<PhpArray, Thrown> {
    let is_per_month = days.is_per_month()?;
    let mut buckets = buckets(days, is_per_month, locale)?;
    let positions = buckets.iter().enumerate();
    let positions: HashMap<_, _> = positions
        .map(|(index, bucket)| (bucket.key.clone(), index))
        .collect();
    let mut groups: Vec<Group> = Vec::new();
    let mut known: HashMap<String, usize> = HashMap::new();
    let (mut duration, mut billable_duration, mut rate) = (0, 0, 0.0);
    // `Y-m-d` or `Y-m`.
    let key_length = if is_per_month { 7 } else { 10 };
    for row in rows {
        let key = row.day.get(..key_length).unwrap_or_default();
        let bucket = positions.get(key).copied();
        if let Some(bucket) = bucket {
            buckets[bucket].duration += row.duration;
        }
        let count = buckets.len();
        let index = *known.entry(grouping.key(row)).or_insert_with(|| {
            groups.push(Group::new(row, grouping, count));
            groups.len() - 1
        });
        groups[index].add(row, bucket);
        duration += row.duration;
        billable_duration += row.billable_duration;
        rate += row.rate;
    }
    groups.iter_mut().for_each(Group::finish);
    groups.sort_by_key(|group| -group.duration);
    let colors = colors::assign(groups.iter().map(|group| group.color[0].as_str()));
    for (group, color) in groups.iter_mut().zip(colors) {
        group.color = color;
    }
    let list = buckets.iter().map(|bucket| {
        let bucket = php_array![
            "key" => bucket.key.as_str(),
            "label" => bucket.label.as_str(),
            "duration" => bucket.duration,
        ];
        bucket.into()
    });
    Ok(php_array![
        "granularity" => if is_per_month { "month" } else { "day" },
        "totals" => php_array![
            "duration" => duration,
            "billableDuration" => billable_duration,
            "rate" => rate,
        ],
        "buckets" => PhpArray::list(list),
        "groups" => PhpArray::list(groups.iter().map(|group| group.value(duration))),
        "chartSeries" => series(&groups, buckets.len()),
    ])
}
