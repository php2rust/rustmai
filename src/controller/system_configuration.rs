//! `src/Controller/SystemConfigurationController.php`: the page with the
//! settings of the application. Each section is a form.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_factory::FormFactory;
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

use super::entity_pages::{flash_thrown, signed_in};
use super::form_page::{UPDATE_ERROR, UPDATE_SUCCESS, is_sent};
use super::page_setup::PageSetup;
use super::{
    Body, action, deny_access_unless_granted, flash, redirect_to, redirect_to_route, render, url,
};
use crate::doctrine::entity::text;
use crate::error::throwable;
use crate::form::system_configuration::SYSTEM_CONFIGURATION_FORM;
use crate::repository::configuration;
use crate::services::Services;
use crate::system_setting::{Section, sections};

const CLASS: &str = "App\\Controller\\SystemConfigurationController";
/// The page with all sections.
const ROUTE: &str = "system_configuration";

pub(super) fn class(services: &Arc<Services>) -> Class {
    let action = |name, parameters, body: Body| action(services, CLASS, name, parameters, body);
    let section = || Parameter::new("section").typed("string");
    let single = Parameter::new("single").typed("string");
    Class::new(CLASS)
        .with_method(action("indexAction", vec![], index))
        .with_method(action("sectionAction", vec![section()], show_section))
        .with_method(action("configUpdate", vec![section(), single], update))
}

/// The forms of a page.
struct Forms<'a> {
    services: &'a Services,
    factory: Arc<FormFactory>,
    sections: Vec<Section>,
    /// The page has only one section.
    is_single: bool,
}

impl<'a> Forms<'a> {
    /// `getInitializedConfigurations()`, for a user who can change the
    /// settings.
    fn new(
        services: &'a Services,
        request: &RequestHandle,
        is_single: bool,
    ) -> Result<Self, Throwable> {
        deny_access_unless_granted(services, "IS_AUTHENTICATED_FULLY")?;
        deny_access_unless_granted(services, "system_configuration")?;
        let user = signed_in(services)?;
        Ok(Self {
            services,
            factory: services.form_factory(request, &user)?,
            sections: sections(&services.configuration, &user).map_err(throwable)?,
            is_single,
        })
    }

    /// `createConfigurationsForm($configuration, $isSingleSection)`.
    fn form(&self, section: &Section, data: Value) -> Result<FormRef, Throwable> {
        let single = if self.is_single { "1" } else { "0" };
        let parameters = php_array!["section" => section.name, "single" => single];
        let address = url(self.services, "system_configuration_update", parameters)?;
        let options = php_array!["action" => address, "method" => "POST"];
        let name = format!("system_configuration_form_{}", section.name);
        self.factory
            .create_named(&name, SYSTEM_CONFIGURATION_FORM, data, options)
            .map_err(throwable)
    }

    /// The sections for the template: all of them, or those with this name.
    /// The sent form replaces the new one of its section.
    fn views(
        &self,
        only: Option<&str>,
        sent: Option<(&str, &FormRef)>,
    ) -> Result<Value, Throwable> {
        let mut views = Vec::new();
        for section in &self.sections {
            if only.is_some_and(|only| only != section.name) {
                continue;
            }
            let form = match sent {
                Some((name, form)) if name == section.name => Arc::clone(form),
                _ => self.form(section, section.data(&self.services.configuration))?,
            };
            let view = form.create_view(None).map_err(throwable)?;
            views.push(Value::from(php_array![
                "model" => section.model(),
                "form" => view_object(&view),
            ]));
        }
        Ok(PhpArray::list(views).into())
    }
}

fn page_setup() -> Value {
    PageSetup::new("menu.system_configuration")
        .with_help("configurations.html")
        .value()
}

/// An argument of the address.
fn argument(arguments: &[Value], index: usize) -> String {
    arguments.get(index).and_then(text).unwrap_or_default()
}

/// `indexAction()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let forms = Forms::new(services, request, false)?;
    let parameters = php_array![
        "page_setup" => page_setup(),
        "sections" => forms.views(None, None)?,
    ];
    render(
        services,
        request,
        "system-configuration/index.html.twig",
        parameters,
    )
}

/// `sectionAction($section)`.
fn show_section(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let forms = Forms::new(services, request, true)?;
    let parameters = php_array![
        "page_setup" => page_setup(),
        "sections" => forms.views(Some(&argument(arguments, 1)), None)?,
    ];
    render(
        services,
        request,
        "system-configuration/section.html.twig",
        parameters,
    )
}

/// `configUpdate($section, $single)`.
fn update(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let name = argument(arguments, 1);
    let is_single = arguments.get(2).is_some_and(Value::is_truthy);
    let forms = Forms::new(services, request, is_single)?;
    let section = forms.sections.iter().find(|section| section.name == name);
    let Some(section) = section else {
        let message = format!("Could not find config model: {name}");
        return Err(throwable(HttpException::not_found(HttpArgs::message(
            message,
        ))));
    };

    let data = section.data(&services.configuration);
    let form = forms.form(section, data.clone())?;
    if is_sent(request, &form)? {
        let manager = services.database.manager().map_err(throwable)?;
        match configuration::save(manager, &section.sent(&data)) {
            Ok(()) => flash(request, "success", UPDATE_SUCCESS)?,
            Err(error) => flash_thrown(request, &error, UPDATE_ERROR)?,
        }
        if is_single {
            let parameters = php_array!["section" => name];
            let address = url(services, "system_configuration_section", parameters)?;
            return redirect_to(address.to_php_string().unwrap_or_default(), 302);
        }
        return redirect_to_route(services, request, ROUTE);
    }

    let only = is_single.then_some(section.name);
    let sections = forms.views(only, Some((section.name, &form)))?;
    render(
        services,
        request,
        "system-configuration/index.html.twig",
        php_array!["sections" => sections],
    )
}
