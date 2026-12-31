//! `src/Form/UserEditType.php` and `UserCreateType.php`: the forms for the
//! account of a user and for a new user.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Value, php_array};
use symfony_form::callable::Callable;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{choice_type, password_type, repeated_type, text_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_options_resolver::OptionsResolver;

use super::entity::{
    COLOR_CHOICE_TYPE, MAIL_TYPE, TEAM_TYPE, TIMEZONE_TYPE, USER_LANGUAGE_TYPE, USER_LOCALE_TYPE,
};
use super::fields::YES_NO_TYPE;
use super::user::{USER_ROLE_TYPE, USER_TYPE};
use super::{FormContext, is_on, set_defaults};
use crate::doctrine::entity::{id_of, read_text, text};
use crate::doctrine::mapping::USER;
use crate::user::entity::{AUTH_INTERNAL, is_internal};
use crate::user::external::switch_to_internal;

/// `UserCreateType::class`.
pub const USER_CREATE_TYPE: &str = "App\\Form\\UserCreateType";

/// `UserEditType::class`.
pub const USER_EDIT_TYPE: &str = "App\\Form\\UserEditType";

/// The types of this file.
pub fn types(context: &Arc<FormContext>) -> Vec<FormTypeRef> {
    vec![
        Arc::new(UserCreateType(Arc::clone(context))),
        Arc::new(UserEditType(Arc::clone(context))),
    ]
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

/// Adds the field for the user to whom this user reports.
fn add_supervisor(builder: &dyn FormBuilderInterface, options: &PhpArray) -> Result<(), Error> {
    let edited = options.get(&Key::from("data")).and_then(Value::as_object);
    let ignored = match edited {
        Some(user) if id_of(user)?.is_some() => vec![Value::Object(Object::clone(user))],
        _ => Vec::new(),
    };
    let supervisor = php_array![
        "required" => false,
        "label" => "supervisor",
        "ignore_users" => PhpArray::list(ignored),
    ];
    builder.add("supervisor".into(), Some(USER_TYPE), supervisor)?;
    Ok(())
}

/// Adds the fields of `UserEditType` that the options ask for.
fn add_account(
    context: &FormContext,
    builder: &dyn FormBuilderInterface,
    options: &PhpArray,
) -> Result<(), Error> {
    let has_avatar = context.configuration.find("theme.avatar_url").is_truthy();
    add_person(builder, has_avatar)?;
    if is_on(options, "include_email") {
        builder.add("email".into(), Some(MAIL_TYPE), PhpArray::new())?;
    }
    if is_on(options, "include_preferences") {
        for (name, class) in [
            ("language", USER_LANGUAGE_TYPE),
            ("locale", USER_LOCALE_TYPE),
            ("timezone", TIMEZONE_TYPE),
        ] {
            builder.add(name.into(), Some(class), php_array!["required" => true])?;
        }
    }
    if is_on(options, "include_active_flag") {
        let enabled = php_array!["label" => "active", "help" => "active.help"];
        builder.add("enabled".into(), Some(YES_NO_TYPE), enabled)?;
    }
    if is_on(options, "include_supervisor") {
        add_supervisor(builder, options)?;
    }
    if is_on(options, "include_password_reset") {
        let system_account =
            php_array!["label" => "system_account", "help" => "system_account.help"];
        builder.add("systemAccount".into(), Some(YES_NO_TYPE), system_account)?;
        let reset = php_array![
            "label" => "force_password_change",
            "help" => "force_password_change_help",
            "required" => false,
        ];
        builder.add("requiresPasswordReset".into(), Some(YES_NO_TYPE), reset)?;
    }
    Ok(())
}

/// Adds the field with which a super administrator gives an account of LDAP or
/// SAML a password of this program.
fn add_authentication(
    context: &FormContext,
    builder: &dyn FormBuilderInterface,
    options: &PhpArray,
) -> Result<(), Error> {
    let edited = options.get(&Key::from("data")).and_then(Value::as_object);
    let Some(user) = edited else {
        return Ok(());
    };
    let is_allowed = is_on(options, "include_auth")
        && !is_internal(user)?
        && context.configuration.is_auth_change_allowed();
    if !is_allowed {
        return Ok(());
    }
    let current = read_text(user, "auth")?;
    let mut choices = PhpArray::new();
    choices.insert(current.to_uppercase().as_str(), Value::from(current));
    choices.insert("authentication.internal", Value::from(AUTH_INTERNAL));
    let setter = Callable::new(|arguments| {
        if let [Value::Object(user), auth, ..] = arguments
            && text(auth).as_deref() == Some(AUTH_INTERNAL)
        {
            switch_to_internal(user)?;
        }
        Ok(Value::Null)
    });
    let field = php_array![
        "label" => "authentication",
        "help" => "authentication.help",
        "choices" => choices,
        "setter" => setter.to_value(),
    ];
    builder.add("auth".into(), Some(choice_type::CLASS), field)?;
    Ok(())
}

/// The options that both forms have.
fn set_common_defaults(resolver: &OptionsResolver, groups: &[&str]) -> Result<(), Error> {
    let groups = groups.iter().copied().map(Value::from);
    set_defaults(
        resolver,
        [
            ("validation_groups", PhpArray::list(groups).into()),
            ("data_class", USER.into()),
            ("csrf_protection", true.into()),
            ("csrf_field_name", "_token".into()),
            ("csrf_token_id", "edit_user_profile".into()),
            ("include_active_flag", true.into()),
            ("include_preferences", true.into()),
            ("include_supervisor", true.into()),
            ("include_email", true.into()),
        ],
    )
}

/// `UserEditType`.
struct UserEditType(Arc<FormContext>);

impl FormTypeInterface for UserEditType {
    fn class(&self) -> &'static str {
        USER_EDIT_TYPE
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        if is_on(options, "include_username") {
            let username = php_array![
                "label" => "user_identifier",
                "help" => "user_identifier.help",
                "required" => true,
            ];
            builder.add("username".into(), Some(text_type::CLASS), username)?;
        }
        add_account(&self.0, builder, options)?;
        add_authentication(&self.0, builder, options)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_common_defaults(resolver, &["Profile", "Default"])?;
        set_defaults(
            resolver,
            [
                ("include_username", false.into()),
                ("include_auth", false.into()),
                ("include_password_reset", false.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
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
        add_account(&self.0, builder, options)?;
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
        set_common_defaults(resolver, &["UserCreate", "Registration", "Default"])?;
        set_defaults(
            resolver,
            [
                ("include_password_reset", true.into()),
                ("include_roles", false.into()),
                ("include_teams", false.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
