//! The validator of the forms and the entities: `src/Validator` of the
//! original.

mod access_token;
mod activity;
mod budget;
mod customer;
mod details;
pub mod export_template;
pub mod hex_color;
pub mod invoice;
pub mod meta_field;
pub mod password;
mod project;
pub mod quick_entry;
pub mod role;
pub mod setting;
mod tag;
mod team;
pub mod timesheet;
pub mod timesheet_multi_update;
mod user;

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use symfony_doctrine_bridge::validator::constraints::unique_entity::UniqueEntity;
use symfony_doctrine_bridge::validator::constraints::unique_entity_validator::UniqueEntityValidator;
use symfony_security_core::authentication::token::storage::TokenStorageInterface;
use symfony_security_core::authorization::{
    AuthorizationChecker, AuthorizationCheckerInterface as _,
};
use symfony_security_core::validator::constraints::{UserPassword, UserPasswordValidator};
use symfony_translation_contracts::TranslatorInterface;
use symfony_validator::constraint::{ConstraintBase, Target, Targets};
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::constraint_validator_factory::ConstraintValidatorFactory;
use symfony_validator::constraint_violation_list::ConstraintViolationList;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::abstract_comparison::ComparisonOptions;
use symfony_validator::constraints::comparisons::GreaterThanOrEqual;
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::constraints::timezone::{Timezone, TimezoneOptions};
use symfony_validator::constraints::url::{Url, UrlOptions};
use symfony_validator::constraints::valid::Valid;
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error;
use symfony_validator::groups::Groups;
use symfony_validator::mapping::class_metadata::ClassMetadata;
use symfony_validator::mapping::loader::LoaderInterface;
use symfony_validator::validator::ValidatorInterface as _;
use symfony_validator::validator::recursive_validator::RecursiveValidator;
use symfony_validator::validator_builder::ValidatorBuilder;

use self::timesheet_multi_update::{TimesheetMultiUpdate, TimesheetMultiUpdateValidator};
use crate::configuration::SystemConfiguration;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::id_of;
use crate::doctrine::mapping::{
    ACCESS_TOKEN, ACTIVITY, ACTIVITY_RATE, CUSTOMER, CUSTOMER_COMMENT, CUSTOMER_RATE,
    EXPORT_TEMPLATE, INVOICE, INVOICE_TEMPLATE, PROJECT, PROJECT_COMMENT, PROJECT_RATE, ROLE, TAG,
    TEAM, TEAM_MEMBER, TIMESHEET, USER,
};
use crate::doctrine::registry::Registry;
use crate::own_field::{self, FieldContext};
use crate::plugin::{plugin_entities, plugins};
use crate::repository::query::Viewer;
use crate::security::password_hashers;
use crate::user::User;

/// The translation domain of the messages.
pub const DOMAIN: &str = "validators";

/// What the rules use.
pub struct RuleContext {
    pub configuration: SystemConfiguration,
    pub database: Arc<RequestDatabase>,
    pub checker: Arc<AuthorizationChecker>,
    /// `security.token_storage`.
    pub tokens: Arc<dyn TokenStorageInterface>,
    /// The user who is signed in.
    pub user: User,
    /// The same user with the teams.
    pub viewer: Viewer,
}

impl RuleContext {
    /// `isGranted($attribute, $subject)`.
    ///
    /// # Errors
    ///
    /// What a voter reports.
    pub fn is_granted(&self, attribute: &str, subject: &Value) -> Result<bool, Thrown> {
        self.checker
            .is_granted(&Value::from(attribute), subject, None)
            .map_err(|error| error.to_thrown())
    }

    /// `loadMetaFields($entity)`: gives an entity the fields of the plugins.
    ///
    /// # Errors
    ///
    /// What a plugin or the database reports.
    pub fn load_own_fields(&self, entity: &Object) -> Result<(), Thrown> {
        let context = FieldContext {
            configuration: &self.configuration,
            is_granted: &|attribute, subject| self.is_granted(attribute, subject),
        };
        own_field::load(&context, entity)
    }

    /// The owner of a record. The signed-in user has also the preferences
    /// that are not stored.
    ///
    /// # Errors
    ///
    /// The database does not answer.
    pub fn owner(&self, record: &crate::timesheet::record::Timesheet) -> Result<User, Thrown> {
        match record.user()? {
            Some(owner) if id_of(&owner)? != Some(self.user.id()) => User::from_entity(&owner),
            _ => Ok(self.user.clone()),
        }
    }
}

/// Why an entity is not saved.
#[derive(Debug)]
pub enum SaveError {
    /// `ValidationFailedException`.
    Invalid(ConstraintViolationList),
    Other(Thrown),
}

impl From<Thrown> for SaveError {
    fn from(thrown: Thrown) -> Self {
        Self::Other(thrown)
    }
}

impl SaveError {
    /// The exception without the violations.
    pub fn into_thrown(self) -> Thrown {
        match self {
            Self::Invalid(_) => {
                let class = "App\\Validator\\ValidationFailedException";
                Thrown::new(class, "Validation Failed", 400)
            }
            Self::Other(thrown) => thrown,
        }
    }
}

/// Checks an entity before a service saves it.
///
/// # Errors
///
/// The entity breaks a rule, or a rule cannot be checked.
pub fn check(validator: &RecursiveValidator, entity: &Object) -> Result<(), SaveError> {
    check_groups(validator, entity, &[])
}

/// [`check`] with the rules of some groups. Without a group, these are the
/// rules of the group `Default`.
///
/// # Errors
///
/// The entity breaks a rule, or a rule cannot be checked.
pub fn check_groups(
    validator: &RecursiveValidator,
    entity: &Object,
    groups: &[&str],
) -> Result<(), SaveError> {
    let groups = groups.iter().map(|&group| group.into()).collect::<Vec<_>>();
    let groups = (!groups.is_empty()).then_some(Groups::List(groups));
    let violations = validator.validate(&Value::Object(entity.clone()), None, groups);
    let violations = violations.map_err(|error| error.to_thrown())?;
    if violations.is_empty() {
        return Ok(());
    }
    Err(SaveError::Invalid(violations))
}

/// The rules for a time record: `#[Constraints\Timesheet]` with all of them,
/// or `#[Constraints\TimesheetDeactivated]` alone.
#[derive(Debug, Clone, PartialEq)]
struct TimesheetConstraint {
    base: ConstraintBase,
    scope: timesheet::Scope,
}

impl TimesheetConstraint {
    const CLASS: &str = "App\\Validator\\Constraints\\Timesheet";

    fn new(scope: timesheet::Scope) -> Arc<Self> {
        Arc::new(Self {
            base: ConstraintBase::new(None, Value::Null),
            scope,
        })
    }

    fn php_properties(&self) -> PhpArray {
        let mut properties = PhpArray::new();
        self.base.properties(&mut properties);
        properties.insert("scope", Value::from(format!("{:?}", self.scope)));
        properties
    }
}

symfony_validator::constraint!(TimesheetConstraint {
    fn get_targets(&self) -> Targets {
        Targets::One(Target::Class)
    }
});

/// The `#[Assert\...]` attributes of the entities.
struct Attributes;

impl LoaderInterface for Attributes {
    fn load_class_metadata(&self, metadata: &mut ClassMetadata) -> Result<bool, Error> {
        match metadata.get_class_name() {
            TIMESHEET => {}
            TAG => return tag::add_constraints(metadata).map(|()| true),
            USER => return user::add_constraints(metadata).map(|()| true),
            ROLE => return role::add_constraints(metadata).map(|()| true),
            ACCESS_TOKEN => return access_token::add_constraints(metadata).map(|()| true),
            EXPORT_TEMPLATE => return export_template::add_constraints(metadata).map(|()| true),
            INVOICE => return invoice::add_constraints(metadata).map(|()| true),
            INVOICE_TEMPLATE => {
                return invoice::add_template_constraints(metadata).map(|()| true);
            }
            CUSTOMER => return customer::add_constraints(metadata).map(|()| true),
            TEAM => return team::add_constraints(metadata).map(|()| true),
            TEAM_MEMBER => return team::add_member_constraints(metadata).map(|()| true),
            CUSTOMER_COMMENT => {
                return details::add_comment_constraints(metadata, "customer").map(|()| true);
            }
            CUSTOMER_RATE => {
                return details::add_rate_constraints(metadata, "customer").map(|()| true);
            }
            PROJECT => return project::add_constraints(metadata).map(|()| true),
            PROJECT_COMMENT => {
                return details::add_comment_constraints(metadata, "project").map(|()| true);
            }
            PROJECT_RATE => {
                return details::add_rate_constraints(metadata, "project").map(|()| true);
            }
            ACTIVITY => return activity::add_constraints(metadata).map(|()| true),
            ACTIVITY_RATE => {
                return details::add_rate_constraints(metadata, "activity").map(|()| true);
            }
            class => {
                let Some(entity) = plugin_entities().find(|entity| entity.class == class) else {
                    return Ok(false);
                };
                return (entity.rules)(metadata).map(|()| true);
            }
        }
        metadata.add_constraint(TimesheetConstraint::new(timesheet::Scope::All))?;
        metadata.add_constraint(TimesheetConstraint::new(timesheet::Scope::Deactivated))?;
        for property in [
            "date", "begin", "user", "activity", "project", "rate", "exported", "billable",
        ] {
            let constraint = NotNull::default_constraint();
            metadata.add_property_constraint(property, Arc::new(constraint))?;
        }
        metadata
            .add_property_constraint("billableMode", Arc::new(NotNull::default_constraint()))?;
        for property in ["break", "rate", "fixedRate", "hourlyRate"] {
            let constraint = GreaterThanOrEqual::new(ComparisonOptions {
                value: Value::Int(0),
                ..ComparisonOptions::default()
            })?;
            metadata.add_property_constraint(property, Arc::new(constraint))?;
        }
        let valid = Valid::new(Common::default(), None);
        metadata.add_property_constraint("tags", Arc::new(valid))?;
        let timezone = Timezone::new(TimezoneOptions::default())?;
        metadata.add_property_constraint("timezone", Arc::new(timezone))?;
        Ok(true)
    }
}

/// `validator` of a request.
///
/// # Errors
///
/// The server refuses the connection.
pub fn validator(
    context: &Arc<RuleContext>,
    translator: Arc<dyn TranslatorInterface>,
) -> Result<Arc<RecursiveValidator>, Thrown> {
    let registry = Registry::new(&context.database)?;
    let rules = Arc::new(timesheet::TimesheetValidator(Arc::clone(context)));
    let name = format!("{}Validator", TimesheetConstraint::CLASS);
    let mut validators: Vec<(String, Arc<dyn ConstraintValidatorInterface>)> = vec![
        (name, rules as _),
        (
            UniqueEntity::SERVICE.to_owned(),
            Arc::new(UniqueEntityValidator::new(Arc::new(registry))) as _,
        ),
        (
            format!("{}Validator", tag::NoSpecialCharacters::CLASS),
            Arc::new(tag::NoSpecialCharactersValidator) as _,
        ),
        (
            format!("{}Validator", export_template::ExportRenderer::CLASS),
            Arc::new(export_template::ExportRendererValidator) as _,
        ),
        (
            format!("{}Validator", hex_color::HexColor::CLASS),
            Arc::new(hex_color::HexColorValidator) as _,
        ),
        (
            format!("{}Validator", setting::SettingRule::CLASS),
            Arc::new(setting::SettingValidator) as _,
        ),
        (
            format!("{}Validator", customer::CustomerConstraint::CLASS),
            Arc::new(customer::CustomerValidator(Arc::clone(context))) as _,
        ),
        (
            format!("{}Validator", project::ProjectConstraint::CLASS),
            Arc::new(project::ProjectValidator(Arc::clone(context))) as _,
        ),
        (
            format!("{}Validator", activity::ActivityConstraint::CLASS),
            Arc::new(activity::ActivityValidator(Arc::clone(context))) as _,
        ),
        (
            format!("{}Validator", team::TeamConstraint::CLASS),
            Arc::new(team::TeamValidator) as _,
        ),
        (
            format!("{}Validator", role::RoleName::CLASS),
            Arc::new(role::RoleNameValidator(Arc::clone(&context.database))) as _,
        ),
        (
            format!("{}Validator", role::KnownRoles::CLASS),
            Arc::new(role::KnownRolesValidator(Arc::clone(&context.database))) as _,
        ),
        (
            format!("{}Validator", password::NotCurrentPassword::CLASS),
            Arc::new(password::NotCurrentPasswordValidator) as _,
        ),
        (
            UserPassword::SERVICE.to_owned(),
            Arc::new(UserPasswordValidator::new(
                Arc::clone(&context.tokens),
                Arc::new(password_hashers()),
            )) as _,
        ),
        (
            format!("{}Validator", user::UserRules::CLASS),
            Arc::new(user::UserValidator(Arc::clone(&context.database))) as _,
        ),
        (
            format!("{}Validator", user::PasswordPolicy::CLASS),
            Arc::new(user::PasswordPolicyValidator(context.configuration.clone())) as _,
        ),
        (
            format!("{}Validator", quick_entry::RowRules::CLASS),
            Arc::new(quick_entry::RowValidator) as _,
        ),
        (
            format!("{}Validator", quick_entry::RecordRules::CLASS),
            Arc::new(quick_entry::RecordValidator) as _,
        ),
        (
            format!("{}Validator", TimesheetMultiUpdate::CLASS),
            Arc::new(TimesheetMultiUpdateValidator(Arc::clone(context))) as _,
        ),
    ];
    for plugin in plugins() {
        validators.extend(plugin.validators(context));
    }
    let factory = ConstraintValidatorFactory::new(validators);
    let mut builder = ValidatorBuilder::new();
    builder
        .set_constraint_validator_factory(Arc::new(factory))
        .add_loader(Arc::new(Attributes))
        .set_translator(translator)
        .set_translation_domain(Some(DOMAIN));
    Ok(builder.get_validator())
}

/// `#[Assert\Url]`. The version of Symfony that Kimai has takes a host without
/// a domain, such as `localhost`.
fn url() -> Url {
    Url::new(UrlOptions {
        require_tld: Some(false),
        ..UrlOptions::default()
    })
}

/// Adds a violation to a field of the form.
///
/// # Errors
///
/// The text cannot be translated.
pub fn violate(
    context: &mut ExecutionContext,
    path: &str,
    message: &str,
    parameters: PhpArray,
) -> Result<(), Error> {
    context
        .build_violation(message)?
        .at_path(path)
        .set_translation_domain(DOMAIN)
        .set_parameters(parameters)
        .add_violation()
}
