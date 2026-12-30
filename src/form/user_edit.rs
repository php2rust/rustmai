//! `src/Form/UserCreateType.php` with the fields of its parent
//! `UserEditType.php`: the form for a new user.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{password_type, repeated_type, text_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_options_resolver::OptionsResolver;

use super::entity::{
    COLOR_CHOICE_TYPE, MAIL_TYPE, TEAM_TYPE, TIMEZONE_TYPE, USER_LANGUAGE_TYPE, USER_LOCALE_TYPE,
};
use super::fields::YES_NO_TYPE;
use super::user::{USER_ROLE_TYPE, USER_TYPE};
use super::{FormContext, is_on, set_defaults};
use crate::doctrine::mapping::USER;

/// `UserCreateType::class`.
pub const USER_CREATE_TYPE: &str = "App\\Form\\UserCreateType";

/// The types of this file.
pub fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    vec![Arc::new(UserCreateType(Arc::clone(context)))]
}

/// Adds the fields that can be empty, for the person who has the account.
fn add_person(builder: &dyn FormBuilderInterface, has_avatar: bool) -> Result<(), Error> {
    for (name, label) in [
        ("alias", "alias"),
        ("title", "title"),
        ("accountNumber", "account_number"),
    ] {
        let options = php_array!["label" => label, "required" => false];
        builder.add(name.into(), Some(text_type::CLASS), options)?;
    }
    if has_avatar {
        // `AvatarType` only has a label.
        let avatar = php_array!["label" => "avatar", "required" => false];
        builder.add("avatar".into(), Some(text_type::CLASS), avatar)?;
    }
    let color = php_array!["required" => false];
    builder.add("color".into(), Some(COLOR_CHOICE_TYPE), color)?;
    Ok(())
}

/// Adds the fields of `UserEditType` that the options ask for.
fn add_account(builder: &dyn FormBuilderInterface, options: &PhpArray) -> Result<(), Error> {
    builder.add("email".into(), Some(MAIL_TYPE), PhpArray::new())?;
    for (name, class) in [
        ("language", USER_LANGUAGE_TYPE),
        ("locale", USER_LOCALE_TYPE),
        ("timezone", TIMEZONE_TYPE),
    ] {
        builder.add(name.into(), Some(class), php_array!["required" => true])?;
    }
    let enabled = php_array!["label" => "active", "help" => "active.help"];
    builder.add("enabled".into(), Some(YES_NO_TYPE), enabled)?;
    if is_on(options, "include_supervisor") {
        let supervisor = php_array!["required" => false, "label" => "supervisor"];
        builder.add("supervisor".into(), Some(USER_TYPE), supervisor)?;
    }
    let system_account = php_array!["label" => "system_account", "help" => "system_account.help"];
    builder.add("systemAccount".into(), Some(YES_NO_TYPE), system_account)?;
    let reset = php_array![
        "label" => "force_password_change",
        "help" => "force_password_change_help",
        "required" => false,
    ];
    builder.add("requiresPasswordReset".into(), Some(YES_NO_TYPE), reset)?;
    Ok(())
}

/// `UserCreateType`.
struct UserCreateType(Arc<FormContext>);

/// Adds the field for the name and the two for the password.
fn add_credentials(builder: &dyn FormBuilderInterface) -> Result<(), Error> {
    let username = php_array![
        "label" => "username",
        "required" => true,
        "attr" => php_array!["autofocus" => "autofocus"],
    ];
    builder.add("username".into(), None, username)?;
    let secret = |label: &str| {
        php_array![
            "label" => label,
            "attr" => php_array!["autocomplete" => "new-password"],
            "block_prefix" => "secret",
        ]
    };
    let password = php_array![
        "required" => true,
        "type" => password_type::CLASS,
        "first_options" => secret("password"),
        "second_options" => secret("password_repeat"),
    ];
    builder.add("plainPassword".into(), Some(repeated_type::CLASS), password)?;
    Ok(())
}

impl FormTypeInterface for UserCreateType {
    fn class(&self) -> &'static str {
        USER_CREATE_TYPE
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        add_credentials(builder)?;
        let has_avatar = self.0.configuration.find("theme.avatar_url").is_truthy();
        add_person(builder, has_avatar)?;
        add_account(builder, options)?;
        let several = || {
            php_array![
                "multiple" => true,
                "expanded" => false,
                "required" => false,
            ]
        };
        if is_on(options, "include_teams") {
            builder.add("teams".into(), Some(TEAM_TYPE), several())?;
        }
        if is_on(options, "include_roles") {
            let mut roles = several();
            roles.insert("restrict_to_assignable", true.into());
            builder.add("roles".into(), Some(USER_ROLE_TYPE), roles)?;
        }
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let groups = ["UserCreate", "Registration", "Default"].map(Value::from);
        set_defaults(
            resolver,
            [
                ("validation_groups", PhpArray::list(groups).into()),
                ("data_class", USER.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "edit_user_profile".into()),
                ("include_supervisor", true.into()),
                ("include_roles", false.into()),
                ("include_teams", false.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
