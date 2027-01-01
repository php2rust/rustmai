//! `Service/QuickCreator.php`: makes a customer, a project or an activity from
//! a name. A name that exists already does not make a second one.
//!
//! The plugin `quick-timer-bar` uses it too. The original has a copy there.

use std::sync::Arc;

use kimai_rs::doctrine::entity::{id_of, write};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::timesheet::service::Error;
use kimai_rs::user::User;
use kimai_rs::validator::SaveError;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_validator::constraint_violation_list::ConstraintViolationList;

use crate::choices::{Choices, by_name, permits_global_activities, related_id};
use crate::trim;

const CREATE_PROJECT: &str = "create_project";
const CREATE_CUSTOMER: &str = "create_customer";
const CREATE_ACTIVITY: &str = "create_activity";
/// The longest name of a customer, a project or an activity.
const MOST_CHARACTERS: usize = 150;
/// Why a change is not saved.
pub enum Failure {
    /// `InvalidInputException`: the key of the message.
    Refused(&'static str),
    /// `ValidationFailedException`.
    Invalid(ConstraintViolationList),
    /// Other errors, which have their own page.
    Other(Throwable),
}

impl From<Thrown> for Failure {
    fn from(thrown: Thrown) -> Self {
        Self::Other(throwable(thrown))
    }
}

impl From<Throwable> for Failure {
    fn from(error: Throwable) -> Self {
        Self::Other(error)
    }
}

impl From<SaveError> for Failure {
    fn from(error: SaveError) -> Self {
        match error {
            SaveError::Invalid(violations) => Self::Invalid(violations),
            SaveError::Other(thrown) => thrown.into(),
        }
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        match error {
            Error::Invalid(violations) | Error::CannotStop(violations) => Self::Invalid(violations),
            Error::Denied(message) => {
                let message = HttpArgs::message(message);
                Self::Other(throwable(HttpException::access_denied(message)))
            }
            Error::Other(thrown) => thrown.into(),
        }
    }
}

impl Failure {
    /// The text for the user. `translate` gets the key of a message.
    ///
    /// # Errors
    ///
    /// The error is not one for the user.
    pub fn message(
        self,
        translate: impl Fn(&str) -> Result<String, Throwable>,
    ) -> Result<String, Throwable> {
        match self {
            Self::Refused(key) => translate(key),
            Self::Invalid(violations) => {
                let texts = violations.iter().map(|violation| {
                    let text = violation.get_message().to_php_string();
                    text.to_string_lossy().into_owned()
                });
                Ok(texts.collect::<Vec<_>>().join(" "))
            }
            Self::Other(error) => Err(error),
        }
    }
}

/// `cleanName($name)`.
fn clean(name: &str) -> Result<&str, Failure> {
    let name = trim(name);
    if name.is_empty() || name.chars().count() > MOST_CHARACTERS {
        return Err(Failure::Refused("quick_create.name_required"));
    }
    Ok(name)
}

/// `getPermissions()` and `getCustomerNames($user)`: what the user can make,
/// and the known customers if the user can make a project.
///
/// # Errors
///
/// What a voter or the database reports.
pub fn permissions<E: From<Thrown>>(
    choices: &Choices<'_>,
    is_granted: impl Fn(&str) -> Result<bool, E>,
) -> Result<PhpArray, E> {
    let can_create = is_granted(CREATE_PROJECT)?;
    let mut permissions = php_array![
        "project" => can_create,
        "customer" => is_granted(CREATE_CUSTOMER)?,
        "activity" => is_granted(CREATE_ACTIVITY)?,
    ];
    let customers = if can_create {
        choices.customer_names()?
    } else {
        PhpArray::new()
    };
    permissions.insert(Key::from("customers"), customers.into());
    Ok(permissions)
}

/// Makes entities for the user who is signed in.
pub struct QuickCreator<'a> {
    services: &'a Arc<Services>,
    request: &'a RequestHandle,
    user: &'a User,
    pub choices: Choices<'a>,
}

impl<'a> QuickCreator<'a> {
    /// The service for this request.
    ///
    /// # Errors
    ///
    /// The teams of the user cannot be read.
    pub fn new(
        services: &'a Arc<Services>,
        request: &'a RequestHandle,
        user: &'a User,
    ) -> Result<Self, Throwable> {
        Ok(Self {
            services,
            request,
            user,
            choices: Choices {
                database: &services.database,
                viewer: services.viewer(user)?,
            },
        })
    }

    /// `requirePermission($permission)`.
    fn require(&self, permission: &str, message: &'static str) -> Result<(), Failure> {
        if self.services.is_granted(permission)? {
            return Ok(());
        }
        Err(Failure::Refused(message))
    }

    /// `createProject($user, $name, $customerName)`: the project with this
    /// name, or a new one.
    ///
    /// # Errors
    ///
    /// A name is not correct, the user has no permission, or the new project
    /// breaks a rule.
    pub fn create_project(&self, name: &str, customer: &str) -> Result<Object, Failure> {
        let (name, customer_name) = (clean(name)?, clean(customer)?);
        let customer = by_name(self.choices.customers()?, customer_name, |_| Ok(true))?;
        if let Some(customer) = &customer {
            let id = id_of(customer)?;
            let is_of_customer = |project: &Object| Ok(related_id(project, "customer")? == id);
            if let Some(known) = by_name(self.choices.projects()?, name, is_of_customer)? {
                return Ok(known);
            }
        }
        self.require(CREATE_PROJECT, "quick_create.create_project")?;
        if let Some(customer) = customer {
            return self.save_project(&customer, name);
        }

        // Without its project, the new customer is not kept.
        let manager = self.services.database.manager()?;
        run_now(manager.begin_transaction())?;
        let project = self
            .create_customer(customer_name)
            .and_then(|customer| self.save_project(&customer, name));
        if project.is_ok() {
            run_now(manager.commit())?;
        } else {
            run_now(manager.rollback())?;
        }
        project
    }

    /// `saveProject($user, $customer, $name)`.
    fn save_project(&self, customer: &Object, name: &str) -> Result<Object, Failure> {
        let service = self.services.project_service(self.request, self.user)?;
        let project = service.create(Some(customer))?;
        write(&project, "name", name.into())?;
        service.save(&project)?;
        Ok(project)
    }

    /// `createCustomer($name)`.
    fn create_customer(&self, name: &str) -> Result<Object, Failure> {
        self.require(CREATE_CUSTOMER, "quick_create.create_customer")?;
        let service = self.services.customer_service(self.request, self.user)?;
        let customer = service.create(name)?;
        service.save(&customer)?;
        Ok(customer)
    }

    /// `createActivity($user, $name, $project)`: the activity with this name,
    /// or a new one. It has no project, unless the project permits only its
    /// own activities.
    ///
    /// # Errors
    ///
    /// The name is not correct, the user has no permission, or the new
    /// activity breaks a rule.
    pub fn create_activity(&self, name: &str, project: Option<Object>) -> Result<Object, Failure> {
        let name = clean(name)?;
        let owner = match project {
            Some(project) if !permits_global_activities(&project)? => Some(project),
            _ => None,
        };
        let id = owner.as_ref().map(id_of).transpose()?.flatten();
        let is_of_owner = |activity: &Object| Ok(related_id(activity, "project")? == id);
        let activities = self.choices.activities(owner.as_slice())?;
        if let Some(known) = by_name(activities, name, is_of_owner)? {
            return Ok(known);
        }
        self.require(CREATE_ACTIVITY, "quick_create.create_activity")?;
        let service = self.services.activity_service(self.request, self.user)?;
        let activity = service.create(owner.as_ref())?;
        write(&activity, "name", name.into())?;
        service.save(&activity)?;
        Ok(activity)
    }
}
