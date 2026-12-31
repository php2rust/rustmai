//! The forms: `src/Form` of the original.

pub mod access_token;
pub mod activity;
pub mod api;
pub mod contract;
pub mod customer;
pub mod date_range;
pub mod date_time;
pub mod entity;
pub mod export_template;
pub mod extensions;
pub mod fields;
pub mod invoice;
pub mod label;
pub mod multi_update;
pub mod period;
pub mod preferences;
pub mod project;
pub mod project_reporting;
pub mod quick_entry;
mod rate;
pub mod registration;
pub mod reporting;
pub mod role;
pub mod search;
pub mod select;
pub mod setting;
pub mod system_configuration;
pub mod tag;
pub mod team;
pub mod timesheet;
pub mod toolbar;
pub mod two_factor;
pub mod user;
pub mod user_access;
pub mod user_edit;

use std::path::PathBuf;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use symfony_doctrine_bridge::form::doctrine_orm_extension::doctrine_orm_extension;
use symfony_doctrine_bridge::form::values::QueryBuilderObject;
use symfony_form::exception::Error;
use symfony_form::extension::core::core_extension::{CoreExtension, CoreLoader};
use symfony_form::extension::csrf::csrf_extension::csrf_extension;
use symfony_form::extension::http_foundation::http_foundation_extension::http_foundation_extension;
use symfony_form::extension::validator::validator_extension::validator_extension;
use symfony_form::form_factory::FormFactory;
use symfony_form::form_view::FormViewRef;
use symfony_form::forms;
use symfony_options_resolver::{DefaultValue, Error as ResolverError, OptionsResolver};
use symfony_security_csrf::CsrfTokenManagerRef;
use symfony_security_csrf::values::token_manager_value;
use symfony_translation_contracts::TranslatorInterface;
use symfony_validator::validator::recursive_validator::RecursiveValidator;

use self::label::Labels;
use crate::configuration::SystemConfiguration;
use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::RequestDatabase;
use crate::doctrine::registry::Registry;
use crate::plugin::plugins;
use crate::repository::query::Viewer;
use crate::routing::Router;
use crate::twig::translator::RequestTranslator;
use crate::validator::RuleContext;

/// What the form types of a request use.
pub struct FormContext {
    pub database: Arc<RequestDatabase>,
    pub router: Arc<Router>,
    /// The user who is signed in.
    pub viewer: Viewer,
    pub labels: Labels,
    /// The dates of the user.
    pub dates: DateTimeFactory,
    /// The locale of the dates (`\Locale::getDefault()`).
    pub locale: String,
    pub timezone: String,
    /// The texts of the page.
    pub translator: RequestTranslator,
    pub csrf_tokens: CsrfTokenManagerRef,
    pub configuration: SystemConfiguration,
    /// `DATA_DIR`.
    pub data: PathBuf,
    /// The directory with the documents for invoices that users uploaded.
    pub invoice_documents: PathBuf,
    pub validator: Arc<RecursiveValidator>,
    /// The permissions for the records.
    pub rules: Arc<RuleContext>,
    /// Those of [`PERMISSIONS`] that the user has.
    pub permissions: Vec<&'static str>,
}

/// The user can type a tag that does not exist.
const CREATE_TAG: &str = "create_tag";
/// The user can see amounts in a report.
const VIEW_OTHER_RATES: &str = "view_rate_other_timesheet";
/// The permissions that change a form.
pub const PERMISSIONS: [&str; 2] = [CREATE_TAG, VIEW_OTHER_RATES];

/// `form.factory` of a request.
///
/// # Errors
///
/// The server refuses the connection, or the validator cannot be built.
pub fn factory(context: &Arc<FormContext>) -> Result<Arc<FormFactory>, Error> {
    let translator: Arc<dyn TranslatorInterface> = Arc::new(context.translator.clone());
    let registry = Arc::new(Registry::new(&context.database)?);
    // It translates the messages about choices that do not exist.
    let core = CoreExtension::new(CoreLoader::new(None, None, Some(Arc::clone(&translator))));
    let mut factory = forms::create_form_factory_builder();
    factory
        .add_extension(Arc::new(core))
        .add_extension(Arc::new(validator_extension(
            Arc::clone(&context.validator) as _,
            None,
            None,
            Some(Arc::clone(&translator)),
        )?))
        // After the validator, so that the shorter length of a constraint wins
        // against the length of the column.
        .add_extension(Arc::new(doctrine_orm_extension(registry)))
        .add_extension(Arc::new(http_foundation_extension()))
        .add_extension(Arc::new(csrf_extension(
            token_manager_value(context.csrf_tokens.clone()),
            Some(translator),
            Some("validators"),
        )))
        .add_type_extensions(&extensions::all(context))
        .add_types(select::types(context)?)
        .add_types(search::types(context))
        .add_types(fields::types(context))
        .add_types(date_time::types(context))
        .add_types(entity::types(context))
        .add_types(timesheet::types(context))
        .add_types(quick_entry::types(context))
        .add_types(period::types(context))
        .add_types(project_reporting::types(context))
        .add_types(reporting::types(context))
        .add_types(customer::types())
        .add_types(project::types(context))
        .add_types(activity::types(context))
        .add_types(user::types(context))
        .add_types(user_access::types(context))
        .add_types(user_edit::types(context))
        .add_types(preferences::types())
        .add_types(setting::types(context))
        .add_types(system_configuration::types())
        .add_types(team::types())
        .add_types(export_template::types(context))
        .add_types(invoice::types(context))
        .add_types(api::types())
        .add_type(Arc::new(tag::TagEditForm))
        .add_type(Arc::new(role::RoleType))
        .add_type(Arc::new(registration::SelfRegistrationForm))
        .add_type(Arc::new(two_factor::UserTwoFactorType(
            context.data.clone(),
        )))
        .add_type(Arc::new(contract::UserContractType))
        .add_type(Arc::new(access_token::AccessTokenForm(Arc::clone(context))))
        .add_type(Arc::new(toolbar::calendar::CalendarToolbarForm::new(
            context,
        )))
        .add_type(Arc::new(toolbar::calendar::CalendarViewType))
        .add_type(Arc::new(toolbar::tag::TagToolbarForm))
        .add_type(Arc::new(toolbar::team::TeamToolbarForm))
        .add_type(Arc::new(toolbar::user::UserToolbarForm(Arc::clone(
            context,
        ))))
        .add_types(multi_update::types(context))
        .add_type(Arc::new(toolbar::timesheet::TimesheetToolbarForm::new(
            context,
        )))
        .add_type(Arc::new(toolbar::export::ExportToolbarForm::new(context)))
        .add_type(Arc::new(toolbar::invoice::InvoiceToolbarForm::new(context)))
        .add_type(Arc::new(toolbar::invoice::InvoiceArchiveToolbarForm::new(
            context,
        )))
        .add_type(Arc::new(toolbar::customer::CustomerToolbarForm::new(
            context,
        )))
        .add_type(Arc::new(toolbar::project::ProjectToolbarForm::new(context)))
        .add_type(Arc::new(toolbar::activity::ActivityToolbarForm::new(
            context,
        )));
    for plugin in plugins() {
        factory.add_types(plugin.form_types(context));
    }
    Ok(factory.get_form_factory())
}

/// The option `query_builder`.
pub fn query(
    context: &Arc<FormContext>,
    build: impl Fn(&FormContext) -> Result<QueryBuilder, Thrown> + Send + Sync + 'static,
) -> Value {
    let context = Arc::clone(context);
    QueryBuilderObject::value(Arc::new(move || build(&context)))
}

/// An error of an option as an error of the form.
fn resolver_error(error: &ResolverError) -> Error {
    let (class, message) = (error.class().name(), error.message().clone());
    Error::php(Thrown::new(class, message, 0))
}

/// `$resolver->setDefaults($defaults)`.
///
/// # Errors
///
/// The resolver refuses an option.
pub fn set_defaults<const N: usize>(
    resolver: &OptionsResolver,
    defaults: [(&str, DefaultValue); N],
) -> Result<(), Error> {
    let result = resolver.set_defaults(defaults);
    result.map(drop).map_err(|error| resolver_error(&error))
}

/// Defines an option with its types and its default value.
///
/// # Errors
///
/// The resolver refuses the option.
pub fn define(
    resolver: &OptionsResolver,
    name: &str,
    types: &[&str],
    default: impl Into<DefaultValue>,
) -> Result<(), Error> {
    let result = resolver
        .set_default(name, default)
        .and_then(|resolver| resolver.set_allowed_types(name, types));
    result.map(drop).map_err(|error| resolver_error(&error))
}

/// `$options[$name]`; `null` when there is none.
pub fn option(options: &PhpArray, name: &str) -> Value {
    options.get(&Key::from(name)).cloned().unwrap_or_default()
}

/// `$options[$name] === true`.
pub fn is_on(options: &PhpArray, name: &str) -> bool {
    matches!(option(options, name), Value::Bool(true))
}

/// An option as text; empty when it is no text.
pub fn text_option(options: &PhpArray, name: &str) -> String {
    match option(options, name) {
        Value::String(text) => text.to_string_lossy().into_owned(),
        _ => String::new(),
    }
}

/// `$view->vars['attr'] = array_merge($view->vars['attr'], $attributes)`.
pub fn merge_attributes(
    view: &FormViewRef,
    attributes: impl IntoIterator<Item = (&'static str, Value)>,
) {
    let mut merged = match view.var("attr") {
        Value::Array(existing) => existing,
        _ => PhpArray::new(),
    };
    for (name, value) in attributes {
        merged.insert(name, value);
    }
    view.set_var("attr", Value::Array(merged));
}
