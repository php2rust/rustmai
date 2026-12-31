//! `src/DependencyInjection/Configuration.php`: the names, the types, the
//! default values and the rules of the settings in a YAML file.

use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_config::definition::builder::{ArrayNodeDefinition, TreeBuilder};
use symfony_config::{ConfigurationInterface, Error};

/// The colors that a user can select.
const COLORS: &str = "Silver|#c0c0c0,Gray|#808080,Black|#000000,Maroon|#800000,Brown|#a52a2a,\
Red|#ff0000,Orange|#ffa500,Gold|#ffd700,Yellow|#ffff00,Peach|#ffdab9,Khaki|#f0e68c,Olive|#808000,\
Lime|#00ff00,Jelly|#9acd32,Green|#008000,Teal|#008080,Aqua|#00ffff,LightBlue|#add8e6,\
DeepSky|#00bfff,Dodger|#1e90ff,Blue|#0000ff,Navy|#000080,Purple|#800080,Fuchsia|#ff00ff,\
Violet|#ee82ee,Rose|#ffe4e1,Lavender|#E6E6FA";
const WEEK_DAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];
const THEMES: [&str; 3] = ["auto", "default", "dark"];
const THEME_ERROR: &str = "The theme must be one of: \"auto\", \"default\", \"dark\"";

/// The parts of the tree below its root.
type Section = ArrayNodeDefinition;

/// The type of a value.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Scalar,
    Boolean,
    Integer,
}

impl Kind {
    const fn name(self) -> &'static str {
        match self {
            Self::Scalar => "scalar",
            Self::Boolean => "boolean",
            Self::Integer => "integer",
        }
    }
}

/// Adds values with a default.
fn defaults<P: Clone, const N: usize>(
    parent: &ArrayNodeDefinition<P>,
    leaves: [(&str, Kind, Value); N],
) -> Result<(), Error> {
    for (name, kind, value) in leaves {
        parent
            .children()
            .node(name, kind.name())?
            .default_value(value)?;
    }
    Ok(())
}

/// Adds values that are not there if the file does not have them.
fn optional<P: Clone, const N: usize>(
    parent: &ArrayNodeDefinition<P>,
    kind: Kind,
    names: [&str; N],
) -> Result<(), Error> {
    for name in names {
        parent.children().node(name, kind.name())?;
    }
    Ok(())
}

/// A section that has its default values also when the file does not name it.
fn section(name: &str) -> Result<TreeBuilder, Error> {
    let builder = TreeBuilder::new(name)?;
    builder.get_root_node().add_defaults_if_not_set();
    Ok(builder)
}

/// A group in a section, with its default values.
fn group<P: Clone>(
    parent: &ArrayNodeDefinition<P>,
    name: &str,
) -> Result<ArrayNodeDefinition<impl Clone + use<P>>, Error> {
    let group = parent.children().array_node(name, None)?;
    Ok(group.add_defaults_if_not_set())
}

/// A list of texts.
fn list<P: Clone>(
    parent: &ArrayNodeDefinition<P>,
    name: &str,
) -> Result<ArrayNodeDefinition<impl Clone + use<P>>, Error> {
    let list = parent.children().array_node(name, None)?;
    list.scalar_prototype()?;
    Ok(list)
}

/// A list of pairs with these two names, which are both necessary.
fn pairs<P: Clone>(
    parent: &ArrayNodeDefinition<P>,
    name: &str,
    names: [&str; 2],
) -> Result<(), Error> {
    let list = parent.children().array_node(name, None)?;
    list.default_value(Value::Array(PhpArray::new()))?;
    let pair = list.array_prototype()?;
    for name in names {
        let value = pair.children().scalar_node(name)?;
        value.is_required()?.cannot_be_empty()?;
    }
    Ok(())
}

fn days() -> Value {
    Value::Array(PhpArray::list(WEEK_DAYS.map(Value::from)))
}

fn is_theme(value: &Value) -> bool {
    matches!(value, Value::String(text) if THEMES.iter().any(|theme| text.as_bytes() == theme.as_bytes()))
}

fn bytes(value: &Value) -> Vec<u8> {
    let text = value.to_php_string().unwrap_or_default();
    text.as_bytes().to_vec()
}

fn count(text: &[u8], part: &[u8]) -> usize {
    text.windows(part.len())
        .filter(|window| *window == part)
        .count()
}

/// The filter is not in parentheses, or some of them have no partner.
fn is_open(filter: &[u8]) -> bool {
    filter.first() != Some(&b'(') || count(filter, b"(") != count(filter, b")")
}

fn is_on(settings: &Value, name: &str) -> bool {
    let settings = settings.as_array();
    settings
        .and_then(|settings| settings.get(&Key::from(name)))
        .is_some_and(Value::is_truthy)
}

/// `Configuration`.
pub(super) struct Configuration;

impl ConfigurationInterface for Configuration {
    fn get_config_tree_builder(&self) -> Result<TreeBuilder, Error> {
        let tree = TreeBuilder::new("kimai")?;
        let root = tree.get_root_node();
        root.children().scalar_node("data_dir")?.default_null()?;
        for section in [
            user()?,
            customer()?,
            timesheet()?,
            invoice()?,
            export()?,
            calendar()?,
            theme()?,
            default_values()?,
            permissions()?,
            ldap()?,
            saml()?,
            quick_entry()?,
            activity()?,
            project()?,
            features()?,
        ] {
            let node: Section = section.get_root_node().detached();
            root.append(&node);
        }
        Ok(tree)
    }
}

fn user() -> Result<TreeBuilder, Error> {
    let builder = section("user")?;
    let root = builder.get_root_node();
    defaults(&root, [("login", Kind::Boolean, true.into())])?;
    theme_choice(&root)?;
    defaults(
        &root,
        [
            ("registration", Kind::Boolean, false.into()),
            ("wizard", Kind::Boolean, true.into()),
            ("password_reset", Kind::Boolean, true.into()),
            ("password_reset_retry_ttl", Kind::Integer, 3600.into()),
            ("password_reset_token_ttl", Kind::Integer, 1800.into()),
        ],
    )?;
    let strength = root.children().integer_node("password_strength")?;
    strength.default_value(Value::from(0))?.min(0)?.max(4)?;
    defaults(&root, [("auth_change", Kind::Boolean, false.into())])?;
    Ok(builder)
}

fn theme_choice<P: Clone>(parent: &ArrayNodeDefinition<P>) -> Result<(), Error> {
    let theme = parent.children().scalar_node("theme")?;
    theme
        .default_value(Value::from("auto"))?
        .validate()
        .if_true_with(|value| !is_theme(value))
        .then_invalid(THEME_ERROR)
        .end()?;
    Ok(())
}

fn customer() -> Result<TreeBuilder, Error> {
    let builder = section("customer")?;
    let root = builder.get_root_node();
    optional(&root, Kind::Scalar, ["timezone", "country"])?;
    defaults(
        &root,
        [
            ("language", Kind::Scalar, "en".into()),
            ("choice_pattern", Kind::Scalar, "{name}".into()),
            ("number_format", Kind::Scalar, "{cc,4}".into()),
        ],
    )?;
    let rules = group(&root, "rules")?;
    defaults(
        &rules,
        [("allow_duplicate_number", Kind::Boolean, false.into())],
    )?;
    Ok(builder)
}

fn timesheet() -> Result<TreeBuilder, Error> {
    let builder = TreeBuilder::new("timesheet")?;
    let root = builder.get_root_node();
    defaults(
        &root,
        [
            ("default_begin", Kind::Scalar, "now".into()),
            ("mode", Kind::Scalar, "default".into()),
            ("markdown_content", Kind::Boolean, false.into()),
        ],
    )?;
    for (name, minimum, error) in [
        ("duration_increment", 0, "Duration increment is invalid"),
        ("time_increment", 1, "Time increment is invalid"),
    ] {
        let step = root.children().integer_node(name)?;
        step.default_value(Value::from(15))?
            .validate()
            .if_true_with(move |value| !value.is_null() && to_int(value) < minimum)
            .then_invalid(error)
            .end()?;
    }
    rounding(&root)?;
    rates(&root)?;

    let active = group(&root, "active_entries")?;
    let limit = active.children().integer_node("hard_limit")?;
    limit
        .default_value(Value::from(1))?
        .validate()
        .if_true_with(|value| to_int(value) <= 0)
        .then_invalid("The hard_limit must be at least 1")
        .end()?;
    let rules = group(&root, "rules")?;
    defaults(
        &rules,
        [
            ("allow_future_times", Kind::Boolean, true.into()),
            ("allow_zero_duration", Kind::Boolean, true.into()),
            ("allow_overbooking_budget", Kind::Boolean, true.into()),
            ("allow_overlapping_records", Kind::Boolean, true.into()),
            ("lockdown_period_start", Kind::Scalar, Value::Null),
            ("lockdown_period_end", Kind::Scalar, Value::Null),
            ("lockdown_period_timezone", Kind::Scalar, Value::Null),
            ("lockdown_grace_period", Kind::Scalar, Value::Null),
            ("break_warning_duration", Kind::Integer, 0.into()),
            ("long_running_duration", Kind::Integer, 0.into()),
            ("require_activity", Kind::Boolean, true.into()),
            ("break_time_active", Kind::Boolean, false.into()),
        ],
    )?;
    Ok(builder)
}

fn rounding<P: Clone>(timesheet: &ArrayNodeDefinition<P>) -> Result<(), Error> {
    let rounding = timesheet.children().array_node("rounding", None)?;
    rounding
        .requires_at_least_one_element()
        .use_attribute_as_key("key", true);
    let rule = rounding.array_prototype()?;
    list(&rule, "days")?
        .use_attribute_as_key("key", true)
        .default_value(days())?;
    defaults(
        &rule,
        [
            ("begin", Kind::Integer, 1.into()),
            ("end", Kind::Integer, 1.into()),
            ("duration", Kind::Integer, 0.into()),
            ("mode", Kind::Scalar, "default".into()),
        ],
    )?;
    let rule = php_array!["days" => days(), "begin" => 1, "end" => 1, "duration" => 0, "mode" => "default"];
    rounding.default_value(Value::Array(php_array!["default" => rule]))?;
    Ok(())
}

fn rates<P: Clone>(timesheet: &ArrayNodeDefinition<P>) -> Result<(), Error> {
    let rates = timesheet.children().array_node("rates", None)?;
    rates
        .requires_at_least_one_element()
        .use_attribute_as_key("key", true);
    let rate = rates.array_prototype()?;
    list(&rate, "days")?
        .requires_at_least_one_element()
        .use_attribute_as_key("key", true)
        .is_required()?;
    let factor = rate.children().float_node("factor")?;
    factor
        .is_required()?
        .validate()
        .if_true_with(|value| to_float(value) <= 0.0)
        .then_invalid("A rate factor smaller or equals 0 is not allowed")
        .end()?;
    rates.default_value(Value::Array(PhpArray::new()))?;
    Ok(())
}

/// The directories with the documents of a user.
fn documents<P: Clone>(
    parent: &ArrayNodeDefinition<P>,
    directories: [&str; 2],
) -> Result<(), Error> {
    let directories = PhpArray::list(directories.map(Value::from));
    list(parent, "defaults")?.default_value(Value::Array(directories))?;
    list(parent, "documents")?
        .requires_at_least_one_element()
        .default_value(Value::Array(PhpArray::new()))?;
    Ok(())
}

fn invoice() -> Result<TreeBuilder, Error> {
    let builder = section("invoice")?;
    let root = builder.get_root_node();
    documents(&root, ["var/invoices/", "templates/invoice/renderer/"])?;
    defaults(
        &root,
        [
            ("number_format", Kind::Scalar, "{Y}/{cy,3}".into()),
            ("upload_twig", Kind::Boolean, false.into()),
        ],
    )?;
    let modes = vec!["decimal".into(), "classic".into()];
    let mode = root.children().enum_node("rounding_mode")?;
    mode.values(modes)?.default_value(Value::from("classic"))?;
    Ok(builder)
}

fn export() -> Result<TreeBuilder, Error> {
    let builder = section("export")?;
    let root = builder.get_root_node();
    documents(&root, ["var/export/", "templates/export/renderer/"])?;
    defaults(&root, [("timeout", Kind::Integer, 60.into())])?;
    Ok(builder)
}

fn calendar() -> Result<TreeBuilder, Error> {
    let builder = section("calendar")?;
    let root = builder.get_root_node();
    defaults(
        &root,
        [
            ("week_numbers", Kind::Boolean, true.into()),
            ("day_limit", Kind::Integer, 4.into()),
            ("slot_duration", Kind::Scalar, "00:30:00".into()),
        ],
    )?;
    for (name, begin, end) in [
        ("businessHours", "08:00", "20:00"),
        ("visibleHours", "00:00", "23:59"),
    ] {
        let hours = [
            ("begin", Kind::Scalar, begin.into()),
            ("end", Kind::Scalar, end.into()),
        ];
        defaults(&group(&root, name)?, hours)?;
    }
    let google = group(&root, "google")?;
    defaults(&google, [("api_key", Kind::Scalar, Value::Null)])?;
    let sources = google.children().array_node("sources", None)?;
    sources
        .requires_at_least_one_element()
        .use_attribute_as_key("key", true);
    let source = sources.array_prototype()?;
    source.children().scalar_node("id")?.is_required()?;
    defaults(&source, [("color", Kind::Scalar, "#ccc".into())])?;

    defaults(&root, [("weekends", Kind::Boolean, true.into())])?;
    let amount = root.children().integer_node("dragdrop_amount")?;
    amount
        .default_value(Value::from(5))?
        .validate()
        .if_true_with(|value| value.is_null() || !(0..=20).contains(&to_int(value)))
        .then_invalid("The dragdrop_amount must be between 0 and 20")
        .end()?;
    defaults(&root, [("dragdrop_data", Kind::Boolean, false.into())])?;
    let patterns = ["{activity}", "{project}", "{customer}", "{description}"];
    let pattern = root.children().enum_node("title_pattern")?;
    pattern
        .values(patterns.into_iter().map(Value::from).collect())?
        .default_value(Value::from("{activity}"))?;
    Ok(builder)
}

fn theme() -> Result<TreeBuilder, Error> {
    let builder = section("theme")?;
    let root = builder.get_root_node();
    defaults(
        &root,
        [
            ("show_about", Kind::Boolean, true.into()),
            ("colors_limited", Kind::Boolean, true.into()),
            ("color_choices", Kind::Scalar, COLORS.into()),
        ],
    )?;
    let branding = group(&root, "branding")?;
    let names = ["logo", "mini", "company", "title"];
    defaults(
        &branding,
        names.map(|name| (name, Kind::Scalar, Value::Null)),
    )?;
    defaults(&root, [("avatar_url", Kind::Boolean, false.into())])?;
    Ok(builder)
}

fn default_values() -> Result<TreeBuilder, Error> {
    let builder = section("defaults")?;
    let root = builder.get_root_node();
    let customer = group(&root, "customer")?;
    defaults(
        &customer,
        [
            ("timezone", Kind::Scalar, Value::Null),
            ("country", Kind::Scalar, "DE".into()),
            ("currency", Kind::Scalar, "EUR".into()),
        ],
    )?;
    let user = group(&root, "user")?;
    defaults(
        &user,
        [
            ("timezone", Kind::Scalar, Value::Null),
            ("language", Kind::Scalar, "en".into()),
            ("locale", Kind::Scalar, Value::Null),
        ],
    )?;
    theme_choice(&user)?;
    Ok(builder)
}

fn permissions() -> Result<TreeBuilder, Error> {
    let builder = section("permissions")?;
    let root = builder.get_root_node();
    let empty = || Value::Array(PhpArray::new());
    for name in ["sets", "maps", "roles"] {
        let map = root.children().array_node(name, None)?;
        map.requires_at_least_one_element()
            .use_attribute_as_key("key", true);
        let names = map.array_prototype()?;
        if name != "roles" {
            names.use_attribute_as_key("key", true);
        }
        names.is_required()?;
        names.scalar_prototype()?;
        if name == "roles" {
            map.default_value(Value::Array(php_array![
                "ROLE_USER" => empty(),
                "ROLE_TEAMLEAD" => empty(),
                "ROLE_ADMIN" => empty(),
                "ROLE_SUPER_ADMIN" => empty(),
            ]))?;
        }
    }
    Ok(builder)
}

fn ldap() -> Result<TreeBuilder, Error> {
    let builder = section("ldap")?;
    let root = builder.get_root_node();
    defaults(&root, [("activate", Kind::Boolean, false.into())])?;

    let connection = group(&root, "connection")?;
    defaults(
        &connection,
        [
            ("host", Kind::Scalar, Value::Null),
            ("port", Kind::Scalar, 389.into()),
            ("useStartTls", Kind::Scalar, false.into()),
            ("useSsl", Kind::Scalar, false.into()),
        ],
    )?;
    optional(&connection, Kind::Scalar, ["username", "password"])?;
    defaults(&connection, [("bindRequiresDn", Kind::Scalar, true.into())])?;
    let names = [
        "baseDn",
        "accountCanonicalForm",
        "accountDomainName",
        "accountDomainNameShort",
    ];
    optional(&connection, Kind::Scalar, names)?;
    let filter = connection.children().scalar_node("accountFilterFormat")?;
    filter
        .default_null()?
        .validate()
        .if_true_with(|value| {
            let filter = bytes(value);
            value.is_truthy() && (is_open(&filter) || count(&filter, b"%s") != 1)
        })
        .then_invalid(
            "The accountFilterFormat must be enclosed by a matching number of parentheses \"()\" and contain one \"%%s\" replacer for the username",
        )
        .end()?;
    let names = [
        "allowEmptyPassword",
        "optReferrals",
        "tryUsernameSplit",
        "networkTimeout",
    ];
    optional(&connection, Kind::Scalar, names)?;
    connection
        .validate()
        .if_true_with(|value| is_on(value, "useSsl") && is_on(value, "useStartTls"))
        .then_invalid(
            "The ldap.connection.useSsl and ldap.connection.useStartTls options are mutually exclusive.",
        )
        .end()?;

    let user = group(&root, "user")?;
    defaults(&user, [("baseDn", Kind::Scalar, Value::Null)])?;
    let filter = user.children().scalar_node("filter")?;
    filter
        .default_value(Value::from(""))?
        .validate()
        .if_true_with(|value| {
            let filter = bytes(value).to_ascii_lowercase();
            value.is_truthy() && (is_open(&filter) || count(&filter, b"%s") != 0)
        })
        .then_invalid(
            "The ldap.user.filter must be enclosed by a matching number of parentheses \"()\" and must NOT contain a \"%%s\" replacer",
        )
        .end()?;
    defaults(
        &user,
        [
            ("attributesFilter", Kind::Scalar, "(objectClass=*)".into()),
            ("usernameAttribute", Kind::Scalar, "uid".into()),
        ],
    )?;
    pairs(&user, "attributes", ["ldap_attr", "user_method"])?;

    let role = group(&root, "role")?;
    defaults(&role, [("baseDn", Kind::Scalar, Value::Null)])?;
    optional(&role, Kind::Scalar, ["filter"])?;
    defaults(
        &role,
        [
            ("usernameAttribute", Kind::Scalar, "dn".into()),
            ("nameAttribute", Kind::Scalar, "cn".into()),
            ("userDnAttribute", Kind::Scalar, "member".into()),
        ],
    )?;
    pairs(&role, "groups", ["ldap_value", "role"])?;

    root.validate()
        .if_true_with(|value| {
            let user = value
                .as_array()
                .and_then(|value| value.get(&Key::from("user")));
            is_on(value, "activate") && !user.is_some_and(|user| is_on(user, "baseDn"))
        })
        .then_invalid("The \"ldap.user.baseDn\" config must be set if LDAP is activated.")
        .end()?;
    Ok(builder)
}

fn saml() -> Result<TreeBuilder, Error> {
    let builder = section("saml")?;
    let root = builder.get_root_node();
    defaults(
        &root,
        [
            ("activate", Kind::Boolean, false.into()),
            ("title", Kind::Scalar, "Login with SAML".into()),
            ("provider", Kind::Scalar, "default".into()),
            ("usernameAttribute", Kind::Scalar, Value::Null),
        ],
    )?;
    let roles = group(&root, "roles")?;
    defaults(
        &roles,
        [
            ("resetOnLogin", Kind::Boolean, true.into()),
            ("attribute", Kind::Scalar, Value::Null),
        ],
    )?;
    pairs(&roles, "mapping", ["saml", "kimai"])?;

    let mapping = root.children().array_node("mapping", None)?;
    mapping.default_value(Value::Array(PhpArray::new()))?;
    let pair = mapping.array_prototype()?;
    let field = pair.children().scalar_node("saml")?;
    field.is_required()?.cannot_be_empty()?;
    let field = pair.children().scalar_node("kimai")?;
    field
        .is_required()?
        .cannot_be_empty()?
        .validate()
        .if_true_with(|value| {
            let field = bytes(value).to_ascii_lowercase();
            field == b"username" || field == b"useridentifier"
        })
        .then_invalid(
            "You cannot configure \"username\" and \"userIdentifier\" for SAML attribute mapping.",
        )
        .end()?;
    saml_connection(&root)?;
    root.validate()
        .if_true_with(|value| is_on(value, "activate") && !has_email_mapping(value))
        .then_invalid("You need to configure a SAML mapping for the email attribute.")
        .end()?;
    Ok(builder)
}

/// A new user needs an email address.
fn has_email_mapping(saml: &Value) -> bool {
    let mapping = saml
        .as_array()
        .and_then(|saml| saml.get(&Key::from("mapping")))
        .and_then(Value::as_array);
    let field = |pair: &Value| {
        let field = pair.as_array()?.get(&Key::from("kimai"))?;
        Some(bytes(field) == b"email")
    };
    mapping.is_some_and(|pairs| pairs.values().any(|pair| field(pair) == Some(true)))
}

/// The settings of php-saml. A part that the file does not have is not there.
fn saml_connection<P: Clone>(saml: &ArrayNodeDefinition<P>) -> Result<(), Error> {
    let connection = group(saml, "connection")?;
    optional(&connection, Kind::Scalar, ["baseurl"])?;
    optional(&connection, Kind::Boolean, ["strict", "debug"])?;
    defaults(
        &connection,
        [("cleanupLongRelayState", Kind::Boolean, false.into())],
    )?;

    let idp = connection.children().array_node("idp", None)?;
    optional(&idp, Kind::Scalar, ["entityId", "x509cert"])?;
    for name in ["singleSignOnService", "singleLogoutService"] {
        let service = idp.children().array_node(name, None)?;
        optional(&service, Kind::Scalar, ["url", "binding"])?;
    }
    let names = ["certFingerprint", "certFingerprintAlgorithm"];
    optional(&idp, Kind::Scalar, names)?;
    let certificates = idp.children().array_node("x509certMulti", None)?;
    list(&certificates, "signing")?;
    list(&certificates, "encryption")?;

    let sp = connection.children().array_node("sp", None)?;
    let names = ["entityId", "NameIDFormat", "x509cert", "privateKey"];
    optional(&sp, Kind::Scalar, names)?;
    let consumer = sp.children().array_node("assertionConsumerService", None)?;
    optional(&consumer, Kind::Scalar, ["url", "binding"])?;
    let attributes = sp
        .children()
        .array_node("attributeConsumingService", None)?;
    let names = ["serviceName", "serviceDescription"];
    optional(&attributes, Kind::Scalar, names)?;
    let requested = attributes
        .children()
        .array_node("requestedAttributes", None)?
        .array_prototype()?;
    optional(&requested, Kind::Scalar, ["name"])?;
    defaults(&requested, [("isRequired", Kind::Boolean, false.into())])?;
    optional(&requested, Kind::Scalar, ["nameFormat", "friendlyName"])?;
    requested.children().array_node("attributeValue", None)?;
    let logout = sp.children().array_node("singleLogoutService", None)?;
    optional(&logout, Kind::Scalar, ["url", "binding"])?;

    let security = connection.children().array_node("security", None)?;
    let names = [
        "nameIdEncrypted",
        "authnRequestsSigned",
        "logoutRequestSigned",
        "logoutResponseSigned",
        "wantMessagesSigned",
        "wantAssertionsSigned",
        "wantAssertionsEncrypted",
        "wantNameId",
        "wantNameIdEncrypted",
    ];
    optional(&security, Kind::Boolean, names)?;
    let context = security.children().variable_node("requestedAuthnContext")?;
    context
        .validate()
        .if_true_with(|value| !matches!(value, Value::Bool(_) | Value::Array(_)))
        .then_invalid("Must be an array or a bool.")
        .end()?;
    let names = ["signMetadata", "wantXMLValidation", "lowercaseUrlencoding"];
    optional(&security, Kind::Boolean, names)?;
    let names = ["signatureAlgorithm", "digestAlgorithm", "entityManagerName"];
    optional(&security, Kind::Scalar, names)?;

    let contacts = connection.children().array_node("contactPerson", None)?;
    for name in ["technical", "support"] {
        let contact = contacts.children().array_node(name, None)?;
        optional(&contact, Kind::Scalar, ["givenName", "emailAddress"])?;
    }
    let organization = connection
        .children()
        .array_node("organization", None)?
        .array_prototype()?;
    optional(&organization, Kind::Scalar, ["name", "displayname", "url"])
}

fn quick_entry() -> Result<TreeBuilder, Error> {
    let builder = section("quick_entry")?;
    defaults(
        &builder.get_root_node(),
        [
            ("recent_activities", Kind::Integer, 5.into()),
            ("recent_activity_weeks", Kind::Integer, Value::Null),
            ("minimum_rows", Kind::Integer, 3.into()),
        ],
    )?;
    Ok(builder)
}

fn activity() -> Result<TreeBuilder, Error> {
    let builder = section("activity")?;
    defaults(
        &builder.get_root_node(),
        [
            ("choice_pattern", Kind::Scalar, "{name}".into()),
            ("allow_inline_create", Kind::Boolean, false.into()),
            ("number_format", Kind::Scalar, "{ac,4}".into()),
            ("allow_duplicate_number", Kind::Boolean, false.into()),
        ],
    )?;
    Ok(builder)
}

fn project() -> Result<TreeBuilder, Error> {
    let builder = section("project")?;
    defaults(
        &builder.get_root_node(),
        [
            ("choice_pattern", Kind::Scalar, "{name}".into()),
            ("copy_teams_on_create", Kind::Boolean, false.into()),
            ("number_format", Kind::Scalar, "{pc,4}".into()),
            ("allow_duplicate_number", Kind::Boolean, false.into()),
        ],
    )?;
    Ok(builder)
}

fn features() -> Result<TreeBuilder, Error> {
    let builder = section("features")?;
    defaults(
        &builder.get_root_node(),
        [("user_registration", Kind::Integer, false.into())],
    )?;
    Ok(builder)
}
