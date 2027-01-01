//! `src/DependencyInjection/AppExtension.php`: the settings that belong to the
//! installation. `config/kimai.yaml` has those of Kimai, and the file in
//! `SETTINGS_FILE` changes them, as `config/packages/local.yaml` does there.

mod tree;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::{env, fs};

use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use symfony_config::definition::processor::Processor;
use symfony_yaml::Flags;

use crate::doctrine::entity::text;
use crate::plugin::{Plugin, plugins};

/// The settings that Kimai brings.
const DEFAULTS: &str = include_str!("../../config/kimai.yaml");
/// The key of the settings of this program in a file.
const ROOT: &str = "kimai";

/// The settings of this process.
static CURRENT: OnceLock<Settings> = OnceLock::new();

/// The parts of a file for plugins.
type Parts = HashMap<&'static str, Value>;

/// The permissions of each role.
pub type RolePermissions = HashMap<String, HashSet<String>>;

/// A factor for the hourly rates of some days.
#[derive(Debug, Clone, PartialEq)]
pub struct RateFactor {
    /// The English names of the days, in lower case.
    pub days: Vec<String>,
    pub factor: f64,
}

/// The settings of an installation.
#[derive(Debug)]
pub struct Settings {
    /// `%kimai.config%`: the values with names such as `user.login`.
    pub values: PhpArray,
    /// `%kimai.permissions%`.
    pub permissions: RolePermissions,
    /// `%kimai.permission_names%`.
    pub permission_names: HashSet<String>,
    /// `%kimai.timesheet.rates%`.
    pub rates: Vec<RateFactor>,
    /// The names in `%kimai.timesheet.rounding%`, in the order of the file.
    pub rounding: Vec<String>,
    /// `%kimai.invoice.documents%`: more directories with documents, which the
    /// program only reads.
    pub invoice_documents: Vec<PathBuf>,
    /// `kimai.export.documents`: more directories with documents for exports.
    pub export_documents: Vec<PathBuf>,
    /// The parts of the file that belong to a plugin, by their names. See
    /// [`Plugin::own_part`].
    pub parts: Parts,
}

/// The settings of this process. Without a call of [`load`], they are those of
/// Kimai.
///
/// # Errors
///
/// The settings of Kimai are not valid.
pub fn current() -> Result<&'static Settings, String> {
    if let Some(settings) = CURRENT.get() {
        return Ok(settings);
    }
    let settings = Settings::with_plugins(plugins(), None)?;
    Ok(CURRENT.get_or_init(|| settings))
}

/// Reads the file with the settings of the installation. Only the first call
/// counts.
///
/// # Errors
///
/// The file cannot be read, or a setting in it is not valid.
pub fn load(file: Option<&Path>) -> Result<(), String> {
    if CURRENT.get().is_some() {
        return Ok(());
    }
    let local = file
        .map(|file| {
            fs::read_to_string(file).map_err(|error| format!("{}: {error}", file.display()))
        })
        .transpose()?;
    let settings = Settings::with_plugins(plugins(), local.as_deref())?;
    CURRENT.get_or_init(|| settings);
    Ok(())
}

/// The settings of this program in a YAML text.
fn parse(yaml: &str) -> Result<Value, String> {
    Ok(parse_with(&[], yaml)?.0)
}

/// The settings of this program in a YAML text, and the parts for plugins.
fn parse_with(plugins: &[Box<dyn Plugin>], yaml: &str) -> Result<(Value, Parts), String> {
    let flags = Flags::PARSE_CONSTANT | Flags::PARSE_CUSTOM_TAGS;
    let document =
        symfony_yaml::parse(yaml.as_bytes(), flags).map_err(|error| error.to_string())?;
    let Value::Array(document) = document else {
        return Ok((Value::Null, Parts::new()));
    };
    let part = |name: &str| resolve(document.get(&Key::from(name)).unwrap_or(&Value::Null));
    let mut parts = Parts::new();
    for own in plugins.iter().filter_map(|plugin| plugin.own_part()) {
        let value = unescape(&part(own.name)?)?;
        (own.check)(&value).map_err(|error| format!("{}: {error}", own.name))?;
        parts.insert(own.name, value);
    }
    let is_known = |name: &&Key| {
        let name = name_of(name);
        name == ROOT || parts.contains_key(&*name)
    };
    for name in document.keys().filter(|name| !is_known(name)) {
        let name = name_of(name);
        tracing::warn!("the settings file has a part that is not for this program: {name}");
    }
    Ok((part(ROOT)?, parts))
}

/// "%%" in a file is one percent sign.
fn unescape(value: &Value) -> Result<Value, String> {
    change_texts(value, &|text| Ok(Value::from(text.replace("%%", "%"))))
}

/// Changes each text in a value.
fn change_texts(
    value: &Value,
    change: &impl Fn(&str) -> Result<Value, String>,
) -> Result<Value, String> {
    match value {
        Value::Array(array) => {
            let mut changed = PhpArray::new();
            for (key, value) in array.iter() {
                changed.insert(key.clone(), change_texts(value, change)?);
            }
            Ok(Value::Array(changed))
        }
        Value::String(text) => change(&text.to_string_lossy()),
        _ => Ok(value.clone()),
    }
}

/// `%env(NAME)%`: the values of environment variables.
fn resolve(value: &Value) -> Result<Value, String> {
    change_texts(value, &|text| {
        let whole = text
            .strip_prefix("%env(")
            .and_then(|text| text.strip_suffix(")%"));
        if let Some(name) = whole.filter(|name| !name.contains('%')) {
            return variable(name);
        }
        let mut parts = text.split("%env(");
        let mut resolved = parts.next().unwrap_or_default().to_owned();
        for part in parts {
            let (name, rest) = part
                .split_once(")%")
                .ok_or_else(|| format!("a variable has no end: {text}"))?;
            let value = variable(name)?.to_php_string().unwrap_or_default();
            resolved.push_str(&value.to_string_lossy());
            resolved.push_str(rest);
        }
        Ok(Value::from(resolved))
    })
}

/// The value of `%env(processor:NAME)%`. The percent signs in it get the form
/// that they have in a file.
fn variable(name: &str) -> Result<Value, String> {
    let (processor, name) = name.split_once(':').unwrap_or(("string", name));
    if processor == "file" || processor == "trim" {
        let value = variable(name)?.to_php_string().unwrap_or_default();
        let value = value.to_string_lossy().replace("%%", "%");
        let value = if processor == "trim" {
            value.trim().to_owned()
        } else {
            fs::read_to_string(&value).map_err(|error| format!("{value}: {error}"))?
        };
        return Ok(Value::from(value.replace('%', "%%")));
    }
    let value =
        env::var(name).map_err(|_| format!("Environment variable not found: \"{name}\"."))?;
    match processor {
        "string" => Ok(Value::from(value.replace('%', "%%"))),
        "bool" => {
            let is_on = ["1", "true", "on", "yes"];
            Ok(Value::Bool(is_on.contains(&value.to_lowercase().as_str())))
        }
        "int" => {
            let number = value.trim().parse();
            let error = |_| format!("Non-numeric env var \"{name}\" cannot be cast to int.");
            number.map(Value::Int).map_err(error)
        }
        _ => Err(format!("Unsupported env var prefix \"{processor}\".")),
    }
}

/// The part of the settings with this name.
fn part<'a>(settings: &'a PhpArray, name: &str) -> Option<&'a PhpArray> {
    settings.get(&Key::from(name)).and_then(Value::as_array)
}

/// The part of the settings with this name, to change it.
fn part_mut<'a>(settings: &'a mut PhpArray, name: &str) -> Option<&'a mut PhpArray> {
    match settings.get_mut(&Key::from(name)) {
        Some(Value::Array(part)) => Some(part),
        _ => None,
    }
}

fn texts(list: &PhpArray) -> impl Iterator<Item = String> {
    list.values().filter_map(text)
}

fn name_of(key: &Key) -> String {
    String::from_utf8_lossy(&key.bytes()).into_owned()
}

/// `createPermissionParameter()`: the permissions of the roles that have sets,
/// and the names of all permissions.
fn permissions(configured: &PhpArray) -> Result<(RolePermissions, HashSet<String>), String> {
    let empty = PhpArray::new();
    let read = |name: &str| part(configured, name).unwrap_or(&empty);
    let (sets, maps, own) = (read("sets"), read("maps"), read("roles"));
    let lists = sets.values().filter_map(Value::as_array);
    let mut names: HashSet<_> = lists.flat_map(texts).collect();
    let mut roles = HashMap::new();
    for (role, map) in maps.iter() {
        let mut permissions = HashSet::new();
        for set in map.as_array().into_iter().flat_map(texts) {
            let list = part(sets, &set).ok_or_else(|| {
                let role = name_of(role);
                format!("Configured permission set \"{set}\" for role \"{role}\" is unknown")
            })?;
            permissions.extend(texts(list));
        }
        if let Some(own) = own.get(role).and_then(Value::as_array) {
            permissions.extend(texts(own));
        }
        names.extend(permissions.iter().cloned());
        roles.insert(name_of(role), permissions);
    }
    Ok((roles, names))
}

/// The values of all levels, with names such as `user.login`.
fn flatten(settings: &PhpArray, prefix: &str, flat: &mut PhpArray) {
    for (key, value) in settings.iter() {
        let name = format!("{prefix}{}", name_of(key));
        match value {
            Value::Array(part) => flatten(part, &format!("{name}."), flat),
            value => flat.insert(Key::from_bytes(name.as_bytes()), value.clone()),
        }
    }
}

/// The settings of the LDAP connection that follow from those of the users.
fn complete_ldap(ldap: &mut PhpArray) {
    let user = part(ldap, "user").cloned().unwrap_or_default();
    let of_user = |name: &str| user.get(&Key::from(name)).cloned().unwrap_or_default();
    let Some(connection) = part_mut(ldap, "connection") else {
        return;
    };
    let is_set = |connection: &PhpArray, name: &str| {
        let value = connection.get(&Key::from(name));
        value.is_some_and(Value::is_truthy)
    };
    let base = connection.get(&Key::from("baseDn"));
    if base.is_none_or(Value::is_null) {
        connection.insert("baseDn", of_user("baseDn"));
    }
    if !is_set(connection, "accountFilterFormat") && is_set(connection, "bindRequiresDn") {
        let filter = text(&of_user("filter")).unwrap_or_default();
        let name = text(&of_user("usernameAttribute")).unwrap_or_default();
        connection.insert(
            "accountFilterFormat",
            Value::from(format!("(&{filter}({name}=%s))")),
        );
    }
}

impl Settings {
    /// The settings of Kimai, changed by those in the text of a file.
    ///
    /// # Errors
    ///
    /// The text is not YAML, or a setting in it is not valid.
    pub fn new(local: Option<&str>) -> Result<Self, String> {
        Self::with_plugins(&[], local)
    }

    /// The same with the settings of plugins.
    fn with_plugins(plugins: &[Box<dyn Plugin>], local: Option<&str>) -> Result<Self, String> {
        let mut files = Vec::new();
        for plugin in plugins.iter().rev() {
            files.push(parse(plugin.settings())?);
        }
        files.push(parse(DEFAULTS)?);
        let mut parts = Parts::new();
        if let Some(local) = local {
            let settings;
            (settings, parts) = parse_with(plugins, local)?;
            files.push(settings);
        }
        let files = files.into_iter().map(|settings| match settings {
            Value::Null => Value::Array(PhpArray::new()),
            settings => settings,
        });
        let settings = Processor::new()
            .process_configuration(&tree::Configuration, &PhpArray::list(files))
            .map_err(|error| String::from_utf8_lossy(error.get_message()).into_owned())?;
        let Value::Array(mut settings) = unescape(&Value::Array(settings))? else {
            return Err("the settings are not a map".to_owned());
        };

        let empty = PhpArray::new();
        let (permissions, permission_names) =
            permissions(part(&settings, "permissions").unwrap_or(&empty))?;
        let timesheet = part_mut(&mut settings, "timesheet");
        let (rates, rounding) = timesheet.map_or_default(Self::take_rules);
        if let Some(ldap) = part_mut(&mut settings, "ldap") {
            complete_ldap(ldap);
        }
        let mut invoice_documents = Vec::new();
        let export = part(&settings, "export");
        let export = export.and_then(|export| export.get(&Key::from("documents")));
        let export_documents = export.and_then(Value::as_array);
        let export_documents =
            export_documents.map_or_default(|names| texts(names).map(PathBuf::from).collect());
        if let Some(invoice) = part_mut(&mut settings, "invoice") {
            let documents = invoice.remove(&Key::from("documents"));
            let documents = documents.as_ref().and_then(Value::as_array);
            invoice_documents =
                documents.map_or_default(|names| texts(names).map(PathBuf::from).collect());
            invoice.remove(&Key::from("defaults"));
        }
        for name in ["export", "data_dir", "permissions"] {
            settings.remove(&Key::from(name));
        }
        let mut values = PhpArray::new();
        flatten(&settings, "", &mut values);
        for (name, value) in plugins.iter().flat_map(|plugin| plugin.configuration()) {
            values.insert(name, value);
        }
        Ok(Self {
            values,
            permissions,
            permission_names,
            rates,
            rounding,
            invoice_documents,
            export_documents,
            parts,
        })
    }

    /// The factors of the rates and the rules for the times. The days of a rule
    /// become one text, as the system settings store them.
    fn take_rules(timesheet: &mut PhpArray) -> (Vec<RateFactor>, Vec<String>) {
        let factor = |rate: &Value| {
            let rate = rate.as_array()?;
            Some(RateFactor {
                days: texts(part(rate, "days")?)
                    .map(|day| day.to_lowercase())
                    .collect(),
                factor: to_float(rate.get(&Key::from("factor"))?),
            })
        };
        let rates = part(timesheet, "rates").map_or_default(|rates| {
            let rates = rates.values();
            rates.filter_map(factor).collect()
        });
        let Some(rounding) = part_mut(timesheet, "rounding") else {
            return (rates, Vec::new());
        };
        let names: Vec<_> = rounding.keys().map(name_of).collect();
        for name in &names {
            if let Some(rule) = part_mut(rounding, name)
                && let Some(days) = part(rule, "days")
            {
                let days = texts(days).collect::<Vec<_>>().join(",");
                rule.insert("days", Value::from(days));
            }
        }
        (rates, names)
    }
}
