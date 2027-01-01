//! A port of [`FarbfaecherBundle`](https://github.com/shrippen/kimai-farbfaecher-bundle).
//!
//! It finds customers, projects and activities with colors that a person
//! cannot easily distinguish, and proposes other colors.

mod backup;
mod command;
mod controller;
mod engine;
mod form;
mod graph;
mod loader;
mod oklab;
mod planner;
mod ranking;
mod scheme;
mod session;
mod settings;
mod style;
mod view;

use std::sync::Arc;

use kimai_rs::color;
use kimai_rs::command::command;
use kimai_rs::doctrine::entity::{id_of, read, read_text, text, write};
use kimai_rs::form::FormContext;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::own_field::{FieldContext, OwnField, Owner};
use kimai_rs::page_actions::{Actions, Buttons};
use kimai_rs::plugin::{Event, Kind as Record, Metadata, Moment, PageView, Place, Plugin};
use kimai_rs::services::Services;
use kimai_rs::system_setting::Section;
use kimai_rs::twig::translator::Messages;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_form::extension::core::types::checkbox_type;
use symfony_form::form_type_extension_interface::FormTypeExtensionRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::engine::Engine;
use crate::graph::{Key, Kind, Node};
use crate::settings::Settings;

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

/// The right for all pages.
const PERMISSION: &str = "farbfaecher";
/// `GraphBuilder::LOCK_META_FIELD`: the plugin does not change the color of
/// such an entity.
const LOCK_FIELD: &str = "farbfaecher_locked";

/// `pick($type, $name, $parentKey)`: a color for a new entity.
fn pick(services: &Services, entity: &Object, kind: Kind) -> Result<Option<String>, Thrown> {
    let engine = Engine::new(Settings(&services.configuration));
    let parent = match kind {
        Kind::Customer => None,
        Kind::Project => Some((Kind::Customer, "customer")),
        Kind::Activity => Some((Kind::Project, "project")),
    };
    let parent = match parent {
        Some((kind, name)) => {
            let parent = read(entity, name)?;
            let id = parent.as_object().map(id_of).transpose()?.flatten();
            id.map(|id| Key::new(kind, id))
        }
        None => None,
    };
    let graph = loader::load(&services.database, engine.settings.days())?;
    let node = Node::new(kind, read_text(entity, "name")?, parent);
    let result = engine.suggest(&graph, &node, None, 1);
    Ok(result.colors.first().map(ToString::to_string))
}

/// The plugin.
pub struct Farbfaecher;

impl Plugin for Farbfaecher {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "FarbfaecherBundle",
            name: "Farbfächer",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }
    }

    fn settings(&self) -> &'static str {
        include_str!("../settings.yaml")
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        vec![controller::class(services)]
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(command::Analyze)?])
    }

    fn permission_sections(&self) -> &'static [(&'static str, &'static str)] {
        &[("farbfaecher.title", "farbfaecher")]
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        sections.push(settings::section()?);
        Ok(())
    }

    /// `ColorLockSubscriber`.
    fn own_fields(
        &self,
        _: &FieldContext<'_>,
        owner: Owner,
        _: &Object,
    ) -> Result<Vec<OwnField>, Thrown> {
        if !matches!(owner, Owner::Customer | Owner::Project | Owner::Activity) {
            return Ok(Vec::new());
        }
        Ok(vec![OwnField {
            label: Some("farbfaecher.lock.label".to_owned()),
            is_visible: false,
            options: php_array!["help" => "farbfaecher.lock.help"],
            ..OwnField::new(LOCK_FIELD, checkbox_type::CLASS)
        }])
    }

    fn own_fields_priority(&self) -> i32 {
        100
    }

    fn form_types(&self, context: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        vec![
            Arc::new(form::PlanForm),
            Arc::new(form::SchemeForm),
            Arc::new(form::FreeColorType(Arc::clone(context))),
        ]
    }

    fn form_extensions(&self, context: &Arc<FormContext>) -> Vec<FormTypeExtensionRef> {
        vec![Arc::new(form::ColorField(Arc::clone(context)))]
    }

    /// `AutoAssignSubscriber`.
    fn on_event(&self, event: &Event<'_>) -> Result<(), Thrown> {
        let kind = match (event.kind, event.moment) {
            (Record::Customer, Moment::CreatePre) => Kind::Customer,
            (Record::Project, Moment::CreatePre) => Kind::Project,
            (Record::Activity, Moment::CreatePre) => Kind::Activity,
            _ => return Ok(()),
        };
        let Some(services) = event.services() else {
            return Ok(());
        };
        if !Settings(&services.configuration).assigns_colors() {
            return Ok(());
        }
        for entity in event.records {
            let color = text(&read(entity, "color")?);
            if color.is_some_and(|color| color != color::DEFAULT) {
                continue;
            }
            // A problem with the color does not stop the new entity.
            let color = pick(&services, entity, kind).unwrap_or_else(|error| {
                tracing::error!("Farbfaecher: auto assign failed: {error}");
                None
            });
            write(entity, "color", color.map_or(Value::Null, Value::from))?;
        }
        Ok(())
    }

    /// `MenuSubscriber`.
    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted("IS_AUTHENTICATED_REMEMBERED", &Value::Null)?
            && is_granted(PERMISSION, &Value::Null)?
        {
            let (title, icon) = ("farbfaecher.title", "fas fa-palette");
            let item = MenuItem::page(controller::INDEX, title, controller::INDEX, icon);
            menu.admin.add(item);
        }
        Ok(())
    }

    /// `OverviewActionsSubscriber`, `PlanActionsSubscriber` and
    /// `HistoryActionsSubscriber`.
    fn change_actions(&self, buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
        let context = buttons.context;
        let (name, title, url) = match buttons.name {
            controller::INDEX if context.can("system_configuration")? => {
                let section = php_array!["section" => "farbfaecher"];
                let url = context.path("system_configuration_section", section)?;
                ("settings", "farbfaecher.action.settings", url)
            }
            controller::PLAN | controller::HISTORY => {
                let url = context.path(controller::INDEX, PhpArray::new())?;
                ("back", "farbfaecher.action.overview", url)
            }
            _ => return Ok(()),
        };
        let action = php_array![
            "url" => url,
            "title" => title,
            "translation_domain" => "messages",
        ];
        actions.add(name, action);
        Ok(())
    }

    /// `ThemeSubscriber`.
    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        if page.user.is_none() {
            return Ok(String::new());
        }
        Ok(match place {
            Place::Stylesheet => {
                let css = include_str!("../assets/farbfaecher.css");
                format!("<style>{css}</style>")
            }
            Place::Javascript => {
                let script = include_str!("../assets/color-field.js");
                format!("<script>{script}</script>")
            }
            _ => String::new(),
        })
    }

    fn content_priority(&self) -> i32 {
        100
    }
}
