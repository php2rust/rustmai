//! The rates and the comments of `src/API/CustomerController.php`,
//! `ProjectController.php` and `ActivityController.php`.

use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use php2rs_doctrine_orm::object::construct;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_core::exception::Error as SecurityError;

use super::api_entity::{Detail, EntityApi};
use super::api_form::{Missing, refusal, submitted};
use super::api_list::render_all;
use super::deny_access_unless_granted;
use super::entity_pages::signed_in;
use super::timesheet_form::find;
use crate::api::{details, entity, no_content, response};
use crate::doctrine::entity::{id, read, related, write};
use crate::doctrine::mapping::USER;
use crate::error::{message, throwable};
use crate::form::api::COMMENT_API_FORM;
use crate::services::Services;

/// Gives a rate or a comment as the serializer writes it.
type Write = fn(&Object) -> Result<Value, Thrown>;

/// `getRatesFor...()` and `getComments()`.
fn list(
    services: &Services,
    detail: &Detail,
    owner: &Object,
    write: Write,
) -> Result<Response, Throwable> {
    let manager = services.database.manager().map_err(throwable)?;
    let entities = (detail.find)(manager, owner).map_err(throwable)?;
    render_all(&entities, |entity| write(entity).map_err(throwable))
}

/// Reads the data of the request into a new rate or comment, and stores it.
fn submit(
    services: &Arc<Services>,
    request: &RequestHandle,
    form: &str,
    detail: &Object,
    write: Write,
) -> Result<Response, Throwable> {
    let options = php_array!["method" => "POST"];
    let form = submitted(services, request, form, detail, options, Missing::Keep)?;
    if let Some(refusal) = refusal(&form, request)? {
        return Ok(refusal);
    }
    services.database.store(detail).map_err(throwable)?;
    response(&write(detail).map_err(throwable)?)
}

impl EntityApi {
    /// The entity of the first argument, and a rate or a comment of the second
    /// one. Both must be there before a permission is necessary.
    fn entities(
        &self,
        services: &Services,
        arguments: &[Value],
        class: &str,
        attributes: &[&str],
    ) -> Result<(Object, Object), Throwable> {
        find(services, self.class, arguments.get(1).map_or(0, to_int))?;
        let detail = find(services, class, arguments.get(2).map_or(0, to_int))?;
        Ok((self.granted(services, arguments, attributes)?, detail))
    }

    /// A rate or a comment is of this entity.
    fn belongs(&self, detail: &Object, entity: &Object) -> Result<bool, Thrown> {
        let owner = related(detail, self.name)?;
        let owner = owner.as_ref().map(id).transpose()?;
        Ok(owner == Some(id(entity)?))
    }

    fn comments(&self) -> Result<&Detail, Throwable> {
        let comments = self.comment.as_ref();
        comments.ok_or_else(|| message("the entity has no comments"))
    }

    /// The comment of the arguments, if the user can change it.
    fn granted_comment(
        &self,
        services: &Services,
        arguments: &[Value],
    ) -> Result<Object, Throwable> {
        let class = self.comments()?.class;
        let attributes = ["view", "edit", "comments"];
        let (entity, comment) = self.entities(services, arguments, class, &attributes)?;
        if self.belongs(&comment, &entity).map_err(throwable)? {
            return Ok(comment);
        }
        let comment = id(&comment).map_err(throwable)?;
        let owner = id(&entity).map_err(throwable)?;
        let name = self.name;
        let message = format!("Comment {comment} does not belong to {name} {owner}");
        Err(throwable(SecurityError::access_denied(message)))
    }

    /// `getRatesAction()`.
    pub(super) fn list_rates(
        &self,
        services: &Arc<Services>,
        _: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let entity = self.granted(services, arguments, &["edit"])?;
        list(services, &self.rate, &entity, details::rate)
    }

    /// `postRateAction()`.
    pub(super) fn create_rate(
        &self,
        services: &Arc<Services>,
        request: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let entity = self.granted(services, arguments, &["edit"])?;
        let rate = construct(self.rate.class, &[]).map_err(throwable)?;
        write(&rate, self.name, Value::Object(entity)).map_err(throwable)?;
        submit(services, request, self.rate_form, &rate, details::rate)
    }

    /// `deleteRateAction()`.
    pub(super) fn delete_rate(
        &self,
        services: &Arc<Services>,
        _: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let (entity, rate) = self.entities(services, arguments, self.rate.class, &["edit"])?;
        deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
        if !self.belongs(&rate, &entity).map_err(throwable)? {
            let not_found = HttpException::not_found(HttpArgs::message("Not Found"));
            return Err(not_found.throwable());
        }
        services.database.remove(&rate).map_err(throwable)?;
        no_content()
    }

    /// `getCommentsAction()`.
    pub(super) fn list_comments(
        &self,
        services: &Arc<Services>,
        _: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let entity = self.granted(services, arguments, &["view", "comments"])?;
        list(services, self.comments()?, &entity, entity::comment)
    }

    /// `postCommentAction()`.
    pub(super) fn create_comment(
        &self,
        services: &Arc<Services>,
        request: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let entity = self.granted(services, arguments, &["view", "comments"])?;
        let comment = construct(self.comments()?.class, &[Value::Object(entity)]);
        let comment = comment.map_err(throwable)?;
        let author = find(services, USER, signed_in(services)?.id())?;
        write(&comment, "createdBy", Value::Object(author)).map_err(throwable)?;
        submit(
            services,
            request,
            COMMENT_API_FORM,
            &comment,
            entity::comment,
        )
    }

    /// `toggleCommentPin()`.
    pub(super) fn toggle_pin(
        &self,
        services: &Arc<Services>,
        _: &RequestHandle,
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
    pub(super) fn delete_comment(
        &self,
        services: &Arc<Services>,
        _: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let comment = self.granted_comment(services, arguments)?;
        services.database.remove(&comment).map_err(throwable)?;
        no_content()
    }
}
