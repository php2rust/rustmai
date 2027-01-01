//! `Entity/`: the clients, the codes, the tokens and the log of the requests.

use kimai_rs::date_time_factory::utc_date;
use kimai_rs::doctrine::entity::{read, write};
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::doctrine::mapping::property::{
    Property, class_attributes, column, declare, join_column,
};
use kimai_rs::doctrine::methods::getter;
use kimai_rs::plugin::EntityClass;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::object::construct;

/// `OAuthClient::class`.
pub(crate) const CLIENT: &str = "KimaiPlugin\\McpBundle\\Entity\\OAuthClient";
/// `OAuthAuthorizationCode::class`.
pub(crate) const CODE: &str = "KimaiPlugin\\McpBundle\\Entity\\OAuthAuthorizationCode";
/// `OAuthAccessToken::class`.
pub(crate) const ACCESS_TOKEN: &str = "KimaiPlugin\\McpBundle\\Entity\\OAuthAccessToken";
/// `OAuthRefreshToken::class`.
pub(crate) const REFRESH_TOKEN: &str = "KimaiPlugin\\McpBundle\\Entity\\OAuthRefreshToken";
/// `McpAuditLog::class`.
pub(crate) const AUDIT_LOG: &str = "KimaiPlugin\\McpBundle\\Entity\\McpAuditLog";

pub(crate) static ENTITIES: [EntityClass; 5] = [
    entity(CLIENT, map_client, client_methods),
    entity(CODE, map_code, code_methods),
    entity(ACCESS_TOKEN, map_access_token, access_token_methods),
    entity(REFRESH_TOKEN, map_refresh_token, refresh_token_methods),
    entity(AUDIT_LOG, map_audit_log, audit_log_methods),
];

const fn entity(class: &'static str, mapping: fn(), methods: fn()) -> EntityClass {
    EntityClass {
        class,
        mapping,
        methods,
        // The plugin never validates these objects.
        rules: |_| Ok(()),
    }
}

/// A date that is always there, or one that can be empty.
fn date(name: &str, column_name: &str, is_optional: bool) -> Property {
    const CLASS: &str = "DateTimeImmutable";
    const TYPE: &str = "datetime_immutable";
    if is_optional {
        Property::optional(name, CLASS, column_name, TYPE)
    } else {
        Property::nullable(name, CLASS, vec![column(column_name, TYPE).into()])
    }
}

fn list(name: &str, column_name: &str) -> Property {
    let none = Value::Array(PhpArray::new());
    Property::with_default(name, "array", none, column(column_name, "json"))
}

fn owner(name: &str, class: &str) -> Property {
    Property::many_to_one(name, class, None, join_column(false, "CASCADE"))
}

fn link(name: &str, class: &str) -> Property {
    Property::many_to_one(name, class, None, join_column(true, "SET NULL"))
}

fn map_client() {
    let properties = vec![
        Property::id(),
        Property::text("clientId", "client_id", 100, false),
        Property::text("name", "name", 100, false),
        Property::text("secret", "secret", 255, true),
        list("redirectUris", "redirect_uris"),
        list("allowedScopes", "allowed_scopes"),
        Property::flag("confidential", "is_confidential", true),
        date("createdAt", "created_at", false),
    ];
    let attributes = class_attributes(CLIENT, "kimai2_oauth_clients");
    declare(CLIENT, attributes, properties);
}

fn map_code() {
    let properties = vec![
        Property::id(),
        owner("client", CLIENT),
        owner("user", USER),
        Property::text("code", "code", 120, false),
        Property::text("redirectUri", "redirect_uri", 2048, false),
        Property::text("scope", "scope", 255, true),
        Property::text("codeChallenge", "code_challenge", 255, true),
        Property::text("codeChallengeMethod", "code_challenge_method", 10, true),
        date("expiresAt", "expires_at", false),
        date("usedAt", "used_at", true),
        date("createdAt", "created_at", false),
    ];
    let attributes = class_attributes(CODE, "kimai2_oauth_authorization_codes");
    declare(CODE, attributes, properties);
}

fn map_access_token() {
    let properties = vec![
        Property::id(),
        owner("client", CLIENT),
        owner("user", USER),
        Property::text("token", "token", 100, false),
        Property::text("scope", "scope", 255, true),
        date("lastUsage", "last_usage", true),
        date("expiresAt", "expires_at", false),
        date("createdAt", "created_at", false),
    ];
    let attributes = class_attributes(ACCESS_TOKEN, "kimai2_oauth_access_tokens");
    declare(ACCESS_TOKEN, attributes, properties);
}

fn map_refresh_token() {
    let properties = vec![
        Property::id(),
        owner("client", CLIENT),
        owner("user", USER),
        link("accessToken", ACCESS_TOKEN),
        Property::text("token", "token", 150, false),
        Property::text("scope", "scope", 255, true),
        date("expiresAt", "expires_at", false),
        date("revokedAt", "revoked_at", true),
        date("createdAt", "created_at", false),
    ];
    let attributes = class_attributes(REFRESH_TOKEN, "kimai2_oauth_refresh_tokens");
    declare(REFRESH_TOKEN, attributes, properties);
}

fn map_audit_log() {
    let properties = vec![
        Property::id(),
        owner("user", USER),
        link("client", CLIENT),
        Property::text("clientLabel", "client_label", 100, true),
        Property::text("toolName", "tool_name", 100, false),
        Property::text("status", "status", 20, false),
        Property::text("errorMessage", "error_message", 500, true),
        Property::optional("arguments", "array", "arguments", "json"),
        Property::optional("durationMs", "int", "duration_ms", "integer"),
        Property::text("ip", "ip", 45, true),
        Property::text("userAgent", "user_agent", 255, true),
        Property::text("requestId", "request_id", 64, true),
        date("createdAt", "created_at", false),
    ];
    let attributes = class_attributes(AUDIT_LOG, "kimai2_mcp_audit_log");
    declare(AUDIT_LOG, attributes, properties);
}

fn getters(class: &str, methods: &[(&str, &'static str)]) {
    for (name, property) in methods {
        getter(class, name, property);
    }
}

// The secret, the codes and the tokens have no method, because no page shows
// them.

fn client_methods() {
    let methods = [
        ("getId", "id"),
        ("getClientId", "clientId"),
        ("getName", "name"),
        ("getRedirectUris", "redirectUris"),
        ("getAllowedScopes", "allowedScopes"),
        ("isConfidential", "confidential"),
        ("getCreatedAt", "createdAt"),
    ];
    getters(CLIENT, &methods);
}

fn code_methods() {
    let methods = [
        ("getId", "id"),
        ("getClient", "client"),
        ("getUser", "user"),
        ("getScope", "scope"),
        ("getCodeChallengeMethod", "codeChallengeMethod"),
        ("getExpiresAt", "expiresAt"),
        ("getUsedAt", "usedAt"),
        ("getCreatedAt", "createdAt"),
    ];
    getters(CODE, &methods);
}

fn access_token_methods() {
    let methods = [
        ("getId", "id"),
        ("getLastUsage", "lastUsage"),
        ("getExpiresAt", "expiresAt"),
    ];
    getters(ACCESS_TOKEN, &methods);
}

fn refresh_token_methods() {
    let methods = [
        ("getId", "id"),
        ("getClient", "client"),
        ("getUser", "user"),
        ("getAccessToken", "accessToken"),
        ("getScope", "scope"),
        ("getExpiresAt", "expiresAt"),
        ("getRevokedAt", "revokedAt"),
        ("getCreatedAt", "createdAt"),
    ];
    getters(REFRESH_TOKEN, &methods);
}

fn audit_log_methods() {
    let methods = [
        ("getId", "id"),
        ("getUser", "user"),
        ("getClient", "client"),
        ("getClientLabel", "clientLabel"),
        ("getToolName", "toolName"),
        ("getStatus", "status"),
        ("getErrorMessage", "errorMessage"),
        ("getArguments", "arguments"),
        ("getDurationMs", "durationMs"),
        ("getIp", "ip"),
        ("getUserAgent", "userAgent"),
        ("getRequestId", "requestId"),
        ("getCreatedAt", "createdAt"),
    ];
    getters(AUDIT_LOG, &methods);
}

/// `new \DateTimeImmutable()`.
pub(crate) fn now() -> Result<Value, Thrown> {
    Ok(Value::new_object(utc_date("now")?))
}

/// A new object with the time of its creation.
pub(crate) fn create(class: &str) -> Result<Object, Thrown> {
    let object = construct(class, &[])?;
    write(&object, "createdAt", now()?)?;
    Ok(object)
}

pub(crate) fn read_date(
    entity: &Object,
    property: &str,
) -> Result<Option<DateTimeImmutable>, Thrown> {
    Ok(date_of(&read(entity, property)?))
}

/// The date of a property is after the present time.
pub(crate) fn is_later(entity: &Object, property: &str) -> Result<bool, Thrown> {
    let now = utc_date("now")?;
    Ok(read_date(entity, property)?.is_some_and(|date| date > now))
}

/// The texts of a property with a list.
pub(crate) fn texts(entity: &Object, property: &str) -> Result<Vec<String>, Thrown> {
    let Value::Array(items) = read(entity, property)? else {
        return Ok(Vec::new());
    };
    let items = items.values().filter_map(Value::to_php_string);
    Ok(items
        .map(|item| item.to_string_lossy().into_owned())
        .collect())
}
