//! The migrations of the database (`src/migrations/`), with the results of
//! Kimai (`tests/recorded/record_commands.php`). `compare/upgrade.py` compares
//! the databases themselves.

use std::fs;

use base64::prelude::{BASE64_STANDARD, Engine as _};
use kimai_rs::migrations::KIMAI;
use kimai_rs::migrations::data::{nearest_translation, roles_to_json};
use rstest::rstest;

use crate::COMMANDS;

/// The versions of the files in a directory, in their order.
fn versions(directory: &str) -> Vec<String> {
    let files = fs::read_dir(directory).unwrap();
    let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    let versions = names.filter_map(|name| {
        let version = name.strip_prefix("Version")?.strip_suffix(".sql")?;
        Some(version.to_owned())
    });
    let mut versions: Vec<String> = versions.collect();
    versions.sort();
    versions
}

#[test]
fn each_file_is_a_migration_in_the_order_of_the_versions() {
    let known: Vec<&str> = KIMAI.all.iter().map(|known| known.version).collect();
    assert_eq!(known, versions("migrations"));
}

#[rstest]
#[case::mariadb(true)]
#[case::mysql(false)]
fn each_statement_begins_with_a_word(#[case] is_mariadb: bool) {
    let statements = KIMAI
        .all
        .iter()
        .flat_map(|known| known.statements(is_mariadb));
    let broken: Vec<&str> = statements
        .filter(|statement| !statement.starts_with(|first: char| first.is_ascii_alphabetic()))
        .collect();
    assert_eq!(broken, Vec::<&str>::new());
}

#[rstest]
#[case::one_role("one role")]
#[case::no_role("no role")]
#[case::the_same_role("the same role")]
#[case::names_as_keys("names as keys")]
#[case::slash_and_umlaut("slash and umlaut")]
#[case::json("JSON")]
#[case::json_object("JSON object")]
#[case::json_text("JSON text")]
#[case::number("number")]
#[case::null("null")]
#[case::list_in_a_list("list in a list")]
#[case::object("object")]
#[case::text("text")]
#[case::empty("empty")]
#[case::broken("broken")]
#[case::empty_name("empty name")]
#[case::digits("digits")]
#[case::not_utf_8("not UTF-8")]
fn the_roles_become_the_json_of_kimai(#[case] name: &str) {
    let case = &COMMANDS["roles"][name];
    let stored = BASE64_STANDARD
        .decode(case["stored"].as_str().unwrap())
        .unwrap();
    let json = roles_to_json(&stored).unwrap_or_else(|_| Some("error".to_owned()));
    assert_eq!(json.as_deref(), case["json"].as_str());
}

#[rstest]
#[case::small_de("de")]
#[case::de_at("de_AT")]
#[case::xx("xx")]
#[case::xx_de("xx_DE")]
#[case::pt_ao("pt_AO")]
#[case::zh_cn("zh_CN")]
#[case::zh("zh")]
#[case::nb("nb")]
#[case::no_no("no_NO")]
#[case::empty("")]
#[case::fr_fr("fr-FR")]
#[case::capital_de("DE")]
#[case::deu_de("deu_DE")]
#[case::before_de("_de")]
fn the_nearest_translation_is_that_of_kimai(#[case] locale: &str) {
    assert_eq!(nearest_translation(locale), COMMANDS["languages"][locale]);
}
