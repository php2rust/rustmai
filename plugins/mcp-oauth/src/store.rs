//! `Repository/`: the stored clients, codes, tokens and log entries.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{id, write};
use kimai_rs::repository::objects;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, Thrown, Value};
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;

use crate::entity::{ACCESS_TOKEN, CLIENT, CODE, REFRESH_TOKEN, now};

const ASCENDING: &str = "ASC";
const DESCENDING: &str = "DESC";

/// The objects of a class, with the name `one`.
fn all(database: &RequestDatabase, class: &str) -> Result<QueryBuilder, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec!["one".into()])?
        .from(class, "one", None)?;
    Ok(builder)
}

/// `find($id)`.
pub(crate) fn find(
    database: &RequestDatabase,
    class: &str,
    id: i64,
) -> Result<Option<Object>, Thrown> {
    run_now(database.manager()?.find(class, Value::Int(id)))
}

/// `findOneBy([$property => $text])`.
fn find_by_text(
    database: &RequestDatabase,
    class: &str,
    property: &str,
    text: &str,
) -> Result<Option<Object>, Thrown> {
    let mut builder = all(database, class)?;
    builder
        .and_where(vec![format!("one.{property} = :text").into()])?
        .set_parameter("text", text, None)
        .set_max_results(Some(1))?;
    Ok(objects(&builder)?.pop())
}

/// `findByClientId($clientId)`.
pub(crate) fn client(
    database: &RequestDatabase,
    client_id: &str,
) -> Result<Option<Object>, Thrown> {
    find_by_text(database, CLIENT, "clientId", client_id)
}

/// `findByCode($code)`.
pub(crate) fn code(database: &RequestDatabase, code: &str) -> Result<Option<Object>, Thrown> {
    find_by_text(database, CODE, "code", code)
}

/// `OAuthAccessTokenRepository::findByToken($token)`.
pub(crate) fn access_token(
    database: &RequestDatabase,
    token: &str,
) -> Result<Option<Object>, Thrown> {
    find_by_text(database, ACCESS_TOKEN, "token", token)
}

/// `OAuthRefreshTokenRepository::findByToken($token)`.
pub(crate) fn refresh_token(
    database: &RequestDatabase,
    token: &str,
) -> Result<Option<Object>, Thrown> {
    find_by_text(database, REFRESH_TOKEN, "token", token)
}

/// `findAllOrderedByName()`.
pub(crate) fn clients(database: &RequestDatabase) -> Result<Vec<Object>, Thrown> {
    let mut builder = all(database, CLIENT)?;
    builder
        .order_by("one.name", Some(ASCENDING.into()))?
        .add_order_by("one.id", Some(ASCENDING.into()))?;
    objects(&builder)
}

/// Which access token the found refresh tokens have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    /// The class has none.
    Unrelated,
    Optional,
    Required,
}

/// `findRecent($client, $limit)` and `findRecentWithAccessToken(…)`: the
/// newest codes or tokens, also of only one client.
pub(crate) fn recent(
    database: &RequestDatabase,
    class: &str,
    client: Option<&Object>,
    access: Access,
) -> Result<Vec<Object>, Thrown> {
    const LIMIT: i64 = 200;
    let mut builder = all(database, class)?;
    for (name, field) in [("client", "one.client"), ("user", "one.user")] {
        builder
            .add_select(vec![name.into()])?
            .join(field, name, None, None, None)?;
    }
    let (field, name) = ("one.accessToken", "accessToken");
    match access {
        Access::Unrelated => {}
        Access::Optional => {
            builder
                .add_select(vec![name.into()])?
                .left_join(field, name, None, None, None)?;
        }
        Access::Required => {
            builder
                .add_select(vec![name.into()])?
                .join(field, name, None, None, None)?;
        }
    }
    builder
        .order_by("one.createdAt", Some(DESCENDING.into()))?
        .add_order_by("one.id", Some(DESCENDING.into()))?
        .set_max_results(Some(LIMIT))?;
    only_of(&mut builder, client)?;
    objects(&builder)
}

fn only_of(builder: &mut QueryBuilder, client: Option<&Object>) -> Result<(), Thrown> {
    if let Some(client) = client {
        builder
            .and_where(vec!["one.client = :client".into()])?
            .set_parameter("client", id(client)?, None);
    }
    Ok(())
}

/// `findBy(['client' => $client])`.
pub(crate) fn of_client(
    database: &RequestDatabase,
    class: &str,
    client: &Object,
) -> Result<Vec<Object>, Thrown> {
    let mut builder = all(database, class)?;
    only_of(&mut builder, Some(client))?;
    objects(&builder)
}

/// `OAuthAuthorizationCodeRepository::findActiveForClient($client)`.
pub(crate) fn active_codes(
    database: &RequestDatabase,
    client: &Object,
) -> Result<Vec<Object>, Thrown> {
    let mut builder = all(database, CODE)?;
    only_of(&mut builder, Some(client))?;
    builder
        .and_where(vec!["one.usedAt IS NULL".into()])?
        .and_where(vec!["one.expiresAt > :now".into()])?
        .set_parameter("now", now()?, None);
    objects(&builder)
}

/// `findByAccessToken($accessToken)`.
pub(crate) fn refresh_tokens_of(
    database: &RequestDatabase,
    access_token: &Object,
) -> Result<Vec<Object>, Thrown> {
    let mut builder = all(database, REFRESH_TOKEN)?;
    builder
        .and_where(vec!["one.accessToken = :token".into()])?
        .set_parameter("token", id(access_token)?, None);
    objects(&builder)
}

/// Writes the present time in an empty property, if the object is still
/// valid. Only one of two requests at the same time can do it.
fn mark(
    database: &RequestDatabase,
    class: &str,
    property: &str,
    entity: &Object,
) -> Result<bool, Thrown> {
    let now = now()?;
    let query = format!(
        "UPDATE {class} one SET one.{property} = :now \
         WHERE one.id = :id AND one.{property} IS NULL AND one.expiresAt > :now"
    );
    let query = database.manager()?.create_query(&query);
    query.set_parameter("now", now.clone(), None);
    query.set_parameter("id", id(entity)?, None);
    let count = run_now(query.execute(None, None))?;
    let is_marked = matches!(count, Value::Int(count) if count > 0);
    if is_marked {
        write(entity, property, now)?;
    }
    Ok(is_marked)
}

/// `markUsedIfUnused($authorizationCode, $usedAt)`.
pub(crate) fn mark_used(database: &RequestDatabase, code: &Object) -> Result<bool, Thrown> {
    mark(database, CODE, "usedAt", code)
}

/// `markRevokedIfActive($refreshToken, $now)`.
pub(crate) fn mark_revoked(database: &RequestDatabase, token: &Object) -> Result<bool, Thrown> {
    mark(database, REFRESH_TOKEN, "revokedAt", token)
}

/// The number of the objects that `cleanupExpiredAndRevoked()` deleted.
#[derive(Debug)]
pub(crate) struct Removed {
    pub codes: usize,
    pub refresh_tokens: usize,
    pub access_tokens: usize,
}

/// `cleanupExpiredAndRevoked($client)`.
pub(crate) fn clean_up(
    database: &RequestDatabase,
    client: Option<&Object>,
) -> Result<Removed, Thrown> {
    let manager = database.manager()?;
    let now = now()?;
    let remove = |mut builder: QueryBuilder| -> Result<usize, Thrown> {
        builder.set_parameter("now", now.clone(), None);
        only_of(&mut builder, client)?;
        let found = objects(&builder)?;
        for entity in &found {
            run_now(manager.remove(entity))?;
        }
        Ok(found.len())
    };
    let is_expired = "one.expiresAt <= :now";

    let mut builder = all(database, CODE)?;
    let condition = format!("one.usedAt IS NOT NULL OR {is_expired}");
    builder.and_where(vec![condition.into()])?;
    let codes = remove(builder)?;

    let mut builder = all(database, REFRESH_TOKEN)?;
    let condition = format!(
        "{is_expired} OR (one.revokedAt IS NOT NULL AND \
         (access.id IS NULL OR access.expiresAt <= :now))"
    );
    builder
        .left_join("one.accessToken", "access", None, None, None)?
        .add_select(vec!["access".into()])?
        .and_where(vec![condition.into()])?;
    let refresh_tokens = remove(builder)?;

    let mut builder = all(database, ACCESS_TOKEN)?;
    builder.and_where(vec![is_expired.into()])?;
    let access_tokens = remove(builder)?;

    run_now(manager.flush())?;
    Ok(Removed {
        codes,
        refresh_tokens,
        access_tokens,
    })
}

/// The entity stays valid only until now.
pub(crate) fn set_now(entity: &Object, property: &str) -> Result<(), Thrown> {
    write(entity, property, now()?)
}

/// A date as the value of a property.
pub(crate) fn value_of(date: DateTimeImmutable) -> Value {
    Value::new_object(date)
}
