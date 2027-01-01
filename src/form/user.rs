//! `src/Form/Type/UserType.php` and `UserRoleType.php`: the select boxes with
//! the users and with the roles.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::compare;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_doctrine_bridge::form::types::entity_type;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::choice_type;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_form::form_view::FormViewRef;
use symfony_options_resolver::{DefaultValue, Error as OptionsError, OptionsResolver};

use super::select::of_entity;
use super::{FormContext, merge_attributes, set_defaults};
use crate::color;
use crate::doctrine::entity::{id, id_of, read, text};
use crate::doctrine::mapping::USER;
use crate::repository::{choices, objects};
use crate::role::available_names;
use crate::user::{ROLE_USER, display_name_of, initials};

/// `UserType::class`.
pub const USER_TYPE: &str = "App\\Form\\Type\\UserType";

/// `UserRoleType::class`.
pub const USER_ROLE_TYPE: &str = "App\\Form\\Type\\UserRoleType";

/// The types of this file.
pub fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    vec![
        Arc::new(UserType(Arc::clone(context))),
        Arc::new(UserRoleType(Arc::clone(context))),
    ]
}

/// `UserRoleType`. It never has the role of all users.
struct UserRoleType(Arc<FormContext>);

impl FormTypeInterface for UserRoleType {
    fn class(&self) -> &'static str {
        USER_ROLE_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(choice_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let context = Arc::clone(&self.0);
        let roles = DefaultValue::lazy(move |options| {
            // The signed-in user must not give a role with more permissions.
            let is_limited = options.offset_get("restrict_to_assignable")?.is_truthy();
            let names = context
                .database
                .manager()
                .and_then(|manager| available_names(manager));
            let names = names.map_err(|error| OptionsError::other(error.class, error.message))?;
            let names = names.iter().map(String::as_str).filter(|name| {
                *name != ROLE_USER && (!is_limited || context.rules.user.can_assign_role(name))
            });
            Ok(PhpArray::from_iter(names.map(|name| (name, Value::from(name)))).into())
        });
        set_defaults(
            resolver,
            [
                ("label", "roles".into()),
                ("restrict_to_assignable", false.into()),
                ("choices", roles),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `UserType`.
struct UserType(Arc<FormContext>);

/// The ids of the stored users in an option, with the users.
fn users_of(option: &Value) -> Result<Vec<(i64, Object)>, Thrown> {
    let Value::Array(users) = option else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    for user in users.values().filter_map(Value::as_object) {
        if let Some(id) = id_of(user)? {
            found.push((id, user.clone()));
        }
    }
    Ok(found)
}

/// The signed-in user, if that is a system account.
fn current_system_account(context: &FormContext) -> Result<Option<Object>, Thrown> {
    let manager = context.database.manager()?;
    let user = run_now(manager.find(USER, context.viewer.id.into()))?;
    let Some(user) = user else {
        return Ok(None);
    };
    Ok(read(&user, "systemAccount")?.is_truthy().then_some(user))
}

/// The users that the signed-in user can select, by their display names. The
/// result does not have the users of `ignored`, and it has all of `included`,
/// also those that the user cannot select.
fn users(
    context: &FormContext,
    ignored: &Value,
    included: &Value,
    current: Option<Object>,
    includes_disabled: bool,
) -> Result<Value, Thrown> {
    let manager = context.database.manager()?;
    let builder = if includes_disabled {
        choices::all_users(manager, &context.viewer)?
    } else {
        choices::users(manager, &context.viewer)?
    };
    let ignored = users_of(ignored)?;
    let mut selected = Vec::new();
    for user in objects(&builder)? {
        let id = id(&user)?;
        if !ignored.iter().any(|(other, _)| *other == id) {
            selected.push((id, user));
        }
    }
    let current = current.map(|user| (context.viewer.id, user));
    for (id, user) in users_of(included)?.into_iter().chain(current) {
        if !selected.iter().any(|(other, _)| *other == id) {
            selected.push((id, user));
        }
    }
    let mut users = Vec::new();
    for (_, user) in selected {
        users.push((Value::from(display_name_of(&user)?), user));
    }
    users.sort_by(|(left, _), (right, _)| compare(left, right));
    let users = users.into_iter().map(|(_, user)| Value::Object(user));
    Ok(Value::Array(PhpArray::list(users)))
}

/// The attributes that a script shows in the select box.
fn attributes(user: &Object) -> Result<PhpArray, Thrown> {
    let name = display_name_of(user)?;
    let color = text(&read(user, "color")?).filter(|color| color != color::DEFAULT);
    let color = color.unwrap_or_else(|| color::for_text(&name).to_owned());
    Ok(php_array![
        "data-id" => id(user)?,
        "data-color" => color,
        "data-title" => read(user, "title")?,
        "data-username" => read(user, "username")?,
        "data-alias" => read(user, "alias")?,
        "data-initials" => initials(&name)?,
        "data-accountNumber" => read(user, "accountNumber")?,
        "data-display" => name,
    ])
}

impl FormTypeInterface for UserType {
    fn class(&self) -> &'static str {
        USER_TYPE
    }

    fn get_parent(&self) -> Option<String> {
        Some(entity_type::CLASS.to_owned())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let context = Arc::clone(&self.0);
        let users = DefaultValue::lazy(move |options| {
            let (includes_disabled, ignored, included, includes_current) = (
                options.offset_get("include_disabled")?.is_truthy(),
                options.offset_get("ignore_users")?,
                options.offset_get("include_users")?,
                options.offset_get("include_current_user_if_system_account")?,
            );
            let current = if includes_current.is_truthy() {
                current_system_account(&context)
            } else {
                Ok(None)
            };
            current
                .and_then(|current| {
                    users(&context, &ignored, &included, current, includes_disabled)
                })
                .map_err(|error| OptionsError::other(error.class, error.message))
        });
        set_defaults(
            resolver,
            [
                ("class", USER.into()),
                ("label", "user".into()),
                ("choice_label", of_entity(display_name_of)),
                ("choice_attr", of_entity(attributes)),
                ("choice_translation_domain", false.into()),
                ("choices", users),
                ("include_disabled", false.into()),
                ("ignore_users", PhpArray::new().into()),
                ("include_users", PhpArray::new().into()),
                ("include_current_user_if_system_account", false.into()),
            ],
        )
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, _: &PhpArray) -> Result<(), Error> {
        let names = "color,title,username,initials,accountNumber,alias";
        merge_attributes(
            view,
            [
                ("data-select-attributes", names.into()),
                ("data-renderer", "color".into()),
            ],
        );
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
