//! `Form/RequiredCustomerExtension.php`: a record needs a customer.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::form::FormContext;
use kimai_rs::form::timesheet::{
    TIMESHEET_ADMIN_EDIT_FORM, TIMESHEET_EDIT_FORM, TIMESHEET_MULTI_USER_EDIT_FORM,
};
use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_form::exception::Error;
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_error::FormError;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_extension_interface::FormTypeExtensionInterface;
use symfony_form::form_view::FormViewRef;
use symfony_form::{form_event, form_events};
use symfony_translation_contracts::TranslatorInterface as _;

const CUSTOMER: &str = "customer";
const MESSAGE: &str = "This value should not be blank.";

pub(crate) struct RequiredCustomer(pub(crate) Arc<FormContext>);

impl FormTypeExtensionInterface for RequiredCustomer {
    fn get_extended_types(&self) -> Vec<String> {
        let forms = [
            TIMESHEET_EDIT_FORM,
            TIMESHEET_ADMIN_EDIT_FORM,
            TIMESHEET_MULTI_USER_EDIT_FORM,
        ];
        forms.map(str::to_owned).into()
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let context = Arc::clone(&self.0);
        let check = form_event::listener(move |event| {
            let form = event.get_form();
            if !form.has(CUSTOMER) {
                return Ok(());
            }
            let customer = form.get(CUSTOMER)?;
            if customer.is_disabled() || !customer.get_data()?.is_null() {
                return Ok(());
            }
            let (text, domain) = (Some(MESSAGE.as_bytes()), Some("validators"));
            let text = context
                .translator
                .trans(text, &PhpArray::new(), domain, None)?;
            let text = text.to_string_lossy();
            let error = FormError::new(text, Some(MESSAGE), PhpArray::new(), None, Value::Null);
            customer.add_error(error)
        });
        builder.add_event_listener(form_events::POST_SUBMIT, check, 0)
    }

    fn finish_view(&self, view: &FormViewRef, form: &FormRef, _: &PhpArray) -> Result<(), Error> {
        let children = view.children();
        let field = children.iter().find(|(name, _)| name == CUSTOMER);
        if let Some((_, field)) = field
            && form.has(CUSTOMER)
            && !form.get(CUSTOMER)?.is_disabled()
        {
            field.set_var("required", true.into());
        }
        Ok(())
    }

    fn class(&self) -> &'static str {
        "KimaiPlugin\\CustomerGroupsBundle\\Form\\RequiredCustomerExtension"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
