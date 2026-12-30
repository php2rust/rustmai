//! `src/Plugin/`: the plugins of this program.
//!
//! A plugin of Kimai is a PHP bundle, which cannot run here. A plugin that is
//! ported to Rust becomes a part of the program, and [`PLUGINS`] names it.

use php2rs_compatibility_tools::value::Value;

use crate::twig::object::view_object;

/// `PluginMetadata`.
pub struct Plugin {
    /// The name of the bundle.
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub version: &'static str,
    pub homepage: &'static str,
}

/// `PluginManager::getPlugins()`: the plugins in this program.
pub const PLUGINS: [Plugin; 0] = [];

impl Plugin {
    /// The object for a template.
    pub fn view(&self) -> Value {
        let metadata = view_object(
            "App\\Plugin\\PluginMetadata",
            [
                ("name", self.name.into()),
                ("description", self.description.into()),
                ("version", self.version.into()),
                ("homepage", self.homepage.into()),
            ],
        );
        view_object(
            "App\\Plugin\\Plugin",
            [
                ("id", self.id.into()),
                ("name", self.name.into()),
                ("metadata", metadata),
            ],
        )
    }
}
