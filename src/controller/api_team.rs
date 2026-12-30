//! `src/API/TeamController.php`.
//!
//! Only the routes that the pages of a team use are ported, and those for the
//! activities.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Value};
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use super::timesheet_form::find;
use super::{action, deny_access_unless_granted, deny_access_unless_granted_on};
use crate::api::{entity, no_content, response};
use crate::doctrine::entity::has;
use crate::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, TEAM};
use crate::error::throwable;
use crate::services::Services;
use crate::team::Link;
use crate::{activity, customer, project};

const CLASS: &str = "App\\API\\TeamController";

/// The entities of one class that a team has access to.
#[derive(Clone, Copy)]
struct Access {
    /// The names of the methods that give and remove the access.
    methods: [&'static str; 2],
    /// The name of the parameter with the id.
    parameter: &'static str,
    class: &'static str,
    /// The collection of the team.
    collection: &'static str,
    link: Link,
}

const ACCESS: [Access; 3] = [
    Access {
        methods: ["postCustomerAction", "deleteCustomerAction"],
        parameter: "customerId",
        class: CUSTOMER,
        collection: "customers",
        link: customer::link,
    },
    Access {
        methods: ["postProjectAction", "deleteProjectAction"],
        parameter: "projectId",
        class: PROJECT,
        collection: "projects",
        link: project::link,
    },
    Access {
        methods: ["postActivityAction", "deleteActivityAction"],
        parameter: "activityId",
        class: ACTIVITY,
        collection: "activities",
        link: activity::link,
    },
];

pub(super) fn class(services: &Arc<Services>) -> Class {
    let id_of = |name| Parameter::new(name).typed("int");
    let ids = vec![id_of("id")];
    let delete = action(services, CLASS, "deleteAction", ids, |s, _, a| delete(s, a));
    let mut class = Class::new(CLASS).with_method(delete);
    for access in ACCESS {
        for (name, adds) in access.methods.into_iter().zip([true, false]) {
            let ids = vec![id_of("id"), id_of(access.parameter)];
            let body = move |s: &Arc<Services>, _: &_, a: &[Value]| access.change(s, a, adds);
            class = class.with_method(action(services, CLASS, name, ids, body));
        }
    }
    class
}

/// The entity of an argument.
fn argument(
    services: &Services,
    arguments: &[Value],
    index: usize,
    class: &str,
) -> Result<Object, Throwable> {
    find(services, class, arguments.get(index).map_or(0, to_int))
}

/// `deleteAction($team)`.
fn delete(services: &Services, arguments: &[Value]) -> Result<Response, Throwable> {
    let team = argument(services, arguments, 1, TEAM)?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted_on(services, "delete", &Value::Object(team.clone()))?;
    services.database.remove(&team).map_err(throwable)?;
    no_content()
}

impl Access {
    /// Gives the team access to an entity, or removes it. The answer is the
    /// team.
    fn change(
        &self,
        services: &Services,
        arguments: &[Value],
        adds: bool,
    ) -> Result<Response, Throwable> {
        let team = argument(services, arguments, 1, TEAM)?;
        let entity = argument(services, arguments, 2, self.class)?;
        deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
        deny_access_unless_granted_on(services, "edit", &Value::Object(team.clone()))?;
        let value = Value::Object(entity.clone());
        deny_access_unless_granted_on(services, "permissions", &value)?;

        if has(&team, self.collection, &entity).map_err(throwable)? == adds {
            let message = if adds {
                "The team has this access already"
            } else {
                "The team does not have this access"
            };
            return Err(HttpException::bad_request(HttpArgs::message(message)).throwable());
        }
        (self.link)(&entity, &team, adds).map_err(throwable)?;
        services.database.store(&entity).map_err(throwable)?;
        response(&entity::one_team(&team).map_err(throwable)?)
    }
}
