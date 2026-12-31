//! `Domain/Watch.php`: which dates to read, to show and to tell.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use indexmap::IndexMap;
use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::entity::{read_text, text};
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};

use crate::dates::{Dates, Domain, Kept, Seen, Told};
use crate::days::{self, DAY, now};
use crate::registry::{Registry, UNPUBLISHED, UNREACHABLE};
use crate::{address, certificate};

/// A domain's date this many days away, or closer, is read every day; a later
/// one every week.
const SOON: i64 = 60 * DAY;
const WEEK: i64 = 7 * DAY;
/// What was read a moment ago is not read again when someone presses the
/// button twice.
const MOMENT: i64 = 600;
const WAITING: &str = "waiting";

/// What a date is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum What {
    Domain,
    Certificate,
}

impl What {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Domain => "domain",
            Self::Certificate => "certificate",
        }
    }

    /// The name of the last mail about it.
    fn key(self, name: &str) -> String {
        format!("{} {name}", self.name())
    }
}

/// What is known about an address of a customer.
pub(crate) struct Known {
    customer: Object,
    address: String,
    domain: Option<String>,
    domain_expires: Option<i64>,
    domain_note: String,
    certificate_expires: Option<i64>,
    /// Nothing before the address was read for the first time.
    checked: Option<i64>,
}

impl Known {
    /// The closer date; an address without a date is the last one.
    fn closest(&self) -> i64 {
        let dates = [self.domain_expires, self.certificate_expires];
        dates.into_iter().flatten().min().unwrap_or(i64::MAX)
    }
}

/// A line of the mail.
pub(crate) struct Line {
    pub(crate) name: String,
    pub(crate) what: What,
    pub(crate) expires: i64,
    stage: i64,
    pub(crate) customers: Vec<String>,
}

/// The dates of the customers.
pub(crate) struct Watch<'a> {
    dates: Dates,
    configuration: &'a SystemConfiguration,
}

impl<'a> Watch<'a> {
    pub(crate) fn new(services: &'a Services) -> Self {
        Self {
            dates: Dates::new(&services.config().data_dir),
            configuration: &services.configuration,
        }
    }

    /// `read($addresses, $seconds, $all)`: how many addresses are left for the
    /// next time after `patience`. With `is_all`, it also reads what is not due
    /// yet.
    pub(crate) fn read(
        &self,
        mut addresses: Vec<String>,
        patience: Duration,
        is_all: bool,
    ) -> Result<usize, Thrown> {
        let start = Instant::now();
        let now = now();
        let kept = self.dates.all();
        let checked = |address: &String| {
            let seen = kept.addresses.get(address);
            seen.map_or(0, |seen| seen.checked)
        };
        if is_all {
            addresses.retain(|address| checked(address) < now - MOMENT);
        }
        // First the ones read the longest ago.
        addresses.sort_by_key(checked);
        let is_new = kept.listed > now - WEEK;
        let servers = if is_new {
            kept.servers
        } else {
            IndexMap::default()
        };
        let mut registry = Registry::new(servers);
        let mut fresh: Vec<String> = Vec::new();
        for (done, address) in addresses.iter().enumerate() {
            if start.elapsed() > patience {
                return Ok(addresses.len() - done);
            }
            let kept = self.dates.all();
            let known = kept.addresses.get(address);
            let known = known.and_then(|seen| seen.domain.clone());
            let mut domain = fresh
                .iter()
                .find(|domain| is_under(address, domain))
                .cloned();
            if domain.is_none() && !is_all {
                let is_due = |domain: &String| is_due(kept.domains.get(domain), now);
                domain = known.clone().filter(|domain| !is_due(domain));
            }
            let mut registered = None;
            if domain.is_none() {
                let answer = registry.read(address);
                // A registry that is down for a day does not erase the date it
                // gave before.
                if answer.note == UNREACHABLE && known.is_some() {
                    domain = known;
                } else {
                    domain = answer.domain;
                    registered = Some(Domain {
                        expires: answer.expires,
                        note: answer.note.to_owned(),
                        checked: now,
                    });
                }
            }
            fresh.extend(domain.clone());
            let seen = Seen {
                domain: domain.clone(),
                expires: certificate::read(address),
                checked: now,
            };
            let servers = registry.servers();
            self.dates.change(|kept| {
                kept.addresses.insert(address.clone(), seen);
                if let Some(registered) = registered {
                    let name = domain.unwrap_or_else(|| address.clone());
                    kept.domains.insert(name, registered);
                }
                if !servers.is_empty() && *servers != kept.servers {
                    kept.servers.clone_from(servers);
                    kept.listed = now;
                }
            })?;
        }
        Ok(0)
    }

    /// `keepOnly($addresses)`: drops what belongs to addresses that no
    /// customer has any more.
    pub(crate) fn keep_only(&self, addresses: &[String]) -> Result<(), Thrown> {
        self.dates.change(|kept| {
            kept.addresses
                .retain(|address, _| addresses.contains(address));
            let mut names = HashSet::new();
            for address in addresses {
                let seen = kept.addresses.get(address);
                let domain = seen
                    .and_then(|seen| seen.domain.as_ref())
                    .unwrap_or(address);
                names.insert(domain.clone());
                names.insert(What::Domain.key(domain));
                names.insert(What::Certificate.key(address));
            }
            kept.domains.retain(|name, _| names.contains(name));
            kept.told.retain(|name, _| names.contains(name));
        })
    }

    /// `of($customers)`: the closest date is first.
    fn known(kept: &Kept, customers: &[Object]) -> Result<Vec<Known>, Thrown> {
        let mut all = Vec::new();
        for customer in customers {
            for address in address::of_customer(customer)? {
                let seen = kept.addresses.get(&address);
                let domain = seen.and_then(|seen| seen.domain.clone());
                let registered = kept.domains.get(domain.as_ref().unwrap_or(&address));
                let registered = registered.filter(|_| seen.is_some());
                let note = registered.map_or(WAITING, |registered| &registered.note);
                all.push(Known {
                    customer: customer.clone(),
                    domain,
                    domain_expires: registered.and_then(|registered| registered.expires),
                    domain_note: note.to_owned(),
                    certificate_expires: seen.and_then(|seen| seen.expires),
                    checked: seen.map(|seen| seen.checked),
                    address,
                });
            }
        }
        all.sort_by_key(Known::closest);
        Ok(all)
    }

    /// `of($customers)` as the templates read it.
    pub(crate) fn of(&self, customers: &[Object]) -> Result<PhpArray, Thrown> {
        let number = |number: Option<i64>| number.map_or(Value::Null, Value::from);
        let known = Self::known(&self.dates.all(), customers)?;
        let known = known.into_iter().map(|known| {
            let expires = known.certificate_expires;
            let note = match (known.checked, expires) {
                (None, _) => WAITING,
                (_, None) => "none",
                _ => "",
            };
            php_array![
                "customer" => Value::Object(known.customer),
                "address" => known.address,
                "domain" => known.domain.map_or(Value::Null, Value::from),
                "domainExpires" => number(known.domain_expires),
                "domainNote" => known.domain_note,
                "domainLevel" => self.level(What::Domain, known.domain_expires),
                "certificateExpires" => number(expires),
                "certificateNote" => note,
                "certificateLevel" => self.level(What::Certificate, expires),
                "checked" => number(known.checked),
            ]
        });
        Ok(PhpArray::list(known.map(Value::from)))
    }

    /// `toTell($customers)`: the dates that reached one of the chosen days,
    /// each day once. A domain that several customers share is one line.
    pub(crate) fn to_tell(&self, customers: &[Object]) -> Result<Vec<(String, Line)>, Thrown> {
        let kept = self.dates.all();
        let mut lines: IndexMap<String, Line> = IndexMap::new();
        for known in Self::known(&kept, customers)? {
            let dates = [
                (What::Domain, known.domain, known.domain_expires),
                (
                    What::Certificate,
                    Some(known.address),
                    known.certificate_expires,
                ),
            ];
            let customer = read_text(&known.customer, "name")?;
            for (what, name, expires) in dates {
                let (Some(name), Some(expires)) = (name, expires) else {
                    continue;
                };
                let Some(stage) = days::stage(expires, &self.days(what)) else {
                    continue;
                };
                let key = what.key(&name);
                let before = kept.told.get(&key);
                if before.is_some_and(|told| told.expires == expires && stage >= told.stage) {
                    continue;
                }
                let line = lines.entry(key).or_insert_with(|| Line {
                    name,
                    what,
                    expires,
                    stage,
                    customers: Vec::new(),
                });
                if !line.customers.contains(&customer) {
                    line.customers.push(customer.clone());
                }
            }
        }
        lines.sort_by(|_, line, _, other| line.expires.cmp(&other.expires));
        Ok(lines.into_iter().collect())
    }

    /// `told($lines)`.
    pub(crate) fn told(&self, lines: Vec<(String, Line)>) -> Result<(), Thrown> {
        self.dates.change(|kept| {
            for (key, line) in lines {
                let (expires, stage) = (line.expires, line.stage);
                kept.told.insert(key, Told { expires, stage });
            }
        })
    }

    fn days(&self, what: What) -> Vec<i64> {
        let name = format!("customer_domains.{}_days", what.name());
        let days = text(&self.configuration.find(&name));
        days::read(&days.unwrap_or_default())
    }

    /// The color of a date: over, close or far.
    fn level(&self, what: What, expires: Option<i64>) -> &'static str {
        match expires.and_then(|expires| days::stage(expires, &self.days(what))) {
            None => "far",
            Some(0) => "over",
            Some(_) => "close",
        }
    }
}

/// `isDue($registered, $now)`.
fn is_due(registered: Option<&Domain>, now: i64) -> bool {
    let Some(registered) = registered.filter(|registered| registered.checked >= now - WEEK) else {
        return true;
    };
    // A registry that keeps its dates private will not have changed its mind by
    // tomorrow.
    registered.note != UNPUBLISHED && registered.expires.unwrap_or_default() < now + SOON
}

/// The name is the domain or belongs to it.
fn is_under(name: &str, domain: &str) -> bool {
    let rest = name.strip_suffix(domain);
    rest.is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}
