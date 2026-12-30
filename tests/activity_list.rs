//! The queries of the lists with activities (`src/repository/activity.rs`).

use kimai_rs::repository::activity::{of_project, query_builder};
use kimai_rs::repository::query::{ActivityQuery, BaseQuery, Order, Viewer, Visibility};
use kimai_rs::search_term::SearchTerm;
use rstest::rstest;
use serde_json::json;

use crate::ENTITIES;
use crate::queries::{assert_recorded, manager, member, viewer};

#[rstest]
fn of_a_project(
    viewer: Viewer,
    member: Viewer,
    #[values("no_team", "member", "super_admin")] who: &str,
) {
    let viewer = Viewer {
        sees_all_data: who == "super_admin",
        ..if who == "member" { member } else { viewer }
    };
    let builder = of_project(&manager(), &viewer, 4).unwrap();
    assert_recorded(&ENTITIES["activities"][who], &builder);
}

#[track_caller]
fn assert_query(name: &str, query: &ActivityQuery) {
    let mut recorded = ENTITIES["activity_list"][name].clone();
    let filters = recorded.as_object_mut().unwrap().remove("filters");
    assert_eq!(filters, Some(json!(query.count_filter())));
    assert_recorded(&recorded, &query_builder(&manager(), query).unwrap());
}

#[rstest]
#[case::default("default", Visibility::Visible, &[], &[])]
#[case::customers("customers", Visibility::Visible, &[4, 5], &[])]
#[case::projects("projects", Visibility::Visible, &[4], &[7, 8])]
#[case::hidden("hidden", Visibility::Hidden, &[], &[])]
#[case::both("both", Visibility::Both, &[], &[])]
fn filters(
    viewer: Viewer,
    #[case] name: &str,
    #[case] visibility: Visibility,
    #[case] customers: &[i64],
    #[case] projects: &[i64],
) {
    let query = ActivityQuery {
        visibility,
        customers: customers.to_vec(),
        projects: projects.to_vec(),
        ..ActivityQuery::new(viewer)
    };
    assert_query(name, &query);
}

#[rstest]
fn globals(viewer: Viewer) {
    let query = ActivityQuery {
        globals_only: true,
        ..ActivityQuery::new(viewer)
    };
    assert_query("globals", &query);
}

#[rstest]
fn teams(member: Viewer) {
    assert_query("member", &ActivityQuery::new(member));
}

#[rstest]
fn super_admin(viewer: Viewer) {
    let viewer = Viewer {
        sees_all_data: true,
        ..viewer
    };
    assert_query("super_admin", &ActivityQuery::new(viewer));
}

#[rstest]
#[case::words("search", "foo !bar a:b baz")]
#[case::excluded("search_excluded", "!bar")]
fn search(viewer: Viewer, #[case] name: &str, #[case] term: &str) {
    let mut query = ActivityQuery::new(viewer);
    query.base.search_term = Some(SearchTerm::new(term));
    assert_query(name, &query);
}

#[rstest]
fn order(
    viewer: Viewer,
    #[values(
        "name",
        "comment",
        "number",
        "customer",
        "project",
        "budget",
        "timeBudget",
        "visible"
    )]
    column: &str,
) {
    let query = ActivityQuery {
        base: BaseQuery::new(column, Order::Descending),
        ..ActivityQuery::new(viewer)
    };
    assert_query(&format!("order_{column}"), &query);
}
