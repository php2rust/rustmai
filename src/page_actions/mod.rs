//! `src/Event/PageActionsEvent.php` and `src/EventSubscriber/Actions/*.php`:
//! the buttons of a page and of a record.

mod activity;
mod customer;
mod dashboard;
mod invoice;
mod project;
mod quick_entry;
mod tag;
mod team;
mod timesheet;
mod user;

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
    /// The id of the signed-in user.
    pub user_id: Option<i64>,
    /// The name of the view: "index" for a list, or the page of a record.
    pub view: &'a str,
    /// The language of the pages to which the buttons go, if it is not that of
    /// the request (`setLocale()`).
    pub locale: Option<&'a str>,
}

impl Context<'_> {
    /// `path($route, $parameters)`.
    fn path(&self, route: &str, mut parameters: PhpArray) -> Result<Value, Error> {
        if let Some(locale) = self.locale {
            parameters.insert("_locale", locale.into());
        }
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

    /// The view is a list of the application or of a plugin.
    fn is_listing(&self) -> bool {
        self.is_index() || self.view == "custom"
    }

    /// The class of a button for a form. A page that has the form does not
    /// open it in a window.
    fn form_class(&self, view: &str) -> &'static str {
        if self.view == view {
            ""
        } else {
            "modal-ajax-form"
        }
    }

    /// `addEdit($url, !$event->isView('edit'))`.
    fn edit(&self, url: Value) -> PhpArray {
        php_array!["url" => url, "class" => self.form_class("edit"), "title" => "edit"]
    }

    /// The button for the form with the teams.
    fn permissions(&self, url: Value) -> PhpArray {
        let class = self.form_class("permissions");
        php_array!["title" => "permissions", "url" => url, "class" => class]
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
    let entity = |name: &str| {
        let entity = payload.get(&Key::from(name)).and_then(Value::as_object);
        entity.ok_or_else(|| Error::logic("The buttons need an entity."))
    };
    let actions = match name {
        "activities" => activity::list(context)?,
        "activity" => activity::entity(context, entity(name)?)?,
        "customers" => customer::list(context)?,
        "customer" => customer::entity(context, entity(name)?)?,
        "dashboard" => dashboard::page(context, payload)?,
        "invoice" => invoice::entity(context, entity(name)?)?,
        "invoice_archive" => invoice::list(context)?,
        "invoice_document" => invoice::document(context, payload)?,
        "invoice_template" => invoice::template(context, entity("template")?)?,
        "invoice_templates" => invoice::templates(context)?,
        "projects" => project::list(context)?,
        "project" => {
            let dates = payload.get(&Key::from("daterange"));
            let dates = dates.filter(|dates| matches!(dates, Value::String(_)));
            let dates = dates.cloned().unwrap_or_else(|| Value::from(""));
            project::entity(context, entity(name)?, &dates)?
        }
        "quick_entry_links" => quick_entry::links(context, payload)?,
        "tags" => tag::list(context)?,
        "users" => user::list(context)?,
        "user" => user::entity(context, entity(name)?)?,
        "user_forms" => user::form_tabs(context, payload)?,
        "user_permissions" => user::permissions(context)?,
        "tag" => tag::row(context, entity(name)?)?,
        "teams" => team::list(context)?,
        "team" => team::entity(context, entity(name)?)?,
        "timesheets" => timesheet::list(context)?,
        "timesheets_team" => timesheet::team_list(context)?,
        "timesheet" => timesheet::entity(context, entity("timesheet")?)?,
        "timesheet_team" => timesheet::team_entity(context, entity("timesheet")?)?,
        // Only a plugin has buttons for these pages.
        "contract" | "contract_links" | "contract_month" | "help_locales" | "weekly-times" => {
            Actions::default()
        }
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

    /// `addDelete($url)`.
    fn add_delete(&mut self, url: Value) {
        let trash = php_array![
            "url" => url,
            "class" => "modal-ajax-form text-red",
            "title" => "trash",
        ];
        self.add("trash", trash);
    }

    /// A button that deletes an entity with the API. Then the page sends the
    /// events.
    fn add_api_delete(&mut self, url: Value, events: &str) {
        self.add("trash", api_delete(url, events));
    }

    /// `addDelete($url, false, $apiEvent)`: the same with a title.
    fn add_confirmed_delete(&mut self, url: Value, events: &str) {
        let mut trash = api_delete(url, events);
        trash.insert("title", "trash".into());
        self.add("trash", trash);
    }

    /// `addQuickExport($url)`.
    fn add_quick_export(&mut self, url: Value) {
        let export = php_array![
            "url" => url,
            "class" => "toolbar-action",
            "title" => "export",
        ];
        self.add("download", export);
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

/// A button that deletes an entity with the API.
fn api_delete(url: Value, events: &str) -> PhpArray {
    php_array![
        "url" => url,
        "class" => "api-link text-red",
        "attr" => php_array![
            "data-event" => events,
            "data-method" => "DELETE",
            "data-question" => "confirm.delete",
            "data-msg-error" => "action.delete.error",
            "data-msg-success" => "action.delete.success",
        ],
    ]
}

/// A menu below a button (`addActionToSubmenu()`).
fn submenu(children: PhpArray) -> PhpArray {
    php_array!["children" => children]
}
