//! `Toolbox/SettingsTool.php` and `Enumeration/ConfigEnum.php`.

use std::collections::HashMap;

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use php2rs_compatibility_tools::value::{PhpArray, Thrown};

pub(crate) const LINK_URL: &str = "approval.meta_field_email_link_url";
pub(crate) const FREE_DAYS_CUSTOMER: &str = "approval.customer_for_free_days";
pub(crate) const WORKFLOW_START: &str = "approval.workflow_start";
pub(crate) const OVERTIME: &str = "approval.overtime_ny";
pub(crate) const BREAK_CHECKS: &str = "approval.breakchecks_ny";
pub(crate) const INCLUDE_ADMIN: &str = "approval.include_admin_ny";
pub(crate) const SELF_APPROVE: &str = "approval.teamlead_selfapprove_ny";
pub(crate) const MAIL_SUBMITTED: &str = "approval.mail_submitted_ny";
pub(crate) const MAIL_ACTION: &str = "approval.mail_action_ny";
pub(crate) const EXPECTED_DURATION: &str = "approval.expected_duration_ny";
pub(crate) const HIDE_APPROVED: &str = "approval.hide_approved_ny";

/// The stored settings of the plugin.
#[derive(Debug)]
pub(crate) struct Settings(HashMap<String, Option<String>>);

impl Settings {
    pub(crate) fn load(database: &RequestDatabase) -> Result<Self, Thrown> {
        let sql = "SELECT name, value FROM kimai2_configuration WHERE name LIKE 'approval.%'";
        let rows = database.rows(sql, &PhpArray::new())?;
        let rows = rows.iter().filter_map(|row| {
            let mut values = row.values();
            Some((text(values.next()?)?, text(values.next()?)))
        });
        Ok(Self(rows.collect()))
    }

    /// `isInConfiguration($key)`.
    pub(crate) fn has(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    /// `getConfiguration($key)`.
    pub(crate) fn text(&self, key: &str) -> &str {
        self.text_or(key, "")
    }

    fn text_or<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        self.0
            .get(key)
            .and_then(Option::as_deref)
            .unwrap_or(default)
    }

    /// `getBooleanConfiguration($key, $default)`.
    pub(crate) fn is_on(&self, key: &str, default: bool) -> bool {
        self.text_or(key, if default { "1" } else { "0" }) == "1"
    }

    /// `FormTool::isChecked($key)`: the setting is not empty.
    pub(crate) fn is_filled(&self, key: &str) -> bool {
        !["", "0"].contains(&self.text(key))
    }

    /// `isOvertimeCheckActive()`.
    pub(crate) fn shows_overtime(&self) -> bool {
        self.text_or(OVERTIME, "1") != "0"
    }
}
