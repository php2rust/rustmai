//! The mapping of `src/Entity/*.php` for Doctrine: the properties of each
//! class with their `#[ORM\...]` attributes. The indexes are not here,
//! because nothing in this application makes the tables.

mod customer;
mod meta;
mod property;
mod team;
mod timesheet;
mod user;

use std::sync::{Arc, Once};

use php2rs_compatibility_tools::value::reflection::{
    ClassInfo, MethodInfo, ParameterInfo, PropertyInfo, Visibility,
};
use php2rs_doctrine_orm::mapping::driver::attribute_driver::Paths;
use php2rs_doctrine_orm::mapping::register_orm_classes;
use php2rs_doctrine_orm::object::EntityObject;
use php2rs_doctrine_persistence::mapping::driver::ClassNames;
use php2rs_doctrine_persistence::php_reflection::class_info;
use symfony_type_info::class_table;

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
/// `App\Entity\Project`.
pub const PROJECT: &str = "App\\Entity\\Project";
/// `App\Entity\ProjectMeta`.
pub const PROJECT_META: &str = "App\\Entity\\ProjectMeta";
/// `App\Entity\Activity`.
pub const ACTIVITY: &str = "App\\Entity\\Activity";
/// `App\Entity\ActivityMeta`.
pub const ACTIVITY_META: &str = "App\\Entity\\ActivityMeta";
/// `App\Entity\Team`.
pub const TEAM: &str = "App\\Entity\\Team";
/// `App\Entity\TeamMember`.
pub const TEAM_MEMBER: &str = "App\\Entity\\TeamMember";

/// The mapped classes.
const CLASSES: [&str; 13] = [
    USER,
    USER_PREFERENCE,
    TIMESHEET,
    TIMESHEET_META,
    TAG,
    CUSTOMER,
    CUSTOMER_META,
    PROJECT,
    PROJECT_META,
    ACTIVITY,
    ACTIVITY_META,
    TEAM,
    TEAM_MEMBER,
];

/// Declares the entities, one time for the process.
pub fn register() {
    static DECLARED: Once = Once::new();
    DECLARED.call_once(|| {
        register_orm_classes();
        user::declare();
        team::declare();
        customer::declare();
        timesheet::declare();
    });
}

/// Declares the entities for the components of Symfony, which have their own
/// table of classes. The bodies of the methods must have their registration.
pub fn declare_for_symfony() {
    static DECLARED: Once = Once::new();
    DECLARED.call_once(|| {
        // The user of the session has the class name of the entity too, but
        // it is another object, with other methods.
        let classes = CLASSES.into_iter().filter(|class| *class != USER);
        let classes = classes.filter_map(described);
        for class in classes {
            // A form checks that the option `data_class` names a class.
            symfony_form::php::declare_class(&class.name);
            class_table::declare_class(class);
        }
    });
}

/// An entity as Symfony looks at it: the validator reads the properties, the
/// property accessor the methods.
fn described(class: &str) -> Option<ClassInfo> {
    let entity = class_info(class)?;
    let mut info = ClassInfo::new(class);
    let properties = entity.properties().iter();
    info.properties = properties
        .map(|property| PropertyInfo::new(property.name()).visibility(Visibility::Private))
        .collect();
    let methods = EntityObject::object(class)?.methods();
    info.methods = methods.iter().map(|name| described_method(name)).collect();
    Some(info)
}

/// A method. The registration has no parameters, but the property accessor
/// asks for the one of a setter.
fn described_method(name: &str) -> MethodInfo {
    let method = MethodInfo::new(name);
    let is_mutator = ["set", "add", "remove"].iter().any(|p| name.starts_with(p));
    if is_mutator {
        method.parameter(ParameterInfo::new("value"))
    } else {
        method
    }
}

/// The classes, in place of the directory `src/Entity`.
pub fn paths() -> Paths {
    Paths::Locator(Arc::new(ClassNames::new(CLASSES)))
}
