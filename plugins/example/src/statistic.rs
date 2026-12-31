//! `EventSubscriber/StatisticSubscriber.php`: a report, and amounts for the
//! statistics.

use std::collections::BTreeMap;

use kimai_rs::budget::Statistic;
use kimai_rs::reporting::Report;
use php2rs_compatibility_tools::value::ops::to_float;

use crate::controller::ROUTE;

pub(crate) const REPORTS: [Report; 1] = [Report {
    route: ROUTE,
    label: "example.title",
    icon: "activity",
    domain: "messages",
    permissions: &[],
}];

/// The seconds of the longest record in the reports.
pub(crate) const LONGEST: i64 = 28800;

/// Amounts for the boxes of the dashboard.
pub(crate) fn revenue(is_all_time: bool, user: Option<i64>) -> Vec<(String, f64)> {
    let euro = match user {
        Some(user) => to_float(&(user * 10).into()),
        None if is_all_time => 100.0,
        None => 12.5,
    };
    let mut amounts = vec![("EUR".to_owned(), euro)];
    if user.is_none() {
        amounts.push(("CHF".to_owned(), 1.0));
    }
    amounts
}

/// Adds something to the sums of each entity.
pub(crate) fn add(statistics: &mut BTreeMap<i64, Statistic>) {
    for (id, statistic) in statistics {
        let amount = to_float(&(*id).into());
        statistic.rate += amount;
        statistic.rate_billable += amount;
        statistic.internal_rate += amount / 2.0;
        statistic.duration += id * 60;
        statistic.duration_billable += id * 60;
        statistic.counter += 1;
    }
}
