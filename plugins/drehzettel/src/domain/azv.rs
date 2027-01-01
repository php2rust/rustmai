//! `Domain/Azv.php` and `Domain/AzvBalance.php`: the free time for shooting
//! days.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};

use super::rules::is_tv_ffs;
use super::units::{MINUTES_PER_HOUR, WEEK_WORKDAYS, key, number};
use crate::model::Engagement;

/// The first day of the rule in the collective agreement.
const EFFECTIVE_FROM: &str = "2025-05-01";
pub(crate) const DAY_MINUTES: i64 = 10 * MINUTES_PER_HOUR;
const BLOCK_DAYS: i64 = 20;
const THRESHOLD_DAYS: i64 = 5;
const LATER_BLOCK_THRESHOLD_DAYS: i64 = 6;
const THRESHOLD_MINUTES: i64 = 150;
const PER_DAY_MINUTES: i64 = 30;

/// `Azv::minutes($shootingDays)`.
const fn minutes(shooting_days: i64) -> i64 {
    let (blocks, rest) = (shooting_days / BLOCK_DAYS, shooting_days % BLOCK_DAYS);
    let threshold = if blocks == 0 {
        THRESHOLD_DAYS
    } else {
        LATER_BLOCK_THRESHOLD_DAYS
    };
    let partial = if rest < threshold {
        0
    } else {
        THRESHOLD_MINUTES + (rest - THRESHOLD_DAYS) * PER_DAY_MINUTES
    };
    blocks * DAY_MINUTES + partial
}

/// `byDefault($rulesetName, $validFrom)`.
pub(crate) fn by_default(ruleset: &str, valid_from: &str) -> bool {
    is_tv_ffs(ruleset) && valid_from >= EFFECTIVE_FROM
}

/// `eligible($engagement)`.
pub(crate) fn is_eligible(engagement: &Engagement) -> bool {
    let default = || by_default(&engagement.ruleset_name, &engagement.valid_from);
    engagement.azv.unwrap_or_else(default)
}

/// `allows($engagement, $date)`: the day can be a free one.
pub(crate) fn allows(engagement: &Engagement, date: &DateTimeImmutable) -> bool {
    let day = key(date);
    let end = engagement.valid_to.as_deref();
    is_eligible(engagement)
        && number(date, "N") <= WEEK_WORKDAYS
        && day.as_str() >= counts_from(engagement)
        && end.is_none_or(|end| day.as_str() <= end)
}

/// `countsFrom($engagement)`.
pub(crate) fn counts_from(engagement: &Engagement) -> &str {
    EFFECTIVE_FROM.max(&engagement.valid_from)
}

/// `AzvBalance`.
#[derive(Debug, Clone)]
pub(crate) struct AzvBalance {
    pub(crate) is_eligible: bool,
    pub(crate) counts_from: Option<String>,
    pub(crate) until: DateTimeImmutable,
    pub(crate) shooting_days: i64,
    pub(crate) taken_days: i64,
}

impl AzvBalance {
    /// `none($until)`.
    pub(crate) const fn none(until: DateTimeImmutable) -> Self {
        Self {
            is_eligible: false,
            counts_from: None,
            until,
            shooting_days: 0,
            taken_days: 0,
        }
    }

    pub(crate) const fn minutes(&self) -> i64 {
        minutes(self.shooting_days)
    }

    /// `remaining()`.
    pub(crate) const fn remaining(&self) -> i64 {
        self.minutes() - self.taken_days * DAY_MINUTES
    }

    /// `remainingDays()`.
    pub(crate) fn remaining_days(&self) -> i64 {
        self.remaining().max(0) / DAY_MINUTES
    }

    pub(crate) const fn days(&self) -> i64 {
        self.minutes() / DAY_MINUTES
    }

    pub(crate) const fn open_minutes(&self) -> i64 {
        self.minutes() % DAY_MINUTES
    }

    /// `ApiJson::azv($engagement, $balance)`.
    pub(crate) fn api_value(&self, engagement: i64) -> PhpArray {
        php_array![
            "engagementId" => engagement,
            "eligible" => self.is_eligible,
            "countsFrom" => self.counts_from.as_deref().map_or(Value::Null, Value::from),
            "date" => key(&self.until),
            "shootingDays" => self.shooting_days,
            "minutes" => self.minutes(),
            "days" => self.days(),
            "openMinutes" => self.open_minutes(),
            "dayMinutes" => DAY_MINUTES,
            "blockDays" => BLOCK_DAYS,
            "takenDays" => self.taken_days,
            "balanceMinutes" => self.remaining(),
        ]
    }
}
