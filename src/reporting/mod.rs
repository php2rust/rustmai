//! `src/Reporting/ReportingService.php`: the reports.

pub mod customer_projects;
pub mod project;
pub mod project_details;
pub mod statistic;
pub mod user;

use php2rs_compatibility_tools::value::{PhpArray, php_array};

/// A report, and the permissions that it needs. A permission with a subject is
/// for all entities of a kind.
struct Report {
    route: &'static str,
    label: &'static str,
    icon: &'static str,
    permissions: &'static [(&'static str, Option<&'static str>)],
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

/// The reports of Kimai. A report of a plugin is one more entry.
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

/// `getAvailableReports($user)`: the reports for the template, for which
/// `is_granted` gives the permission.
///
/// # Errors
///
/// What `is_granted` reports.
pub fn available<E>(
    is_granted: impl Fn(&str, Option<&str>) -> Result<bool, E>,
) -> Result<PhpArray, E> {
    let mut available = Vec::new();
    for report in &REPORTS {
        let mut is_available = true;
        for (permission, subject) in report.permissions {
            is_available = is_available && is_granted(permission, *subject)?;
        }
        if is_available {
            let values = php_array![
                "route" => report.route,
                "label" => report.label,
                "reportIcon" => report.icon,
                "translationDomain" => "reporting",
            ];
            available.push(values.into());
        }
    }
    Ok(PhpArray::list(available))
}
