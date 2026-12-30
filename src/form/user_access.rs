//! `src/Form/UserPasswordType.php`, `UserRolesType.php` and
//! `UserTeamsType.php`: the forms for what a user can do and see.

use std::any::Any;
use std::sync::{Arc, Mutex, PoisonError};

use php2rs_compatibility_tools::value::{PhpArray, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{password_type, repeated_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_form::{form_event, form_events};
use symfony_options_resolver::{DefaultValue, OptionsResolver};
use symfony_validator::constraint::Constraint;
use symfony_validator::validator::ConstraintObject;

use super::entity::TEAM_TYPE;
use super::user::USER_ROLE_TYPE;
use super::{FormContext, is_on, set_defaults};
use crate::doctrine::mapping::USER;
use crate::user::entity::add_role;
use crate::user::stored_roles;
use crate::validator::password;

/// `UserPasswordType::class`.
pub const USER_PASSWORD_TYPE: &str = "App\\Form\\UserPasswordType";
/// `UserRolesType::class`.
pub const USER_ROLES_TYPE: &str = "App\\Form\\UserRolesType";
/// `UserTeamsType::class`.
pub const USER_TEAMS_TYPE: &str = "App\\Form\\UserTeamsType";

/// The types of this file.
pub fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    vec![
        Arc::new(UserPasswordType),
        Arc::new(UserRolesType(Arc::clone(context))),
        Arc::new(UserTeamsType),
    ]
}

/// The options that each form for a user has.
fn set_user_defaults(resolver: &OptionsResolver, token: &str) -> Result<(), Error> {
    set_defaults(
        resolver,
        [
            ("data_class", USER.into()),
            ("csrf_protection", true.into()),
            ("csrf_field_name", "_token".into()),
            ("csrf_token_id", token.into()),
        ],
    )
}

/// `UserPasswordType`.
struct UserPasswordType;

impl FormTypeInterface for UserPasswordType {
    fn class(&self) -> &'static str {
        USER_PASSWORD_TYPE
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let secret = |label: &str, kind: &str| {
            php_array![
                "label" => label,
                "attr" => php_array!["autocomplete" => kind],
                "block_prefix" => "secret",
            ]
        };
        if is_on(options, "require_current_password") {
            let mut current = secret("password_current", "current-password");
            current.insert("mapped", false.into());
            let constraint: Arc<dyn Constraint> = Arc::new(password::current());
            current.insert("constraints", ConstraintObject::list(&[constraint]));
            let class = Some(password_type::CLASS);
            builder.add("currentPassword".into(), class, current)?;
        }
        let password = php_array![
            "type" => password_type::CLASS,
            "first_options" => secret("password", "new-password"),
            "second_options" => secret("password_repeat", "new-password"),
        ];
        builder.add("plainPassword".into(), Some(repeated_type::CLASS), password)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_user_defaults(resolver, "edit_user_password")?;
        let constraints = DefaultValue::lazy(|options| {
            let mut constraints: Vec<Arc<dyn Constraint>> = Vec::new();
            if options.offset_get("deny_current_password")?.is_truthy() {
                constraints.push(Arc::new(password::NotCurrentPassword::new()));
            }
            Ok(ConstraintObject::list(&constraints))
        });
        set_defaults(
            resolver,
            [
                (
                    "validation_groups",
                    PhpArray::list([password::UPDATE.into()]).into(),
                ),
                // Only for users who change their own password.
                ("require_current_password", false.into()),
                ("deny_current_password", false.into()),
                ("constraints", constraints),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `UserRolesType`.
struct UserRolesType(Arc<FormContext>);

impl FormTypeInterface for UserRolesType {
    fn class(&self) -> &'static str {
        USER_ROLES_TYPE
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let roles = php_array![
            "multiple" => true,
            "expanded" => true,
            "restrict_to_assignable" => true,
        ];
        builder.add("roles".into(), Some(USER_ROLE_TYPE), roles)?;

        // The form does not show the roles that the signed-in user cannot
        // give, so it would remove them. The user keeps them.
        let kept = Arc::new(Mutex::new(Vec::new()));
        let (context, found) = (Arc::clone(&self.0), Arc::clone(&kept));
        let remember = form_event::listener(move |event| {
            if let Some(user) = event.get_data().as_object() {
                let roles = stored_roles(user)?.into_iter();
                let roles = roles.filter(|role| !context.rules.user.can_assign_role(role));
                *found.lock().unwrap_or_else(PoisonError::into_inner) = roles.collect();
            }
            Ok(())
        });
        builder.add_event_listener(form_events::PRE_SET_DATA, remember, 0)?;
        let restore = form_event::listener(move |event| {
            if let Some(user) = event.get_data().as_object() {
                for role in &*kept.lock().unwrap_or_else(PoisonError::into_inner) {
                    add_role(user, role)?;
                }
            }
            Ok(())
        });
        builder.add_event_listener(form_events::POST_SUBMIT, restore, 0)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_user_defaults(resolver, "edit_user_roles")?;
        let groups = PhpArray::list(["RolesUpdate".into()]);
        set_defaults(resolver, [("validation_groups", groups.into())])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `UserTeamsType`.
struct UserTeamsType;

impl FormTypeInterface for UserTeamsType {
    fn class(&self) -> &'static str {
        USER_TEAMS_TYPE
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let teams = php_array!["multiple" => true, "expanded" => true];
        builder.add("teams".into(), Some(TEAM_TYPE), teams)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_user_defaults(resolver, "edit_user_teams")
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
