//! What `src/Controller/CustomerController.php`, `ProjectController.php` and
//! `ActivityController.php` have in common: the pages for the teams, the
//! comments, the rates and the deletion of an entity.

use std::sync::Arc;

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use symfony_doctrine_bridge::form::values::QueryBuilderObject;
use symfony_form::extension::core::types::form_type;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::redirect_response::RedirectResponse;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use symfony_security_core::exception::Error as SecurityError;

use super::form_page::{UPDATE_ERROR, UPDATE_SUCCESS, flash_error, is_sent};
use super::page_setup::PageSetup;
use super::timesheet_form::find;
use super::{
    deny_access_unless_granted, deny_access_unless_granted_on, flash, redirect_to,
    redirect_to_route, render, url,
};
use crate::budget::{Owner, Statistic};
use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::RequestDatabase;
use crate::doctrine::entity::{id, read_text, related, write};
use crate::doctrine::getters::is_monthly_budget;
use crate::doctrine::mapping::USER;
use crate::error::{message, throwable};
use crate::form::team::TEAM_EDIT_FORM;
use crate::plugin::{Kind, Subject};
use crate::repository::query::Viewer;
use crate::services::Services;
use crate::team::add_teamlead;
use crate::team::service::TeamService;
use crate::user::User;

/// `TimesheetQuery::STATE_NOT_EXPORTED`.
pub(super) const NOT_EXPORTED: i64 = 5;

/// A class whose objects belong to an entity.
pub(super) struct Detail {
    pub(super) class: &'static str,
    pub(super) form: &'static str,
    /// The route of the page that adds an object.
    pub(super) add: &'static str,
}

/// The routes of the pages.
pub(super) struct Routes {
    pub(super) list: &'static str,
    pub(super) details: &'static str,
    pub(super) permissions: &'static str,
    pub(super) create_team: &'static str,
    pub(super) delete: &'static str,
    pub(super) edit_rate: &'static str,
}

/// The form that asks before an entity is deleted.
pub(super) struct Deletion {
    /// The event that the page sends after the deletion.
    pub(super) event: &'static str,
    /// The type of the field with the replacement.
    pub(super) field: &'static str,
    /// The entities that can be the replacement.
    pub(super) replacements:
        fn(&EntityManager, &Viewer, &Object, &DateTimeImmutable) -> Result<QueryBuilder, Thrown>,
    /// Deletes the entity, and gives what belongs to it to the replacement.
    pub(super) delete: fn(&RequestDatabase, &Object, Option<&Object>) -> Result<(), Thrown>,
}

/// The pages for the entities of one class.
pub(super) struct EntityPages {
    pub(super) class: &'static str,
    /// The name of the entity in the templates, which is also the directory of
    /// the templates and the property of a comment or a rate.
    pub(super) name: &'static str,
    pub(super) owner: Owner,
    pub(super) page_setup: fn() -> PageSetup,
    pub(super) routes: Routes,
    pub(super) rate: Detail,
    pub(super) permission_form: &'static str,
    /// Adds a team to the entity, or removes it.
    pub(super) link: fn(&Object, &Object, bool) -> Result<(), Thrown>,
    pub(super) deletion: Deletion,
}

/// Entities as an array of PHP.
pub(super) fn list(entities: Vec<Object>) -> Value {
    Value::Array(PhpArray::list(entities.into_iter().map(Value::Object)))
}

/// `getUser()` of a page for users.
pub fn signed_in(services: &Services) -> Result<User, Throwable> {
    let user = services.current_user()?;
    user.ok_or_else(|| message("the page needs a user"))
}

/// The time now for the signed-in user.
pub(super) fn now(user: &User) -> Result<DateTimeImmutable, Throwable> {
    let dates = DateTimeFactory::for_user(user).map_err(throwable)?;
    dates.date("now").map_err(throwable)
}

/// `flashUpdateException()` and `flashDeleteException()`.
pub fn flash_thrown(request: &RequestHandle, error: &Thrown, key: &str) -> Result<(), Throwable> {
    flash_error(request, &error.message.to_string_lossy(), key)
}

/// `redirectToRouteAfterCreate($route, $parameters)`: a script that sent the
/// form reads the address in a header.
///
/// # Errors
///
/// The address is empty.
pub fn redirect_after_create(url: &Value) -> Result<Response, Throwable> {
    let url = url.to_php_string().unwrap_or_default();
    let headers = [("x-modal-redirect", url.clone())];
    RedirectResponse::new(url, 201, headers)
        .map(Response::from)
        .map_err(throwable)
}

impl EntityPages {
    /// The entity of the argument `id`.
    pub(super) fn find(
        &self,
        services: &Services,
        arguments: &[Value],
    ) -> Result<Object, Throwable> {
        let id = arguments.get(1).map_or(0, to_int);
        find(services, self.class, id)
    }

    /// The entity of the argument `id`, if the user has the permission for
    /// it.
    pub(super) fn granted(
        &self,
        services: &Services,
        arguments: &[Value],
        attribute: &str,
    ) -> Result<Object, Throwable> {
        let entity = self.find(services, arguments)?;
        deny_access_unless_granted_on(services, attribute, &Value::Object(entity.clone()))?;
        Ok(entity)
    }

    fn template(&self, page: &str) -> String {
        format!("{}/{page}.html.twig", self.name)
    }

    /// The page with a form.
    pub(super) fn show(
        &self,
        services: &Services,
        request: &RequestHandle,
        page: &str,
        entity: &Object,
        form: &FormRef,
    ) -> Result<Response, Throwable> {
        let view = form.create_view(None).map_err(throwable)?;
        let parameters = php_array![
            "page_setup" => (self.page_setup)().value(),
            self.name => Value::Object(entity.clone()),
            "form" => view_object(&view),
        ];
        render(services, request, &self.template(page), parameters)
    }

    /// `redirectToRoute()` to the page of the entity.
    pub(super) fn redirect_to_details(
        &self,
        services: &Services,
        entity: &Object,
    ) -> Result<Response, Throwable> {
        let url = entity_url(services, self.routes.details, entity)?;
        redirect_to(url.to_php_string().unwrap_or_default(), 302)
    }

    /// `redirectToRouteAfterCreate()` to the page of the entity: the script
    /// of a dialog reads the address from the header.
    pub(super) fn redirect_after_create(
        &self,
        services: &Services,
        entity: &Object,
    ) -> Result<Response, Throwable> {
        redirect_after_create(&entity_url(services, self.routes.details, entity)?)
    }

    /// `teamPermissionsAction()`.
    pub(super) fn permissions(
        &self,
        services: &Arc<Services>,
        request: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let entity = self.find(services, arguments)?;
        let value = Value::Object(entity.clone());
        deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
        deny_access_unless_granted_on(services, "permissions", &value)?;
        let options = php_array![
            "action" => entity_url(services, self.routes.permissions, &entity)?,
            "method" => "POST",
        ];
        let form = services
            .form_factory(request, &signed_in(services)?)?
            .create(self.permission_form, value.clone(), options)
            .map_err(throwable)?;
        if is_sent(request, &form)? {
            let stored = match self.owner {
                // Kimai stores a customer without its service here.
                Owner::Customer => services.database.store(&entity),
                Owner::Project => Subject::new(&services.database, Kind::Project, &entity).store(),
                Owner::Activity => {
                    Subject::new(&services.database, Kind::Activity, &entity).store()
                }
            };
            match stored {
                Ok(()) => {
                    flash(request, "success", UPDATE_SUCCESS)?;
                    if services.is_granted_on("view", &value)? {
                        return self.redirect_to_details(services, &entity);
                    }
                    return redirect_to_route(services, request, self.routes.list);
                }
                Err(error) => flash_thrown(request, &error, UPDATE_ERROR)?,
            }
        }
        self.show(services, request, "permissions", &entity, &form)
    }

    /// `createTeam()`: a team with the name of the entity, which the user
    /// leads.
    pub(super) fn create_team(
        &self,
        services: &Arc<Services>,
        request: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let entity = self.find(services, arguments)?;
        deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
        deny_access_unless_granted(services, "create_team")?;
        let value = Value::Object(entity.clone());
        deny_access_unless_granted_on(services, "permissions", &value)?;
        let user = signed_in(services)?;
        let service = services.team_service(request, &user)?;
        let name = read_text(&entity, "name").map_err(throwable)?;
        let team = TeamService::create(&services.database, &name).map_err(throwable)?;
        add_teamlead(&team, &find(services, USER, user.id())?).map_err(throwable)?;
        (self.link)(&entity, &team, true).map_err(throwable)?;

        let options = php_array![
            "action" => entity_url(services, self.routes.create_team, &entity)?,
            "method" => "POST",
        ];
        let form = services
            .form_factory(request, &user)?
            .create(TEAM_EDIT_FORM, Value::Object(team.clone()), options)
            .map_err(throwable)?;
        if is_sent(request, &form)? {
            match service.save(&team) {
                Ok(()) => {
                    flash(request, "success", UPDATE_SUCCESS)?;
                    return self.redirect_after_create(services, &entity);
                }
                Err(error) => flash_thrown(request, &error.into_thrown(), UPDATE_ERROR)?,
            }
        }
        self.show(services, request, "form", &entity, &form)
    }

    /// The form that asks before the entity is deleted.
    fn delete_form(
        &self,
        services: &Arc<Services>,
        request: &RequestHandle,
        user: &User,
        entity: &Object,
    ) -> Result<FormRef, Throwable> {
        let attributes = php_array![
            "data-form-event" => self.deletion.event,
            "data-msg-success" => "action.delete.success",
            "data-msg-error" => "action.delete.error",
        ];
        let options = php_array!["attr" => attributes];
        let builder = services
            .form_factory(request, user)?
            .create_builder(form_type::CLASS, Value::Null, options)
            .map_err(throwable)?;
        let (database, viewer) = (Arc::clone(&services.database), services.viewer(user)?);
        let (replacements, today) = (self.deletion.replacements, now(user)?);
        let deleted = entity.clone();
        let others = QueryBuilderObject::value(Arc::new(move || {
            replacements(database.manager()?, &viewer, &deleted, &today)
        }));
        let options = php_array!["query_builder" => others, "required" => false];
        builder
            .add(self.name.into(), Some(self.deletion.field), options)
            .map_err(throwable)?;
        let action = entity_url(services, self.routes.delete, entity)?;
        let action = action.to_php_string().unwrap_or_default();
        builder
            .set_action(&action.to_string_lossy())
            .map_err(throwable)?;
        builder.set_method("POST").map_err(throwable)?;
        builder.get_form().map_err(throwable)
    }

    /// `deleteAction()`.
    pub(super) fn delete(
        &self,
        services: &Arc<Services>,
        request: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let entity = self.find(services, arguments)?;
        let value = Value::Object(entity.clone());
        deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
        deny_access_unless_granted_on(services, "delete", &value)?;
        let entity_id = id(&entity).map_err(throwable)?;
        let statistic = Statistic::load(&services.database, self.owner, entity_id, None);
        let statistic = statistic.map_err(throwable)?;
        let form = self.delete_form(services, request, &signed_in(services)?, &entity)?;
        if is_sent(request, &form)? {
            let field = form.get(self.name).map_err(throwable)?;
            let replacement = field.get_data().map_err(throwable)?;
            match (self.deletion.delete)(&services.database, &entity, replacement.as_object()) {
                Ok(()) => flash(request, "success", "action.delete.success")?,
                Err(error) => flash_thrown(request, &error, "action.delete.error")?,
            }
            return redirect_to_route(services, request, self.routes.list);
        }
        let view = form.create_view(None).map_err(throwable)?;
        let parameters = php_array![
            "page_setup" => (self.page_setup)().value(),
            self.name => value,
            "stats" => php_array![
                "counter" => statistic.counter,
                "duration" => statistic.duration,
            ],
            "form" => view_object(&view),
        ];
        render(services, request, &self.template("delete"), parameters)
    }

    /// `getBudgetStatisticModel()`, for a user who sees a budget.
    pub(super) fn statistic(
        &self,
        services: &Services,
        entity: &Object,
        now: &DateTimeImmutable,
    ) -> Result<Value, Throwable> {
        let value = Value::Object(entity.clone());
        if !services.is_granted_on("budget", &value)? && !services.is_granted_on("time", &value)? {
            return Ok(Value::Null);
        }
        let load = || {
            let month = is_monthly_budget(entity)?.then_some(now);
            Statistic::load(&services.database, self.owner, id(entity)?, month)
        };
        load().map(|statistic| statistic.value()).map_err(throwable)
    }

    /// A new comment of the user, and `getCommentForm($comment)`.
    pub(super) fn comment_form(
        comments: &Detail,
        services: &Services,
        request: &RequestHandle,
        user: &User,
        entity: &Object,
    ) -> Result<(Object, FormRef), Throwable> {
        let comment = construct(comments.class, &[Value::Object(entity.clone())]);
        let comment = comment.map_err(throwable)?;
        let author = find(services, USER, user.id())?;
        write(&comment, "createdBy", Value::Object(author)).map_err(throwable)?;
        let options = php_array![
            "action" => entity_url(services, comments.add, entity)?,
            "method" => "POST",
        ];
        let form = services
            .form_factory(request, user)?
            .create(comments.form, Value::Object(comment.clone()), options)
            .map_err(throwable)?;
        Ok((comment, form))
    }

    /// `addCommentAction()`.
    pub(super) fn add_comment(
        &self,
        comments: &Detail,
        services: &Arc<Services>,
        request: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let entity = self.granted(services, arguments, "comments")?;
        let user = signed_in(services)?;
        let (comment, form) = Self::comment_form(comments, services, request, &user, &entity)?;
        if is_sent(request, &form)?
            && let Err(error) = services.database.store(&comment)
        {
            flash_thrown(request, &error, UPDATE_ERROR)?;
        }
        self.redirect_to_details(services, &entity)
    }

    /// `rateFormAction()`.
    fn save_rate(
        &self,
        services: &Arc<Services>,
        request: &RequestHandle,
        entity: &Object,
        rate: &Object,
        action: Value,
    ) -> Result<Response, Throwable> {
        let options = php_array!["action" => action, "method" => "POST"];
        let form = services
            .form_factory(request, &signed_in(services)?)?
            .create(self.rate.form, Value::Object(rate.clone()), options)
            .map_err(throwable)?;
        if is_sent(request, &form)? {
            match services.database.store(rate) {
                Ok(()) => {
                    flash(request, "success", UPDATE_SUCCESS)?;
                    return self.redirect_to_details(services, entity);
                }
                Err(error) => flash_thrown(request, &error, UPDATE_ERROR)?,
            }
        }
        self.show(services, request, "form", entity, &form)
    }

    /// `addRateAction()`.
    pub(super) fn add_rate(
        &self,
        services: &Arc<Services>,
        request: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        let entity = self.granted(services, arguments, "edit")?;
        let rate = construct(self.rate.class, &[]).map_err(throwable)?;
        write(&rate, self.name, Value::Object(entity.clone())).map_err(throwable)?;
        let action = entity_url(services, self.rate.add, &entity)?;
        self.save_rate(services, request, &entity, &rate, action)
    }

    /// `editRateAction()`.
    pub(super) fn edit_rate(
        &self,
        services: &Arc<Services>,
        request: &RequestHandle,
        arguments: &[Value],
    ) -> Result<Response, Throwable> {
        // The arguments are entities before a permission is necessary.
        let entity = self.find(services, arguments)?;
        let rate_id = arguments.get(2).map_or(0, to_int);
        let rate = find(services, self.rate.class, rate_id)?;
        deny_access_unless_granted_on(services, "edit", &Value::Object(entity.clone()))?;
        let entity_id = id(&entity).map_err(throwable)?;
        let owner = related(&rate, self.name).map_err(throwable)?;
        let owner_id = owner.as_ref().map(id).transpose().map_err(throwable)?;
        if owner_id != Some(entity_id) {
            let name = self.name;
            let message = format!("Trying to edit rate and {name} that do not belong together.");
            return Err(throwable(SecurityError::access_denied(message)));
        }
        let parameters = php_array!["id" => entity_id, "rate" => rate_id];
        let action = url(services, self.routes.edit_rate, parameters)?;
        self.save_rate(services, request, &entity, &rate, action)
    }
}

/// The address of a page of a stored entity.
pub(super) fn entity_url(
    services: &Services,
    route: &str,
    entity: &Object,
) -> Result<Value, Throwable> {
    let id = id(entity).map_err(throwable)?;
    url(services, route, php_array!["id" => id])
}

/// The teams of an entity are for a user who can know them.
pub(super) fn can_see_teams(services: &Services, entity: &Object) -> Result<bool, Throwable> {
    let value = Value::Object(entity.clone());
    Ok(services.is_granted_on("permissions", &value)?
        || services.is_granted_on("details", &value)?
        || services.is_granted("view_team")?)
}

/// The addresses of the export and of the invoices with these parameters, for
/// a user who can use them.
pub(super) fn links(
    services: &Services,
    export: PhpArray,
    invoice: PhpArray,
) -> Result<[Value; 2], Throwable> {
    let link = |permission, route, parameters| {
        if services.is_granted(permission)? {
            url(services, route, parameters)
        } else {
            Ok(Value::Null)
        }
    };
    Ok([
        link("create_export", "export", export)?,
        link("view_invoice", "invoice", invoice)?,
    ])
}

/// The addresses of the export and of the invoices with the open records of
/// a customer. `project` is the id of one project, or an empty text for all of
/// them.
pub(super) fn export_links(
    services: &Services,
    customer: &Object,
    project: &Value,
) -> Result<[Value; 2], Throwable> {
    let invoice = php_array![
        "customers[]" => id(customer).map_err(throwable)?,
        "projects[]" => project.clone(),
        "daterange" => "",
        "exported" => NOT_EXPORTED,
    ];
    let (mut export, mut invoice) = (invoice.clone(), invoice);
    export.insert("preview", true.into());
    for parameters in [&mut export, &mut invoice] {
        parameters.insert("billable", true.into());
    }
    links(services, export, invoice)
}
