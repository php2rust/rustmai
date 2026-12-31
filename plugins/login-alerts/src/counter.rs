//! `countAttempt($kind, $user, $ip)`.

use std::time::{SystemTime, UNIX_EPOCH};

use php2rs_compatibility_tools::hash::{Output, hash};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, Value, php_array};
use psr_cache::{CacheItemInterface as _, CacheItemPoolInterface as _, Ttl};
use symfony_cache::adapter::SharedAdapter;

/// The seconds after which the count starts again.
const WINDOW: i64 = 600;

/// The time of the first attempt and the number of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Entry {
    first: i64,
    count: i64,
}

impl Entry {
    fn read(value: &Value) -> Option<Self> {
        let value = value.as_array()?;
        let number = |name: &str| value.get(&Key::from(name)).map(to_int);
        Some(Self {
            first: number("first")?,
            count: number("count")?,
        })
    }

    /// The entry with one more attempt.
    fn next(stored: Option<Self>, now: i64) -> Self {
        let stored = stored.filter(|entry| now - entry.first < WINDOW);
        let Self { first, count } = stored.unwrap_or(Self {
            first: now,
            count: 0,
        });
        Self {
            first,
            count: count + 1,
        }
    }
}

fn now() -> i64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    time.map_or(0, |time| time.as_secs().cast_signed())
}

/// The number of the attempts with this user and address in ten minutes, or
/// nothing if the files cannot be read.
pub(crate) fn count(pool: &SharedAdapter, kind: &str, user: &str, address: &str) -> Option<i64> {
    let user = user.to_lowercase();
    let subject = format!("{kind}|{user}|{address}");
    let subject = hash(b"sha1", subject.as_bytes(), Output::Hex).ok()?;
    let key = format!("login_alerts_{}", subject.to_string_lossy());
    let mut item = pool.get_item(key.as_bytes()).ok()?;
    let stored = item.is_hit().then(|| Entry::read(&item.get())).flatten();
    let now = now();
    let entry = Entry::next(stored, now);
    item.set(php_array!["first" => entry.first, "count" => entry.count].into());
    let rest = (WINDOW - (now - entry.first)).max(1);
    item.expires_after(Some(Ttl::Seconds(rest)));
    pool.save(&item);
    Some(entry.count)
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::Entry;

    #[rstest]
    #[case::first(None, 1000, Entry { first: 1000, count: 1 })]
    #[case::second(Some(Entry { first: 1000, count: 1 }), 1599, Entry { first: 1000, count: 2 })]
    #[case::after_ten_minutes(
        Some(Entry { first: 1000, count: 7 }),
        1600,
        Entry { first: 1600, count: 1 }
    )]
    fn counts(#[case] stored: Option<Entry>, #[case] now: i64, #[case] expected: Entry) {
        assert_eq!(Entry::next(stored, now), expected);
    }
}
