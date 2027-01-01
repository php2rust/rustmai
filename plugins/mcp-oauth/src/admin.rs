//! `Controller/AdminOAuthController.php` and `OAuth/OAuthAdminService.php`:
//! the pages with the clients, the codes and the tokens.

use std::sync::Arc;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, flash, has_token, redirect_to, redirect_to_route,
    render, url,
};
use kimai_rs::doctrine::entity::{id, read, read_text, related, write};
use kimai_rs::doctrine::{RequestDatabase, entity};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::random::random_bytes;
use php2rs_compatibility_tools::value::url::bin2hex;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_password_hasher::php::password::{PasswordAlgorithm, PasswordOptions, password_hash};

use crate::entity::{ACCESS_TOKEN, CLIENT, CODE, REFRESH_TOKEN, create, is_later};
use crate::oauth::trim;
use crate::store::{self, Access, set_now};

const CLASS: &str = "KimaiPlugin\\McpBundle\\Controller\\AdminOAuthController";
pub(crate) const PERMISSION: &str = "oauth_client_manage";
pub(crate) const CONSOLE: &str = "mcp_admin_index";
const GRANTS: &str = "mcp_admin_grants";
/// The message with a new secret, which the next page shows one time.
const SECRET: &str = "mcp_revealed_secret";
pub(crate) const INVALID_TOKEN: &str = "Invalid CSRF token.";
/// `PASSWORD_DEFAULT` of PHP 8.4.
const COST: i64 = 12;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, body: Body| action(services, CLASS, name, vec![], body);
    let entity_method = |name, body: Body| {
        let parameters = vec![Parameter::new("id").typed("int")];
        action(services, CLASS, name, parameters, body)
    };
    Class::new(CLASS)
        .with_method(method("indexAction", index))
        .with_method(method("grantsAction", grants))
        .with_method(method("cleanupGrantsAction", clean_up))
        .with_method(method("createClientAction", create_client))
        .with_method(entity_method("updateClientAction", update_client))
        .with_method(entity_method("rotateSecretAction", rotate_secret))
        .with_method(entity_method("revokeClientAction", revoke_client))
        .with_method(entity_method("deleteClientAction", delete_client))
        .with_method(entity_method("revokeAuthorizationCodeAction", revoke_code))
        .with_method(entity_method("revokeRefreshTokenAction", revoke_refresh))
        .with_method(entity_method("revokeAccessTokenAction", revoke_access))
}

fn objects(objects: Vec<Object>) -> Value {
    PhpArray::list(objects.into_iter().map(Value::Object)).into()
}

/// A text of the submitted form.
fn field(request: &RequestHandle, name: &str) -> Result<String, Throwable> {
    let value = request.with(|request| request.request().get(name, Value::Null));
    Ok(entity::text(&value.map_err(throwable)?).unwrap_or_default())
}

/// `normalizeList(parseTextareaList($value))`: each line one time.
fn lines(text: &str) -> Value {
    let mut lines: Vec<&str> = Vec::new();
    for line in text.split(['\r', '\n']).map(trim) {
        if !line.is_empty() && !lines.contains(&line) {
            lines.push(line);
        }
    }
    PhpArray::list(lines.into_iter().map(Value::from)).into()
}

/// The refusal of a form without the correct token.
fn refused(
    services: &Services,
    request: &RequestHandle,
    message: &str,
    route: &str,
) -> Result<Response, Throwable> {
    flash(request, "error", message)?;
    redirect_to_route(services, request, route)
}

fn done(
    services: &Services,
    request: &RequestHandle,
    message: &str,
) -> Result<Response, Throwable> {
    flash(request, "success", message)?;
    redirect_to_route(services, request, CONSOLE)
}

/// `storeSecretFlash($clientId, $secret)`.
fn keep_secret(request: &RequestHandle, client: &Object, secret: &str) -> Result<(), Throwable> {
    let session = request.with_mut(Request::get_session).map_err(throwable)?;
    if let Some(session) = session.as_flash_bag_aware() {
        let client_id = read_text(client, "clientId").map_err(throwable)?;
        let secret = php_array!["client_id" => client_id, "client_secret" => secret];
        let messages = session.get_flash_bag().map_err(throwable)?;
        messages.add(SECRET, secret.into()).map_err(throwable)?;
    }
    Ok(())
}

/// `consumeSecretFlash()`.
fn take_secret(request: &RequestHandle) -> Result<Value, Throwable> {
    if !request.with(|request| request.has_session(false)) {
        return Ok(Value::Null);
    }
    let session = request.with_mut(Request::get_session).map_err(throwable)?;
    let Some(session) = session.as_flash_bag_aware() else {
        return Ok(Value::Null);
    };
    let messages = session.get_flash_bag().map_err(throwable)?;
    let secrets = messages.get(SECRET, PhpArray::new()).map_err(throwable)?;
    Ok(secrets.values().next().cloned().unwrap_or(Value::Null))
}

fn random_hex(bytes: i64) -> Result<String, Thrown> {
    let text = bin2hex(&random_bytes(bytes)?);
    Ok(String::from_utf8_lossy(&text).into_owned())
}

/// `generateClientId()`.
pub(crate) fn new_client_id() -> Result<String, Thrown> {
    Ok(format!("kimai_{}", random_hex(12)?))
}

/// `generateClientSecret(true)`: gives the client a new secret.
pub(crate) fn new_secret(client: &Object) -> Result<String, Thrown> {
    let secret = random_hex(24)?;
    let options = PasswordOptions {
        cost: COST,
        time_cost: 0,
        memory_cost: 0,
        threads: 0,
    };
    let hash = password_hash(secret.as_bytes(), &PasswordAlgorithm::Bcrypt, &options);
    let hash = hash.map_err(|error| Thrown::new("RuntimeException", error.to_string(), 0))?;
    write(client, "secret", hash.into())?;
    Ok(secret)
}

/// A client can have an id of letters, digits, `_` and `-`.
pub(crate) fn is_client_id(text: &str) -> bool {
    (3..=100).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

pub(crate) const WRONG_ID: &str = "client_id must be 3–100 characters and contain only letters, digits, underscores, and hyphens.";

/// `indexAction()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let clients = store::clients(&services.database).map_err(throwable)?;
    let parameters = php_array![
        "page_setup" => PageSetup::new("OAuth2 Console").value(),
        "clients" => objects(clients),
        "revealed_secret" => take_secret(request)?,
    ];
    render(services, request, "@Mcp/oauth/index.html.twig", parameters)
}

/// `resolveSelectedClient($selectedClientId)`.
fn selected(services: &Services, id: i64) -> Result<Option<Object>, Throwable> {
    if id <= 0 {
        return Ok(None);
    }
    store::find(&services.database, CLIENT, id).map_err(throwable)
}

/// `grantsAction($request)`.
fn grants(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let id = request.with(|request| request.query().get("client", 0.into()));
    let client = selected(services, to_int(&id.map_err(throwable)?))?;
    let database = &services.database;
    let recent = |class, access| {
        let found = store::recent(database, class, client.as_ref(), access);
        found.map(objects).map_err(throwable)
    };
    let parameters = php_array![
        "page_setup" => PageSetup::new("OAuth2 Grants & Tokens").value(),
        "clients" => objects(store::clients(database).map_err(throwable)?),
        "authorization_codes" => recent(CODE, Access::Unrelated)?,
        "refresh_tokens" => recent(REFRESH_TOKEN, Access::Optional)?,
        "access_token_links" => recent(REFRESH_TOKEN, Access::Required)?,
        "selected_client" => client.map_or(Value::Null, Value::Object),
    ];
    render(services, request, "@Mcp/oauth/grants.html.twig", parameters)
}

/// `redirectToGrants($client)`.
fn redirect_to_grants(services: &Services, client: Option<&Object>) -> Result<Response, Throwable> {
    let parameters = match client {
        Some(client) => php_array!["client" => id(client).map_err(throwable)?],
        None => PhpArray::new(),
    };
    let url = url(services, GRANTS, parameters)?;
    redirect_to(url.to_php_string().unwrap_or_default(), 302)
}

/// `cleanupGrantsAction($request)`.
fn clean_up(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    if !has_token(services, request, "mcp_grants_cleanup")? {
        return refused(services, request, INVALID_TOKEN, GRANTS);
    }
    let id = to_int(&field(request, "client")?.into());
    let client = selected(services, id)?;
    if id > 0 && client.is_none() {
        return refused(services, request, "Unknown client filter.", GRANTS);
    }
    let removed = store::clean_up(&services.database, client.as_ref()).map_err(throwable)?;
    let (codes, refresh_tokens) = (removed.codes, removed.refresh_tokens);
    let access_tokens = removed.access_tokens;
    if codes + refresh_tokens + access_tokens == 0 {
        flash(request, "info", "No expired or revoked records found.")?;
    } else {
        let message = format!(
            "Cleanup complete: {codes} authorization codes, {refresh_tokens} refresh tokens and \
             {access_tokens} access tokens removed."
        );
        flash(request, "success", &message)?;
    }
    redirect_to_grants(services, client.as_ref())
}

/// The fields of a client, or why they are not correct.
struct Fields {
    name: String,
    redirect_uris: Value,
    allowed_scopes: Value,
    is_confidential: bool,
}

const NO_NAME: &str = "Client name is required.";

impl Fields {
    fn read(
        request: &RequestHandle,
        name: String,
    ) -> Result<Result<Self, &'static str>, Throwable> {
        let redirect_uris = lines(&field(request, "redirect_uris")?);
        if !redirect_uris.is_truthy() {
            return Ok(Err("At least one redirect URI is required."));
        }
        Ok(Ok(Self {
            name,
            redirect_uris,
            allowed_scopes: lines(&field(request, "allowed_scopes")?),
            is_confidential: Value::from(field(request, "is_confidential")?).is_truthy(),
        }))
    }

    fn write(self, client: &Object) -> Result<(), Thrown> {
        write(client, "name", self.name.into())?;
        write(client, "redirectUris", self.redirect_uris)?;
        write(client, "allowedScopes", self.allowed_scopes)?;
        write(client, "confidential", self.is_confidential.into())
    }
}

/// `createClientAction($request)`.
fn create_client(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    if !has_token(services, request, "mcp_client_create")? {
        return refused(services, request, INVALID_TOKEN, CONSOLE);
    }
    let name = trim(&field(request, "name")?).to_owned();
    if name.is_empty() {
        return refused(services, request, NO_NAME, CONSOLE);
    }
    let mut client_id = trim(&field(request, "client_id")?).to_owned();
    if client_id.is_empty() {
        client_id = new_client_id().map_err(throwable)?;
    }
    if !is_client_id(&client_id) {
        return refused(services, request, WRONG_ID, CONSOLE);
    }
    let database = &services.database;
    let other = store::client(database, &client_id).map_err(throwable)?;
    if other.is_some() {
        let message = format!("The given client_id already exists: {client_id}");
        return refused(services, request, &message, CONSOLE);
    }
    let fields = match Fields::read(request, name)? {
        Ok(fields) => fields,
        Err(message) => return refused(services, request, message, CONSOLE),
    };
    let is_confidential = fields.is_confidential;
    let store = || -> Result<(Object, Option<String>), Thrown> {
        let client = create(CLIENT)?;
        write(&client, "clientId", client_id.into())?;
        fields.write(&client)?;
        let secret = is_confidential.then(|| new_secret(&client)).transpose()?;
        database.store(&client)?;
        Ok((client, secret))
    };
    let (client, secret) = store().map_err(throwable)?;
    if let Some(secret) = secret {
        keep_secret(request, &client, &secret)?;
    }
    done(services, request, "OAuth client created.")
}

/// The object of the address.
fn find(services: &Services, class: &str, arguments: &[Value]) -> Result<Object, Throwable> {
    let id = arguments.get(1).map_or(0, to_int);
    let found = store::find(&services.database, class, id).map_err(throwable)?;
    found.ok_or_else(|| {
        let message = format!("Unknown object: {id}");
        throwable(HttpException::not_found(HttpArgs::message(message)))
    })
}

/// The object of the address, if the token for it is correct. Else it is the
/// refusal.
fn checked(
    services: &Services,
    request: &RequestHandle,
    (class, token, route): (&str, &str, &str),
    arguments: &[Value],
) -> Result<Result<Object, Response>, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let found = find(services, class, arguments)?;
    let id = id(&found).map_err(throwable)?;
    if has_token(services, request, &format!("{token}_{id}"))? {
        return Ok(Ok(found));
    }
    refused(services, request, INVALID_TOKEN, route).map(Err)
}

/// `updateClientAction($client, $request)`.
fn update_client(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let place = (CLIENT, "mcp_client_update", CONSOLE);
    let client = match checked(services, request, place, arguments)? {
        Ok(client) => client,
        Err(refusal) => return Ok(refusal),
    };
    let name = trim(&field(request, "name")?).to_owned();
    if name.is_empty() {
        return refused(services, request, NO_NAME, CONSOLE);
    }
    let fields = match Fields::read(request, name)? {
        Ok(fields) => fields,
        Err(message) => return refused(services, request, message, CONSOLE),
    };
    let is_confidential = fields.is_confidential;
    let store = || -> Result<Option<String>, Thrown> {
        let has_secret = read(&client, "confidential")?.is_truthy()
            && !matches!(read(&client, "secret")?, Value::Null);
        fields.write(&client)?;
        let mut secret = None;
        if !is_confidential {
            write(&client, "secret", Value::Null)?;
        } else if !has_secret {
            secret = Some(new_secret(&client)?);
        }
        services.database.store(&client)?;
        Ok(secret)
    };
    if let Some(secret) = store().map_err(throwable)? {
        keep_secret(request, &client, &secret)?;
    }
    done(services, request, "OAuth client updated.")
}

/// `rotateSecretAction($client, $request)`.
fn rotate_secret(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let place = (CLIENT, "mcp_client_rotate", CONSOLE);
    let client = match checked(services, request, place, arguments)? {
        Ok(client) => client,
        Err(refusal) => return Ok(refusal),
    };
    let is_confidential = read(&client, "confidential").map_err(throwable)?;
    if !is_confidential.is_truthy() {
        let message = "Public clients do not use a secret.";
        return refused(services, request, message, CONSOLE);
    }
    let secret = new_secret(&client).map_err(throwable)?;
    services.database.store(&client).map_err(throwable)?;
    keep_secret(request, &client, &secret)?;
    done(services, request, "Client secret rotated.")
}

/// `expireAccessToken($accessToken)`.
fn expire(token: &Object) -> Result<(), Thrown> {
    if is_later(token, "expiresAt")? {
        set_now(token, "expiresAt")?;
    }
    Ok(())
}

/// Writes the present time in a date that is empty.
fn end(entity: &Object, property: &str) -> Result<(), Thrown> {
    if matches!(read(entity, property)?, Value::Null) {
        set_now(entity, property)?;
    }
    Ok(())
}

/// The entities that changed go to the database.
fn save(database: &RequestDatabase, entities: &[Object]) -> Result<(), Thrown> {
    let manager = database.manager()?;
    for entity in entities {
        manager.persist(entity)?;
    }
    run_now(manager.flush())
}

/// `revokeClient($client)`.
fn revoke(database: &RequestDatabase, client: &Object) -> Result<(), Thrown> {
    let mut changed = store::active_codes(database, client)?;
    for code in &changed {
        set_now(code, "usedAt")?;
    }
    for token in store::of_client(database, REFRESH_TOKEN, client)? {
        end(&token, "revokedAt")?;
        if let Some(access) = related(&token, "accessToken")? {
            expire(&access)?;
            changed.push(access);
        }
        changed.push(token);
    }
    for token in store::of_client(database, ACCESS_TOKEN, client)? {
        expire(&token)?;
        changed.push(token);
    }
    save(database, &changed)
}

/// `revokeClientAction($client, $request)`.
fn revoke_client(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let place = (CLIENT, "mcp_client_revoke", CONSOLE);
    let client = match checked(services, request, place, arguments)? {
        Ok(client) => client,
        Err(refusal) => return Ok(refusal),
    };
    revoke(&services.database, &client).map_err(throwable)?;
    let message = "All active grants and tokens for this client were revoked.";
    done(services, request, message)
}

/// `deleteClientAction($client, $request)`.
fn delete_client(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let place = (CLIENT, "mcp_client_delete", CONSOLE);
    let client = match checked(services, request, place, arguments)? {
        Ok(client) => client,
        Err(refusal) => return Ok(refusal),
    };
    services.database.remove(&client).map_err(throwable)?;
    done(services, request, "OAuth client deleted.")
}

/// The list again, only with the client of a changed object.
fn back_to_client(
    services: &Services,
    request: &RequestHandle,
    message: &str,
    entity: &Object,
) -> Result<Response, Throwable> {
    flash(request, "success", message)?;
    let client = related(entity, "client").map_err(throwable)?;
    redirect_to_grants(services, client.as_ref())
}

/// `revokeAuthorizationCodeAction($authorizationCode, $request)`.
fn revoke_code(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let place = (CODE, "mcp_code_revoke", GRANTS);
    let code = match checked(services, request, place, arguments)? {
        Ok(code) => code,
        Err(refusal) => return Ok(refusal),
    };
    end(&code, "usedAt").map_err(throwable)?;
    services.database.store(&code).map_err(throwable)?;
    back_to_client(services, request, "Authorization code revoked.", &code)
}

/// `revokeRefreshTokenAction($refreshToken, $request)`.
fn revoke_refresh(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let place = (REFRESH_TOKEN, "mcp_refresh_revoke", GRANTS);
    let token = match checked(services, request, place, arguments)? {
        Ok(token) => token,
        Err(refusal) => return Ok(refusal),
    };
    let revoke = || -> Result<(), Thrown> {
        let mut changed = vec![Arc::clone(&token)];
        end(&token, "revokedAt")?;
        if let Some(access) = related(&token, "accessToken")? {
            expire(&access)?;
            changed.push(access);
        }
        save(&services.database, &changed)
    };
    revoke().map_err(throwable)?;
    let message = "Refresh token revoked. Linked access token was invalidated.";
    back_to_client(services, request, message, &token)
}

/// `revokeAccessTokenAction($id, $request)`.
fn revoke_access(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    let id = arguments.get(1).map_or(0, to_int);
    if !has_token(services, request, &format!("mcp_access_revoke_{id}"))? {
        return refused(services, request, INVALID_TOKEN, GRANTS);
    }
    let token = find(services, ACCESS_TOKEN, arguments)?;
    let revoke = || -> Result<(), Thrown> {
        let database = &services.database;
        expire(&token)?;
        let mut changed = store::refresh_tokens_of(database, &token)?;
        for refresh in &changed {
            end(refresh, "revokedAt")?;
        }
        changed.push(Arc::clone(&token));
        save(database, &changed)
    };
    revoke().map_err(throwable)?;
    let message = "Access token revoked. Linked refresh tokens were revoked.";
    back_to_client(services, request, message, &token)
}
