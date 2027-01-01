//! `src/Form/Extension/*.php`: the options that each form type of a kind has
//! in this application.

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_doctrine_bridge::form::types::entity_type;
use symfony_form::exception::Error;
use symfony_form::extension::core::types::{checkbox_type, choice_type, text_type};
use symfony_form::form_builder_interface::FormBuilderInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_extension_interface::{
    FormTypeExtensionInterface, FormTypeExtensionRef,
};
use symfony_form::form_type_interface::FORM_TYPE;
use symfony_form::form_view::FormViewRef;
use symfony_options_resolver::OptionsResolver;
use symfony_routing::url_generator::ReferenceType;

use super::api::API_FORMS;
use super::fields::{BILLABLE_TYPE, YES_NO_TYPE};
use super::{FormContext, define, is_on, merge_attributes, option, resolver_error};
use crate::plugin::plugins;
use crate::routing::Router;

/// The extensions, in the order of the container of Symfony.
pub fn all(context: &Arc<FormContext>) -> Vec<FormTypeExtensionRef> {
    let mut extensions: Vec<FormTypeExtensionRef> = vec![
        Arc::new(DocumentationLinkExtension),
        Arc::new(EnhancedChoiceTypeExtension),
        Arc::new(HelpTranslationDomainExtension),
        Arc::new(IconExtension),
        Arc::new(SelectWithApiDataExtension {
            router: Arc::clone(&context.router),
        }),
        Arc::new(ApiFormExtension),
    ];
    let plugins = plugins().iter();
    extensions.extend(plugins.flat_map(|plugin| plugin.form_extensions(context)));
    extensions
}

/// The chapter of the manual that a field has a link to.
#[derive(Debug)]
struct DocumentationLinkExtension;

impl FormTypeExtensionInterface for DocumentationLinkExtension {
    fn get_extended_types(&self) -> Vec<String> {
        vec![FORM_TYPE.to_owned()]
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, "docu_chapter", &["string"], "")
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, options: &PhpArray) -> Result<(), Error> {
        view.set_var("docu_chapter", option(options, "docu_chapter"));
        Ok(())
    }

    fn class(&self) -> &'static str {
        "App\\Form\\Extension\\DocumentationLinkExtension"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The translation domain of the help text.
#[derive(Debug)]
struct HelpTranslationDomainExtension;

impl FormTypeExtensionInterface for HelpTranslationDomainExtension {
    fn get_extended_types(&self) -> Vec<String> {
        vec![FORM_TYPE.to_owned()]
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let types = ["string", "null"];
        define(resolver, "help_translation_domain", &types, Value::Null)
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, options: &PhpArray) -> Result<(), Error> {
        let domain = option(options, "help_translation_domain");
        view.set_var("help_translation_domain", domain);
        Ok(())
    }

    fn class(&self) -> &'static str {
        "App\\Form\\Extension\\HelpTranslationDomainExtension"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `ApiFormExtension`: changes the forms for the data that a client of the API
/// sends. A client has no token against forged requests, and it can send a
/// field with yes or no as each value that is true.
///
/// PHP finds the forms by the interface `ApiFormInterface`. Here they are in
/// the list [`API_FORMS`] and in those of the plugins.
#[derive(Debug)]
struct ApiFormExtension;

impl FormTypeExtensionInterface for ApiFormExtension {
    fn get_extended_types(&self) -> Vec<String> {
        let plugins = plugins().iter().flat_map(|plugin| plugin.api_forms());
        let forms = API_FORMS.iter().chain(plugins);
        forms.map(|&class| class.to_owned()).collect()
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, "csrf_protection", &["bool"], false)
    }

    fn build_form(&self, builder: &dyn FormBuilderInterface, _: &PhpArray) -> Result<(), Error> {
        if builder.has("metaFields")? {
            builder.remove("metaFields")?;
        }
        let mut flags = Vec::new();
        for (name, field) in builder.all()? {
            let parent = field.get_type()?.get_inner_type().get_parent();
            let is_flag = parent.is_some_and(|parent| {
                [checkbox_type::CLASS, BILLABLE_TYPE, YES_NO_TYPE].contains(&parent.as_str())
            });
            if is_flag {
                let options = php_array![
                    "label" => field.get_option("label", Value::Null),
                    "required" => field.get_required(),
                ];
                flags.push((name, options));
            }
        }
        for (name, options) in flags {
            builder.remove(&name)?;
            builder.add(name.as_str().into(), Some(checkbox_type::CLASS), options)?;
        }
        Ok(())
    }

    fn class(&self) -> &'static str {
        "App\\Form\\Extension\\ApiFormExtension"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The icon in front of a text field.
#[derive(Debug)]
struct IconExtension;

impl FormTypeExtensionInterface for IconExtension {
    fn get_extended_types(&self) -> Vec<String> {
        vec![text_type::CLASS.to_owned()]
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, "icon", &["string", "null"], "")
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, options: &PhpArray) -> Result<(), Error> {
        view.set_var("icon", option(options, "icon"));
        Ok(())
    }

    fn class(&self) -> &'static str {
        "App\\Form\\Extension\\IconExtension"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The attributes for the script that makes a select box searchable.
#[derive(Debug)]
struct EnhancedChoiceTypeExtension;

impl FormTypeExtensionInterface for EnhancedChoiceTypeExtension {
    fn get_extended_types(&self) -> Vec<String> {
        vec![entity_type::CLASS.to_owned(), choice_type::CLASS.to_owned()]
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        define(resolver, "selectpicker", &["boolean"], true)?;
        define(resolver, "width", &["string", "boolean"], "100%")?;
        define(resolver, "search", &["boolean"], true)?;
        define(resolver, "order", &["boolean"], false)
    }

    fn build_view(&self, view: &FormViewRef, _: &FormRef, options: &PhpArray) -> Result<(), Error> {
        // A choice that is not a select box has check boxes.
        if !is_on(options, "selectpicker") || is_on(options, "expanded") {
            return Ok(());
        }
        let mut attributes = vec![("class", Value::from("selectpicker"))];
        if is_on(options, "multiple") {
            attributes.push(("size", Value::Int(1)));
        }
        let width = option(options, "width");
        if !matches!(width, Value::Bool(false)) {
            attributes.push(("data-width", width));
        }
        if !is_on(options, "search") {
            attributes.push(("data-disable-search", Value::Int(1)));
        }
        if is_on(options, "order") {
            attributes.push(("data-order", Value::Int(1)));
        }
        // The theme of Symfony removes `required` from a select box without
        // a placeholder.
        let size = match option(options, "attr") {
            Value::Array(attributes) => option(&attributes, "size"),
            _ => Value::Null,
        };
        let is_one_line = matches!(size, Value::Null | Value::Int(..=1));
        if is_on(options, "required") && is_one_line {
            attributes.push(("required", Value::from("required")));
            attributes.push(("placeholder", Value::from("")));
        }
        merge_attributes(view, attributes);
        Ok(())
    }

    fn class(&self) -> &'static str {
        "App\\Form\\Extension\\EnhancedChoiceTypeExtension"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The addresses from which a select box fills another one.
struct SelectWithApiDataExtension {
    router: Arc<Router>,
}

impl SelectWithApiDataExtension {
    /// `$router->generate($route, $parameters)`.
    fn url(&self, route: &Value, parameters: PhpArray) -> Result<Value, Error> {
        let route = route.to_php_string().unwrap_or_default();
        let url = self
            .router
            .generate(&route, parameters, ReferenceType::AbsolutePath);
        url.map(Value::from)
            .map_err(|error| Error::php(Thrown::new("RuntimeException", error.to_string(), 0)))
    }
}

/// The names of the parents, from the first one.
fn form_prefix(form: &FormRef) -> String {
    let mut names = Vec::new();
    let mut parent = form.get_parent();
    while let Some(form) = parent {
        names.push(form.get_name());
        parent = form.get_parent();
    }
    names.reverse();
    names.join("_")
}

/// `$data[$name]` as parameters of a route.
fn parameters(data: &PhpArray, name: &str) -> PhpArray {
    match option(data, name) {
        Value::Array(parameters) => parameters,
        _ => PhpArray::new(),
    }
}

impl FormTypeExtensionInterface for SelectWithApiDataExtension {
    fn get_extended_types(&self) -> Vec<String> {
        vec![entity_type::CLASS.to_owned()]
    }

    fn configure_options(&self, resolver: &OptionsResolver) -> Result<(), Error> {
        let result = resolver
            .set_defined("api_data")
            .and_then(|resolver| resolver.set_allowed_types("api_data", "array"));
        result.map(drop).map_err(|error| resolver_error(&error))
    }

    fn build_view(
        &self,
        view: &FormViewRef,
        form: &FormRef,
        options: &PhpArray,
    ) -> Result<(), Error> {
        let Value::Array(data) = option(options, "api_data") else {
            return Ok(());
        };
        let create = option(&data, "create");
        if !create.is_null() {
            let url = self.url(&create, PhpArray::new())?;
            merge_attributes(view, [("data-create", url)]);
        }
        let Some(select) = option(&data, "select").to_php_string() else {
            return Ok(());
        };
        if !data.contains_key(&Key::from("select")) {
            return Ok(());
        }

        let prefix = form_prefix(form);
        let select = select.to_string_lossy();
        let field = if prefix.is_empty() {
            select.into_owned()
        } else {
            format!("{prefix}_{select}")
        };
        let route = option(&data, "route");
        let url = self.url(&route, parameters(&data, "route_params"))?;
        merge_attributes(
            view,
            [
                ("data-form-prefix", Value::from(prefix)),
                ("data-related-select", Value::from(field)),
                ("data-api-url", url),
            ],
        );
        if data.contains_key(&Key::from("empty_route_params")) {
            let url = self.url(&route, parameters(&data, "empty_route_params"))?;
            merge_attributes(view, [("data-empty-url", url)]);
        }
        let reload = option(&data, "reload");
        if !reload.is_null() {
            let url = self.url(&reload, php_array![])?;
            merge_attributes(view, [("data-reload", url)]);
        }
        Ok(())
    }

    fn class(&self) -> &'static str {
        "App\\Form\\Extension\\SelectWithApiDataExtension"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
