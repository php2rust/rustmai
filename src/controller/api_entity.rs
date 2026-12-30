//! What `src/API/CustomerController.php` and `src/API/ProjectController.php`
//! have in common.
//!
//! Only the routes that the page of an entity uses for its rates and comments
//! are ported.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_core::exception::Error as SecurityError;

use super::timesheet_form::find;
use super::{action, deny_access_unless_granted, deny_access_unless_granted_on};
use crate::api::{entity, no_content, response};
use crate::doctrine::entity::{id, read, related, write};
use crate::doctrine::mapping::{
    CUSTOMER, CUSTOMER_COMMENT, CUSTOMER_RATE, PROJECT, PROJECT_COMMENT, PROJECT_RATE,
};
use crate::error::throwable;
use crate::services::Services;

/// The API for the entities of one class.
struct EntityApi {
    /// The class of the controller.
    controller: &'static str,
    class: &'static str,
    /// The property of a comment and of a rate that has the entity.
    name: &'static str,
    comment: &'static str,
    rate: &'static str,
}

/// `src/API/CustomerController.php`.
const CUSTOMERS: EntityApi = EntityApi {
    controller: "App\\API\\CustomerController",
    class: CUSTOMER,
    name: "customer",
    comment: CUSTOMER_COMMENT,
    rate: CUSTOMER_RATE,
};

/// `src/API/ProjectController.php`.
const PROJECTS: EntityApi = EntityApi {
    controller: "App\\API\\ProjectController",
    class: PROJECT,
    name: "project",
    comment: PROJECT_COMMENT,
    rate: PROJECT_RATE,
};

pub(super) fn classes(services: &Arc<Services>) -> [Class; 2] {
    [&CUSTOMERS, &PROJECTS].map(|api| api.class(services))
}

impl EntityApi {
    fn class(&'static self, services: &Arc<Services>) -> Class {
        let ids = |detail| {
            let id = |name| Parameter::new(name).typed("int");
            vec![id("id"), id(detail)]
        };
        let action = |name, detail, body: Action| {
            action(
                services,
                self.controller,
                name,
                ids(detail),
                move |s, _, a| body(self, s, a),
            )
        };
        Class::new(self.controller)
            .with_method(action("deleteRateAction", "rateId", Self::delete_rate))
            .with_method(action("toggleCommentPin", "comment", Self::toggle_pin))
            .with_method(action(
                "deleteCommentAction",
                "comment",
                Self::delete_comment,
            ))
    }

    /// The entity of the first argument, and a rate or a comment of the second
    /// one.
    fn entities(
        &self,
        services: &Services,
        arguments: &[Value],
        class: &str,
    ) -> Result<(Object, Object), Throwable> {
        let id = |position| arguments.get(position).map_or(0, to_int);
        let entity = find(services, self.class, id(1))?;
        let detail = find(services, class, id(2))?;
        Ok((entity, detail))
    }

    /// A rate or a comment is of this entity.
    fn belongs(&self, detail: &Object, entity: &Object) -> Result<bool, Thrown> {
        let owner = related(detail, self.name)?;
        let owner = owner.as_ref().map(id).transpose()?;
        Ok(owner == Some(id(entity)?))
    }

    /// The comment of the arguments, if the user can change it.
    fn granted_comment(
        &self,
        services: &Services,
        arguments: &[Value],
    ) -> Result<Object, Throwable> {
        let (entity, comment) = self.entities(services, arguments, self.comment)?;
        deny_unless_granted(services, &entity, &["view", "edit", "comments"])?;
        if self.belongs(&comment, &entity).map_err(throwable)? {
            return Ok(comment);
        }
        let comment = id(&comment).map_err(throwable)?;
        let owner = id(&entity).map_err(throwable)?;
        let name = self.name;
        let message = format!("Comment {comment} does not belong to {name} {owner}");
        Err(throwable(SecurityError::access_denied(message)))
    }

    /// `deleteRateAction()`.
    fn delete_rate(
        &self,
        services: &Arc<Services>,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let (entity, rate) = self.entities(services, arguments, self.rate)?;
        deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
        deny_unless_granted(services, &entity, &["edit"])?;
        if !self.belongs(&rate, &entity).map_err(throwable)? {
            let not_found = HttpException::not_found(HttpArgs::message("Not Found"));
            return Err(not_found.throwable());
        }
        services.database.remove(&rate).map_err(throwable)?;
        no_content()
    }

    /// `toggleCommentPin()`.
    fn toggle_pin(
        &self,
        services: &Arc<Services>,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let comment = self.granted_comment(services, arguments)?;
        let toggle = || {
            let is_pinned = read(&comment, "pinned")?.is_truthy();
            write(&comment, "pinned", Value::Bool(!is_pinned))?;
            services.database.store(&comment)?;
            entity::comment(&comment)
        };
        response(&toggle().map_err(throwable)?)
    }

    /// `deleteCommentAction()`.
    fn delete_comment(
        &self,
        services: &Arc<Services>,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let comment = self.granted_comment(services, arguments)?;
        services.database.remove(&comment).map_err(throwable)?;
        no_content()
    }
}

/// The body of an action.
type Action = fn(&EntityApi, &Arc<Services>, &[Value]) -> Result<Response, Throwable>;

/// Refuses a user who does not have each of the permissions for the entity.
fn deny_unless_granted(
    services: &Services,
    entity: &Object,
    attributes: &[&str],
) -> Result<(), Throwable> {
    deny_access_unless_granted(services, "API")?;
    let subject = Value::Object(entity.clone());
    for attribute in attributes {
        deny_access_unless_granted_on(services, attribute, &subject)?;
    }
    Ok(())
}
