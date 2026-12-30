//! `src/Form/TeamEditForm.php` and `src/Form/Type/TeamMemberType.php`: the
//! form for a team and its members.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{collection_type, text_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::{FormTypeInterface, FormTypeRef};
use symfony_options_resolver::OptionsResolver;

use super::entity::COLOR_CHOICE_TYPE;
use super::fields::YES_NO_TYPE;
use super::user::USER_TYPE;
use super::{option, set_defaults};
use crate::doctrine::mapping::{TEAM, TEAM_MEMBER};
use crate::team::users;

/// `TeamEditForm::class`.
pub const TEAM_EDIT_FORM: &str = "App\\Form\\TeamEditForm";
/// `TeamMemberType::class`.
const TEAM_MEMBER_TYPE: &str = "App\\Form\\Type\\TeamMemberType";

/// The types of this file.
pub fn types() -> Vec<FormTypeRef> {
    vec![Arc::new(TeamEditForm), Arc::new(TeamMemberType)]
}

/// `TeamEditForm`.
struct TeamEditForm;

impl FormTypeInterface for TeamEditForm {
    fn class(&self) -> &'static str {
        TEAM_EDIT_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let users = match option(options, "data") {
            Value::Object(team) => users(&team)?,
            _ => Vec::new(),
        };
        let users = PhpArray::list(users.into_iter().map(Value::Object));
        let name = php_array![
            "label" => "name",
            "attr" => php_array!["autofocus" => "autofocus"],
        ];
        builder.add("name".into(), Some(text_type::CLASS), name)?;
        let color = php_array!["required" => false];
        builder.add("color".into(), Some(COLOR_CHOICE_TYPE), color)?;
        let members = php_array![
            "entry_type" => TEAM_MEMBER_TYPE,
            "entry_options" => php_array!["label" => false, "include_users" => users.clone()],
            "allow_add" => true,
            "by_reference" => false,
            "allow_delete" => true,
            "label" => "team.member",
            "translation_domain" => "teams",
        ];
        builder.add("members".into(), Some(collection_type::CLASS), members)?;
        // A script moves the user from this select box to the members.
        let others = php_array![
            "label" => "add_user.label",
            "help" => "team.add_user.help",
            "mapped" => false,
            "multiple" => false,
            "expanded" => false,
            "required" => false,
            "ignore_users" => users,
        ];
        builder.add("users".into(), Some(USER_TYPE), others)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let attributes = php_array!["data-form-event" => "kimai.teamUpdate"];
        set_defaults(
            resolver,
            [
                ("data_class", TEAM.into()),
                ("csrf_protection", true.into()),
                ("csrf_field_name", "_token".into()),
                ("csrf_token_id", "admin_team_edit".into()),
                ("attr", attributes.into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `TeamMemberType`: a user, and if this user leads the team.
struct TeamMemberType;

impl FormTypeInterface for TeamMemberType {
    fn class(&self) -> &'static str {
        TEAM_MEMBER_TYPE
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let user = php_array![
            "selectpicker" => false,
            "include_users" => option(options, "include_users"),
        ];
        builder.add("user".into(), Some(USER_TYPE), user)?;
        let teamlead = php_array!["label" => "teamlead"];
        builder.add("teamlead".into(), Some(YES_NO_TYPE), teamlead)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(
            resolver,
            [
                ("data_class", TEAM_MEMBER.into()),
                ("label", "user".into()),
                ("compound", true.into()),
                ("include_users", PhpArray::new().into()),
            ],
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
