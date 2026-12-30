//! `src/Event/PageActionsEvent.php` and `src/EventSubscriber/Actions/*.php`:
//! the buttons of a page and of a record.

mod customer;
mod timesheet;

use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use symfony_routing::url_generator::ReferenceType;
use twig::Error;

use crate::doctrine::RequestDatabase;
use crate::routing::Router;

/// What the buttons depend on.
pub struct Context<'a> {
    /// Gives if the user has a permission for a subject.
    pub is_granted: &'a dyn Fn(&str, &Value) -> Result<bool, Error>,
    pub router: &'a Router,
    pub database: &'a RequestDatabase,
    /// The name of the view: "index" for a list, or the page of a record.
    pub view: &'a str,
}

impl Context<'_> {
    /// `path($route, $parameters)`.
    fn path(&self, route: &str, parameters: PhpArray) -> Result<Value, Error> {
        let path = self
            .router
            .generate(route.as_bytes(), parameters, ReferenceType::AbsolutePath)
            .map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))?;
        Ok(Value::String(path))
    }

    /// `isIndexView()`: the buttons are for a list, not for the page of a
    /// record.
    fn is_index(&self) -> bool {
        self.view == "index"
    }

    fn can(&self, permission: &str) -> Result<bool, Error> {
        (self.is_granted)(permission, &Value::Null)
    }
}

/// The buttons with a name, as the templates read them.
///
/// # Errors
///
/// What a voter, a route or the database reports, or the name is not known.
pub fn actions(context: &Context<'_>, name: &str, payload: &PhpArray) -> Result<PhpArray, Error> {
    let entity = || {
        let entity = payload.get(&Key::from(name)).and_then(Value::as_object);
        entity.ok_or_else(|| Error::logic("The buttons need an entity."))
    };
    let actions = match name {
        "customers" => customer::list(context)?,
        "customer" => customer::entity(context, entity()?)?,
        "timesheets" => timesheet::list(context)?,
        "timesheet" => timesheet::entity(context, entity()?)?,
        _ => {
            let message = format!("The buttons of \"{name}\" are not ported.");
            return Err(Error::logic(message));
        }
    };
    Ok(actions.in_order())
}

/// The buttons that a subscriber adds.
#[derive(Debug, Default)]
struct Actions {
    items: PhpArray,
    dividers: usize,
}

impl Actions {
    /// `addAction($key, $action)`.
    fn add(&mut self, name: &str, action: PhpArray) {
        self.items.insert(name, Value::Array(action));
    }

    /// `addCreate($url)`.
    fn add_create(&mut self, url: Value) {
        let create = php_array![
            "url" => url,
            "class" => "modal-ajax-form",
            "title" => "create",
            "accesskey" => "a",
        ];
        self.add("create", create);
    }

    /// `addDivider()`.
    fn add_divider(&mut self) {
        let name = format!("divider{}", self.dividers);
        self.items.insert(name.as_str(), Value::Null);
        self.dividers += 1;
    }

    /// `getActions()`: the help and the deletion are the last ones.
    fn in_order(mut self) -> PhpArray {
        for name in ["help", "trash"] {
            if let Some(action) = self.items.remove(&Key::from(name)) {
                self.items.insert(name, action);
            }
        }
        self.items
    }
}

/// A menu below a button (`addActionToSubmenu()`).
fn submenu(children: PhpArray) -> PhpArray {
    php_array!["children" => children]
}
