//! The application with the plugins of this repository. The environment
//! variable `RUSTMAI_PLUGINS` has the names of those that are active, with
//! commas between them: `RUSTMAI_PLUGINS=custom-css,fail2ban`. A name is that
//! of the directory in `plugins/`.

use std::env;
use std::error::Error;

use kimai_rs::plugin::Plugin;

const VARIABLE: &str = "RUSTMAI_PLUGINS";

/// The plugin with a name.
#[expect(clippy::too_many_lines, reason = "one arm for each plugin")]
fn plugin(name: &str) -> Option<Box<dyn Plugin>> {
    Some(match name {
        "aak-saml" => Box::new(aak_saml::AakSaml),
        "abrechnung" => Box::new(abrechnung::Abrechnung),
        "absences" => Box::new(absences::Absences),
        "activity-icon" => Box::new(activity_icon::CustomFields),
        "ai-assistant" => Box::new(ai_assistant::AiAssistant),
        "api-jwt" => Box::new(api_jwt::ApiJwt),
        "api-user-permissions" => Box::new(api_user_permissions::ApiUserPermissions),
        "app-push" => Box::new(app_push::AppPush),
        "approval" => Box::new(approval::Approval),
        "archive-timesheets-command" => {
            Box::new(archive_timesheets_command::ArchiveTimesheetsCommand)
        }
        "asyntai-chatbot" => Box::new(asyntai_chatbot::AsyntaiChatbot),
        "auto-profile" => Box::new(auto_profile::AutoProfile),
        "auto-refresh" => Box::new(auto_refresh::AutoRefresh),
        "automatic-breaks" => Box::new(automatic_breaks::AutomaticBreaks),
        "caldav-sync" => Box::new(caldav_sync::CalDavSync),
        "client-report" => Box::new(client_report::ClientReport),
        "compact-week-report" => Box::new(compact_week_report::CompactWeek),
        "contracts" => Box::new(contracts::Contracts),
        "custom-css" => Box::new(custom_css::CustomCSS),
        "custom-fields" => Box::new(custom_fields::CustomFields),
        "customer-domains" => Box::new(customer_domains::CustomerDomains),
        "customer-groups" => Box::new(customer_groups::CustomerGroups),
        "customer-portal" => Box::new(customer_portal::CustomerPortal),
        "dash-news" => Box::new(dash_news::DashNews),
        "deduction-time" => Box::new(deduction_time::DeductionTime),
        "description-suggestions" => Box::new(description_suggestions::DescriptionSuggestions),
        "dompdf-renderer" => Box::new(dompdf_renderer::DompdfRenderer),
        "drehzettel" => Box::new(drehzettel::Drehzettel),
        "duration-rounding" => Box::new(duration_rounding::GlorpenDuration),
        "easy-backup" => Box::new(easy_backup::EasyBackup),
        "expenses" => Box::new(expenses::Expenses),
        "fail2ban" => Box::new(fail2ban::Fail2Ban),
        "farbfaecher" => Box::new(farbfaecher::Farbfaecher),
        "favourite-timesheet-api" => Box::new(favourite_timesheet_api::FavouriteTimesheetApi),
        "forecast-import" => Box::new(forecast_import::ForecastImport),
        "fortnox" => Box::new(fortnox::Fortnox),
        "gitlab" => Box::new(gitlab::GitLab),
        "google-calendar" => Box::new(google_calendar::GoogleCalendar),
        "grades-reviews" => Box::new(grades_reviews::GradesReviews),
        "guidelines" => Box::new(guidelines::Guidelines),
        "happiness" => Box::new(happiness::Happiness),
        "holiday" => Box::new(holiday::Holiday),
        "host-timezone" => Box::new(host_timezone::HostTimezone),
        "inline-edit" => Box::new(inline_edit::InlineTimesheetEdit),
        "invoice-email" => Box::new(invoice_email::InvoiceEmail),
        "invoice-emailer" => Box::new(invoice_emailer::InvoiceEmailer),
        "invoice-format-fixation" => Box::new(invoice_format_fixation::InvoiceFormatFixation),
        "kanban" => Box::new(kanban::Kanban),
        "lockdown-per-user" => Box::new(lockdown_per_user::LockdownPerUser),
        "login-alerts" => Box::new(login_alerts::LoginAlerts),
        "loopback-auth" => Box::new(loopback_auth::LoopbackAuth),
        "management-reports" => Box::new(management_reports::ManagementReports),
        "mcp-oauth" => Box::new(mcp_oauth::Mcp),
        "mcp-server" => Box::new(mcp_server::Mcp),
        "missing-hours" => Box::new(missing_hours::MissingHours),
        "mobile-gps" => Box::new(mobile_gps::KimaiMobileGPSInfo),
        "odt-templates" => Box::new(odt_templates::OdtTemplates),
        "oidc" => Box::new(oidc::Oidc),
        "period-insert" => Box::new(period_insert::PeriodInsert),
        "personal-calendar-pref" => Box::new(personal_calendar_pref::PersonalCalendarPref),
        "personal-tasks" => Box::new(personal_tasks::PersonalTasks),
        "planner" => Box::new(planner::Planner),
        "pomodoro" => Box::new(pomodoro::Pomodoro),
        "project-context-report" => Box::new(project_context_report::ProjectContextReport),
        "quick-restart" => Box::new(quick_restart::QuickRestart),
        "quick-timer-bar" => Box::new(quick_timer_bar::QuickTimerBar),
        "recalculate-rates" => Box::new(recalculate_rates::RecalculateRates),
        "recurring-timesheet" => Box::new(recurring_timesheet::RecurringTimesheet),
        "remote-work" => Box::new(remote_work::RemoteWork),
        "reporting-graphs" => Box::new(reporting_graphs::ReportingGraphs),
        "resizable-columns" => Box::new(resizable_columns::ResizableColumns),
        "revenue" => Box::new(revenue::Revenue),
        "running-balance" => Box::new(running_balance::RunningBalance),
        "security-headers" => Box::new(security_headers::KimaiSecurity),
        "simple-accounting" => Box::new(simple_accounting::SimpleAccounting),
        "slovak" => Box::new(slovak::Slovakia),
        "small-business-rule" => Box::new(small_business_rule::SmallBusinessRule),
        "statistics" => Box::new(statistics::Statistics),
        "stripe-connector" => Box::new(stripe_connector::KimaiStripeConnector),
        "support-hours" => Box::new(support_hours::SupportHours),
        "swiss-qr" => Box::new(swiss_qr::SwissQr),
        "switch-user" => Box::new(switch_user::SwitchUser),
        "timer-notes" => Box::new(timer_notes::TimerNotes),
        "timer-seconds" => Box::new(timer_seconds::TimerSeconds),
        "timesheet-category" => Box::new(timesheet_category::TimesheetCategory),
        "timesheet-renderer" => Box::new(timesheet_renderer::Codality),
        "user-activity-report" => Box::new(user_activity_report::UserActivityReport),
        "user-preference" => Box::new(user_preference::UserPreference),
        "weekend-tracking" => Box::new(weekend_tracking::WeekendTracking),
        "weekly-overview" => Box::new(weekly_overview::WeeklyOverview),
        "weekly-planning" => Box::new(weekly_planning::WeeklyPlanning),
        "weekly-targets" => Box::new(weekly_targets::WeeklyTargets),
        "whatsapp-reminders" => Box::new(whatsapp_reminders::WhatsappReminders),
        "working-time-lock" => Box::new(working_time_lock::WorkingTimeLock),
        "working-time-span" => Box::new(working_time_span::WorkingTimeSpan),
        "ws-timesheet" => Box::new(ws_timesheet::WsTimesheet),
        _ => return None,
    })
}

/// The plugins of a list with commas.
fn selected(names: &str) -> Result<Vec<Box<dyn Plugin>>, String> {
    let names = names.split(',').map(str::trim);
    names
        .filter(|name| !name.is_empty())
        .map(|name| {
            plugin(name).ok_or_else(|| format!("{VARIABLE}: there is no plugin \"{name}\""))
        })
        .collect()
}

fn main() -> Result<(), Box<dyn Error>> {
    let names = env::var(VARIABLE).unwrap_or_default();
    kimai_rs::program::run(selected(&names)?)
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::selected;

    #[rstest]
    #[case::none("", &[])]
    #[case::two(" fail2ban, custom-css,", &["Fail2BanBundle", "CustomCSSBundle"])]
    fn selects_plugins(#[case] names: &str, #[case] expected: &[&str]) {
        let plugins = selected(names).unwrap_or_default();
        let ids: Vec<_> = plugins.iter().map(|plugin| plugin.metadata().id).collect();
        assert_eq!(ids, expected);
    }

    #[rstest]
    fn refuses_a_wrong_name() {
        assert!(selected("fail2ban,wrong").is_err());
    }
}
