//! `Form/TemplateUploadForm.php`: the form for a new template.

use std::any::Any;
use std::sync::Arc;

use kimai_rs::form::set_defaults;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{checkbox_type, choice_type, file_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_options_resolver::OptionsResolver;
use symfony_validator::constraints::file::{File, FileOptions};
use symfony_validator::constraints::not_null::NotNull;
use symfony_validator::validator::ConstraintObject;

use crate::document::CONTENT_TYPE;
use crate::library::TemplateKind;

/// `TemplateUploadForm::class`.
pub(crate) const UPLOAD_FORM: &str = "KimaiPlugin\\OdtTemplatesBundle\\Form\\TemplateUploadForm";
/// `TemplateUploadForm::TRANSLATION_DOMAIN`.
pub(crate) const DOMAIN: &str = "odt_templates";

/// The largest file.
const MAX_SIZE: &str = "2M";

pub(crate) struct UploadForm;

impl FormTypeInterface for UploadForm {
    fn class(&self) -> &'static str {
        UPLOAD_FORM
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        let file = File::new(FileOptions {
            max_size: Some(MAX_SIZE.into()),
            ..FileOptions::default()
        });
        let file = file.map_err(|error| Error::php(error.to_thrown()))?;
        let document = php_array![
            "label" => "odt.document",
            "help" => "odt.document.help",
            "required" => true,
            "attr" => php_array!["accept" => format!(".odt,{CONTENT_TYPE}")],
            "constraints" => ConstraintObject::list(&[
                Arc::new(NotNull::default_constraint()),
                Arc::new(file),
            ]),
        ];
        builder.add("document".into(), Some(file_type::CLASS), document)?;
        let kinds = TemplateKind::ALL
            .into_iter()
            .map(|kind| (Key::from(kind.label()), Value::from(kind.name())));
        let kind = php_array![
            "choices" => kinds.collect::<PhpArray>(),
            "label" => "odt.kind",
            "expanded" => true,
            "data" => TemplateKind::Export.name(),
        ];
        builder.add("kind".into(), Some(choice_type::CLASS), kind)?;
        let replace = php_array!["label" => "odt.replace", "required" => false];
        builder.add("replace".into(), Some(checkbox_type::CLASS), replace)?;
        Ok(())
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        set_defaults(resolver, [("translation_domain", DOMAIN.into())])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
