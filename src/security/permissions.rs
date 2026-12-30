//! `src/Security/RolePermissionManager.php`: which role has which
//! permission.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use serde_json::Value as Json;
use symfony_security_core::user::UserInterface as _;

use crate::doctrine::RequestDatabase;
use crate::json::{self, Document};
use crate::repository::query::Viewer;
use crate::user::{ROLE_SUPER_ADMIN, User};

/// `%kimai.permissions%` and `%kimai.permission_names%`, which Kimai builds
/// from the sets and maps of `kimai.yaml`.
static CONFIGURED: Document =
    LazyLock::new(|| json::object(include_str!("../../config/permissions.json")));

/// `RolePermissionManager::SUPER_ADMIN_PERMISSIONS`: nobody can take these
/// from a super administrator.
pub const SUPER_ADMIN_PERMISSIONS: [&str; 3] = ["view_all_data", "role_permissions", "view_user"];

/// A part of the configuration as names.
fn names(list: &Json) -> HashSet<String> {
    let names = list.as_array().into_iter().flatten();
    names.filter_map(Json::as_str).map(str::to_owned).collect()
}

/// The names of all permissions.
static NAMES: LazyLock<HashSet<String>> = LazyLock::new(|| {
    let configured = CONFIGURED.as_ref().ok();
    configured
        .and_then(|document| document.get("names"))
        .map_or_default(names)
});

/// The permissions of each role.
#[derive(Debug, Clone)]
pub struct RolePermissions {
    roles: HashMap<String, HashSet<String>>,
}

impl RolePermissions {
    /// The configured permissions, changed by the stored rows (`role`,
    /// `permission` and `allowed`).
    ///
    /// # Errors
    ///
    /// The configuration is not valid.
    pub fn new(stored: &[PhpArray]) -> Result<Self, String> {
        let configured = CONFIGURED.as_ref().map_err(Clone::clone)?;
        let roles = configured.get("roles").and_then(Json::as_object);
        let mut roles: HashMap<String, HashSet<String>> = roles
            .ok_or("config/permissions.json has no roles")?
            .iter()
            .map(|(role, list)| (role.clone(), names(list)))
            .collect();
        for row in stored {
            let text = |name: &str| {
                let value = row.get(&Key::from(name))?.to_php_string()?;
                Some(value.to_string_lossy().into_owned())
            };
            let permissions = roles.entry(text("role").unwrap_or_default()).or_default();
            let permission = text("permission").unwrap_or_default();
            if row.get(&Key::from("allowed")).is_some_and(Value::is_truthy) {
                permissions.insert(permission);
            } else {
                permissions.remove(&permission);
            }
        }
        roles
            .entry(ROLE_SUPER_ADMIN.to_owned())
            .or_default()
            .extend(SUPER_ADMIN_PERMISSIONS.map(str::to_owned));
        Ok(Self { roles })
    }

    /// `hasPermission($role, $permission)`.
    pub fn has(&self, role: &str, permission: &str) -> bool {
        self.roles
            .get(&role.to_uppercase())
            .is_some_and(|permissions| permissions.contains(permission))
    }
}

/// `getPermissions()`: the names of all permissions, in the order of the
/// alphabet.
pub fn all() -> Vec<&'static str> {
    let mut names: Vec<_> = NAMES.iter().map(String::as_str).collect();
    names.sort_unstable();
    names
}

/// `isRegisteredPermission($permission)`.
pub fn is_registered(permission: &str) -> bool {
    NAMES.contains(permission)
}

/// The permissions of one request. It reads the stored rows when a
/// permission is first needed.
pub struct RolePermissionManager {
    database: Arc<RequestDatabase>,
    permissions: OnceLock<Result<RolePermissions, Thrown>>,
    /// The user whose teams were read.
    viewer: Mutex<Option<Arc<Viewer>>>,
}

impl RolePermissionManager {
    /// The manager for the database of a request.
    pub const fn new(database: Arc<RequestDatabase>) -> Self {
        Self {
            database,
            permissions: OnceLock::new(),
            viewer: Mutex::new(None),
        }
    }

    fn load(&self) -> Result<RolePermissions, Thrown> {
        let stored = self.database.rows(
            "SELECT r.name AS role, rp.permission, rp.allowed \
             FROM kimai2_roles_permissions rp LEFT JOIN kimai2_roles r ON r.id = rp.role_id",
            &PhpArray::default(),
        )?;
        RolePermissions::new(&stored).map_err(|message| Thrown::new("RuntimeException", message, 0))
    }

    /// The permissions of all roles.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn permissions(&self) -> Result<&RolePermissions, Thrown> {
        let permissions = self.permissions.get_or_init(|| self.load());
        permissions.as_ref().map_err(Thrown::clone)
    }

    /// `hasRolePermission($user, $permission)`.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn has(&self, user: &User, permission: &str) -> Result<bool, Thrown> {
        let permissions = self.permissions()?;
        Ok(user
            .get_roles()
            .iter()
            .any(|role| permissions.has(role, permission)))
    }

    /// `checkUserAccess($subject, $user, $onlyEnabled)`: the access to an
    /// account, which is stricter than that to a time record.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn can_access(
        &self,
        subject: &User,
        user: &User,
        needs_enabled: bool,
    ) -> Result<bool, Thrown> {
        if subject.id() == user.id() {
            return Ok(true);
        }
        let viewer = self.viewer(user)?;
        if viewer.sees_all_data {
            return Ok(true);
        }
        if needs_enabled && !subject.is_enabled()
            || subject.is_system_account() && !user.is_system_account()
        {
            return Ok(false);
        }
        if viewer.leads(subject.id()) {
            return Ok(true);
        }
        // With this rule, the teams are optional for a small company.
        if (user.is_teamlead() || user.is_admin()) && subject.has_only_default_role() {
            return Ok(self.viewer_of(subject)?.teams.is_empty());
        }
        Ok(false)
    }

    /// Reads the teams of the user again when they are needed. Call it after a
    /// team of the user is stored.
    pub fn forget_viewer(&self) {
        *self.viewer.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Reads another user with the teams, and `canSeeAllData()`.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn viewer_of(&self, user: &User) -> Result<Viewer, Thrown> {
        let sees_all_data = user.is_super_admin() || self.has(user, "view_all_data")?;
        Viewer::load(&self.database, user.id(), sees_all_data)
    }

    /// The signed-in user with the teams, and `canSeeAllData()`. They are read
    /// only one time.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn viewer(&self, user: &User) -> Result<Arc<Viewer>, Thrown> {
        let mut known = self.viewer.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(viewer) = known.as_ref().filter(|viewer| viewer.id == user.id()) {
            return Ok(Arc::clone(viewer));
        }
        let viewer = Arc::new(self.viewer_of(user)?);
        *known = Some(Arc::clone(&viewer));
        Ok(viewer)
    }
}
