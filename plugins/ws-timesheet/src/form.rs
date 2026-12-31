//! `Form/MergedProjectPickerExtension.php`: one list with the projects of all
//! customers, without the field for the customer.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::doctrine::entity::id;
use kimai_rs::form::FormContext;
use kimai_rs::form::select::PROJECT_TYPE;
use kimai_rs::form::timesheet::{TIMESHEET_EDIT_FORM, current_projects};
use kimai_rs::timesheet::record::Timesheet;
use php2rs_compatibility_tools::value::{Key, PhpArray, php_array};
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_extension_interface::FormTypeExtensionInterface;

const CUSTOMER: &str = "customer";

pub(crate) struct MergedProjects(pub(crate) Arc<FormContext>);

impl FormTypeExtensionInterface for MergedProjects {
    fn get_extended_types(&self) -> Vec<String> {
        vec![TIMESHEET_EDIT_FORM.to_owned()]
    }

    /// The form reads the customer that the user sends. Without the field, it
    /// offers the projects of all customers.
    fn build_form(
        &self,
        builder: &dyn FormBuilderInterface,
        options: &PhpArray,
    ) -> Result<(), Error> {
        // The API and a system with one customer have no such field.
        if !builder.has(CUSTOMER)? {
            return Ok(());
        }
        builder.remove(CUSTOMER)?;
        let record = options.get(&Key::from("data")).and_then(Timesheet::of);
        let project = record.map(|record| record.project()).transpose()?.flatten();
        let project = project.as_ref().map(id).transpose()?;
        let projects = current_projects(&self.0, Vec::from_iter(project), Vec::new());
        let field = php_array![
            "placeholder" => "",
            "activity_enabled" => "project",
            "query_builder" => projects,
        ];
        builder.add("project".into(), Some(PROJECT_TYPE), field)?;
        Ok(())
    }

    fn class(&self) -> &'static str {
        "KimaiPlugin\\WsTimesheetBundle\\Form\\MergedProjectPickerExtension"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
