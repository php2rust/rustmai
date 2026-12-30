//! The query of the list of the tags (`src/repository/tag.rs`).

use kimai_rs::repository::query::{BaseQuery, Order, TagQuery, Visibility};
use kimai_rs::repository::tag::query_builder;
use kimai_rs::search_term::SearchTerm;
use rstest::rstest;
use serde_json::json;

use crate::ENTITIES;
use crate::queries::{assert_recorded, manager};

#[track_caller]
fn assert_query(name: &str, query: &TagQuery) {
    let mut recorded = ENTITIES["tag_list"][name].clone();
    let filters = recorded.as_object_mut().unwrap().remove("filters");
    assert_eq!(filters, Some(json!(query.count_filter())));
    assert_recorded(&recorded, &query_builder(&manager(), query).unwrap());
}

#[rstest]
#[case::default("default", Visibility::Visible)]
#[case::hidden("hidden", Visibility::Hidden)]
#[case::both("both", Visibility::Both)]
fn filters(#[case] name: &str, #[case] visibility: Visibility) {
    let query = TagQuery {
        visibility,
        ..TagQuery::default()
    };
    assert_query(name, &query);
}

#[rstest]
#[case::words("search", "foo !bar a:b baz")]
#[case::excluded("search_excluded", "!bar")]
fn search(#[case] name: &str, #[case] term: &str) {
    let mut query = TagQuery::default();
    query.base.search_term = Some(SearchTerm::new(term));
    assert_query(name, &query);
}

#[rstest]
fn order(#[values("name", "amount")] column: &str) {
    let query = TagQuery {
        base: BaseQuery::new(column, Order::Descending),
        ..TagQuery::default()
    };
    assert_query(&format!("order_{column}"), &query);
}
