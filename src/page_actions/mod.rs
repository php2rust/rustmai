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
use symfony_translation_contracts::TranslatorInterface as _;
use twig::Error;

use crate::doctrine::RequestDatabase;
use crate::plugin::plugins;
use crate::routing::Router;
use crate::twig::translator::RequestTranslator;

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
    /// The language of the texts.
    pub texts: &'a str,
    /// The query of the main request.
    pub query: &'a PhpArray,
}

impl Context<'_> {
    /// A title in the language of the texts, for a domain that the templates
    /// do not read.
    ///
    /// # Errors
    ///
    /// The text is not valid.
    pub fn translate(&self, id: &str, domain: &str) -> Result<Value, Error> {
        let translator = RequestTranslator::new(self.texts.to_owned());
        let text = translator.trans(Some(id.as_bytes()), &PhpArray::new(), Some(domain), None)?;
        Ok(Value::String(text))
    }

    /// `path($route, $parameters)`.
    ///
    /// # Errors
    ///
    /// The route does not exist, or a parameter is missing.
    pub fn path(&self, route: &str, mut parameters: PhpArray) -> Result<Value, Error> {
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
    pub fn is_index(&self) -> bool {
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
    pub fn edit(&self, url: Value) -> PhpArray {
        php_array!["url" => url, "class" => self.form_class("edit"), "title" => "edit"]
    }

    /// The button for the form with the teams.
    fn permissions(&self, url: Value) -> PhpArray {
        let class = self.form_class("permissions");
        php_array!["title" => "permissions", "url" => url, "class" => class]
    }

    /// If the user has a permission.
    ///
    /// # Errors
    ///
    /// What a voter reports.
    pub fn can(&self, permission: &str) -> Result<bool, Error> {
        (self.is_granted)(permission, &Value::Null)
    }
}

/// What a plugin can read about the buttons (`PageActionsEvent`).
pub struct Buttons<'a> {
    /// `getActionName()`, such as `customer`.
    pub name: &'a str,
    /// `getPayload()`: the record.
    pub payload: &'a PhpArray,
    pub context: &'a Context<'a>,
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
    let mut actions = match name {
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
        // Only a plugin has buttons for the other pages.
        _ => Actions::default(),
    };
    let buttons = Buttons {
        name,
        payload,
        context,
    };
    for plugin in plugins() {
        plugin.change_actions(&buttons, &mut actions)?;
    }
    Ok(actions.in_order())
}

/// The buttons that a subscriber adds.
#[derive(Debug, Default)]
pub struct Actions {
    items: PhpArray,
    dividers: usize,
}

impl Actions {
    /// `addAction($key, $action)`.
    pub fn add(&mut self, name: &str, action: PhpArray) {
        if !self.items.contains_key(&Key::from(name)) {
            self.replace(name, action);
        }
    }

    /// `replaceAction($key, $action)`.
    pub fn replace(&mut self, name: &str, action: PhpArray) {
        self.items.insert(name, Value::Array(action));
    }

    /// `getActions()[$key]`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.items.get(&Key::from(name))
    }

    /// `removeAction($key)`.
    pub fn remove(&mut self, name: &str) {
        self.items.remove(&Key::from(name));
    }

    /// `addActionToSubmenu($submenu, $key, $action)`.
    pub fn add_to_submenu(&mut self, menu: &str, name: &str, action: PhpArray) {
        let menu = Key::from(menu);
        if !matches!(self.items.get(&menu), Some(Value::Array(_))) {
            self.items.insert(menu.clone(), PhpArray::new().into());
        }
        let Some(Value::Array(menu)) = self.items.get_mut(&menu) else {
            return;
        };
        let children = Key::from("children");
        if !matches!(menu.get(&children), Some(Value::Array(_))) {
            menu.insert(children.clone(), PhpArray::new().into());
        }
        if let Some(Value::Array(children)) = menu.get_mut(&children) {
            children.insert(name, action.into());
        }
    }

    /// `addCreate($url)`.
    pub fn add_create(&mut self, url: Value) {
        let create = php_array![
            "url" => url,
            "class" => "modal-ajax-form",
            "title" => "create",
            "accesskey" => "a",
        ];
        self.add("create", create);
    }

    /// `addDelete($url)`.
    pub fn add_delete(&mut self, url: Value) {
        let trash = php_array![
            "url" => url,
            "class" => "modal-ajax-form text-red",
            "title" => "trash",
        ];
        self.add("trash", trash);
    }

    /// `addDelete($url, false)`: a link that asks the user first.
    pub fn add_confirmed_link(&mut self, url: Value) {
        let trash = php_array![
            "url" => url,
            "class" => "confirmation-link text-red",
            "attr" => php_array!["data-question" => "confirm.delete"],
            "title" => "trash",
        ];
        self.add("trash", trash);
    }

    /// A button that deletes an entity with the API. Then the page sends the
    /// events.
    pub fn add_api_delete(&mut self, url: Value, events: &str) {
        self.add("trash", api_delete(url, events));
    }

    /// `addDelete($url, false, $apiEvent)`: the same with a title.
    pub fn add_confirmed_delete(&mut self, url: Value, events: &str) {
        let mut trash = api_delete(url, events);
        trash.insert("title", "trash".into());
        self.add("trash", trash);
    }

    /// `addQuickExport($url)`.
    pub fn add_quick_export(&mut self, url: Value) {
        let export = php_array![
            "url" => url,
            "class" => "toolbar-action",
            "title" => "export",
        ];
        self.add("download", export);
    }

    /// `countActions()` is zero.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// `addDivider()`.
    pub fn add_divider(&mut self) {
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
