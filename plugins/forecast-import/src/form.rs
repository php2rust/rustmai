//! `Form/`: the connection to Forecast, the target of a person or a project,
//! and the tags of plans that are not certain.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, related, text};
use kimai_rs::form::fields::DATE_PICKER_TYPE;
use kimai_rs::form::multi_update::values;
use kimai_rs::form::select::CUSTOMER_TYPE;
use kimai_rs::form::timesheet::{Selection, add_project};
use kimai_rs::form::user::USER_TYPE;
use kimai_rs::form::{FormContext, define, is_on, option, query, set_defaults};
use kimai_rs::repository::choices;
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{
    checkbox_type, choice_type, password_type, text_type, textarea_type,
};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraint::Constraint;
use symfony_validator::constraints::Common;
use symfony_validator::constraints::callback::{Callback, CallbackTarget};
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::constraints::not_blank::{NotBlank, NotBlankOptions};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::constraints::regex::{Regex, RegexOptions};
use symfony_validator::exception::Error as ValidatorError;
use symfony_validator::validator::ConstraintObject;

use crate::reservation::Reservations;
use crate::target::{Kind, Target};

pub(crate) const CONNECT_FORM: &str = "KimaiPlugin\\ForecastImportBundle\\Form\\ConnectForm";
pub(crate) const PERSON_FORM: &str = "KimaiPlugin\\ForecastImportBundle\\Form\\PersonMappingForm";
pub(crate) const PROJECT_FORM: &str = "KimaiPlugin\\ForecastImportBundle\\Form\\ProjectMappingForm";
pub(crate) const TAGS_FORM: &str = "KimaiPlugin\\ForecastImportBundle\\Form\\TentativeTagsForm";

/// The option of [`CONNECT_FORM`] if a token is stored.
pub(crate) const HAS_TOKEN: &str = "token_saved";
/// The field and the option of [`TAGS_FORM`].
pub(crate) const TAGS: &str = "tags";
const LONGEST_COMMENT: i64 = 1000;

/// A field with a name, a class and options.
type Field = (&'static str, &'static str, PhpArray);

pub(crate) fn all(context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
    vec![
        Arc::new(ConnectForm),
        Arc::new(PersonForm),
        Arc::new(ProjectForm(Arc::clone(context))),
        Arc::new(TagsForm),
    ]
}

fn add_all(
    builder: &dyn FormBuilderInterface,
    fields: impl IntoIterator<Item = Field>,
) -> Result<(), Error> {
    for (name, class, options) in fields {
        builder.add(name.into(), Some(class), options)?;
    }
    Ok(())
}

/// A text of this plugin.
fn label(name: &str) -> String {
    format!("forecast_import.{name}")
}

/// The options of a rule are not valid.
fn refused(error: &ValidatorError) -> Error {
    Error::from(error.to_thrown())
}

/// `ConnectForm`.
struct ConnectForm;

/// The rule for the number of an account.
fn is_number() -> Result<Value, ValidatorError> {
    let options = RegexOptions {
        pattern: Some(r"/^\d+$/".into()),
        message: Some(label("account_id_invalid")),
        ..RegexOptions::default()
    };
    Ok(ConstraintObject::list(&[
        Arc::new(NotBlank::new(NotBlankOptions::default())),
        Arc::new(Regex::new(options)?),
    ]))
}

impl FormTypeInterface for ConnectForm {
    fn class(&self) -> &'static str {
        CONNECT_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let has_token = is_on(options, HAS_TOKEN);
        let account = php_array![
            "label" => label("account_id"),
            "help" => label("account_id_help"),
            "constraints" => is_number().map_err(|error| refused(&error))?,
        ];
        let help = if has_token {
            "token_help_saved"
        } else {
            "token_help"
        };
        let token = php_array![
            "label" => label("token"),
            "help" => label(help),
            "always_empty" => true,
            "required" => !has_token,
            "attr" => php_array!["autocomplete" => "off"],
        ];
        let choice = |name: &str| {
            php_array![
                "label" => label(name),
                "help" => label(&format!("{name}_help")),
                "required" => false,
            ]
        };
        let is_set = || ConstraintObject::list(&[Arc::new(NotNull::default_constraint())]);
        let begin = php_array![
            "label" => label("begin"),
            "help" => label("begin_help"),
            "constraints" => is_set(),
        ];
        let end = php_array!["label" => label("end"), "constraints" => is_set()];
        let fields = [
            ("accountId", text_type::CLASS, account),
            ("token", password_type::CLASS, token),
            ("remember", checkbox_type::CLASS, choice("remember_token")),
            ("begin", DATE_PICKER_TYPE, begin),
            ("end", DATE_PICKER_TYPE, end),
            (
                "assignmentNotes",
                checkbox_type::CLASS,
                choice("assignment_notes"),
            ),
            (
                "projectNotes",
                checkbox_type::CLASS,
                choice("project_notes"),
            ),
        ];
        add_all(builder, fields)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, HAS_TOKEN, &["bool"], false)?;
        protect(resolver, "forecast_import_connect", PhpArray::new())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The options of a form with a token against foreign requests.
fn protect(resolver: &OptionsResolver, token: &str, more: PhpArray) -> Result<(), Error> {
    set_defaults(
        resolver,
        [
            ("csrf_protection", true.into()),
            ("csrf_token_id", token.into()),
        ],
    )?;
    if more.is_empty() {
        return Ok(());
    }
    set_defaults(resolver, [("attr", more.into())])
}

/// `MappingData::fromTarget($target, $default)`: the values of the fields.
pub(crate) fn from_target(target: Option<&Target>, default: Kind) -> PhpArray {
    let object = |object: Option<&Object>| object.cloned().map_or(Value::Null, Value::Object);
    let action = target.map_or(default, |target| target.kind);
    let comment = target.and_then(|target| target.comment.as_deref());
    let reservation = target.and_then(|target| target.reservation);
    php_array![
        "action" => action.name(),
        "user" => object(target.and_then(|target| target.user.as_ref())),
        "customer" => object(target.and_then(|target| target.customer.as_ref())),
        "project" => object(target.and_then(|target| target.project.as_ref())),
        "reservation" => reservation.map_or(Value::Null, |id| id.to_string().into()),
        "comment" => comment.map_or(Value::Null, Value::from),
    ]
}

/// The action and the entities of the fields.
struct Choice {
    kind: Kind,
    user: Option<Object>,
    customer: Option<Object>,
    project: Option<Object>,
    reservation: Option<i64>,
}

fn object(values: &PhpArray, name: &str) -> Option<Object> {
    option(values, name).as_object().cloned()
}

impl Choice {
    fn new(values: &PhpArray) -> Self {
        let kind = text(&option(values, "action"));
        let kind = kind.and_then(|kind| Kind::named(&kind));
        let reservation = option(values, "reservation");
        let has_reservation = text(&reservation).is_some_and(|key| !key.is_empty());
        Self {
            kind: kind.unwrap_or(Kind::Skip),
            user: object(values, "user"),
            customer: object(values, "customer"),
            project: object(values, "project"),
            reservation: has_reservation.then(|| to_int(&reservation)),
        }
    }

    /// The field that the action needs, and the message if it is empty or wrong.
    fn problem(&self) -> Result<Option<(&'static str, &'static str)>, Thrown> {
        let problem = match self.kind {
            Kind::User if self.user.is_none() => ("user", "choose_user"),
            Kind::Reservation if self.reservation.is_none() => {
                ("reservation", "choose_reservation")
            }
            Kind::Work if !self.is_project_of_customer()? => {
                ("project", "project_of_other_customer")
            }
            _ => return Ok(None),
        };
        Ok(Some(problem))
    }

    fn is_project_of_customer(&self) -> Result<bool, Thrown> {
        let Some(project) = &self.project else {
            return Ok(true);
        };
        let owner = related(project, "customer")?;
        let owner = owner.as_ref().map(id).transpose()?;
        let customer = self.customer.as_ref().map(id).transpose()?;
        Ok(owner == customer)
    }
}

/// `toTarget()` of a valid form.
pub(crate) fn to_target(values: &PhpArray) -> Target {
    let choice = Choice::new(values);
    let target = match (choice.kind, choice.user, choice.customer) {
        (Kind::User, Some(user), _) => Target::user(user),
        (Kind::Work, _, Some(customer)) => Target::work(customer, choice.project),
        (Kind::TimeOff, _, _) => Target::new(Kind::TimeOff),
        (Kind::Reservation, _, _) => choice
            .reservation
            .map_or_else(|| Target::new(Kind::Skip), Target::reservation),
        _ => Target::new(Kind::Skip),
    };
    let comment = text(&option(values, "comment"));
    target.with_comment(comment.as_deref())
}

/// `MappingData::validate($context)`.
fn is_complete() -> Callback {
    let target = CallbackTarget::closure(|value, context, _| {
        let choice = Choice::new(&values(value));
        let needs_customer = choice.kind == Kind::Work && choice.customer.is_none();
        let customer = needs_customer.then_some(("customer", "choose_customer"));
        for (field, message) in customer.into_iter().chain(choice.problem()?) {
            context
                .build_violation(label(message).as_str())?
                .at_path(field)
                .set_translation_domain("messages")
                .add_violation()?;
        }
        Ok(())
    });
    Callback::new(target, Common::default())
}

/// The options of the two forms for a target.
fn mapping_options(resolver: &OptionsResolver) -> Result<(), Error> {
    let rules = ConstraintObject::list(&[Arc::new(is_complete())]);
    set_defaults(
        resolver,
        [
            ("data_class", StdClass::CLASS.into()),
            ("constraints", rules.into()),
        ],
    )?;
    // The list shows the row again after this event.
    let event = php_array!["data-form-event" => "forecast_import.mapping"];
    protect(resolver, "forecast_import_mapping", event)
}

/// The field for the kind of the target.
fn action(help: &str, kinds: &[(&str, Kind)]) -> Field {
    let choices = kinds
        .iter()
        .map(|(name, kind)| (label(name), Value::from(kind.name())));
    let options = php_array![
        "label" => label("action"),
        "help" => label(help),
        "expanded" => true,
        "choices" => choices.collect::<PhpArray>(),
    ];
    ("action", choice_type::CLASS, options)
}

/// `PersonMappingForm`.
struct PersonForm;

impl FormTypeInterface for PersonForm {
    fn class(&self) -> &'static str {
        PERSON_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let kinds = [
            ("action_user", Kind::User),
            ("action_skip_person", Kind::Skip),
        ];
        let user = php_array![
            "label" => "user",
            "required" => false,
            "include_disabled" => true,
        ];
        let fields = [
            action("action_help_person", &kinds),
            ("user", USER_TYPE, user),
        ];
        add_all(builder, fields)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        mapping_options(resolver)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ProjectMappingForm`.
struct ProjectForm(Arc<FormContext>);

/// The reservations that the user can select, with the selected one, also if it
/// is in the archive.
fn reservations(
    database: &RequestDatabase,
    selected: Option<i64>,
) -> Result<Vec<(String, Value)>, Thrown> {
    let reservations = Reservations::new(database);
    let mut choices = reservations.selectable()?;
    let name;
    if let Some(selected) = selected
        && !choices.iter().any(|(id, _)| *id == selected)
    {
        name = reservations.name(selected)?;
        choices.push((selected, &name));
    }
    let choices = choices.into_iter();
    Ok(choices
        .map(|(id, name)| (name.to_owned(), id.to_string().into()))
        .collect())
}

impl ProjectForm {
    fn add_work(&self, builder: &dyn FormBuilderInterface, choice: Choice) -> Result<(), Error> {
        let customer = choice.customer.as_ref().map(id).transpose()?;
        let customer: Vec<i64> = customer.into_iter().collect();
        let customers = query(&self.0, move |context| {
            let manager = context.database.manager()?;
            choices::customers(manager, &context.viewer, &customer, None)
        });
        let customer = php_array![
            "label" => "customer",
            "required" => false,
            "placeholder" => "",
            "query_builder" => customers,
            "project_enabled" => true,
        ];
        builder.add("customer".into(), Some(CUSTOMER_TYPE), customer)?;
        let selection = Selection {
            is_new: false,
            customer: choice.customer,
            project: choice.project,
            activity: None,
        };
        let project = php_array![
            "label" => "project",
            "required" => false,
            "activity_enabled" => false,
        ];
        add_project(&self.0, builder, &selection, &project)
    }
}

impl FormTypeInterface for ProjectForm {
    fn class(&self) -> &'static str {
        PROJECT_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let data = builder.get_data();
        let choice = Choice::new(&values(&data));
        let reservations = reservations(&self.0.database, choice.reservation)?;
        let mut kinds = vec![
            ("action_work", Kind::Work),
            ("action_time_off", Kind::TimeOff),
        ];
        if !reservations.is_empty() {
            kinds.push(("action_reservation", Kind::Reservation));
        }
        kinds.push(("action_skip_project", Kind::Skip));
        add_all(builder, [action("action_help_project", &kinds)])?;
        if !reservations.is_empty() {
            let options = php_array![
                "label" => label("reservation"),
                "help" => label("reservation_help"),
                "required" => false,
                "placeholder" => "",
                "choices" => reservations.into_iter().collect::<PhpArray>(),
                "choice_translation_domain" => false,
            ];
            add_all(builder, [("reservation", choice_type::CLASS, options)])?;
        }
        self.add_work(builder, choice)?;
        let length = LengthOptions {
            max: Some(LONGEST_COMMENT),
            ..LengthOptions::default()
        };
        let length: Arc<dyn Constraint> =
            Arc::new(Length::new(length).map_err(|error| refused(&error))?);
        let comment = php_array![
            "label" => "comment",
            "help" => label("comment_help"),
            "required" => false,
            "attr" => php_array!["rows" => 2, "maxlength" => LONGEST_COMMENT],
            "constraints" => ConstraintObject::list(&[length]),
        ];
        add_all(builder, [("comment", textarea_type::CLASS, comment)])
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        mapping_options(resolver)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `TentativeTagsForm`.
struct TagsForm;

impl FormTypeInterface for TagsForm {
    fn class(&self) -> &'static str {
        TAGS_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let tags = option(options, TAGS);
        let tags = tags.as_array().into_iter().flat_map(PhpArray::values);
        let choices = tags.filter_map(|tag| Some((text(tag)?, tag.clone())));
        let field = php_array![
            "label" => label("tentative_tags"),
            "help" => label("tentative_tags_help"),
            "multiple" => true,
            "expanded" => true,
            "required" => false,
            "choices" => choices.collect::<PhpArray>(),
            "choice_translation_domain" => false,
        ];
        add_all(builder, [(TAGS, choice_type::CLASS, field)])
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, TAGS, &["array"], PhpArray::new())?;
        protect(resolver, "forecast_import_tentative", PhpArray::new())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
