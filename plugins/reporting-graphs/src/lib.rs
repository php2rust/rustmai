//! A port of [`ReportingGraphsBundle`](https://github.com/FaliseDotCom/kimai-reporting-graphs-bundle).
//!
//! Reports about a quarter and about any period, a summary with charts, charts
//! above the reports about one user, and two boxes for the dashboard.

mod assets;
mod charts;
mod colors;
mod form;
mod hours;
mod period;
mod routes;
mod summary;
mod summary_page;
mod user_report;
mod users_report;
mod widgets;
mod work;

use std::sync::Arc;

use kimai_rs::date_time_factory::{end_of_day, start_of_day};
use kimai_rs::doctrine::getters::project_date;
use kimai_rs::error::{exception, throwable};
use kimai_rs::form::FormContext;
use kimai_rs::form::date_range::DateRange;
use kimai_rs::plugin::{Metadata, PageView, Place, Plugin, PublicFile};
use kimai_rs::reporting::Report;
use kimai_rs::repository::project_report::Period;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::Messages;
use kimai_rs::widget::{Context, Widget};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_extension_interface::FormTypeExtensionRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::period::{DATE_RANGE, DAY};
use crate::routes::{
    SUMMARY, USER_MONTH, USER_PERIOD, USER_QUARTER, USER_YEAR, USERS_MONTH, USERS_QUARTER,
};

kimai_rs::plugin_files!();
kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The messages of the plugin.
const DOMAIN: &str = "reporting_graphs";
/// Who can see the reports about the own work, and those about other users.
const SEE_OWN: &str = "report:user";
const SEE_OTHERS: &str = "report:other";

static REPORTS: [Report; 4] = [
    Report {
        route: USER_QUARTER,
        label: "quarter.report_user",
        icon: "user",
        domain: DOMAIN,
        permissions: &[(SEE_OWN, None)],
    },
    Report {
        route: USER_PERIOD,
        label: "period.report_user",
        icon: "user",
        domain: DOMAIN,
        permissions: &[(SEE_OWN, None)],
    },
    Report {
        route: USERS_QUARTER,
        label: "quarter.report_users",
        icon: "users",
        domain: DOMAIN,
        permissions: &[(SEE_OWN, None), (SEE_OTHERS, None)],
    },
    Report {
        route: SUMMARY,
        label: "summary.title",
        icon: "fas fa-chart-pie",
        domain: DOMAIN,
        permissions: &[(SEE_OWN, None)],
    },
];

/// `PLACE_AFTER`: a report of the plugin and the one before it.
const PLACES: [(&str, &str); 3] = [
    (USER_QUARTER, USER_MONTH),
    (USERS_QUARTER, USERS_MONTH),
    (USER_PERIOD, USER_YEAR),
];

/// The plugin.
pub struct ReportingGraphs;

impl Plugin for ReportingGraphs {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "ReportingGraphsBundle",
            name: "Reporting extras",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        let mut classes = vec![
            assets::class(services),
            summary_page::class(services),
            users_report::class(services),
        ];
        classes.extend(user_report::classes(services));
        classes
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn files(&self) -> &'static [PublicFile] {
        FILES
    }

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        form::types(context)
    }

    fn form_extensions(&self, _: &Arc<FormContext>) -> Vec<FormTypeExtensionRef> {
        vec![Arc::new(form::ProjectPeriod)]
    }

    fn form_themes(&self) -> &'static [&'static str] {
        &["@ReportingGraphs/project_period_theme.html.twig"]
    }

    fn widgets(&self) -> Vec<Arc<dyn Widget>> {
        vec![
            Arc::new(widgets::HoursOverview),
            Arc::new(widgets::WorkingTime),
        ]
    }

    /// `onController($event)`: the boxes with hours lead to a report.
    fn widget_options(&self, context: &Context<'_>, id: &str) -> Result<PhpArray, Thrown> {
        let Some((permission, route)) = charts::report_of_box(id) else {
            return Ok(PhpArray::new());
        };
        let Some(services) = context.database.services() else {
            return Ok(PhpArray::new());
        };
        let granted = services.is_granted(permission);
        Ok(if granted.map_err(|error| exception(&error))? {
            php_array!["route" => route]
        } else {
            PhpArray::new()
        })
    }

    fn reports(&self) -> &'static [Report] {
        &REPORTS
    }

    /// `placeAddedReports($event)`.
    fn change_reports(&self, reports: &mut Vec<Report>) {
        for (route, after) in PLACES {
            let find = |reports: &[Report], name| {
                let mut reports = reports.iter();
                reports.position(|report| report.route == name)
            };
            if find(reports, after).is_none() {
                continue;
            }
            if let Some(index) = find(reports, route) {
                let report = reports.remove(index);
                let place = find(reports, after).map_or(reports.len(), |index| index + 1);
                reports.insert(place, report);
            }
        }
    }

    /// `onPostSubmit($event)`: the period that the user sent, or that of the
    /// project.
    fn project_period(
        &self,
        services: &Services,
        form: &FormRef,
        project: &Value,
    ) -> Result<Option<Period>, Throwable> {
        let field = form.get(DATE_RANGE).map_err(throwable)?;
        if !field.is_submitted() {
            let mut range = DateRange::default();
            if let Value::Object(entity) = project {
                let date = |name| project_date(entity, name).map(|date| date_of(&date));
                let begin = date("start").map_err(throwable)?;
                let end = date("end").map_err(throwable)?;
                if begin.is_some() && end.is_some() && services.is_granted_on("details", project)? {
                    // `setBegin()` and `setEnd()` of the range.
                    let begin = begin.as_ref().map(start_of_day).transpose();
                    let end = end.as_ref().map(end_of_day).transpose();
                    range = DateRange {
                        begin: begin.map_err(throwable)?,
                        end: end.map_err(throwable)?,
                    };
                }
            }
            let range = Value::new_object(range);
            field.set_data(range).map_err(throwable)?;
        }
        let range = DateRange::of(&field.get_data().map_err(throwable)?).unwrap_or_default();
        let day = |date: Option<_>| date.map(|date: DateTimeImmutable| date.format(DAY));
        let period = Period {
            first: day(range.begin),
            last: day(range.end),
        };
        Ok(Some(period).filter(|period| period.first.is_some() || period.last.is_some()))
    }

    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        match place {
            Place::ContentStart => charts::content(page),
            _ => Ok(String::new()),
        }
    }
}
