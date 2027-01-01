//! `Service/SessionStore.php`: the plans that a user can apply, and the
//! changes that the user can take back for 15 minutes.

use kimai_rs::error::throwable;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::url::bin2hex;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::session::session_interface::SessionInterface;
use symfony_http_kernel::exception::Throwable;

const PLANS: &str = "farbfaecher.plans";
const UNDO: &str = "farbfaecher.undo";
const MAX_PLANS: usize = 5;
const UNDO_SECONDS: i64 = 900;

/// A plan that the user can apply.
pub(crate) struct StoredPlan {
    /// The new colors, by the keys of the entities.
    pub(crate) colors: Vec<(String, String)>,
    pub(crate) label: String,
}

/// `SessionStore`.
pub(crate) struct Store<'a>(pub(crate) &'a RequestHandle);

fn text(value: &Value) -> String {
    let text = value.to_php_string().unwrap_or_default();
    text.to_string_lossy().into_owned()
}

fn field<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    value.as_array()?.get(&Key::from(name))
}

impl Store<'_> {
    fn with<T>(
        &self,
        action: impl FnOnce(&dyn SessionInterface) -> symfony_http_foundation::exception::Result<T>,
    ) -> Result<T, Throwable> {
        let session = self.0.with_mut(Request::get_session).map_err(throwable)?;
        action(&*session).map_err(throwable)
    }

    fn get(&self, name: &str) -> Result<PhpArray, Throwable> {
        let stored = self.with(|session| session.get(name, Value::Null))?;
        Ok(stored.as_array().cloned().unwrap_or_default())
    }

    fn set(&self, name: &str, value: PhpArray) -> Result<(), Throwable> {
        self.with(|session| session.set(name, value.into()))
    }

    /// `savePlan($colors, $label)`: the name of the plan.
    pub(crate) fn save_plan(&self, colors: PhpArray, label: &str) -> Result<String, Throwable> {
        let random = bin2hex(&random_bytes(6).map_err(throwable)?);
        let name = String::from_utf8_lossy(&random).into_owned();
        let mut plans = self.get(PLANS)?;
        let plan = php_array!["colors" => colors, "label" => label];
        plans.insert(Key::from(name.as_str()), plan.into());
        let old = plans.len().saturating_sub(MAX_PLANS);
        let plans = plans.iter().skip(old);
        let plans = plans.map(|(name, plan)| (name.clone(), plan.clone()));
        self.set(PLANS, plans.collect())?;
        Ok(name)
    }

    /// `getPlan($id)`.
    pub(crate) fn plan(&self, name: &str) -> Result<Option<StoredPlan>, Throwable> {
        let plans = self.get(PLANS)?;
        Ok(plans.get(&Key::from(name)).map(|plan| {
            let colors = field(plan, "colors").and_then(Value::as_array);
            let colors = colors.into_iter().flat_map(PhpArray::iter);
            let colors = colors.map(|(key, color)| (text(&key.clone().into()), text(color)));
            StoredPlan {
                colors: colors.collect(),
                label: field(plan, "label").map_or_default(text),
            }
        }))
    }

    /// `forgetPlan($id)`.
    pub(crate) fn forget_plan(&self, name: &str) -> Result<(), Throwable> {
        self.forget(PLANS, name)
    }

    fn forget(&self, list: &str, name: &str) -> Result<(), Throwable> {
        let mut entries = self.get(list)?;
        entries.remove(&Key::from(name));
        self.set(list, entries)
    }

    fn is_open(entry: &Value) -> bool {
        let limit = DateTimeImmutable::now().get_timestamp() - UNDO_SECONDS;
        field(entry, "at").map_or(0, to_int) > limit
    }

    /// `allowUndo($backupId, $userId)`.
    pub(crate) fn allow_undo(&self, backup: &str, user: i64) -> Result<(), Throwable> {
        let entries = self.get(UNDO)?;
        let entries = entries.iter().filter(|(_, entry)| Self::is_open(entry));
        let entries = entries.map(|(name, entry)| (name.clone(), entry.clone()));
        let mut entries: PhpArray = entries.collect();
        let entry = php_array!["user" => user, "at" => DateTimeImmutable::now().get_timestamp()];
        entries.insert(Key::from(backup), entry.into());
        self.set(UNDO, entries)
    }

    /// `canUndo($backupId, $userId)`.
    pub(crate) fn can_undo(&self, backup: &str, user: i64) -> Result<bool, Throwable> {
        let entries = self.get(UNDO)?;
        let entry = entries.get(&Key::from(backup));
        Ok(entry.is_some_and(|entry| {
            field(entry, "user").map(to_int) == Some(user) && Self::is_open(entry)
        }))
    }

    /// `forgetUndo($backupId)`.
    pub(crate) fn forget_undo(&self, backup: &str) -> Result<(), Throwable> {
        self.forget(UNDO, backup)
    }
}
