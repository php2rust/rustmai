//! `src/Form/Toolbar/ExportToolbarForm.php`: which time records are in an
//! export.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::hidden_type;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_form::{form_event, form_events};
use symfony_options_resolver::OptionsResolver;

use super::timesheet::{
    INCLUDE_USER, add_entities, apply as apply_timesheet, first_fields, people, state_fields,
    values,
};
use super::{ProjectDates, set_toolbar_defaults};
use crate::doctrine::entity::text;
use crate::form::{FormContext, define, is_on};
use crate::repository::query::TimesheetQuery;

/// `ExportToolbarForm::class`.
pub const EXPORT_TOOLBAR_FORM: &str = "App\\Form\\Toolbar\\ExportToolbarForm";

/// The option for the field that marks the records as exported.
pub const INCLUDE_EXPORT: &str = "include_export";

/// The field with the id of the file format.
const RENDERER: &str = "renderer";
/// The field that marks the records as exported.
const MARK_AS_EXPORTED: &str = "markAsExported";

/// `ExportToolbarForm`.
pub struct ExportToolbarForm(Arc<FormContext>);

impl ExportToolbarForm {
    /// The type for the user of a request.
    pub fn new(context: &Arc<FormContext>) -> Self {
        Self(Arc::clone(context))
    }
}

impl FormTypeInterface for ExportToolbarForm {
    fn class(&self) -> &'static str {
        EXPORT_TOOLBAR_FORM
    }

    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let add = |(name, class, options): (&str, _, _)| {
            builder.add(name.into(), Some(class), options).map(drop)
        };
        // The browser does not select the only activity.
        let attributes = php_array!["data-autoselect" => "false"];
        let mut fields = first_fields();
        if let Some((_, _, options)) = fields.iter_mut().find(|(name, ..)| *name == "activities") {
            options.insert("attr", attributes.clone().into());
        }
        fields.into_iter().try_for_each(add)?;
        if is_on(options, INCLUDE_USER) {
            people(&self.0)?.into_iter().try_for_each(add)?;
        }
        let [state, billable, exported] = state_fields();
        [exported, state, billable].into_iter().try_for_each(add)?;
        add((RENDERER, hidden_type::CLASS, PhpArray::new()))?;
        if is_on(options, INCLUDE_EXPORT) {
            let options = php_array!["label" => "mark_as_exported", "required" => false];
            add((MARK_AS_EXPORTED, hidden_type::CLASS, options))?;
        }

        let context = Arc::clone(&self.0);
        let listener = form_event::listener(move |event| {
            let attributes = Some(attributes.clone());
            add_entities(&context, event, ProjectDates::Unlimited, attributes)
        });
        builder.add_event_listener(form_events::PRE_SUBMIT, listener, 0)
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, INCLUDE_USER, &["bool"], true)?;
        define(resolver, INCLUDE_EXPORT, &["bool"], true)?;
        set_toolbar_defaults(resolver)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ExportQuery`: which records are in the file, and what happens to them.
#[derive(Debug, Clone)]
pub struct ExportQuery {
    pub records: TimesheetQuery,
    /// The id of the file format.
    pub renderer: Option<String>,
    pub marks_as_exported: bool,
}

impl ExportQuery {
    /// An export without a file format.
    pub const fn new(records: TimesheetQuery) -> Self {
        Self {
            records,
            renderer: None,
            marks_as_exported: false,
        }
    }
}

/// The data of the form for a new query.
pub fn data(query: &ExportQuery) -> Value {
    let mut data = values(&query.records);
    data.insert(RENDERER, Value::Null);
    data.insert(MARK_AS_EXPORTED, query.marks_as_exported.into());
    StdClass::object(data)
}

/// Puts the submitted data in the query.
///
/// # Errors
///
/// What the form reports.
pub fn apply(form: &FormRef, query: &mut ExportQuery) -> Result<(), Error> {
    apply_timesheet(form, &mut query.records)?;
    for (name, field) in form.all() {
        match name.as_str() {
            RENDERER => query.renderer = text(&field.get_data()?),
            MARK_AS_EXPORTED => query.marks_as_exported = field.get_data()?.is_truthy(),
            _ => {}
        }
    }
    Ok(())
}
