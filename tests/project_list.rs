//! The query of the lists with projects (`src/repository/project.rs`).

use kimai_rs::repository::project::of_customer;
use kimai_rs::repository::query::Viewer;
use rstest::rstest;

use crate::ENTITIES;
use crate::queries::{assert_recorded, manager, member, viewer};

#[track_caller]
fn assert_projects(name: &str, viewer: &Viewer) {
    let builder = of_customer(&manager(), viewer, 4).unwrap();
    assert_recorded(&ENTITIES["projects"][name], &builder);
}

#[rstest]
fn of_a_customer_without_a_team(viewer: Viewer) {
    assert_projects("no_team", &viewer);
}

#[rstest]
fn of_a_customer_for_a_member(member: Viewer) {
    assert_projects("member", &member);
}

#[rstest]
fn of_a_customer_for_a_super_admin(viewer: Viewer) {
    let viewer = Viewer {
        sees_all_data: true,
        ..viewer
    };
    assert_projects("super_admin", &viewer);
}
