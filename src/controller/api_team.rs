//! `src/API/TeamController.php`: the teams in the API.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use super::api_form::{Missing, refusal, save_error, submitted};
use super::api_list::{Listed, page_of_query};
use super::entity_pages::signed_in;
use super::timesheet_form::find;
use super::{Body, action, deny_access_unless_granted, deny_access_unless_granted_on};
use crate::api::parameters::Parameters;
use crate::api::{entity, no_content, response};
use crate::doctrine::entity::{collection_items, has, read};
use crate::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, TEAM, USER};
use crate::error::throwable;
use crate::form::api::TEAM_API_EDIT_FORM;
use crate::repository::query::TeamQuery;
use crate::repository::team as repository;
use crate::services::Services;
use crate::team::service::{TeamService, delete as delete_team};
use crate::team::{Link, add_team, members, membership, remove_team};
use crate::user::User;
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
    let id = || vec![id_of("id")];
    let ids = || vec![id_of("id"), id_of("userId")];
    let method = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let mut class = Class::new(CLASS)
        .with_method(method("cgetAction", vec![], list))
        .with_method(method("getAction", id(), get))
        .with_method(method("postAction", vec![], create))
        .with_method(method("patchAction", id(), change))
        .with_method(method("deleteAction", id(), delete))
        .with_method(method("postMemberAction", ids(), add_member))
        .with_method(method("deleteMemberAction", ids(), remove_member));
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

/// The team of the first argument, if the user has the permission for it.
fn granted(services: &Services, arguments: &[Value], attribute: &str) -> Result<Object, Throwable> {
    let team = argument(services, arguments, 1, TEAM)?;
    deny_access_unless_granted(services, "API")?;
    deny_access_unless_granted_on(services, attribute, &Value::Object(team.clone()))?;
    Ok(team)
}

fn render(team: &Object) -> Result<Response, Throwable> {
    response(&entity::one_team(team).map_err(throwable)?)
}

fn bad_request(message: &str) -> Throwable {
    HttpException::bad_request(HttpArgs::message(message)).throwable()
}

/// `cgetAction()`.
fn list(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    deny_access_unless_granted(services, "view_team")?;
    let parameters = Parameters::of_query(request);
    let mut query = TeamQuery::new(services.viewer(&signed_in(services)?)?);
    page_of_query(&parameters, &mut query.base)?;
    let listed = Listed::find(
        services,
        &parameters,
        query.base.page,
        |manager| repository::find_all(manager, &query),
        |manager| repository::find(manager, &query),
    )?;
    listed.render(|team| entity::team(team).map_err(throwable))
}

/// `getAction($team)`.
fn get(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    render(&granted(services, arguments, "view")?)
}

/// `saveTeam($team)`, and the answer with the team.
fn save(
    services: &Services,
    request: &RequestHandle,
    team: &Object,
) -> Result<Response, Throwable> {
    let service = services.team_service(request, &signed_in(services)?)?;
    service.save(team).map_err(save_error)?;
    render(team)
}

/// `postAction()`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "API")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    deny_access_unless_granted(services, "create_team")?;
    let team = TeamService::create(&services.database, "").map_err(throwable)?;
    let options = PhpArray::new();
    let form = submitted(
        services,
        request,
        TEAM_API_EDIT_FORM,
        &team,
        options,
        Missing::Clear,
    )?;
    match refusal(&form, request)? {
        Some(refusal) => Ok(refusal),
        None => save(services, request, &team),
    }
}

/// `patchAction($team)`.
fn change(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let team = granted(services, arguments, "edit")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    let known = Parameters::of_body(request)
        .has("members")
        .then(|| members::collect(&team));
    let known = known.transpose().map_err(throwable)?;
    let options = PhpArray::new();
    let form = submitted(
        services,
        request,
        TEAM_API_EDIT_FORM,
        &team,
        options,
        Missing::Keep,
    )?;
    if let Some(refusal) = refusal(&form, request)? {
        return Ok(refusal);
    }
    if let Some(known) = known {
        let wanted = form.get("members").and_then(|field| field.get_data());
        let wanted = wanted.map_err(throwable)?;
        let replace = || {
            let wanted = collection_items(&wanted)?;
            members::replace(services.database.manager()?, &team, &wanted, known)
        };
        replace().map_err(throwable)?;
    }
    save(services, request, &team)
}

/// `deleteAction($team)`.
fn delete(
    services: &Arc<Services>,
    _: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let team = granted(services, arguments, "delete")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    delete_team(&services.database, &team).map_err(throwable)?;
    no_content()
}

/// `postMemberAction($team, $member)`.
fn add_member(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let user = argument(services, arguments, 2, USER)?;
    let team = granted(services, arguments, "edit")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    let member = User::from_entity(&user).map_err(throwable)?;
    deny_access_unless_granted_on(services, "access_user", &Value::new_object(member))?;
    if membership(&team, &user).map_err(throwable)?.is_some() {
        return Err(bad_request("User is already member of the team"));
    }
    add_team(&user, &team).map_err(throwable)?;
    save(services, request, &team)
}

/// `deleteMemberAction($team, $member)`. The permission `access_user` is not
/// necessary: without it, nobody could remove a disabled user.
fn remove_member(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let user = argument(services, arguments, 2, USER)?;
    let team = granted(services, arguments, "edit")?;
    deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
    let Some(member) = membership(&team, &user).map_err(throwable)? else {
        return Err(bad_request("User is not a member of the team"));
    };
    if read(&member, "teamlead").map_err(throwable)?.is_truthy() {
        return Err(bad_request("Cannot remove teamlead"));
    }
    remove_team(&user, &team).map_err(throwable)?;
    save(services, request, &team)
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
            return Err(bad_request(message));
        }
        (self.link)(&entity, &team, adds).map_err(throwable)?;
        services.database.store(&entity).map_err(throwable)?;
        render(&team)
    }
}
