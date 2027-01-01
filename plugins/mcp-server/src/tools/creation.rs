//! `Tools/CreateCustomer.php`, `Tools/CreateProject.php`,
//! `Tools/CreateActivities.php` and `Tools/SetupWorkspace.php`.

use kimai_rs::doctrine::entity::{id, read, read_text, write};
use kimai_rs::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT};
use kimai_rs::project::set_date;
use kimai_rs::repository::query::Visibility;
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;

use super::{Context, text_of, texts_of};
use crate::failure::Failure;
use crate::output;
use crate::server::given;

/// `DEFAULT_ACTIVITIES`: those of a workspace without a list of its own.
const DEFAULT_ACTIVITIES: [&str; 6] = [
    "Planning",
    "Spec Writing",
    "Implementation",
    "Bug Fixing",
    "Code Review",
    "Research",
];

fn is_visible(entity: &Object) -> Result<bool, Thrown> {
    Ok(read(entity, "visible")?.is_truthy())
}

/// A new activity, or the one that has this name.
enum Activity {
    Known(Object),
    Missing(String),
}

impl Context<'_> {
    fn find_one(&self, class: &str, criteria: &PhpArray) -> Result<Option<Object>, Thrown> {
        let repository = self.manager()?.get_repository(class)?;
        run_now(repository.find_one_by(criteria, None))
    }

    /// `findActivityByName($name, $project)` for some names. An activity in
    /// the archive cannot be used for a timer, so that it is an error.
    fn activities(
        &self,
        names: Vec<String>,
        project: Option<&Object>,
    ) -> Result<Vec<Activity>, Failure> {
        let project = project.map(id).transpose()?;
        let project = project.map_or(Value::Null, Value::Int);
        let activities = names.into_iter().map(|name| {
            let criteria = php_array!["project" => project.clone(), "name" => name.as_str()];
            let Some(activity) = self.find_one(ACTIVITY, &criteria)? else {
                return Ok(Activity::Missing(name));
            };
            if is_visible(&activity)? {
                return Ok(Activity::Known(activity));
            }
            Err(Failure::Refused(format!(
                "An archived activity named \"{name}\" already exists (ID {}). Un-archive it in \
                 Kimai or choose a different name — an archived activity cannot be used to start \
                 a timer.",
                id(&activity)?
            )))
        });
        activities.collect()
    }

    /// `createMissing($names, $project)`.
    fn create_missing(
        &self,
        names: Vec<String>,
        project: Option<&Object>,
    ) -> Result<PhpArray, Failure> {
        let service = self.services.activity_service(self.request, &self.user)?;
        let (mut created, mut existing) = (vec![], vec![]);
        // One after the other: a name can be two times in the list.
        for name in names {
            for activity in self.activities(vec![name], project)? {
                match activity {
                    Activity::Known(activity) => existing.push(output::activity(&activity)?),
                    Activity::Missing(name) => {
                        let activity = service.create(project)?;
                        write(&activity, "name", name.into())?;
                        service.save(&activity)?;
                        created.push(output::activity(&activity)?);
                    }
                }
            }
        }
        Ok(php_array![
            "created" => PhpArray::list(created.into_iter().map(Value::Array)),
            "existing" => PhpArray::list(existing.into_iter().map(Value::Array)),
        ])
    }

    /// `parseDate($value, $field)`: a day in the time zone of the user.
    fn day(&self, value: &str, field: &str) -> Result<Value, Failure> {
        let zone = DateTimeZone::new(self.user.timezone()).ok();
        let date = DateTimeImmutable::create_from_format("!Y-m-d", value, zone.as_ref());
        match date {
            Ok(date) => Ok(DateTime::object(date)),
            Err(_) => Err(Failure::Refused(format!(
                "Could not understand the date \"{value}\" for \"{field}\". Use YYYY-MM-DD."
            ))),
        }
    }
}

/// `CreateActivities::execute($arguments)`.
pub(super) fn create_activities(
    context: &Context<'_>,
    arguments: &PhpArray,
) -> Result<PhpArray, Failure> {
    let message = "Permission denied — your Kimai user may not create activities.";
    context.require("create_activity", message)?;
    let project = given(arguments, "project");
    let project = project.map(|project| context.project(project, Visibility::Visible));
    let project = project.transpose()?;
    let names = given(arguments, "names").map_or_default(texts_of);
    let mut answer = context.create_missing(names, project.as_ref())?;
    for (name, property) in [("project_id", "id"), ("project_name", "name")] {
        let value = project.as_ref().map(|project| read(project, property));
        answer.insert(Key::from(name), value.transpose()?.unwrap_or(Value::Null));
    }
    Ok(answer)
}

/// `CreateCustomer::execute($arguments)`.
pub(super) fn create_customer(
    context: &Context<'_>,
    arguments: &PhpArray,
) -> Result<PhpArray, Failure> {
    let message = "Permission denied — your Kimai user may not create customers.";
    context.require("create_customer", message)?;
    let services = context.services;
    let service = services.customer_service(context.request, &context.user)?;
    let customer = service.create(&text_of(arguments, "name").unwrap_or_default())?;
    for name in ["country", "currency", "timezone"] {
        if let Some(value) = text_of(arguments, name) {
            write(&customer, name, value.into())?;
        }
    }
    service.save(&customer)?;
    Ok(php_array!["customer" => output::customer(&customer)?])
}

/// `CreateProject::execute($arguments)`.
pub(super) fn create_project(
    context: &Context<'_>,
    arguments: &PhpArray,
) -> Result<PhpArray, Failure> {
    let message = "Permission denied — your Kimai user may not create projects.";
    context.require("create_project", message)?;
    let needle = given(arguments, "customer").unwrap_or(&Value::Null);
    let customer = context.customer(needle, Visibility::Visible)?;
    let services = context.services;
    let service = services.project_service(context.request, &context.user)?;
    let project = service.create(Some(&customer))?;
    let name = text_of(arguments, "name").unwrap_or_default();
    write(&project, "name", name.into())?;
    if let Some(number) = text_of(arguments, "order_number") {
        write(&project, "orderNumber", number.into())?;
    }
    for name in ["start", "end"] {
        if let Some(day) = text_of(arguments, name) {
            set_date(&project, name, context.day(&day, name)?)?;
        }
    }
    service.save_for_nobody(&project)?;
    Ok(php_array!["project" => output::project(&project)?])
}

/// `SetupWorkspace::execute($arguments)`: finds or creates a customer, a
/// project and its activities.
pub(super) fn set_up_workspace(
    context: &Context<'_>,
    arguments: &PhpArray,
) -> Result<PhpArray, Failure> {
    let services = context.services;
    let name_of = |name: &str| {
        let names = given(arguments, name).cloned().map(|name| php_array![name]);
        let names = names.map(|names| texts_of(&Value::Array(names)));
        names.unwrap_or_default().pop().unwrap_or_default()
    };
    let (customer_name, project_name) = (name_of("customer"), name_of("project"));

    let known = context.find_one(CUSTOMER, &php_array!["name" => customer_name.as_str()])?;
    let is_new_customer = known.is_none();
    let customer = match known {
        Some(customer) if is_visible(&customer)? => customer,
        Some(customer) => {
            return Err(Failure::Refused(format!(
                "An archived customer named \"{customer_name}\" already exists (ID {}). \
                 Un-archive it in Kimai or choose a different name — an archived customer cannot \
                 be billed against.",
                id(&customer)?
            )));
        }
        None => {
            let message = format!(
                "Customer \"{customer_name}\" does not exist and your Kimai user may not create \
                 customers."
            );
            context.require("create_customer", &message)?;
            let service = services.customer_service(context.request, &context.user)?;
            let customer = service.create(&customer_name)?;
            service.save(&customer)?;
            customer
        }
    };

    let criteria = php_array!["name" => project_name.as_str(), "customer" => id(&customer)?];
    let known = context.find_one(PROJECT, &criteria)?;
    let is_new_project = known.is_none();
    let project = match known {
        Some(project) if is_visible(&project)? => project,
        Some(project) => {
            return Err(Failure::Refused(format!(
                "An archived project named \"{project_name}\" already exists under customer \
                 \"{}\" (ID {}). Un-archive it in Kimai or choose a different name — an archived \
                 project cannot be billed against.",
                read_text(&customer, "name")?,
                id(&project)?
            )));
        }
        None => {
            let message = format!(
                "Project \"{project_name}\" does not exist and your Kimai user may not create \
                 projects."
            );
            context.require("create_project", &message)?;
            let service = services.project_service(context.request, &context.user)?;
            let project = service.create(Some(&customer))?;
            write(&project, "name", project_name.into())?;
            service.save_for_nobody(&project)?;
            project
        }
    };

    let names = given(arguments, "activities").map(texts_of);
    let names = names.unwrap_or_else(|| DEFAULT_ACTIVITIES.map(str::to_owned).to_vec());
    // A user without the permission can still use a workspace that is complete.
    let activities = context.activities(names.clone(), Some(&project))?;
    let is_missing = |activity: &Activity| matches!(activity, Activity::Missing(_));
    if activities.iter().any(is_missing) {
        let message = "Your Kimai user may not create activities, so the workspace is incomplete.";
        context.require("create_activity", message)?;
    }
    let activities = context.create_missing(names, Some(&project))?;
    Ok(php_array![
        "customer" => output::customer(&customer)?,
        "customer_created" => is_new_customer,
        "project" => output::project(&project)?,
        "project_created" => is_new_project,
        "activities" => activities,
    ])
}
