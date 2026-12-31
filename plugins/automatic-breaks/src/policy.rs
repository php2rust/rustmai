//! `Calculation/Policy.php` and `Configuration/Settings.php`: the rules that an
//! administrator sets.

use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::entity::text;
use php2rs_compatibility_tools::value::Thrown;
use serde::{Deserialize, Deserializer, Serialize};

/// The setting with the rules as JSON.
pub(crate) const KEY: &str = "automatic_breaks.policy";
pub(crate) const MAX_RULES: usize = 10;
const MINUTE: i64 = 60;
const HOUR: i64 = 3600;

/// How much of a break a rule takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Mode {
    /// The complete break, just above the threshold.
    #[default]
    Fixed,
    /// Only the time above the threshold, up to the break.
    Capped,
}

/// A rule: after more than `threshold` seconds, the breaks have `pause` seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rule {
    pub(crate) threshold: i64,
    #[serde(rename = "break")]
    pub(crate) pause: i64,
    #[serde(default)]
    pub(crate) mode: Mode,
}

impl Rule {
    const fn new(threshold: i64, pause: i64, mode: Mode) -> Self {
        Self {
            threshold,
            pause,
            mode,
        }
    }
}

/// All times are in seconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Policy {
    pub(crate) rules: Vec<Rule>,
    pub(crate) enabled: bool,
    /// The longest work of a day, or 0.
    pub(crate) maximum_work: i64,
    /// A pause of this length starts a new block of work, except with 0.
    pub(crate) reset_gap: i64,
    /// A pause of this length starts a new day.
    pub(crate) workday_gap: i64,
    pub(crate) excluded_teams: Vec<i64>,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            rules: vec![
                Rule::new(6 * HOUR, 30 * MINUTE, Mode::Capped),
                Rule::new(9 * HOUR, 45 * MINUTE, Mode::Capped),
            ],
            enabled: true,
            maximum_work: 0,
            reset_gap: 15 * MINUTE,
            workday_gap: 11 * HOUR,
            excluded_teams: Vec::new(),
        }
    }
}

/// A value that can be missing, but not `null`.
fn some<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<i64>, D::Error> {
    i64::deserialize(deserializer).map(Some)
}

const fn is_enabled() -> bool {
    true
}

/// The first versions of the plugin had this limit.
const fn old_maximum() -> i64 {
    10 * HOUR
}

const fn reset_gap() -> i64 {
    15 * MINUTE
}

const fn workday_gap() -> i64 {
    11 * HOUR
}

/// The stored settings, which can come from an older version.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Stored {
    #[serde(default, deserialize_with = "some_rules")]
    rules: Option<Vec<Rule>>,
    #[serde(default = "is_enabled")]
    enabled: bool,
    #[serde(default = "old_maximum")]
    maximum_work: i64,
    #[serde(default = "reset_gap")]
    reset_gap: i64,
    #[serde(default = "workday_gap")]
    workday_gap: i64,
    #[serde(default)]
    excluded_teams: Vec<i64>,
    // Version 1.0 had two rules.
    #[serde(default, deserialize_with = "some")]
    first_threshold: Option<i64>,
    #[serde(default, deserialize_with = "some")]
    first_break: Option<i64>,
    #[serde(default, deserialize_with = "some")]
    second_threshold: Option<i64>,
    #[serde(default, deserialize_with = "some")]
    second_break: Option<i64>,
}

fn some_rules<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Vec<Rule>>, D::Error> {
    Vec::deserialize(deserializer).map(Some)
}

impl Stored {
    fn has_old_rules(&self) -> bool {
        let old = [
            self.first_threshold,
            self.first_break,
            self.second_threshold,
            self.second_break,
        ];
        old.iter().any(Option::is_some)
    }

    fn old_rules(&self) -> Vec<Rule> {
        let rule = |threshold: Option<i64>, hours, pause: Option<i64>, minutes| {
            let threshold = threshold.unwrap_or(hours * HOUR);
            Rule::new(threshold, pause.unwrap_or(minutes * MINUTE), Mode::Fixed)
        };
        vec![
            rule(self.first_threshold, 6, self.first_break, 30),
            rule(self.second_threshold, 9, self.second_break, 45),
        ]
    }
}

impl Policy {
    /// The rules of the constructor of the original.
    pub(crate) fn check(self) -> Result<Self, String> {
        if self.maximum_work < 0
            || self.reset_gap < 0
            || self.workday_gap < 1
            || self.workday_gap < self.reset_gap
        {
            return Err("Invalid automatic break policy.".to_owned());
        }
        if self.excluded_teams.iter().any(|&id| id <= 0) {
            return Err("Team IDs must be positive integers.".to_owned());
        }
        if !(1..=MAX_RULES).contains(&self.rules.len()) {
            return Err("One to ten ordered break rules are required.".to_owned());
        }
        let mut last = Rule::new(0, 0, Mode::Fixed);
        for rule in &self.rules {
            let is_ordered = rule.threshold > last.threshold && rule.pause >= last.pause;
            if rule.threshold < MINUTE || !is_ordered || rule.pause > rule.threshold {
                let message = "Rule thresholds must increase and total breaks must not decrease.";
                return Err(message.to_owned());
            }
            last = *rule;
        }
        Ok(self)
    }

    /// `fromArray($data)`, from the stored JSON.
    fn parse(json: &str) -> Result<Self, String> {
        let stored: Stored = serde_json::from_str(json).map_err(|error| error.to_string())?;
        let has_old_rules = stored.has_old_rules();
        if stored.rules.is_some() && has_old_rules {
            return Err("Legacy and current rule formats cannot be combined.".to_owned());
        }
        let rules = match stored.rules {
            Some(rules) => rules,
            None => stored.old_rules(),
        };
        let policy = Self {
            rules,
            enabled: stored.enabled,
            maximum_work: stored.maximum_work,
            reset_gap: stored.reset_gap,
            workday_gap: stored.workday_gap,
            excluded_teams: stored.excluded_teams,
        };
        policy.check()
    }

    /// `getPolicy()`. Settings that are not valid are an error, and no reason
    /// to take breaks with other rules.
    pub(crate) fn of(configuration: &SystemConfiguration) -> Result<Self, Thrown> {
        match text(&configuration.find(KEY)) {
            Some(json) if !json.is_empty() => Self::parse(&json).map_err(|error| {
                let message = "Invalid stored automatic break settings.";
                tracing::error!("{message} {error}");
                Thrown::new("UnexpectedValueException", message, 0)
            }),
            _ => Ok(Self::default()),
        }
    }

    /// The JSON for the database.
    pub(crate) fn json(&self) -> Result<String, Thrown> {
        serde_json::to_string(self)
            .map_err(|error| Thrown::new("JsonException", error.to_string(), 0))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use rstest::rstest;

    use super::*;

    /// A policy with the first values of the old versions.
    pub(crate) fn policy(json: &str) -> Policy {
        Policy::parse(json).expect("the policy is valid")
    }

    // `PolicyTest.php`.
    #[rstest]
    #[case::unknown_option(r#"{"maximumWorked":0}"#)]
    #[case::string_duration(r#"{"maximumWork":"36000"}"#)]
    #[case::fractional_seconds(r#"{"firstBreak":1800.5}"#)]
    #[case::string_boolean(r#"{"enabled":"false"}"#)]
    #[case::null_duration(r#"{"firstBreak":null}"#)]
    #[case::teams_must_be_a_collection(r#"{"excludedTeams":2}"#)]
    #[case::invalid_team_id(r#"{"excludedTeams":[0]}"#)]
    #[case::string_team_id(r#"{"excludedTeams":["2"]}"#)]
    #[case::reversed_thresholds(r#"{"secondThreshold":18000}"#)]
    #[case::unknown_mode(r#"{"rules":[{"threshold":3600,"break":60,"mode":"unknown"}]}"#)]
    #[case::null_mode(r#"{"rules":[{"threshold":3600,"break":60,"mode":null}]}"#)]
    #[case::empty_rules(r#"{"rules":[]}"#)]
    #[case::non_list_rules(r#"{"rules":{"2":{"threshold":3600,"break":60}}}"#)]
    #[case::null_rules(r#"{"rules":null}"#)]
    #[case::missing_break(r#"{"rules":[{"threshold":3600}]}"#)]
    #[case::extra_rule_field(r#"{"rules":[{"threshold":3600,"break":60,"extra":1}]}"#)]
    #[case::string_threshold(r#"{"rules":[{"threshold":"3600","break":60}]}"#)]
    #[case::equal_thresholds(
        r#"{"rules":[{"threshold":3600,"break":60},{"threshold":3600,"break":120}]}"#
    )]
    #[case::descending_threshold(
        r#"{"rules":[{"threshold":7200,"break":60},{"threshold":3600,"break":120}]}"#
    )]
    #[case::decreasing_total_break(
        r#"{"rules":[{"threshold":3600,"break":120},{"threshold":7200,"break":60}]}"#
    )]
    #[case::break_exceeds_threshold(r#"{"rules":[{"threshold":3600,"break":3601}]}"#)]
    #[case::negative_break(r#"{"rules":[{"threshold":3600,"break":-1}]}"#)]
    #[case::ambiguous_rules(
        r#"{"firstThreshold":21600,"rules":[{"threshold":21600,"break":1800}]}"#
    )]
    #[case::negative_block_reset(r#"{"resetGap":-1}"#)]
    #[case::zero_workday(r#"{"resetGap":0,"workdayGap":0}"#)]
    fn malformed_settings_are_refused(#[case] json: &str) {
        assert!(Policy::parse(json).is_err());
    }

    fn rules(count: usize) -> Policy {
        let numbers = (1..).take(count);
        Policy {
            rules: numbers
                .map(|n| Rule::new(n * HOUR, n * MINUTE, Mode::Fixed))
                .collect(),
            ..Policy::default()
        }
    }

    #[rstest]
    fn ten_rules_can_be_stored(#[values(1, 2, 9, 10)] count: usize) {
        let json = rules(count).json().expect("JSON");
        assert_eq!(Policy::parse(&json), Ok(rules(count)));
    }

    #[test]
    fn eleven_rules_are_refused() {
        assert!(rules(11).check().is_err());
    }

    #[test]
    fn settings_of_the_first_version_keep_their_values() {
        let policy = policy(include_str!("../tests/first_version.json"));
        let expected = Policy {
            rules: vec![
                Rule::new(23400, 1200, Mode::Fixed),
                Rule::new(34200, 3000, Mode::Fixed),
            ],
            enabled: false,
            maximum_work: 43200,
            reset_gap: 300,
            workday_gap: 43200,
            excluded_teams: vec![2, 7],
        };
        assert_eq!(policy, expected);
    }
}
