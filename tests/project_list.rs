//! The queries of the lists with projects (`src/repository/project.rs`) and
//! with the activities of a project (`src/repository/activity.rs`).

use kimai_rs::repository::activity::of_project;
use kimai_rs::repository::project::{of_customer, query_builder};
use kimai_rs::repository::query::{BaseQuery, Order, ProjectQuery, Viewer, Visibility};
use kimai_rs::search_term::SearchTerm;
use rstest::rstest;
use serde_json::json;

use crate::ENTITIES;
use crate::queries::{assert_recorded, manager, member, viewer};

#[rstest]
fn of_a_customer(
    viewer: Viewer,
    member: Viewer,
    #[values("no_team", "member", "super_admin")] who: &str,
) {
    let viewer = Viewer {
        sees_all_data: who == "super_admin",
        ..if who == "member" { member } else { viewer }
    };
    let builder = of_customer(&manager(), &viewer, 4).unwrap();
    assert_recorded(&ENTITIES["projects"][who], &builder);
}

#[rstest]
fn activities_of_a_project(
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
fn assert_query(name: &str, query: &ProjectQuery) {
    let mut recorded = ENTITIES["project_list"][name].clone();
    let filters = recorded.as_object_mut().unwrap().remove("filters");
    assert_eq!(filters, Some(json!(query.count_filter())));
    assert_recorded(&recorded, &query_builder(&manager(), query).unwrap());
}

#[rstest]
#[case::default("default", Visibility::Visible, &[])]
#[case::customers("customers", Visibility::Visible, &[4, 5])]
#[case::hidden("hidden", Visibility::Hidden, &[])]
#[case::both("both", Visibility::Both, &[])]
fn filters(
    viewer: Viewer,
    #[case] name: &str,
    #[case] visibility: Visibility,
    #[case] customers: &[i64],
) {
    let query = ProjectQuery {
        visibility,
        customers: customers.to_vec(),
        ..ProjectQuery::new(viewer)
    };
    assert_query(name, &query);
}

#[rstest]
fn teams(member: Viewer) {
    assert_query("member", &ProjectQuery::new(member));
}

#[rstest]
fn super_admin(viewer: Viewer) {
    let viewer = Viewer {
        sees_all_data: true,
        ..viewer
    };
    assert_query("super_admin", &ProjectQuery::new(viewer));
}

#[rstest]
#[case::words("search", "foo !bar a:b baz")]
#[case::excluded("search_excluded", "!bar")]
fn search(viewer: Viewer, #[case] name: &str, #[case] term: &str) {
    let mut query = ProjectQuery::new(viewer);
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
        "orderNumber",
        "orderDate",
        "project_start",
        "project_end",
        "lockedUntil",
        "budget",
        "timeBudget",
        "visible"
    )]
    column: &str,
) {
    let query = ProjectQuery {
        base: BaseQuery::new(column, Order::Descending),
        ..ProjectQuery::new(viewer)
    };
    assert_query(&format!("order_{column}"), &query);
}
