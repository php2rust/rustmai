//! `src/Reporting/ReportingService.php`: the reports.

pub mod customer_projects;
pub mod project;
pub mod project_details;
pub mod statistic;
pub mod user;

use std::cmp::Reverse;

use php2rs_compatibility_tools::value::{PhpArray, php_array};

use crate::plugin::plugins;

/// A report, and the permissions that it needs. A permission with a subject is
/// for all entities of a kind.
#[derive(Debug, Clone, Copy)]
pub struct Report {
    /// The name of the page, which must have no other parameters than the
    /// language.
    pub route: &'static str,
    /// A translation key.
    pub label: &'static str,
    pub icon: &'static str,
    pub domain: &'static str,
    pub permissions: &'static [(&'static str, Option<&'static str>)],
}

const fn report(
    route: &'static str,
    icon: &'static str,
    permissions: &'static [(&'static str, Option<&'static str>)],
) -> Report {
    Report {
        route,
        label: route,
        icon,
        domain: "reporting",
        permissions,
    }
}

const USER: &[(&str, Option<&str>)] = &[("report:user", None)];
const USERS: &[(&str, Option<&str>)] = &[("report:other", None)];
const PROJECT_DETAILS: &[(&str, Option<&str>)] =
    &[("report:project", None), ("details", Some("project"))];
const PROJECTS: &[(&str, Option<&str>)] =
    &[("report:project", None), ("budget_any", Some("project"))];
const CUSTOMERS: &[(&str, Option<&str>)] = &[("report:customer", None), ("report:other", None)];

/// The reports of Kimai.
const REPORTS: [Report; 11] = [
    report("report_user_week", "user", USER),
    report("report_user_month", "user", USER),
    report("report_user_year", "user", USER),
    report("report_weekly_users", "users", USERS),
    report("report_monthly_users", "users", USERS),
    report("report_yearly_users", "users", USERS),
    report("report_project_details", "project", PROJECT_DETAILS),
    report("report_project_view", "project", PROJECTS),
    report("report_project_daterange", "project", PROJECTS),
    Report {
        label: "report_inactive_project",
        ..report("report_project_inactive", "project", PROJECTS)
    },
    report("report_customer_monthly_projects", "customer", CUSTOMERS),
];

/// `getAvailableReports($user)`: the reports for the template, also those of the
/// plugins, for which `is_granted` gives the permission.
///
/// # Errors
///
/// What `is_granted` reports.
pub fn available<E>(
    is_granted: impl Fn(&str, Option<&str>) -> Result<bool, E>,
) -> Result<PhpArray, E> {
    let mut available: Vec<Report> = Vec::new();
    let mut listeners: Vec<_> = plugins().iter().collect();
    listeners.sort_by_key(|plugin| Reverse(plugin.reports_priority()));
    let added = listeners.iter().flat_map(|plugin| plugin.reports());
    for report in REPORTS.iter().chain(added) {
        let mut is_available = true;
        for (permission, subject) in report.permissions {
            is_available = is_available && is_granted(permission, *subject)?;
        }
        if is_available {
            available.push(*report);
        }
    }
    for plugin in plugins() {
        plugin.change_reports(&mut available);
    }
    let available = available.iter().map(|report| {
        let values = php_array![
            "route" => report.route,
            "label" => report.label,
            "reportIcon" => report.icon,
            "translationDomain" => report.domain,
        ];
        values.into()
    });
    Ok(PhpArray::list(available))
}
