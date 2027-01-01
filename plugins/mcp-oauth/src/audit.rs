//! `Audit/McpAuditor.php` and `Repository/McpAuditLogRepository.php`: the log
//! of the calls.

use std::time::Duration;

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::{read_text, write};
use kimai_rs::error::exception;
use kimai_rs::pagination::{Page, Pagination};
use kimai_rs::repository::query::BaseQuery;
use kimai_rs::repository::{list, objects};
use kimai_rs::search_term::SearchTerm;
use kimai_rs::user::external::load;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::json::encode;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_http_foundation::request::Request;
use symfony_http_kernel::exception::Throwable;

use crate::bearer::client_of;
use crate::entity::{AUDIT_LOG, create};
use crate::store::value_of;
use crate::tools::Context;

/// The most bytes of the arguments in the log.
const MAX_BYTES: usize = 8192;
/// The levels that `json_encode()` goes down.
const DEPTH: usize = 512;
/// `JSON_UNESCAPED_UNICODE`.
const UNESCAPED_UNICODE: i64 = 256;

/// The arguments with these names are not in the log.
const SECRET: [&str; 44] = [
    "password",
    "secret",
    "token",
    "client_secret",
    "clientsecret",
    "authorization",
    "api_key",
    "apikey",
    "access_token",
    "accesstoken",
    "refresh_token",
    "refreshtoken",
    "mail",
    "email",
    "phone",
    "fax",
    "mobile",
    "address",
    "contact",
    "homepage",
    "vat_id",
    "vatid",
    "tax_id",
    "taxid",
    "description",
    "comment",
    "comments",
    "searchterm",
    "search_term",
    "name",
    "company",
    "rate",
    "fixed_rate",
    "fixedrate",
    "hourly_rate",
    "hourlyrate",
    "internal_rate",
    "internalrate",
    "budget",
    "time_budget",
    "timebudget",
    "revenue",
    "cost",
    "amount",
];

/// A call of a tool.
pub(crate) struct Call<'a> {
    pub tool: &'a str,
    pub arguments: &'a PhpArray,
    /// Why the tool failed.
    pub error: Option<&'a str>,
    pub duration: Duration,
}

/// `record($user, $toolName, $arguments, …)`. An error here does not stop the
/// answer.
pub(crate) fn record(context: &Context<'_>, call: &Call<'_>) {
    if let Err(error) = store(context, call) {
        let error = exception(&error);
        tracing::error!(tool = call.tool, %error, "the log of the MCP server failed");
    }
}

/// `substr($text, 0, $length)`. The original can cut a character in two.
fn cut(text: &str, length: usize) -> Value {
    text[..text.floor_char_boundary(length)].into()
}

fn store(context: &Context<'_>, call: &Call<'_>) -> Result<(), Throwable> {
    let (database, request) = (&context.services.database, context.request);
    let fill = || -> Result<(), Thrown> {
        let log = create(AUDIT_LOG)?;
        let user = load(database, &context.user)?.map_or(Value::Null, Value::Object);
        write(&log, "user", user)?;
        write(&log, "toolName", call.tool.into())?;
        let status = if call.error.is_some() {
            "error"
        } else {
            "success"
        };
        write(&log, "status", status.into())?;
        if let Some(error) = call.error {
            write(&log, "errorMessage", cut(error, 500))?;
        }
        write(&log, "arguments", redacted(call.arguments).into())?;
        let duration = (call.duration.as_micros() + 500) / 1000;
        let duration = i64::try_from(duration).unwrap_or(i64::MAX);
        write(&log, "durationMs", duration.into())?;

        let ip = request.with_mut(Request::get_client_ip).ok().flatten();
        if let Some(ip) = ip {
            write(&log, "ip", cut(&ip.to_string_lossy(), 45))?;
        }
        let header = |name| request.with(|request| request.headers().get(name, None));
        if let Some(agent) = header("User-Agent") {
            write(&log, "userAgent", cut(&agent.to_string_lossy(), 255))?;
        }
        let id = ["X-Request-Id", "X-Correlation-Id", "CF-Ray"];
        if let Some(id) = id.into_iter().find_map(header) {
            write(&log, "requestId", cut(&id.to_string_lossy(), 64))?;
        }
        if let Some(client) = client_of(request) {
            write(&log, "clientLabel", cut(&read_text(&client, "name")?, 100))?;
            write(&log, "client", Value::Object(client))?;
        }
        database.store(&log)
    };
    fill().map_err(kimai_rs::error::throwable)
}

/// `redactArguments($arguments)`.
fn redacted(arguments: &PhpArray) -> PhpArray {
    let cleaned = without_secrets(arguments);
    let encoded = encode(&cleaned.clone().into(), UNESCAPED_UNICODE, DEPTH);
    let is_short =
        encoded.is_ok_and(|encoded| encoded.json.is_some_and(|json| json.len() <= MAX_BYTES));
    if is_short {
        return cleaned;
    }
    php_array!["__redacted" => format!("arguments exceeded {MAX_BYTES} bytes after JSON encoding")]
}

/// `stripSensitiveKeys($input)`.
fn without_secrets(arguments: &PhpArray) -> PhpArray {
    let values = arguments.iter().map(|(key, value)| {
        let value = match (key, value) {
            (Key::Str(name), _) if is_secret(&name.to_string_lossy()) => "***".into(),
            (_, Value::Array(values)) => without_secrets(values).into(),
            _ => value.clone(),
        };
        (key.clone(), value)
    });
    values.collect()
}

fn is_secret(name: &str) -> bool {
    let mut name = name.to_owned();
    name.retain(|sign| sign.is_ascii_alphanumeric() || sign == '_');
    name.make_ascii_lowercase();
    SECRET.contains(&name.as_str())
}

/// `McpAuditFilter`: which calls a page shows.
#[derive(Debug)]
pub(crate) struct Filter {
    pub base: BaseQuery,
    pub begin: Option<DateTimeImmutable>,
    pub end: Option<DateTimeImmutable>,
    pub clients: Vec<i64>,
    pub users: Vec<i64>,
    pub tools: Vec<String>,
    pub statuses: Vec<String>,
}

impl Filter {
    fn search(&self) -> Option<&str> {
        let text = self.base.search_term.as_ref().map(SearchTerm::original);
        text.filter(|text| !text.is_empty())
    }

    /// `countFilter()`.
    pub(crate) fn count(&self) -> i64 {
        let active = [
            self.search().is_some(),
            self.begin.is_some() || self.end.is_some(),
            !self.clients.is_empty(),
            !self.users.is_empty(),
            !self.tools.is_empty(),
            !self.statuses.is_empty(),
        ];
        active.into_iter().map(i64::from).sum()
    }

    /// The condition of the filter.
    fn apply(&self, builder: &mut QueryBuilder) -> Result<(), Thrown> {
        let texts = |texts: &[String]| {
            let texts = texts.iter().map(String::as_str);
            Value::Array(PhpArray::list(texts.map(Value::from)))
        };
        let selections = [
            ("user", list(&self.users)),
            ("client", list(&self.clients)),
            ("toolName", texts(&self.tools)),
            ("status", texts(&self.statuses)),
        ];
        for (property, values) in selections {
            if values.is_truthy() {
                builder
                    .and_where(vec![format!("log.{property} IN (:{property})").into()])?
                    .set_parameter(property, values, None);
            }
        }
        for (date, name, sign) in [(&self.begin, "since", ">="), (&self.end, "until", "<=")] {
            if let Some(date) = date {
                builder
                    .and_where(vec![format!("log.createdAt {sign} :{name}").into()])?
                    .set_parameter(name, value_of(date.clone()), None);
            }
        }
        if let Some(search) = self.search() {
            let condition =
                "log.ip LIKE :search OR log.userAgent LIKE :search OR log.requestId LIKE :search";
            builder.and_where(vec![condition.into()])?.set_parameter(
                "search",
                format!("%{search}%"),
                None,
            );
        }
        Ok(())
    }
}

fn logs(database: &RequestDatabase, select: &str) -> Result<QueryBuilder, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec![select.into()])?
        .from(AUDIT_LOG, "log", None)?;
    Ok(builder)
}

fn count(builder: &QueryBuilder) -> Result<i64, Thrown> {
    let count = run_now(builder.get_query()?.get_single_scalar_result())?;
    Ok(to_int(&count))
}

/// `searchLogs($filter)` and `countLogs($filter)`. A page that does not exist
/// becomes the first one.
pub(crate) fn search(database: &RequestDatabase, filter: &mut Filter) -> Result<Page, Thrown> {
    let mut counter = logs(database, "COUNT(log.id)")?;
    filter.apply(&mut counter)?;
    let total = count(&counter)?;
    let mut pagination = Pagination::new(total, filter.base.page_size, filter.base.page);
    if pagination.page != filter.base.page {
        filter.base.page = 1;
        pagination.page = 1;
    }
    let mut builder = logs(database, "log")?;
    for name in ["user", "client"] {
        builder.add_select(vec![name.into()])?.left_join(
            &format!("log.{name}"),
            name,
            None,
            None,
            None,
        )?;
    }
    let order = || Some(filter.base.order.keyword().into());
    builder
        .order_by(format!("log.{}", filter.base.order_by), order())?
        .add_order_by("log.id", order())?
        .set_first_result(Some(pagination.offset()))
        .set_max_results(Some(filter.base.page_size))?;
    filter.apply(&mut builder)?;
    Ok(Page {
        pagination,
        records: objects(&builder)?,
    })
}

const IS_OLD: &str = "log.createdAt < :cutoff";

/// `countOlderThan($cutoff)`.
pub(crate) fn count_older(
    database: &RequestDatabase,
    cutoff: &DateTimeImmutable,
) -> Result<i64, Thrown> {
    let mut builder = logs(database, "COUNT(log.id)")?;
    builder
        .and_where(vec![IS_OLD.into()])?
        .set_parameter("cutoff", value_of(cutoff.clone()), None);
    count(&builder)
}

/// `purgeOlderThan($cutoff)`: the number of the deleted calls.
pub(crate) fn purge(database: &RequestDatabase, cutoff: &DateTimeImmutable) -> Result<i64, Thrown> {
    let query = format!("DELETE FROM {AUDIT_LOG} log WHERE {IS_OLD}");
    let query = database.manager()?.create_query(&query);
    query.set_parameter("cutoff", value_of(cutoff.clone()), None);
    Ok(to_int(&run_now(query.execute(None, None))?))
}

/// `findDistinctToolNames()`.
pub(crate) fn tool_names(database: &RequestDatabase) -> Result<Vec<String>, Thrown> {
    let sql = "SELECT DISTINCT tool_name FROM kimai2_mcp_audit_log ORDER BY tool_name";
    let rows = database.rows(sql, &PhpArray::new())?;
    let names = rows.iter().filter_map(|row| row.values().next());
    Ok(names.filter_map(kimai_rs::doctrine::entity::text).collect())
}
