//! `Forecast/ForecastClient.php` and `Forecast/ForecastCredentials.php`: reads
//! an account of Forecast.
//!
//! Forecast has no public interface for programs. These are the addresses that
//! its own pages use. The program sends only `GET` requests.

use indexmap::IndexMap;
use kimai_rs::date_time_factory::modify;
use kimai_rs::{constants, http_client};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use planner::entity::{DAY, trim};
use symfony_http_client::contracts::HttpClientInterface as _;
use symfony_http_client::exception::Exception;

use crate::data::ForecastData;

const BASE_URL: &str = "https://api.forecastapp.com/";
/// The seconds that Forecast has for an answer.
const TIMEOUT: i64 = 60;
/// The period of one request for assignments, after its first day.
const PERIOD: &str = "+179 days";

/// `ForecastApiException`: why the data cannot be read, as a text for the
/// user.
pub(crate) struct Refusal(pub(crate) String);

/// Why a request stops.
pub(crate) enum Stop {
    Refused(Refusal),
    Failed(Thrown),
}

impl From<Refusal> for Stop {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<Thrown> for Stop {
    fn from(error: Thrown) -> Self {
        Self::Failed(error)
    }
}

/// An account of Forecast, and the token of a person who can read it.
pub(crate) struct Credentials {
    pub(crate) account: String,
    token: String,
}

impl Credentials {
    pub(crate) fn new(account: &str, token: &str) -> Result<Self, Refusal> {
        if account.is_empty() || !account.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(Refusal("The Forecast account ID is the number in your Forecast address, forecastapp.com/<account ID>/.".to_owned()));
        }
        if trim(token).is_empty() {
            return Err(Refusal(
                "A Harvest personal access token is required.".to_owned(),
            ));
        }
        Ok(Self {
            account: account.to_owned(),
            token: token.to_owned(),
        })
    }

    pub(crate) fn token(&self) -> &str {
        &self.token
    }

    /// The list with this name.
    fn get(&self, path: &str, query: PhpArray, key: &str) -> Result<PhpArray, Refusal> {
        let agent = format!(
            "{} ForecastImport ({})",
            constants::SOFTWARE,
            env!("CARGO_PKG_HOMEPAGE")
        );
        let headers = php_array![
            "Authorization" => format!("Bearer {}", self.token),
            "Forecast-Account-ID" => self.account.as_str(),
            "User-Agent" => agent,
            "Accept" => "application/json",
        ];
        let options = php_array!["query" => query, "timeout" => TIMEOUT, "headers" => headers];
        let url = format!("{BASE_URL}{path}");
        let response = http_client::create()
            .and_then(|client| client.request("GET", url.as_bytes(), options))
            .map_err(unreachable)?;
        let message = match response.get_status_code().map_err(unreachable)? {
            200 => None,
            401 | 403 => Some("Forecast refused the token or account ID. Check that the token belongs to someone with access to this Forecast account.".to_owned()),
            404 if path == "whoami" => Some("Forecast does not know this account ID.".to_owned()),
            status => Some(format!("Forecast answered \"{path}\" with HTTP {status}.")),
        };
        if let Some(message) = message {
            return Err(Refusal(message));
        }
        let data = response.to_array(false).map_err(unreachable)?;
        match data.get(&Key::from(key)) {
            Some(Value::Array(list)) => Ok(list.clone()),
            _ => Err(Refusal(format!(
                "Forecast's answer to \"{path}\" has no \"{key}\". Its API may have changed; nothing was imported."
            ))),
        }
    }

    /// `assignments(...)`: one request for each part of the period. An
    /// assignment in two parts is there only one time.
    fn assignments(&self, [begin, end]: [&DateTimeImmutable; 2]) -> Result<PhpArray, Stop> {
        let mut found: IndexMap<i64, Value> = IndexMap::new();
        let mut from = begin.clone();
        while from <= *end {
            let until = modify(&from, PERIOD)?;
            let until = if until < *end { until } else { end.clone() };
            let query = php_array![
                "start_date" => from.format(DAY),
                "end_date" => until.format(DAY),
            ];
            for assignment in self.get("assignments", query, "assignments")?.values() {
                let id = assignment.as_array().and_then(|one| one.get(&"id".into()));
                if let Some(id) = id.filter(|id| !id.is_null()) {
                    found.insert(to_int(id), assignment.clone());
                }
            }
            from = modify(&until, "+1 day")?;
        }
        Ok(PhpArray::list(found.into_values()))
    }

    /// `fetch($credentials, $begin, $end)`.
    pub(crate) fn fetch(
        &self,
        [begin, end]: [&DateTimeImmutable; 2],
    ) -> Result<ForecastData, Stop> {
        if end < begin {
            return Err(Stop::Refused(Refusal(
                "The end of the import range lies before its start.".to_owned(),
            )));
        }
        // A small request shows first if the token is correct.
        self.get("whoami", PhpArray::new(), "current_user")?;
        let mut lists = PhpArray::new();
        for name in ["people", "placeholders", "clients", "projects"] {
            lists.insert(name, self.get(name, PhpArray::new(), name)?.into());
        }
        lists.insert("assignments", self.assignments([begin, end])?.into());
        let dates = [begin.clone(), end.clone(), DateTimeImmutable::now()];
        Ok(ForecastData::new(self.account.clone(), dates, &lists)?)
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "`map_err` gives the error by value"
)]
fn unreachable(error: Exception) -> Refusal {
    Refusal(format!(
        "Could not reach Forecast ({}). The {} server needs outbound HTTPS to api.forecastapp.com.",
        error.message().to_string_lossy(),
        constants::SOFTWARE,
    ))
}
