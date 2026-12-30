//! The query of the list with the customers (`src/repository/customer.rs`).

use kimai_rs::repository::customer::query_builder;
use kimai_rs::repository::query::{BaseQuery, CustomerQuery, Order, Viewer, Visibility};
use kimai_rs::search_term::SearchTerm;
use rstest::rstest;
use serde_json::json;

use crate::ENTITIES;
use crate::queries::{assert_recorded, manager, member, viewer};

#[track_caller]
fn assert_query(name: &str, query: &CustomerQuery) {
    let mut recorded = ENTITIES["customers"][name].clone();
    let filters = recorded.as_object_mut().unwrap().remove("filters");
    assert_eq!(filters, Some(json!(query.count_filter())));
    assert_recorded(&recorded, &query_builder(&manager(), query).unwrap());
}

#[rstest]
#[case::default("default", Visibility::Visible, None)]
#[case::country("country", Visibility::Visible, Some("DE"))]
#[case::hidden("hidden", Visibility::Hidden, None)]
#[case::both("both", Visibility::Both, None)]
fn filters(
    viewer: Viewer,
    #[case] name: &str,
    #[case] visibility: Visibility,
    #[case] country: Option<&str>,
) {
    let query = CustomerQuery {
        visibility,
        country: country.map(str::to_owned),
        ..CustomerQuery::new(viewer)
    };
    assert_query(name, &query);
}

#[rstest]
fn teams(member: Viewer) {
    assert_query("member", &CustomerQuery::new(member));
}

#[rstest]
fn super_admin(viewer: Viewer) {
    let viewer = Viewer {
        sees_all_data: true,
        ..viewer
    };
    assert_query("super_admin", &CustomerQuery::new(viewer));
}

#[rstest]
#[case::words("search", "foo !bar a:b baz")]
#[case::excluded("search_excluded", "!bar")]
fn search(viewer: Viewer, #[case] name: &str, #[case] term: &str) {
    let mut query = CustomerQuery::new(viewer);
    query.base.search_term = Some(SearchTerm::new(term));
    assert_query(name, &query);
}

#[rstest]
fn order(
    viewer: Viewer,
    #[values(
        "name",
        "comment",
        "country",
        "number",
        "homepage",
        "email",
        "mobile",
        "fax",
        "phone",
        "currency",
        "contact",
        "company",
        "vat_id",
        "budget",
        "timeBudget",
        "visible",
        "invoice_email"
    )]
    column: &str,
) {
    let query = CustomerQuery {
        base: BaseQuery::new(column, Order::Descending),
        ..CustomerQuery::new(viewer)
    };
    assert_query(&format!("order_{column}"), &query);
}
