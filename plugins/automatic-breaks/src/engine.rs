//! `Calculation/BreakEngine.php`, `Calculation/Block.php` and
//! `Calculation/Result.php`: how much break a time record needs. All times are
//! in seconds, also when the clocks change.

use std::cmp::Reverse;

use serde::{Deserialize, Serialize};

use crate::policy::{Mode, Policy};

/// The time of a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Block {
    pub(crate) begin: i64,
    pub(crate) end: i64,
    pub(crate) pause: i64,
}

impl Block {
    const fn gross(self) -> i64 {
        self.end - self.begin
    }

    const fn net(self) -> i64 {
        self.gross() - self.pause
    }

    fn is_valid(self) -> bool {
        self.begin < self.end && (0..=self.gross()).contains(&self.pause)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    Ok,
    /// The break is longer than the work.
    Limited,
    /// Another record is at the same time.
    Overlap,
    Skipped,
}

impl Status {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Limited => "limited",
            Self::Overlap => "overlap",
            Self::Skipped => "skipped",
        }
    }
}

/// Why a record gets a longer break.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Reason {
    Rule,
    /// The longest work of a day.
    Maximum,
}

/// A break that a record gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Deduction {
    pub(crate) seconds: i64,
    pub(crate) reason: Reason,
    pub(crate) threshold: i64,
    pub(crate) block_work: i64,
    pub(crate) workday_net: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub(crate) status: Status,
    pub(crate) deduction: Option<Deduction>,
}

impl Outcome {
    const fn without(status: Status) -> Self {
        Self {
            status,
            deduction: None,
        }
    }
}

/// The records of the same day before this one, from the last to the first.
/// Without a result, two of them are at the same time.
fn workday(current: Block, mut history: Vec<Block>, policy: &Policy) -> Option<Vec<Block>> {
    history.sort_by_key(|block| Reverse(block.end));
    let mut day = Vec::new();
    let mut start = current.begin;
    // A record that is written later must not change those after it.
    for block in history.into_iter().filter(|b| b.begin < current.end) {
        if start - block.end >= policy.workday_gap {
            break;
        }
        if block.end > start || !block.is_valid() {
            return None;
        }
        day.push(block);
        start = block.begin;
    }
    Some(day)
}

/// The break that the rules want after this time, and the threshold of the rule.
fn required(work: i64, policy: &Policy) -> (i64, i64) {
    let mut required = (0, 0);
    for rule in &policy.rules {
        if work <= rule.threshold {
            break;
        }
        let pause = match rule.mode {
            Mode::Capped => rule.pause.min(work - rule.threshold),
            Mode::Fixed => rule.pause,
        };
        // A later rule never takes back what an earlier one wants.
        if pause > required.0 {
            required = (pause, rule.threshold);
        }
    }
    required
}

/// `calculate($current, $history, $policy)`.
pub(crate) fn calculate(current: Block, history: Vec<Block>, policy: &Policy) -> Outcome {
    if !policy.enabled || !current.is_valid() {
        return Outcome::without(Status::Skipped);
    }
    let Some(day) = workday(current, history, policy) else {
        return Outcome::without(Status::Overlap);
    };
    let workday_net = current.net() + day.iter().map(|block| block.net()).sum::<i64>();
    let (mut block_work, mut pause) = (current.gross(), current.pause);
    let mut start = current.begin;
    for block in day {
        if policy.reset_gap > 0 && start - block.end >= policy.reset_gap {
            break;
        }
        block_work += block.gross();
        pause += block.pause;
        start = block.begin;
    }

    let (required, threshold) = required(block_work, policy);
    let missing = (required - pause).max(0);
    let excess = match policy.maximum_work {
        1.. => (workday_net - policy.maximum_work).max(0),
        _ => 0,
    };
    let (seconds, reason, threshold) = if excess > missing {
        (excess, Reason::Maximum, policy.maximum_work)
    } else {
        (missing, Reason::Rule, threshold)
    };
    let status = if seconds > current.net() {
        Status::Limited
    } else {
        Status::Ok
    };
    let deduction = Deduction {
        seconds: seconds.min(current.net()),
        reason,
        threshold,
        block_work,
        workday_net,
    };
    Outcome {
        status,
        deduction: (deduction.seconds > 0).then_some(deduction),
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::policy::tests::policy;

    /// The fixed rules of 6 and 9 hours, with a limit of 10 hours.
    const OLD: &str = "{}";
    const NO_LIMIT: &str = r#"{"maximumWork":0}"#;
    const CAPPED: &str = r#"{"rules":[{"threshold":21600,"break":1800,"mode":"capped"},{"threshold":32400,"break":2700,"mode":"capped"}]}"#;
    const ONE_CAPPED: &str = r#"{"rules":[{"threshold":21600,"break":1800,"mode":"capped"}]}"#;
    const MIXED: &str = r#"{"rules":[{"threshold":21600,"break":1800},{"threshold":32400,"break":2700,"mode":"capped"}]}"#;
    const SHORT_RESET: &str = r#"{"resetGap":300}"#;
    const NO_RESET: &str = r#"{"resetGap":0}"#;

    const fn block(begin: i64, end: i64) -> Block {
        with_break(begin, end, 0)
    }

    const fn with_break(begin: i64, end: i64, pause: i64) -> Block {
        Block { begin, end, pause }
    }

    fn seconds(outcome: Outcome) -> i64 {
        outcome.deduction.map_or(0, |deduction| deduction.seconds)
    }

    // `BreakEngineTest.php`.
    #[rstest]
    #[case::exactly_six_hours(OLD, block(0, 21600), &[], 0)]
    #[case::one_second_above_six(OLD, block(0, 21601), &[], 1800)]
    #[case::exactly_nine_hours(OLD, block(0, 32400), &[], 1800)]
    #[case::one_second_above_nine(OLD, block(0, 32401), &[], 2700)]
    #[case::ten_hours_net(OLD, block(0, 38700), &[], 2700)]
    #[case::eleven_hours_gross(OLD, block(0, 39600), &[], 3600)]
    #[case::manual_full_break(OLD, with_break(0, 28800, 1800), &[], 0)]
    #[case::manual_partial_break(OLD, with_break(0, 28800, 900), &[], 900)]
    #[case::manual_extra_break(OLD, with_break(0, 28800, 3600), &[], 0)]
    #[case::reverse_interval(OLD, block(3600, 0), &[], 0)]
    #[case::negative_break(OLD, with_break(0, 28800, -1), &[], 0)]
    #[case::excessive_break(OLD, with_break(0, 28800, 30000), &[], 0)]
    #[case::project_switch(OLD, block(14400, 28800), &[block(0, 14400)], 1800)]
    #[case::pause_resets_the_block(OLD, block(15300, 29700), &[block(0, 14400)], 0)]
    #[case::shorter_pause_does_not(OLD, block(15240, 29640), &[block(0, 14400)], 1800)]
    #[case::short_gaps_are_not_work(OLD, block(11699, 22499), &[block(0, 10800)], 0)]
    #[case::earlier_break_counts(OLD, block(25200, 28800), &[with_break(0, 25200, 1800)], 0)]
    #[case::second_rule_has_a_total(OLD, block(25200, 36000), &[with_break(0, 25200, 1800)], 900)]
    #[case::limit_across_pauses(OLD, block(23400, 41400), &[block(0, 21600)], 3600)]
    #[case::next_workday(OLD, block(61200, 79200), &[block(0, 21600)], 0)]
    #[case::one_second_below_next_workday(OLD, block(61199, 79199), &[block(0, 21600)], 3600)]
    #[case::overlap(OLD, block(10800, 28800), &[block(0, 14400)], 0)]
    #[case::later_records_do_not_count(OLD, block(0, 28800), &[block(30000, 40000)], 1800)]
    #[case::not_more_than_the_record(OLD, block(39600, 39660), &[block(0, 39600)], 60)]
    #[case::any_order(OLD, block(18000, 28800), &[block(0, 10800), block(10800, 18000)], 1800)]
    #[case::midnight(OLD, block(86400, 100_800), &[block(72000, 86400)], 1800)]
    #[case::no_limit(NO_LIMIT, block(0, 50000), &[], 2700)]
    #[case::disabled(r#"{"enabled":false}"#, block(0, 50000), &[], 0)]
    #[case::short_reset(SHORT_RESET, block(18300, 32700), &[block(0, 18000)], 0)]
    #[case::below_short_reset(SHORT_RESET, block(18299, 32699), &[block(0, 18000)], 1800)]
    #[case::short_reset_and_limit(SHORT_RESET, block(18300, 38100), &[block(0, 18000)], 1800)]
    #[case::no_reset(NO_RESET, block(18900, 33300), &[block(0, 18000)], 1800)]
    #[case::no_reset_next_workday(NO_RESET, block(57600, 72000), &[block(0, 18000)], 0)]
    #[case::no_reset_same_workday(NO_RESET, block(57599, 71999), &[block(0, 18000)], 1800)]
    #[case::no_reset_short(NO_RESET, block(19800, 30600), &[block(0, 10800)], 0)]
    #[case::capped_exact_threshold(CAPPED, block(0, 21600), &[], 0)]
    #[case::capped_one_second(CAPPED, block(0, 21601), &[], 1)]
    #[case::capped_quarter_hour(CAPPED, block(0, 22500), &[], 900)]
    #[case::capped_full(CAPPED, block(0, 23400), &[], 1800)]
    #[case::capped_second_threshold(CAPPED, block(0, 32401), &[], 1800)]
    #[case::capped_second_increase(CAPPED, block(0, 34201), &[], 1801)]
    #[case::capped_second_full(CAPPED, block(0, 35100), &[], 2700)]
    #[case::capped_and_limit(CAPPED, block(0, 39600), &[], 3600)]
    #[case::capped_manual(ONE_CAPPED, with_break(0, 22500, 600), &[], 300)]
    #[case::capped_manual_enough(ONE_CAPPED, with_break(0, 22500, 1200), &[], 0)]
    #[case::capped_earlier(ONE_CAPPED, block(22500, 23400), &[with_break(0, 22500, 900)], 900)]
    #[case::capped_earlier_full(ONE_CAPPED, block(23400, 24300), &[with_break(0, 23400, 1800)], 0)]
    #[case::mixed(MIXED, block(0, 32460), &[], 1800)]
    #[case::mixed_increase(MIXED, block(0, 34260), &[], 1860)]
    fn breaks(
        #[case] rules: &str,
        #[case] current: Block,
        #[case] history: &[Block],
        #[case] expected: i64,
    ) {
        let outcome = calculate(current, history.to_vec(), &policy(rules));
        assert_eq!(seconds(outcome), expected);
    }

    #[rstest]
    #[case::overlap(block(100, 30000), block(0, 200), Status::Overlap)]
    #[case::limited(block(39600, 39660), block(0, 39600), Status::Limited)]
    #[case::ok(block(39600, 39660), block(0, 200), Status::Ok)]
    #[case::skipped(block(2, 1), block(0, 200), Status::Skipped)]
    fn statuses(#[case] current: Block, #[case] earlier: Block, #[case] expected: Status) {
        let outcome = calculate(current, vec![earlier], &policy(OLD));
        assert_eq!(outcome.status, expected);
    }

    #[test]
    fn mixed_rules_name_the_threshold_that_counts() {
        let outcome = calculate(block(0, 32460), Vec::new(), &policy(MIXED));
        let threshold = outcome.deduction.map(|deduction| deduction.threshold);
        assert_eq!(threshold, Some(21600));
    }

    /// Records of one minute get the same break as one record.
    #[test]
    fn parts_get_the_break_of_the_whole() {
        let policy = policy(CAPPED);
        let mut history = Vec::new();
        for end in (60..=43200).step_by(60) {
            let part = calculate(block(end - 60, end), history.clone(), &policy);
            history.push(with_break(end - 60, end, seconds(part)));
        }
        let whole = calculate(block(0, 43200), Vec::new(), &policy);
        let parts: i64 = history.iter().map(|part| part.pause).sum();
        assert_eq!(parts, seconds(whole));
    }
}
