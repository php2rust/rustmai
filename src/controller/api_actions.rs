//! `src/API/ActionsController.php`: the buttons of a record, as the scripts of
//! the pages need them.

use std::sync::Arc;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Value, php_array};
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_translation_contracts::TranslatorInterface as _;
use twig::Error;

use super::timesheet_form::find;
use super::{action, deny_access_unless_granted, deny_access_unless_granted_on, main_query};
use crate::api::response;
use crate::doctrine::entity::text;
use crate::doctrine::mapping::{ACTIVITY, CUSTOMER, PROJECT, TIMESHEET};
use crate::error::{message, throwable};
use crate::page_actions::{self, Context};
use crate::services::Services;
use crate::twig::translator::RequestTranslator;

const CLASS: &str = "App\\API\\ActionsController";

/// The methods with the names of the buttons and the classes of the entities.
const METHODS: [(&str, &str, &str); 4] = [
    ("getTimesheetActions", "timesheet", TIMESHEET),
    ("getActivityActions", "activity", ACTIVITY),
    ("getProjectActions", "project", PROJECT),
    ("getCustomerActions", "customer", CUSTOMER),
];

pub(super) fn class(services: &Arc<Services>) -> Class {
    let mut class = Class::new(CLASS);
    for (method, name, entity) in METHODS {
        let parameters = ["id", "view", "locale"].map(Parameter::new).into();
        class = class.with_method(action(
            services,
            CLASS,
            method,
            parameters,
            move |services, _, arguments| {
                let id = arguments.get(1).map_or(0, to_int);
                let argument = |index| arguments.get(index).and_then(text).unwrap_or_default();
                let entity = find(services, entity, id)?;
                buttons(services, name, &entity, &argument(2), &argument(3))
            },
        ));
    }
    class
}

/// `get...Actions($entity, $view, $locale)`.
fn buttons(
    services: &Services,
    name: &str,
    entity: &Object,
    view: &str,
    locale: &str,
) -> Result<Response, Throwable> {
    let subject = Value::Object(Object::clone(entity));
    deny_access_unless_granted_on(services, "view", &subject)?;
    deny_access_unless_granted(services, "API")?;

    let is_granted = |attribute: &str, subject: &Value| {
        let is_granted = services.is_granted_on(attribute, subject);
        is_granted.map_err(|error| Error::logic(error.to_string()))
    };
    let query = main_query(services);
    let context = Context {
        is_granted: &is_granted,
        router: &services.router,
        database: &services.database,
        user_id: services.current_user()?.map(|user| user.id()),
        view,
        locale: Some(locale),
        texts: locale,
        query: &query,
    };
    let actions = page_actions::actions(&context, name, &php_array![name => subject]);
    let actions = actions.map_err(|error| message(error.to_string()))?;

    let translator = RequestTranslator::new(locale.to_owned());
    let mut buttons = Vec::new();
    for (name, action) in actions.iter() {
        // A divider has no settings.
        let settings = match action {
            Value::Array(settings) => settings.clone(),
            _ => PhpArray::new(),
        };
        buttons.push(button(
            &translator,
            &String::from_utf8_lossy(&name.bytes()),
            &settings,
        )?);
    }
    response(&Value::Array(PhpArray::list(buttons)))
}

/// `new PageAction($name, $action)`, with its title in the language.
fn button(
    translator: &RequestTranslator,
    name: &str,
    action: &PhpArray,
) -> Result<Value, Throwable> {
    let setting = |name: &str| action.get(&Key::from(name)).cloned();
    let option = |name: &str| setting(name).as_ref().and_then(text);
    let title = option("title").unwrap_or_else(|| name.to_owned());
    let domain = option("translation_domain").unwrap_or_else(|| "messages".to_owned());
    let title = translator.trans(
        Some(title.as_bytes()),
        &PhpArray::new(),
        Some(&domain),
        None,
    );
    let url = option("url");
    let has_url = url.as_deref().is_some_and(|url| !url.is_empty());
    let attributes = match setting("attr") {
        Some(Value::Array(attributes)) => attributes,
        _ => PhpArray::new(),
    };
    Ok(Value::Array(php_array![
        "id" => name,
        "title" => Value::String(title.map_err(throwable)?),
        "url" => url.map_or(Value::Null, Value::from),
        "class" => option("class").map_or(Value::Null, Value::from),
        "attr" => StdClass::object(attributes),
        "divider" => name == "trash" || name.contains("divider") && !has_url,
    ]))
}
