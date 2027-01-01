//! `Controller/McpController.php`: the tools for one customer, project,
//! activity or tag.

use kimai_rs::doctrine::entity::{id, write};
use kimai_rs::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, TAG};
use kimai_rs::project::set_date;
use kimai_rs::{activity, customer, project};
use php2rs_compatibility_tools::date::object::DateTime;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::construct;

use super::arguments::{Arguments, CUSTOMER_ID, ID, Names, PROJECT_ID};
use super::{Context, Done, Stop, output};

/// How a text goes in the property.
#[derive(Clone, Copy)]
enum Case {
    AsIs,
    Upper,
}

/// Writes the texts that the arguments have. An empty text becomes no text.
fn write_texts(
    entity: &Object,
    arguments: Arguments<'_>,
    texts: &[(Names, &str, Case)],
) -> Result<(), Thrown> {
    for (names, property, case) in texts {
        let Some(text) = arguments.text(names) else {
            continue;
        };
        let text = match case {
            Case::AsIs => text,
            Case::Upper => text.to_ascii_uppercase(),
        };
        let value = Some(text).filter(|text| !text.is_empty());
        write(entity, property, value.map_or(Value::Null, Value::from))?;
    }
    Ok(())
}

fn write_flags(
    entity: &Object,
    arguments: Arguments<'_>,
    flags: &[(Names, &str)],
) -> Result<(), Thrown> {
    for (names, property) in flags {
        if let Some(flag) = arguments.flag(names) {
            write(entity, property, Value::Bool(flag))?;
        }
    }
    Ok(())
}

fn write_name(entity: &Object, arguments: Arguments<'_>) -> Result<(), Thrown> {
    match arguments.text(&["name"]) {
        Some(name) => write(entity, "name", name.into()),
        None => Ok(()),
    }
}

const NUMBER: (Names, &str, Case) = (&["number"], "number", Case::AsIs);
const COMMENT: (Names, &str, Case) = (&["description", "comment"], "comment", Case::AsIs);
const COLOR: (Names, &str, Case) = (&["color"], "color", Case::AsIs);
const VISIBLE: (Names, &str) = (&["visible"], "visible");
const BILLABLE: (Names, &str) = (&["billable"], "billable");

fn change_customer(entity: &Object, arguments: Arguments<'_>) -> Result<(), Thrown> {
    write_name(entity, arguments)?;
    write_flags(entity, arguments, &[VISIBLE, BILLABLE])?;
    let texts: [(Names, &str, Case); 15] = [
        NUMBER,
        COMMENT,
        (&["company"], "company", Case::AsIs),
        (&["vat_id", "vatId"], "vatId", Case::AsIs),
        (&["contact"], "contact", Case::AsIs),
        (&["address"], "address", Case::AsIs),
        (&["country"], "country", Case::Upper),
        (&["currency"], "currency", Case::Upper),
        (&["phone"], "phone", Case::AsIs),
        (&["fax"], "fax", Case::AsIs),
        (&["mobile"], "mobile", Case::AsIs),
        (&["email"], "email", Case::AsIs),
        (&["homepage"], "homepage", Case::AsIs),
        (&["timezone"], "timezone", Case::AsIs),
        COLOR,
    ];
    write_texts(entity, arguments, &texts)
}

/// What a tool did with a record.
fn done(action: &str, name: &str, record: Value) -> PhpArray {
    let mut done = php_array![action => true];
    done.insert(name, record);
    done
}

pub(super) fn deleted(id: i64) -> PhpArray {
    php_array!["deleted" => true, "id" => id]
}

impl Context<'_> {
    /// A record that an argument names, which the user can see.
    fn visible(
        &self,
        arguments: Arguments<'_>,
        names: Names,
        class: &str,
        name: &str,
    ) -> Result<Object, Stop> {
        let record = self.find(class, name, arguments.id(names)?)?;
        self.needs_on("view", &record, &format!("missing {name} view permission."))?;
        Ok(record)
    }

    /// The same, if the arguments have the name.
    pub(super) fn visible_if_named(
        &self,
        arguments: Arguments<'_>,
        names: Names,
        class: &str,
        name: &str,
    ) -> Result<Option<Object>, Stop> {
        let is_there = arguments.has(names);
        let record = is_there.then(|| self.visible(arguments, names, class, name));
        record.transpose()
    }

    /// The record with the argument `id`, for an action with it.
    pub(super) fn record(
        &self,
        arguments: Arguments<'_>,
        (class, name): (&str, &str),
        action: &str,
    ) -> Result<Object, Stop> {
        let record = self.find(class, name, arguments.id(ID)?)?;
        let message = format!("missing {name} {action} permission.");
        self.needs_on(action, &record, &message)?;
        Ok(record)
    }

    /// `toolGetCustomer($arguments)`.
    pub(super) fn customer(&self, arguments: Arguments<'_>) -> Done {
        let customer = self.record(arguments, (CUSTOMER, "customer"), "view")?;
        Ok(php_array!["customer" => output::customer(&customer)?])
    }

    /// `toolCreateCustomer($arguments)`.
    pub(super) fn create_customer(&self, arguments: Arguments<'_>) -> Done {
        let is_granted = self.may("create_customer")?;
        self.needs(is_granted, "missing customer create permission.")?;
        let name = arguments.required(&["name"])?;
        let service = self.services.customer_service(self.request, &self.user)?;
        let customer = service.create(&name)?;
        change_customer(&customer, arguments)?;
        service.save(&customer)?;
        Ok(done("created", "customer", output::customer(&customer)?))
    }

    /// `toolUpdateCustomer($arguments)`.
    pub(super) fn update_customer(&self, arguments: Arguments<'_>) -> Done {
        let customer = self.record(arguments, (CUSTOMER, "customer"), "edit")?;
        self.services.load_own_fields(&customer)?;
        change_customer(&customer, arguments)?;
        let service = self.services.customer_service(self.request, &self.user)?;
        service.save(&customer)?;
        Ok(done("updated", "customer", output::customer(&customer)?))
    }

    /// `toolDeleteCustomer($arguments)`.
    pub(super) fn delete_customer(&self, arguments: Arguments<'_>) -> Done {
        let customer = self.record(arguments, (CUSTOMER, "customer"), "delete")?;
        let id = id(&customer)?;
        customer::service::delete(&self.services.database, &customer, None)?;
        Ok(deleted(id))
    }

    /// `applyProjectChanges($project, $arguments, $isCreate)`.
    fn change_project(&self, entity: &Object, arguments: Arguments<'_>) -> Result<(), Stop> {
        let customer = self.visible_if_named(arguments, CUSTOMER_ID, CUSTOMER, "customer")?;
        if let Some(customer) = customer {
            write(entity, "customer", Value::Object(customer))?;
        }
        write_name(entity, arguments)?;
        let order: (Names, &str, Case) =
            (&["order_number", "orderNumber"], "orderNumber", Case::AsIs);
        write_texts(entity, arguments, &[NUMBER, COMMENT, order, COLOR])?;
        let dates = self.dates()?;
        let days: [(Names, &str); 3] = [
            (&["order_date", "orderDate"], "orderDate"),
            (&["project_start", "projectStart"], "start"),
            (&["project_end", "projectEnd"], "end"),
        ];
        for (names, property) in days {
            if arguments.has(names) {
                let date = arguments.strict_date(names, &dates)?;
                set_date(entity, property, date.map_or(Value::Null, DateTime::object))?;
            }
        }
        let activities: (Names, &str) = (
            &["global_activities", "globalActivities"],
            "globalActivities",
        );
        write_flags(entity, arguments, &[VISIBLE, BILLABLE, activities])?;
        Ok(())
    }

    /// `toolGetProject($arguments)`.
    pub(super) fn project(&self, arguments: Arguments<'_>) -> Done {
        let project = self.record(arguments, (PROJECT, "project"), "view")?;
        Ok(php_array!["project" => output::project(&project)?])
    }

    /// `toolCreateProject($arguments)`.
    pub(super) fn create_project(&self, arguments: Arguments<'_>) -> Done {
        let is_granted = self.may("create_project")?;
        self.needs(is_granted, "missing project create permission.")?;
        let id = arguments.integer(CUSTOMER_ID).filter(|id| *id > 0);
        let id =
            id.ok_or_else(|| Stop::Argument("Argument \"customer_id\" is required.".to_owned()))?;
        let customer = self.find(CUSTOMER, "customer", id)?;
        self.needs_on("view", &customer, "missing customer view permission.")?;
        let name = arguments.required(&["name"])?;
        let service = self.services.project_service(self.request, &self.user)?;
        let project = service.create(Some(&customer))?;
        write(&project, "name", name.into())?;
        self.change_project(&project, arguments)?;
        service.save(&project)?;
        Ok(done("created", "project", output::project(&project)?))
    }

    /// `toolUpdateProject($arguments)`.
    pub(super) fn update_project(&self, arguments: Arguments<'_>) -> Done {
        let project = self.record(arguments, (PROJECT, "project"), "edit")?;
        self.services.load_own_fields(&project)?;
        self.change_project(&project, arguments)?;
        let service = self.services.project_service(self.request, &self.user)?;
        service.save(&project)?;
        Ok(done("updated", "project", output::project(&project)?))
    }

    /// `toolDeleteProject($arguments)`.
    pub(super) fn delete_project(&self, arguments: Arguments<'_>) -> Done {
        let project = self.record(arguments, (PROJECT, "project"), "delete")?;
        let id = id(&project)?;
        project::service::delete(&self.services.database, &project, None)?;
        Ok(deleted(id))
    }

    /// `applyActivityChanges($activity, $arguments, $isCreate)`.
    fn change_activity(&self, entity: &Object, arguments: Arguments<'_>) -> Result<(), Stop> {
        if arguments.has(PROJECT_ID) {
            let is_empty = match arguments.get(PROJECT_ID) {
                Value::Null => true,
                _ => arguments.text(PROJECT_ID).is_some_and(|id| id.is_empty()),
            };
            let project = if is_empty {
                Value::Null
            } else {
                Value::Object(self.visible(arguments, PROJECT_ID, PROJECT, "project")?)
            };
            write(entity, "project", project)?;
        }
        write_name(entity, arguments)?;
        write_texts(entity, arguments, &[NUMBER, COMMENT, COLOR])?;
        write_flags(entity, arguments, &[VISIBLE, BILLABLE])?;
        Ok(())
    }

    /// `toolGetActivity($arguments)`.
    pub(super) fn activity(&self, arguments: Arguments<'_>) -> Done {
        let activity = self.record(arguments, (ACTIVITY, "activity"), "view")?;
        Ok(php_array!["activity" => output::activity(&activity)?])
    }

    /// `toolCreateActivity($arguments)`.
    pub(super) fn create_activity(&self, arguments: Arguments<'_>) -> Done {
        let is_granted = self.may("create_activity")?;
        self.needs(is_granted, "missing activity create permission.")?;
        let name = arguments.required(&["name"])?;
        let project = self.visible_if_named(arguments, PROJECT_ID, PROJECT, "project")?;
        let service = self.services.activity_service(self.request, &self.user)?;
        let activity = service.create(project.as_ref())?;
        write(&activity, "name", name.into())?;
        self.change_activity(&activity, arguments)?;
        service.save(&activity)?;
        Ok(done("created", "activity", output::activity(&activity)?))
    }

    /// `toolUpdateActivity($arguments)`.
    pub(super) fn update_activity(&self, arguments: Arguments<'_>) -> Done {
        let activity = self.record(arguments, (ACTIVITY, "activity"), "edit")?;
        self.services.load_own_fields(&activity)?;
        self.change_activity(&activity, arguments)?;
        let service = self.services.activity_service(self.request, &self.user)?;
        service.save(&activity)?;
        Ok(done("updated", "activity", output::activity(&activity)?))
    }

    /// `toolDeleteActivity($arguments)`.
    pub(super) fn delete_activity(&self, arguments: Arguments<'_>) -> Done {
        let activity = self.record(arguments, (ACTIVITY, "activity"), "delete")?;
        let id = id(&activity)?;
        activity::service::delete(&self.services.database, &activity, None)?;
        Ok(deleted(id))
    }

    /// `toolGetTag($arguments)`.
    pub(super) fn tag(&self, arguments: Arguments<'_>) -> Done {
        self.needs(self.may("view_tag")?, "missing tag view permission.")?;
        let tag = self.find(TAG, "tag", arguments.id(ID)?)?;
        Ok(php_array!["tag" => output::tag(&tag)?])
    }

    /// `toolCreateTag($arguments)`.
    pub(super) fn create_tag(&self, arguments: Arguments<'_>) -> Done {
        let is_granted = self.may_any(["manage_tag", "create_tag"])?;
        self.needs(is_granted, "missing tag create permission.")?;
        let name = arguments.required(&["name"])?;
        let tag = construct(TAG, &[])?;
        write(&tag, "name", name.into())?;
        write_flags(&tag, arguments, &[VISIBLE])?;
        write_texts(&tag, arguments, &[COLOR])?;
        self.services.database.store(&tag)?;
        Ok(done("created", "tag", output::tag(&tag)?))
    }

    /// `toolDeleteTag($arguments)`.
    pub(super) fn delete_tag(&self, arguments: Arguments<'_>) -> Done {
        self.needs(self.may("delete_tag")?, "missing tag delete permission.")?;
        let tag = self.find(TAG, "tag", arguments.id(ID)?)?;
        let id = id(&tag)?;
        self.services.database.remove(&tag)?;
        Ok(deleted(id))
    }
}
