//! The names of the server (`src/trusted_hosts.rs`), with the patterns that
//! Kimai makes (`tests/recorded/record_trusted_hosts.php`).

use std::sync::LazyLock;

use kimai_rs::trusted_hosts::pattern;
use rstest::rstest;
use serde_json::Value as Json;

static PATTERNS: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/trusted_hosts.json")).unwrap());

#[rstest]
#[case::nothing("nothing")]
#[case::spaces("spaces")]
#[case::a_name("a name")]
#[case::spaces_around_a_name("spaces around a name")]
#[case::names("names")]
#[case::an_ipv6_address("an IPv6 address")]
#[case::spaces_between_names("spaces between names")]
#[case::tabs_between_names("tabs between names")]
#[case::both_anchors("both anchors")]
#[case::the_start_of_the_text("the start of the text")]
#[case::the_end_of_the_text_or_line("the end of the text or line")]
#[case::only_the_start("only the start")]
#[case::only_the_end("only the end")]
#[case::the_first_name_has_an_anchor("the first name has an anchor")]
#[case::the_second_name_has_an_anchor("the second name has an anchor")]
#[case::a_regular_expression("a regular expression")]
#[case::a_group("a group")]
#[case::one_name_and_one_expression("one name and one expression")]
#[case::a_small_anchor("a small anchor")]
#[case::an_empty_name("an empty name")]
#[case::brackets_without_an_address("brackets without an address")]
#[case::a_letter_that_is_not_in_an_address("a letter that is not in an address")]
#[case::capital_letters("capital letters")]
#[case::an_underscore("an underscore")]
#[case::letters_of_other_languages("letters of other languages")]
#[case::a_line_at_the_end("a line at the end")]
fn the_pattern_is_that_of_kimai(#[case] name: &str) {
    let recorded = &PATTERNS[name];
    let value = recorded["value"].as_str().unwrap();
    assert_eq!(recorded["pattern"], pattern(value));
}
