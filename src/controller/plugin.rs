//! `src/Controller/PluginController.php`.
//!
//! The original also loads a list of plugins that one can buy. Those are for
//! PHP, so this page does not have the list.

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::page_setup::PageSetup;
use super::{action, deny_access_unless_granted, render};
use crate::plugin::{PLUGINS, Plugin};
use crate::services::Services;

const CLASS: &str = "App\\Controller\\PluginController";

pub(super) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS).with_method(action(services, CLASS, "indexAction", Vec::new(), index))
}

/// `indexAction()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, "plugins")?;
    let parameters = php_array![
        "page_setup" => PageSetup::new("menu.plugin").with_help("plugins.html").value(),
        "plugins" => PhpArray::list(PLUGINS.iter().map(Plugin::view)),
        "installed" => PhpArray::list(PLUGINS.iter().map(|plugin| Value::from(plugin.id))),
        "extensions" => PhpArray::new(),
        "bundles" => PhpArray::new(),
        "updates" => PhpArray::new(),
    ];
    render(services, request, "plugin/index.html.twig", parameters)
}
