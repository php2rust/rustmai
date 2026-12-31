//! The mapping of `src/Entity/*.php` for Doctrine: the properties of each
//! class with their `#[ORM\...]` attributes. The indexes are not here,
//! because nothing in this application makes the tables.

mod access_token;
mod configuration;
mod customer;
mod details;
mod export_template;
mod invoice;
pub mod meta;
pub mod property;
mod role;
mod team;
mod timesheet;
mod user;

use std::sync::{Arc, Once};

use php2rs_doctrine_orm::mapping::driver::attribute_driver::Paths;
use php2rs_doctrine_orm::mapping::register_orm_classes;
use php2rs_doctrine_persistence::mapping::driver::ClassNames;
use symfony_doctrine_bridge::entity_classes;

use crate::plugin::plugin_entities;

/// `App\Entity\User`.
pub const USER: &str = "App\\Entity\\User";
/// `App\Entity\UserPreference`.
pub const USER_PREFERENCE: &str = "App\\Entity\\UserPreference";
/// `App\Entity\Timesheet`.
pub const TIMESHEET: &str = "App\\Entity\\Timesheet";
/// `App\Entity\TimesheetMeta`.
pub const TIMESHEET_META: &str = "App\\Entity\\TimesheetMeta";
/// `App\Entity\Tag`.
pub const TAG: &str = "App\\Entity\\Tag";
/// `App\Entity\Customer`.
pub const CUSTOMER: &str = "App\\Entity\\Customer";
/// `App\Entity\CustomerMeta`.
pub const CUSTOMER_META: &str = "App\\Entity\\CustomerMeta";
/// `App\Entity\CustomerComment`.
pub const CUSTOMER_COMMENT: &str = "App\\Entity\\CustomerComment";
/// `App\Entity\CustomerRate`.
pub const CUSTOMER_RATE: &str = "App\\Entity\\CustomerRate";
/// `App\Entity\Project`.
pub const PROJECT: &str = "App\\Entity\\Project";
/// `App\Entity\ProjectMeta`.
pub const PROJECT_META: &str = "App\\Entity\\ProjectMeta";
/// `App\Entity\ProjectComment`.
pub const PROJECT_COMMENT: &str = "App\\Entity\\ProjectComment";
/// `App\Entity\ProjectRate`.
pub const PROJECT_RATE: &str = "App\\Entity\\ProjectRate";
/// `App\Entity\Activity`.
pub const ACTIVITY: &str = "App\\Entity\\Activity";
/// `App\Entity\ActivityMeta`.
pub const ACTIVITY_META: &str = "App\\Entity\\ActivityMeta";
/// `App\Entity\ActivityRate`.
pub const ACTIVITY_RATE: &str = "App\\Entity\\ActivityRate";
/// `App\Entity\Team`.
pub const TEAM: &str = "App\\Entity\\Team";
/// `App\Entity\TeamMember`.
pub const TEAM_MEMBER: &str = "App\\Entity\\TeamMember";

/// `App\Entity\Invoice`.
pub const INVOICE: &str = "App\\Entity\\Invoice";
/// `App\Entity\InvoiceMeta`.
pub const INVOICE_META: &str = "App\\Entity\\InvoiceMeta";
/// `App\Entity\InvoiceTemplate`.
pub const INVOICE_TEMPLATE: &str = "App\\Entity\\InvoiceTemplate";
/// `App\Entity\InvoiceTemplateMeta`.
pub const INVOICE_TEMPLATE_META: &str = "App\\Entity\\InvoiceTemplateMeta";

/// `App\Entity\Role`.
pub const ROLE: &str = "App\\Entity\\Role";
/// `App\Entity\RolePermission`.
pub const ROLE_PERMISSION: &str = "App\\Entity\\RolePermission";

/// `App\Entity\AccessToken`.
pub const ACCESS_TOKEN: &str = "App\\Entity\\AccessToken";

/// `App\Entity\Configuration`.
pub const CONFIGURATION: &str = "App\\Entity\\Configuration";
/// `ExportTemplate::class`.
pub const EXPORT_TEMPLATE: &str = "App\\Entity\\ExportTemplate";

/// The mapped classes.
const CLASSES: [&str; 27] = [
    USER,
    USER_PREFERENCE,
    TIMESHEET,
    TIMESHEET_META,
    TAG,
    CUSTOMER,
    CUSTOMER_META,
    CUSTOMER_COMMENT,
    CUSTOMER_RATE,
    PROJECT,
    PROJECT_META,
    PROJECT_COMMENT,
    PROJECT_RATE,
    ACTIVITY,
    ACTIVITY_META,
    ACTIVITY_RATE,
    TEAM,
    TEAM_MEMBER,
    INVOICE,
    INVOICE_META,
    INVOICE_TEMPLATE,
    INVOICE_TEMPLATE_META,
    ROLE,
    ROLE_PERMISSION,
    ACCESS_TOKEN,
    CONFIGURATION,
    EXPORT_TEMPLATE,
];

/// The classes of the application and those of the plugins.
fn classes() -> impl Iterator<Item = &'static str> {
    let plugins = plugin_entities().map(|entity| entity.class);
    CLASSES.into_iter().chain(plugins)
}

/// Declares the entities, one time for the process.
pub fn register() {
    static DECLARED: Once = Once::new();
    DECLARED.call_once(|| {
        register_orm_classes();
        user::declare();
        team::declare();
        invoice::declare();
        customer::declare();
        timesheet::declare();
        role::declare();
        access_token::declare();
        configuration::declare();
        export_template::declare();
        for entity in plugin_entities() {
            (entity.mapping)();
        }
    });
}

/// Declares the entities for the validator, the property accessor and the
/// forms. The bodies of the methods must have their registration.
pub fn declare_for_symfony() {
    static DECLARED: Once = Once::new();
    DECLARED.call_once(|| {
        for class in classes() {
            entity_classes::declare(class);
        }
    });
}

/// The classes, in place of the directory `src/Entity`.
pub fn paths() -> Paths {
    Paths::Locator(Arc::new(ClassNames::new(classes())))
}
