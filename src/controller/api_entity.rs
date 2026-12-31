//! What `src/API/CustomerController.php`, `ProjectController.php` and
//! `ActivityController.php` have in common, and the copy of a project. The
//! rates and the comments are in [`super::api_entity_details`].

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use super::api_entity_lists::{list_activities, list_customers, list_projects};
use super::api_form::{Missing, change_field, refusal, save_error, submitted};
use super::entity_pages::signed_in;
use super::timesheet_form::find;
use super::{action, deny_access_unless_granted, deny_access_unless_granted_on};
use crate::api::details::{self, Budget, CustomerDetails};
use crate::api::{no_content, response, response_with};
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::read_text;
use crate::doctrine::mapping::{
    ACTIVITY, ACTIVITY_RATE, CUSTOMER, CUSTOMER_COMMENT, CUSTOMER_RATE, PROJECT, PROJECT_COMMENT,
    PROJECT_RATE,
};
use crate::error::throwable;
use crate::form::api::{
    ACTIVITY_API_EDIT_FORM, ACTIVITY_RATE_API_FORM, CUSTOMER_API_EDIT_FORM, CUSTOMER_RATE_API_FORM,
    PROJECT_API_EDIT_FORM, PROJECT_RATE_API_FORM,
};
use crate::own_field;
use crate::repository::{activity, customer, project};
use crate::services::Services;

/// `BaseApiController::DATE_ONLY_FORMAT`.
const DATE_ONLY_FORMAT: &str = "yyyy-MM-dd";
/// `BaseApiController::DATE_FORMAT`.
const DATE_TIME_FORMAT: &str = "yyyy-MM-dd'T'HH:mm:ss";

/// Reads what belongs to an entity.
type Related = fn(&EntityManager, &Object) -> Result<Vec<Object>, Thrown>;

/// A class whose objects belong to an entity.
pub(super) struct Detail {
    pub(super) class: &'static str,
    pub(super) find: Related,
}

/// The API for the entities of one class.
pub(super) struct EntityApi {
    /// The class of the controller.
    controller: &'static str,
    pub(super) class: &'static str,
    /// The property of a comment and of a rate that has the entity, and the
    /// last part of the permission to make an entity.
    pub(super) name: &'static str,
    form: &'static str,
    /// The class of a comment, if the entity has comments.
    pub(super) comment: Option<Detail>,
    pub(super) rate: Detail,
    pub(super) rate_form: &'static str,
    list: super::Body,
    /// `createNewCustomer('')` and the same for the others.
    create: fn(&Services, &RequestHandle) -> Result<Object, Throwable>,
    save: fn(&Services, &RequestHandle, &Object) -> Result<(), Throwable>,
    delete: fn(&RequestDatabase, &Object, Option<&Object>) -> Result<(), Thrown>,
    write: fn(&Object, Budget) -> Result<Value, Thrown>,
}

/// `src/API/CustomerController.php`.
const CUSTOMERS: EntityApi = EntityApi {
    controller: "App\\API\\CustomerController",
    class: CUSTOMER,
    name: "customer",
    form: CUSTOMER_API_EDIT_FORM,
    comment: Some(Detail {
        class: CUSTOMER_COMMENT,
        find: customer::comments,
    }),
    rate: Detail {
        class: CUSTOMER_RATE,
        find: customer::rates,
    },
    rate_form: CUSTOMER_RATE_API_FORM,
    list: list_customers,
    create: |services, request| {
        let service = services.customer_service(request, &signed_in(services)?)?;
        service.create("").map_err(throwable)
    },
    save: |services, request, customer| {
        let service = services.customer_service(request, &signed_in(services)?)?;
        service.save(customer).map_err(save_error)
    },
    delete: crate::customer::service::delete,
    write: |customer, budget| details::one_customer(customer, CustomerDetails::All, budget),
};

/// `src/API/ProjectController.php`.
const PROJECTS: EntityApi = EntityApi {
    controller: "App\\API\\ProjectController",
    class: PROJECT,
    name: "project",
    form: PROJECT_API_EDIT_FORM,
    comment: Some(Detail {
        class: PROJECT_COMMENT,
        find: project::comments,
    }),
    rate: Detail {
        class: PROJECT_RATE,
        find: project::rates,
    },
    rate_form: PROJECT_RATE_API_FORM,
    list: list_projects,
    create: |services, request| {
        let service = services.project_service(request, &signed_in(services)?)?;
        service.create(None).map_err(throwable)
    },
    save: |services, request, project| {
        let service = services.project_service(request, &signed_in(services)?)?;
        service.save_for_nobody(project).map_err(save_error)
    },
    delete: crate::project::service::delete,
    write: details::one_project,
};

/// `src/API/ActivityController.php`.
const ACTIVITIES: EntityApi = EntityApi {
    controller: "App\\API\\ActivityController",
    class: ACTIVITY,
    name: "activity",
    form: ACTIVITY_API_EDIT_FORM,
    comment: None,
    rate: Detail {
        class: ACTIVITY_RATE,
        find: activity::rates,
    },
    rate_form: ACTIVITY_RATE_API_FORM,
    list: list_activities,
    create: |services, request| {
        let service = services.activity_service(request, &signed_in(services)?)?;
        service.create(None).map_err(throwable)
    },
    save: |services, request, activity| {
        let service = services.activity_service(request, &signed_in(services)?)?;
        service.save(activity).map_err(save_error)
    },
    delete: crate::activity::service::delete,
    write: details::one_activity,
};

pub(super) fn classes(services: &Arc<Services>) -> [Class; 3] {
    let id = vec![Parameter::new("id").typed("int")];
    let name = "duplicateAction";
    let copy = action(services, PROJECTS.controller, name, id, duplicate_project);
    [
        CUSTOMERS.class(services),
        PROJECTS.class(services).with_method(copy),
        ACTIVITIES.class(services),
    ]
}

/// `BudgetExclusionStrategy`: the parts of the budget that the user can see.
pub(super) fn budget_of(services: &Services, entity: &Object) -> Result<Budget, Throwable> {
    let value = Value::Object(entity.clone());
    let sees_money = services.is_granted_on("budget", &value)?;
    let sees_time = services.is_granted_on("time", &value)?;
    Ok(match (sees_money, sees_time) {
        (true, true) => Budget::All,
        (true, false) => Budget::Money,
        (false, true) => Budget::Time,
        (false, false) => Budget::Hidden,
    })
}

/// `duplicateAction()` of `src/API/ProjectController.php`.
fn duplicate_project(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let project = PROJECTS.granted(services, arguments, &["edit"])?;
    deny_access_unless_granted(services, "create_project")?;
    deny_access_unless_granted(services, "create_activity")?;
    let name = read_text(&project, "name").map_err(throwable)?;
    let service = services.project_duplication(request, &signed_in(services)?)?;
    let copy = service
        .duplicate(&project, &format!("{name} [COPY]"))
        .map_err(save_error)?;
    let budget = budget_of(services, &copy)?;
    let copy = details::one_project(&copy, budget).map_err(throwable)?;
    response_with(&copy, 201)
}

/// The body of an action.
type Action =
    fn(&EntityApi, &Arc<Services>, &RequestHandle, &[Value]) -> Result<Response, Throwable>;

impl EntityApi {
    fn class(&'static self, services: &Arc<Services>) -> Class {
        let id = |name| Parameter::new(name).typed("int");
        let method = |name, parameters, body: Action| {
            action(
                services,
                self.controller,
                name,
                parameters,
                move |s, r, a| body(self, s, r, a),
            )
        };
        let one = |name, body| method(name, vec![id("id")], body);
        let detail = |name, detail, body| method(name, vec![id("id"), id(detail)], body);
        let list = action(services, self.controller, "cgetAction", vec![], self.list);
        let name = "postDefaultTeamAction";
        let gone = action(services, self.controller, name, vec![], gone);
        let class = Class::new(self.controller)
            .with_method(list)
            .with_method(one("getAction", Self::get))
            .with_method(method("postAction", vec![], Self::create))
            .with_method(one("patchAction", Self::change))
            .with_method(one("deleteAction", Self::delete))
            .with_method(one("metaAction", Self::change_meta))
            .with_method(one("getRatesAction", Self::list_rates))
            .with_method(one("postRateAction", Self::create_rate))
            .with_method(detail("deleteRateAction", "rateId", Self::delete_rate))
            .with_method(gone);
        if self.comment.is_none() {
            return class;
        }
        class
            .with_method(one("getCommentsAction", Self::list_comments))
            .with_method(one("postCommentAction", Self::create_comment))
            .with_method(detail("toggleCommentPin", "comment", Self::toggle_pin))
            .with_method(detail(
                "deleteCommentAction",
                "comment",
                Self::delete_comment,
            ))
    }

    /// The entity of the first argument, if the user has each of the
    /// permissions for it.
    pub(super) fn granted(
        &self,
        services: &Services,
        arguments: &[Value],
        attributes: &[&str],
    ) -> Result<Object, Throwable> {
        let entity = find(services, self.class, arguments.get(1).map_or(0, to_int))?;
        deny_unless_granted(services, &entity, attributes)?;
        Ok(entity)
    }

    /// `renderEntity()`.
    fn render(&self, services: &Services, entity: &Object) -> Result<Response, Throwable> {
        let budget = budget_of(services, entity)?;
        response(&(self.write)(entity, budget).map_err(throwable)?)
    }

    /// `getAction()`.
    fn get(
        &self,
        services: &Arc<Services>,
        _: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let entity = self.granted(services, arguments, &["view"])?;
        self.render(services, &entity)
    }

    /// Reads the data of the request into an entity, and stores it.
    fn submit(
        &self,
        services: &Arc<Services>,
        request: &RequestHandle,
        entity: &Object,
        date_format: &str,
    ) -> Result<Response, Throwable> {
        let value = Value::Object(entity.clone());
        let mut options = php_array![
            "include_budget" => services.is_granted_on("budget", &value)?,
            "include_time" => services.is_granted_on("time", &value)?,
        ];
        if self.class == PROJECT {
            options.insert("date_format", date_format.into());
        }
        let form = submitted(services, request, self.form, entity, options, Missing::Keep)?;
        if let Some(refusal) = refusal(&form, request)? {
            return Ok(refusal);
        }
        (self.save)(services, request, entity)?;
        self.render(services, entity)
    }

    /// `postAction()`.
    fn create(
        &self,
        services: &Arc<Services>,
        request: &RequestHandle,
        _: &[Value],
    ) -> Result<Response, Throwable> {
        deny_access_unless_granted(services, "API")?;
        deny_access_unless_granted(services, &format!("create_{}", self.name))?;
        let entity = (self.create)(services, request)?;
        self.submit(services, request, &entity, DATE_ONLY_FORMAT)
    }

    /// `patchAction()`.
    fn change(
        &self,
        services: &Arc<Services>,
        request: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let entity = self.granted(services, arguments, &["edit"])?;
        own_field::load(&services.configuration, &entity).map_err(throwable)?;
        self.submit(services, request, &entity, DATE_TIME_FORMAT)
    }

    /// `deleteAction()`.
    fn delete(
        &self,
        services: &Arc<Services>,
        _: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let entity = self.granted(services, arguments, &["delete"])?;
        deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
        (self.delete)(&services.database, &entity, None).map_err(throwable)?;
        no_content()
    }

    /// `metaAction()`.
    fn change_meta(
        &self,
        services: &Arc<Services>,
        request: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let entity = self.granted(services, arguments, &["edit"])?;
        change_field(services, request, &entity)?;
        (self.save)(services, request, &entity)?;
        self.render(services, &entity)
    }
}

/// `postDefaultTeamAction()`.
fn gone(services: &Arc<Services>, _: &RequestHandle, _: &[Value]) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    let message = "This endpoint was removed, use \"POST /api/teams/\" instead.";
    Err(HttpException::gone(HttpArgs::message(message)).throwable())
}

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
