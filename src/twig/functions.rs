//! The functions and filters of `callables.rs`, as the compiled templates
//! call them.

#![expect(
    clippy::needless_pass_by_value,
    clippy::unnecessary_wraps,
    reason = "the signature that a Twig callable has"
)]

use std::cmp::Reverse;
use std::sync::{Arc, LazyLock};
use std::time::{SystemTime, UNIX_EPOCH};

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::url::bin2hex;
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Thrown, Value, php_array};
use symfony_security_core::user::UserInterface;
use symfony_security_core::user::user_interface::user_value;
use symfony_translation_contracts::TranslatorInterface as _;
use twig::Error;
use twig::runtime::{Call, R};

use super::AppExtension;
use super::encore::FileKind;
use super::object::view_object;
use super::translator::RequestTranslator;
use crate::export::format::{hours, sanitize};
use crate::json::{self, Document};
use crate::menu::{self, Checker, MainMenu, MenuItem};
use crate::plugin::{PageView, Place, plugins};
use crate::services::Services;
use crate::timesheet::favorite;
use crate::user::User;
use crate::widget::WidgetObject;
use crate::{color, constants, format, locales, page_actions, qr_code, theme, timesheet};

/// The bytes for red, green and blue.
const COLOR_BYTES: i64 = 3;

/// `tabler.icons` of `config/packages/tabler.yaml`; `-` is `_` in a name.
static ICONS: Document = LazyLock::new(|| json::object(include_str!("../../config/icons.json")));

/// Gives the application's extension of the environment.
pub(super) fn with_extension<T>(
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

/// The services of the request, for a function of a plugin.
///
/// # Errors
///
/// The page has no request.
pub fn services(call: &Call<'_>) -> Result<Arc<Services>, Error> {
    let services = with_extension(call, |extension| Ok(extension.database.services()))?;
    services.ok_or_else(|| Error::logic("There is no request."))
}

/// A string argument; an argument that is missing is an empty string.
pub(super) fn text(arguments: &[Value], index: usize) -> String {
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

/// The page for a plugin.
fn page_view<'a>(
    call: &'a Call<'_>,
    extension: &'a AppExtension,
    is_granted: Checker<'a, Error>,
) -> PageView<'a> {
    PageView {
        router: &extension.router,
        is_granted,
        user: extension.page.user.as_ref().and_then(User::of),
        locale: &extension.page.locale,
        configuration: &extension.configuration,
        database: &extension.database,
        permissions: &extension.permissions,
        data: &extension.data,
        route: extension.page.route.as_deref(),
        twig: call.env,
    }
}

/// The HTML that the plugins have for a place.
fn plugin_content(call: &Call<'_>, name: &str) -> Result<Value, Error> {
    let Some(place) = Place::named(name) else {
        return Ok(Value::from(""));
    };
    with_extension(call, |extension| {
        let is_granted =
            |attribute: &str, subject: &Value| extension.is_granted(attribute, subject);
        let page = page_view(call, extension, &is_granted);
        let mut plugins: Vec<_> = plugins().iter().collect();
        plugins.sort_by_key(|plugin| Reverse(plugin.content_priority()));
        let mut content = String::new();
        for plugin in plugins {
            content.push_str(&plugin.content(place, &page)?);
        }
        Ok(Value::from(content))
    })
}

/// `trigger($eventName)`: the event with the HTML that plugins add.
pub fn trigger(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let content = plugin_content(call, &text(&arguments, 0))?;
    let payload = arguments.get(1).filter(|payload| !payload.is_null());
    let payload = payload.cloned().unwrap_or_else(|| PhpArray::new().into());
    Ok(view_object(
        "App\\Event\\ThemeEvent",
        [("getContent", content), ("getPayload", payload)],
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

/// `encore_entry_css_source($packageName)`: the text of the style sheets.
pub fn encore_entry_css_source(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let package = text(&arguments, 0);
    if !["invoice", "invoice-pdf", "export-pdf"].contains(&package.as_str()) {
        let message = format!("Unknown CSS package requested: {package}");
        return Err(Error::runtime(message, -1, None));
    }
    with_extension(call, |extension| {
        let source = extension.entrypoints.style_source(&package);
        source
            .map(Value::from)
            .map_err(|message| Error::exception("RuntimeException", message))
    })
}

/// `RuntimeExtension::icon($name, $withIconClass, $default)`.
fn icon(arguments: &[Value]) -> String {
    let name = text(arguments, 0);
    let prefix = if arguments.get(1).is_some_and(Value::is_truthy) {
        "icon "
    } else {
        ""
    };
    let alias = name.replace('-', "_");
    let of_plugin = plugins()
        .iter()
        .flat_map(|plugin| plugin.icons())
        .find(|(icon, _)| *icon == alias);
    let of_program = || ICONS.as_ref().ok()?.get(&alias)?.as_str();
    let class = of_plugin
        .map(|(_, class)| *class)
        .or_else(of_program)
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
    with_extension(call, |extension| {
        Ok(Value::from(extension.page.locale.as_str()))
    })
}

/// `tabler_theme()`.
pub fn tabler_theme(call: &Call<'_>, _: Vec<Value>) -> R {
    with_extension(call, |extension| {
        let theme = if extension.page.theme.is_dark {
            "dark"
        } else {
            "light"
        };
        Ok(Value::from(theme))
    })
}

/// `progressbar_color($percent, $reverseColors)`: a budget that is almost
/// used is red. The reverse is for a value that must be high.
pub fn progressbar_color(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let percent = arguments.first().map_or(0.0, to_float);
    let is_reversed = arguments.get(1).is_some_and(Value::is_truthy);
    // The lowest percentage with its color and its color in the reverse.
    let colors = [
        (90.0, "bg-red", "bg-green"),
        (70.0, "bg-warning", "bg-green"),
        (50.0, "bg-green", "bg-warning"),
        (30.0, "bg-green", "bg-red"),
    ];
    let found = colors.into_iter().find(|(limit, ..)| percent > *limit);
    Ok(Value::from(found.map_or("", |(_, usual, reversed)| {
        if is_reversed { reversed } else { usual }
    })))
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

/// `$class|tabler_container`: the layout has the full width.
pub fn tabler_container(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let class = format!("{} container-fluid", text(&arguments, 0));
    Ok(Value::from(class.trim()))
}

/// `uniqid($prefix)`: the time in hexadecimal digits.
pub fn unique_id(prefix: &str) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.unwrap_or_default();
    format!("{prefix}{:08x}{:05x}", now.as_secs(), now.subsec_micros())
}

/// `tabler_unique_id($prefix)`.
pub fn tabler_unique_id(_: &Call<'_>, arguments: Vec<Value>) -> R {
    Ok(Value::from(unique_id(&text(&arguments, 0))))
}

/// `render_widget($widget, $options)`: a box of the dashboard, or the box with
/// a name.
pub fn render_widget(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let mut widget = arguments.first().cloned().unwrap_or_default();
    if WidgetObject::of(&widget).is_none() {
        let name = text(&arguments, 0);
        let named = WidgetObject::named(&name).ok_or_else(|| {
            let message = format!("Unknown widget \"{name}\" requested");
            Thrown::new("InvalidArgumentException", message, 0)
        })?;
        widget = named.into();
    }
    let Some(object) = WidgetObject::of(&widget) else {
        return Ok(Value::Null);
    };
    let options = match arguments.get(1) {
        Some(Value::Array(options)) => options.clone(),
        _ => PhpArray::new(),
    };
    let mut variables = with_extension(call, |extension| {
        let context = extension.widget_context()?;
        Ok(object.variables(&context, &options)?)
    })?;
    let template = object.widget().template();
    variables.insert("widget", widget.clone());
    let html = call.env.render(template.as_bytes(), variables)?;
    Ok(Value::from(PhpString::from(html)))
}

/// `$entity|color`.
pub fn color_of(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let entity = arguments.first().and_then(Value::as_object);
    let color = entity.map_or(Ok(None), color::of_entity)?;
    let uses_default = arguments.get(1).is_some_and(Value::is_truthy);
    let color = color.or_else(|| uses_default.then(|| color::DEFAULT.to_owned()));
    Ok(color.map_or(Value::Null, Value::from))
}

/// `tabler_menu()`: the items of the main menu.
pub fn tabler_menu(call: &Call<'_>, _: Vec<Value>) -> R {
    with_extension(call, |extension| {
        let Some(user) = &extension.page.user else {
            return Ok(Value::Array(PhpArray::new()));
        };
        let is_granted =
            |attribute: &str, subject: &Value| extension.is_granted(attribute, subject);
        let mut menu = MainMenu::new(&user_value(user), &extension.database, &is_granted)?;
        let page = page_view(call, extension, &is_granted);
        for plugin in plugins() {
            for (identifier, badge) in plugin.menu_badges(&page)? {
                if let Some(item) = menu.item(identifier) {
                    item.set_badge(badge);
                }
            }
        }
        let items = menu.into_items(extension.page.route.as_deref());
        Ok(Value::Array(PhpArray::list(
            items.iter().map(MenuItem::value),
        )))
    })
}

/// `tabler_user()`: the user with the links to the pages of the account.
pub fn tabler_user(call: &Call<'_>, _: Vec<Value>) -> R {
    with_extension(call, |extension| {
        let user = extension.page.user.as_ref();
        let Some((object, user)) = user.and_then(|user| Some((user_value(user), User::of(user)?)))
        else {
            return Ok(Value::Null);
        };
        let is_granted =
            |attribute: &str, subject: &Value| extension.is_granted(attribute, subject);
        let mut links = menu::user_links(user, &object, &is_granted)?;
        if let Some(services) = extension.database.services() {
            for plugin in plugins() {
                plugin.change_user_links(&services, &mut links, &is_granted)?;
            }
        }
        Ok(view_object(
            "KevinPapst\\TablerBundle\\Event\\UserDetailsEvent",
            [
                ("getUser", object),
                (
                    "getLinks",
                    Value::Array(PhpArray::list(links.iter().map(MenuItem::value))),
                ),
                ("isShowLogoutLink", Value::Bool(true)),
            ],
        ))
    })
}

/// `tabler_notifications()`: only plugins add notifications, and the theme
/// shows nothing without one.
pub fn tabler_notifications(_: &Call<'_>, _: Vec<Value>) -> R {
    Ok(view_object(
        "KevinPapst\\TablerBundle\\Event\\NotificationEvent",
        [("isVisible", Value::Bool(false))],
    ))
}

/// The application's user that a template gave.
fn user_argument(arguments: &[Value]) -> Option<&User> {
    arguments.first()?.as_object()?.downcast_ref::<User>()
}

/// `active_timesheets($user)`: the newest record that runs.
pub fn active_timesheets(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let Some(user) = user_argument(&arguments) else {
        return Err(Error::logic("active_timesheets() needs a user."));
    };
    with_extension(call, |extension| {
        let active = timesheet::newest_active(&extension.database, user.id())?;
        Ok(Value::Array(PhpArray::list(active)))
    })
}

/// `favorite_timesheets($user, $limit)`: the records to start again.
pub fn favorite_timesheets(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let Some(user) = user_argument(&arguments) else {
        return Err(Error::logic("favorite_timesheets() needs a user."));
    };
    let limit = arguments.get(1).map_or(0, to_int);
    with_extension(call, |extension| {
        let viewer = extension.permissions.viewer(user)?;
        let limit = usize::try_from(limit).unwrap_or_default();
        let favorites = favorite::favorites(&extension.database, &viewer, limit)?;
        Ok(Value::Array(PhpArray::list(favorites.into_iter().map(
            |favorite| {
                view_object(
                    "App\\Model\\FavoriteTimesheet",
                    [
                        ("getTimesheet", favorite.record.value()),
                        ("isFavorite", Value::Bool(favorite.is_favorite)),
                    ],
                )
            },
        ))))
    })
}

/// `user_shortcuts($user)`: the menu items that are favorites.
pub fn user_shortcuts(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let favorites = user_argument(&arguments).and_then(|user| user.preference("favorite_routes"));
    let Some(favorites) = favorites.filter(|favorites| !favorites.trim().is_empty()) else {
        return Ok(Value::Array(PhpArray::new()));
    };
    with_extension(call, |extension| {
        let is_granted =
            |attribute: &str, subject: &Value| extension.is_granted(attribute, subject);
        let menu = MainMenu::new(&arguments[0], &extension.database, &is_granted)?;
        let items = menu.shortcuts(favorites);
        Ok(Value::Array(PhpArray::list(
            items.into_iter().map(MenuItem::value),
        )))
    })
}

/// `actions($user, $action, $view, $payload)`: the buttons of a page or of a
/// record.
pub fn actions(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let (name, view) = (text(&arguments, 1), text(&arguments, 2));
    let payload = match arguments.get(3) {
        Some(Value::Array(payload)) => payload.clone(),
        _ => PhpArray::new(),
    };
    with_extension(call, |extension| {
        let is_granted =
            |attribute: &str, subject: &Value| extension.is_granted(attribute, subject);
        let user = extension.page.user.as_ref().and_then(User::of);
        let context = page_actions::Context {
            is_granted: &is_granted,
            router: &extension.router,
            database: &extension.database,
            user_id: user.map(User::id),
            view: &view,
            locale: None,
            texts: &extension.page.locale,
            query: &extension.page.query,
        };
        let actions = page_actions::actions(&context, &name, &payload)?;
        Ok(view_object(
            "App\\Event\\PageActionsEvent",
            [("getActions", Value::Array(actions))],
        ))
    })
}

/// `theme_event($eventName)`: the HTML that plugins add.
pub fn theme_event(call: &Call<'_>, arguments: Vec<Value>) -> R {
    plugin_content(call, &text(&arguments, 0))
}

/// `iso_day_by_name($weekDay)`: 1 for Monday, which is also the answer for an
/// unknown name.
pub fn iso_day_by_name(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let name = text(&arguments, 0).to_ascii_lowercase();
    let day = match name.as_str() {
        "tuesday" => 2,
        "wednesday" => 3,
        "thursday" => 4,
        "friday" => 5,
        "saturday" => 6,
        "sunday" => 7,
        _ => 1,
    };
    Ok(Value::Int(day))
}

/// `javascript_configurations($user, $language)`: the settings of the scripts
/// in the browser.
pub fn javascript_configurations(call: &Call<'_>, arguments: Vec<Value>) -> R {
    with_extension(call, |extension| {
        let user = user_argument(&arguments);
        let locale = extension.format_locale();
        let language = match arguments.get(1) {
            Some(Value::Null) | None => user.map_or(locale, User::language).to_owned(),
            Some(_) => text(&arguments, 1),
        };
        let preference = |name| user.and_then(|user| user.preference(name));
        let roles = user.map_or_default(UserInterface::get_roles);
        Ok(Value::Array(php_array![
            "locale" => locale,
            "language" => language,
            "formatDuration" => "%h:%m",
            "formatDate" => locales::date_format(locale),
            "defaultColor" => color::DEFAULT,
            "twentyFourHours" => locales::is_24_hour(locale),
            "updateBrowserTitle" => preference("update_browser_title")
                .is_some_and(|value| !["", "0"].contains(&value)),
            "timezone" => user.map_or("UTC", User::timezone),
            "user" => php_array![
                "id" => user.map_or(Value::Null, |user| Value::Int(user.id())),
                "name" => user.map_or("anonymous", User::display_name),
                "admin" => user.is_some_and(User::is_admin),
                "superAdmin" => user.is_some_and(User::is_super_admin),
                "roles" => PhpArray::list(roles.into_iter().map(Value::from)),
            ],
        ]))
    })
}

/// `ThemeJavascriptTranslationsEvent`: the name in the scripts, the message
/// and its domain.
/// `random_color($input)`: always the same color for a text.
pub fn random_color(_: &Call<'_>, arguments: Vec<Value>) -> R {
    if arguments.first().is_some_and(|input| !input.is_null()) {
        return Ok(color::for_text(&text(&arguments, 0)).into());
    }
    let mut color = b"#".to_vec();
    color.extend(bin2hex(&random_bytes(COLOR_BYTES)?));
    Ok(PhpString::from(color).into())
}

const JAVASCRIPT_TRANSLATIONS: [(&str, &str, &str); 17] = [
    ("confirm", "confirm", "messages"),
    ("cancel", "cancel", "messages"),
    ("close", "action.close", "messages"),
    (
        "timesheet.start.success",
        "timesheet.start.success",
        "flashmessages",
    ),
    (
        "timesheet.start.error",
        "timesheet.start.error",
        "flashmessages",
    ),
    (
        "timesheet.stop.success",
        "timesheet.stop.success",
        "flashmessages",
    ),
    (
        "timesheet.stop.error",
        "timesheet.stop.error",
        "flashmessages",
    ),
    (
        "action.update.success",
        "action.update.success",
        "flashmessages",
    ),
    (
        "action.update.error",
        "action.update.error",
        "flashmessages",
    ),
    (
        "action.delete.success",
        "action.delete.success",
        "flashmessages",
    ),
    (
        "action.delete.error",
        "action.delete.error",
        "flashmessages",
    ),
    ("confirm.delete", "confirm.delete", "messages"),
    ("delete", "delete", "messages"),
    ("login.required", "login_required", "messages"),
    ("modal.dirty", "modal.dirty", "messages"),
    ("select.search.notfound", "search.no_results", "messages"),
    ("select.search.create", "select.add_new", "messages"),
];

/// `javascript_translations()`.
pub fn javascript_translations(call: &Call<'_>, _: Vec<Value>) -> R {
    with_extension(call, |extension| {
        let translator = RequestTranslator::new(extension.page.locale.clone());
        let mut messages = PhpArray::new();
        let plugins = plugins().iter();
        let plugins = plugins.flat_map(|plugin| plugin.script_texts());
        for (name, message, domain) in JAVASCRIPT_TRANSLATIONS.iter().chain(plugins) {
            let text = translator.trans(
                Some(message.as_bytes()),
                &PhpArray::new(),
                Some(domain),
                None,
            )?;
            messages.insert(Key::from(*name), Value::String(text));
        }
        Ok(Value::Array(messages))
    })
}

/// `$text|sanitize_dde`.
pub fn sanitize_dde(_: &Call<'_>, arguments: Vec<Value>) -> R {
    Ok(Value::from(sanitize(&text(&arguments, 0))))
}

/// `$color|colorize($identifier)`: the color, or else one for the text.
pub fn colorize(_: &Call<'_>, arguments: Vec<Value>) -> R {
    match arguments.as_slice() {
        [color, ..] if !color.is_null() => Ok(color.clone()),
        [_, identifier, ..] if !identifier.is_null() => {
            Ok(Value::from(color::for_text(&text(&arguments, 1))))
        }
        // Kimai takes a random color.
        _ => Err(Error::logic("A color needs a text.")),
    }
}

/// `$color|default_color`.
pub fn default_color(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let color = arguments.into_iter().next().unwrap_or_default();
    Ok(if color.is_null() {
        Value::from(color::DEFAULT)
    } else {
        color
    })
}

/// `class_name($object)`.
pub fn class_name(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let object = arguments.first().and_then(Value::as_object);
    Ok(object.map_or(Value::Null, |object| Value::from(object.class())))
}

/// `$color|font_contrast`.
pub fn font_contrast(_: &Call<'_>, arguments: Vec<Value>) -> R {
    Ok(Value::from(color::font_contrast(&text(&arguments, 0))))
}

/// `$date|date_format($format)`: a date object as text.
pub fn date_format(_: &Call<'_>, arguments: Vec<Value>) -> R {
    match arguments.first() {
        None | Some(Value::Null) => Ok(Value::from("")),
        Some(Value::Object(date)) => {
            let format = arguments.get(1).cloned().unwrap_or(Value::Null);
            let formatted = date.call_method("format", &[format]);
            Ok(formatted.ok_or_else(|| Error::logic("date_format() needs a date."))??)
        }
        Some(_) => {
            let date = text(&arguments, 0);
            let date = (!date.is_empty()).then(|| DateTimeImmutable::new(&date, None));
            let date = date.and_then(Result::ok);
            let formatted = date.map(|date| date.format(&text(&arguments, 1)));
            Ok(Value::from(formatted.unwrap_or_default()))
        }
    }
}

/// `$duration|duration($decimal)`.
pub fn duration(call: &Call<'_>, arguments: Vec<Value>) -> R {
    let seconds = timesheet::seconds_of(arguments.first().unwrap_or(&Value::Null))?;
    if !arguments.get(1).is_some_and(Value::is_truthy) {
        let own = plugins()
            .iter()
            .rev()
            .find_map(|plugin| plugin.duration(seconds));
        let text = own.unwrap_or_else(|| timesheet::duration::format(seconds));
        return Ok(Value::from(text));
    }
    with_extension(call, |extension| {
        let hours = format::decimal(extension.format_locale(), hours(seconds))?;
        Ok(hours.map_or(Value::Null, Value::from))
    })
}

/// `$url|docu_link($medium)`: a page of the documentation of Kimai. The
/// address does not say, as in Kimai, that the visitor comes from Kimai.
pub fn docu_link(_: &Call<'_>, arguments: Vec<Value>) -> R {
    Ok(Value::from(format!(
        "{}/documentation/{}",
        constants::HOMEPAGE,
        text(&arguments, 0)
    )))
}

/// `qr_code_data_uri($data)`: a picture of a QR code.
pub fn qr_code_data_uri(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let picture = qr_code::data_uri(&text(&arguments, 0));
    let picture = picture.map_err(|error| Error::logic(error.to_string()));
    Ok(Value::from(picture?))
}
