//! The query of the list of the teams (`src/repository/team.rs`).

use kimai_rs::repository::query::{BaseQuery, Order, TeamQuery, Viewer};
use kimai_rs::repository::team::query_builder;
use kimai_rs::search_term::SearchTerm;
use rstest::rstest;
use serde_json::json;

use crate::ENTITIES;
use crate::queries::{assert_recorded, manager, viewer};

#[track_caller]
fn assert_query(name: &str, query: &TeamQuery) {
    let mut recorded = ENTITIES["team_list"][name].clone();
    let filters = recorded.as_object_mut().unwrap().remove("filters");
    assert_eq!(filters, Some(json!(query.count_filter())));
    assert_recorded(&recorded, &query_builder(&manager(), query).unwrap());
}

#[rstest]
#[case::default("default", false, &[])]
#[case::users("users", false, &[4, 5])]
#[case::super_admin("super_admin", true, &[])]
#[case::super_admin_users("super_admin_users", true, &[4])]
fn filters(viewer: Viewer, #[case] name: &str, #[case] sees_all_data: bool, #[case] users: &[i64]) {
    let viewer = Viewer {
        sees_all_data,
        ..viewer
    };
    let query = TeamQuery {
        users: users.to_vec(),
        ..TeamQuery::new(viewer)
    };
    assert_query(name, &query);
}

#[rstest]
#[case::words("search", "foo !bar a:b b%_z")]
#[case::excluded("search_excluded", "!bar")]
fn search(viewer: Viewer, #[case] name: &str, #[case] term: &str) {
    let mut query = TeamQuery::new(viewer);
    query.base.search_term = Some(SearchTerm::new(term));
    assert_query(name, &query);
}

#[rstest]
fn order(viewer: Viewer) {
    let query = TeamQuery {
        base: BaseQuery::new("name", Order::Descending),
        ..TeamQuery::new(viewer)
    };
    assert_query("order", &query);
}
