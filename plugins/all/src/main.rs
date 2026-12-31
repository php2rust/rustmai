//! The application with the plugins of this repository. The environment
//! variable `RUSTMAI_PLUGINS` has the names of those that are active, with
//! commas between them: `RUSTMAI_PLUGINS=custom-css,fail2ban`. A name is that
//! of the directory in `plugins/`.

use std::env;
use std::error::Error;

use kimai_rs::plugin::Plugin;

const VARIABLE: &str = "RUSTMAI_PLUGINS";

/// The plugin with a name.
fn plugin(name: &str) -> Option<Box<dyn Plugin>> {
    Some(match name {
        "activity-icon" => Box::new(activity_icon::CustomFields),
        "api-user-permissions" => Box::new(api_user_permissions::ApiUserPermissions),
        "auto-profile" => Box::new(auto_profile::AutoProfile),
        "custom-css" => Box::new(custom_css::CustomCSS),
        "custom-fields" => Box::new(custom_fields::CustomFields),
        "deduction-time" => Box::new(deduction_time::DeductionTime),
        "fail2ban" => Box::new(fail2ban::Fail2Ban),
        "favourite-timesheet-api" => Box::new(favourite_timesheet_api::FavouriteTimesheetApi),
        "invoice-format-fixation" => Box::new(invoice_format_fixation::InvoiceFormatFixation),
        "lockdown-per-user" => Box::new(lockdown_per_user::LockdownPerUser),
        "recalculate-rates" => Box::new(recalculate_rates::RecalculateRates),
        "security-headers" => Box::new(security_headers::KimaiSecurity),
        "timesheet-category" => Box::new(timesheet_category::TimesheetCategory),
        "user-preference" => Box::new(user_preference::UserPreference),
        "weekend-tracking" => Box::new(weekend_tracking::WeekendTracking),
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
