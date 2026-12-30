//! The functions and filters of `callables.rs`, as the compiled templates
//! call them.

#![expect(
    clippy::needless_pass_by_value,
    clippy::unnecessary_wraps,
    reason = "the signature that a Twig callable has"
)]

use std::sync::LazyLock;

use php2rs_compatibility_tools::value::Value;
use twig::Error;
use twig::runtime::{Call, R};

use super::AppExtension;
use super::encore::FileKind;
use super::object::view_object;
use crate::json::{self, Document};
use crate::{constants, theme};

/// `tabler.icons` of `config/packages/tabler.yaml`; `-` is `_` in a name.
static ICONS: Document = LazyLock::new(|| json::object(include_str!("../../config/icons.json")));

fn with_extension<T>(
    call: &Call<'_>,
    read: impl FnOnce(&AppExtension) -> Result<T, Error>,
) -> Result<T, Error> {
    let extension = call.env.extension(super::callables::EXTENSION)?;
    let extension = extension
        .as_any()
        .and_then(|any| any.downcast_ref::<AppExtension>())
        .ok_or_else(|| Error::logic("The application's Twig extension is not registered."))?;
    read(extension)
}

/// A string argument; an argument that is missing is an empty string.
fn text(arguments: &[Value], index: usize) -> String {
    arguments
        .get(index)
        .and_then(Value::to_php_string)
        .map_or_default(|value| value.to_string_lossy().into_owned())
}

/// `config($name)`.
pub fn config(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let name = text(&arguments, 0);
    with_extension(call, |extension| {
        Ok(extension.configuration.template_value(&name))
    })
}

/// `get_title()`.
pub fn get_title(_: &Call<'_>, _: Vec<Value>) -> R {
    Ok(Value::from(constants::SOFTWARE))
}

/// `trigger($eventName)`: the event with the HTML that plugins add. This
/// port has no plugins.
pub fn trigger(_: &Call<'_>, _: Vec<Value>) -> R {
    Ok(view_object(
        "App\\Event\\ThemeEvent",
        [("getContent", Value::from(""))],
    ))
}

fn encore_tags(call: &Call<'_>, arguments: &[Value], kind: FileKind) -> R {
    let entry = text(arguments, 0);
    with_extension(call, |extension| {
        let mut rendered = extension.rendered.borrow_mut();
        extension
            .entrypoints
            .tags(&entry, kind, &mut rendered)
            .map(Value::from)
            .map_err(|message| Error::exception("InvalidArgumentException", message))
    })
}

/// `encore_entry_link_tags($entryName)`.
pub fn encore_entry_link_tags(call: &Call<'_>, arguments: Vec<Value>) -> R {
    encore_tags(call, &arguments, FileKind::Style)
}

/// `encore_entry_script_tags($entryName)`.
pub fn encore_entry_script_tags(call: &Call<'_>, arguments: Vec<Value>) -> R {
    encore_tags(call, &arguments, FileKind::Script)
}

/// `RuntimeExtension::icon($name, $withIconClass, $default)`.
fn icon(arguments: &[Value]) -> String {
    let name = text(arguments, 0);
    let prefix = if arguments.get(1).is_some_and(Value::is_truthy) {
        "icon "
    } else {
        ""
    };
    let class = ICONS
        .as_ref()
        .ok()
        .and_then(|icons| icons.get(&name.replace('-', "_")))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    let class = class.unwrap_or_else(|| match arguments.get(2) {
        None | Some(Value::Null) => name,
        Some(_) => text(arguments, 2),
    });
    format!("{prefix}{class}")
}

/// `tabler_icon($name, $withIconClass, $default)`: the `<i>` element.
pub fn tabler_icon(_: &Call<'_>, arguments: Vec<Value>) -> R {
    Ok(Value::from(format!(
        "<i class=\"{}\"></i>",
        icon(&arguments)
    )))
}

/// `$name|tabler_icon`: only the class.
pub fn tabler_icon_class(_: &Call<'_>, arguments: Vec<Value>) -> R {
    Ok(Value::from(icon(&arguments)))
}

/// `tabler_locale()`.
pub fn tabler_locale(call: &Call<'_>, _: Vec<Value>) -> R {
    with_extension(call, |extension| Ok(Value::from(extension.locale.as_str())))
}

/// `tabler_theme()`.
pub fn tabler_theme(call: &Call<'_>, _: Vec<Value>) -> R {
    with_extension(call, |extension| {
        let theme = if extension.theme.is_dark {
            "dark"
        } else {
            "light"
        };
        Ok(Value::from(theme))
    })
}

/// `$routeName|tabler_route`: the application's route for a name of the
/// theme.
pub fn tabler_route(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let name = text(&arguments, 0);
    Ok(Value::from(theme::route(&name)))
}

/// `$class|tabler_body`.
pub fn tabler_body(_: &Call<'_>, arguments: Vec<Value>) -> R {
    Ok(Value::from(text(&arguments, 0)))
}
