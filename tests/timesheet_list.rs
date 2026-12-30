//! The query of the timesheet list (`src/repository/timesheet.rs`).

use kimai_rs::repository::choices::{self, ActivityScope};
use kimai_rs::repository::query::{BaseQuery, Order, State, Team, TimesheetQuery, Viewer};
use kimai_rs::repository::timesheet::{TeamEntity, query_builder};
use kimai_rs::search_term::SearchTerm;
use php2rs_compatibility_tools::date::{DateTimeImmutable, DateTimeZone};
use rstest::rstest;

use crate::ENTITIES;
use crate::queries::{assert_recorded, manager, member, viewer};

const ALL_ENTITIES: [TeamEntity; 3] = [
    TeamEntity::Project,
    TeamEntity::Customer,
    TeamEntity::Activity,
];

/// The records of the user.
fn own(viewer: Viewer) -> TimesheetQuery {
    TimesheetQuery {
        users: vec![viewer.id],
        ..TimesheetQuery::new(Some(viewer))
    }
}

#[track_caller]
fn assert_query(name: &str, query: &TimesheetQuery, restricted: &[TeamEntity]) {
    let builder = query_builder(&manager(), query, restricted).unwrap();
    assert_recorded(&ENTITIES["queries"][name], &builder);
}

#[rstest]
fn default(viewer: Viewer) {
    assert_query("default", &own(viewer), &[]);
}

#[rstest]
fn order(
    viewer: Viewer,
    #[values(
        "begin",
        "end",
        "duration",
        "rate",
        "hourlyRate",
        "customer",
        "project",
        "activity",
        "description",
        "billable",
        "exported"
    )]
    column: &str,
) {
    let query = TimesheetQuery {
        base: BaseQuery::new(column, Order::Ascending),
        ..own(viewer)
    };
    assert_query(&format!("order_{column}"), &query, &[]);
}

#[rstest]
#[case::running("state_running", Some(State::Running), None, None)]
#[case::stopped("state_stopped", Some(State::Stopped), None, None)]
#[case::exported("exported", None, Some(true), None)]
#[case::not_exported("not_exported", None, Some(false), None)]
#[case::billable("billable", None, None, Some(true))]
#[case::not_billable("not_billable", None, None, Some(false))]
fn conditions(
    viewer: Viewer,
    #[case] name: &str,
    #[case] state: Option<State>,
    #[case] is_exported: Option<bool>,
    #[case] is_billable: Option<bool>,
) {
    let query = TimesheetQuery {
        state,
        is_exported,
        is_billable,
        ..own(viewer)
    };
    assert_query(name, &query, &[]);
}

#[rstest]
fn dates(viewer: Viewer) {
    let zone = DateTimeZone::new("Asia/Tokyo").unwrap();
    let date = |timestamp| {
        let date = DateTimeImmutable::create_from_timestamp(timestamp).unwrap();
        date.set_timezone(&zone)
    };
    let query = TimesheetQuery {
        begin: Some(date(1_772_290_800)),
        end: Some(date(1_774_969_199)),
        ..own(viewer)
    };
    assert_query("dates", &query, &[]);
}

#[rstest]
fn selected_entities(viewer: Viewer) {
    let query = TimesheetQuery {
        activities: vec![3],
        projects: vec![4, 5],
        customers: vec![6],
        tags: vec![7],
        ..own(viewer)
    };
    assert_query("selected", &query, &[]);
}

/// The records of a user, when entities are given to teams.
#[rstest]
#[case::project("project", &[TeamEntity::Project])]
#[case::customer("customer", &[TeamEntity::Customer])]
#[case::activity("activity", &[TeamEntity::Activity])]
#[case::all("all", &ALL_ENTITIES)]
fn teams(
    viewer: Viewer,
    member: Viewer,
    #[case] entity: &str,
    #[case] restricted: &[TeamEntity],
    #[values(false, true)] is_member: bool,
) {
    let (suffix, viewer) = if is_member {
        ("member", member)
    } else {
        ("no_team", viewer)
    };
    let name = format!("teams_{entity}_{suffix}");
    assert_query(&name, &own(viewer), restricted);
}

#[rstest]
fn teams_without_entities(member: Viewer) {
    assert_query("teams_none_member", &own(member), &[]);
}

/// The list of the records of more than one user.
#[rstest]
fn everyone_for_a_member(member: Viewer) {
    assert_query(
        "everyone_member",
        &TimesheetQuery::new(Some(member)),
        &ALL_ENTITIES,
    );
}

#[test]
fn everyone_for_a_teamlead() {
    let team = Team {
        id: 10,
        is_led: true,
        members: vec![3, 2],
    };
    let viewer = Viewer {
        id: 3,
        sees_all_data: false,
        teams: vec![team],
    };
    let query = TimesheetQuery::new(Some(viewer));
    assert_query("everyone_teamlead", &query, &ALL_ENTITIES);
}

#[rstest]
fn everyone_for_a_super_admin(viewer: Viewer) {
    let viewer = Viewer {
        sees_all_data: true,
        ..viewer
    };
    let query = TimesheetQuery::new(Some(viewer));
    assert_query("everyone_super_admin", &query, &ALL_ENTITIES);
}

#[rstest]
#[case::one("one", "foo")]
#[case::two("two", " foo  bar ")]
#[case::excluded("excluded", "foo !bar")]
#[case::only_excluded("only_excluded", "!bar")]
#[case::mark("mark", "!")]
#[case::wildcards("wildcards", "50%_!")]
#[case::field("field", "a:b")]
#[case::field_any("field_any", "a:*")]
#[case::field_missing("field_missing", "a:~")]
#[case::field_empty("field_empty", "a:\"\"")]
#[case::field_excluded("field_excluded", "a:!b foo")]
#[case::field_internal("field_internal", "__a:b")]
#[case::field_letters("field_letters", "é:b")]
#[case::colon("colon", "a:")]
#[case::two_colons("two_colons", "a:b:c")]
#[case::empty("empty", " ")]
fn search(viewer: Viewer, #[case] name: &str, #[case] term: &str) {
    let mut query = own(viewer);
    query.base.search_term = Some(SearchTerm::new(term));
    assert_query(&format!("search_{name}"), &query, &[]);
}

/// What the search form lets a user select.
#[rstest]
fn form_choices(
    viewer: Viewer,
    member: Viewer,
    #[values("no_team", "member", "super_admin")] who: &str,
    #[values("none", "some")] selection: &str,
    #[values("customers", "projects", "activities_of_none", "activities_of_some")] entity: &str,
) {
    let viewer = Viewer {
        sees_all_data: who == "super_admin",
        ..if who == "member" { member } else { viewer }
    };
    let selected: &[i64] = if selection == "some" { &[4, 5] } else { &[] };
    let manager = manager();
    let activities = |scope| choices::activities(&manager, &viewer, selected, scope, None);
    let builder = match entity {
        "customers" => choices::customers(&manager, &viewer, selected, None),
        "projects" => choices::projects(&manager, &viewer, selected, selected, None, None),
        "activities_of_none" => activities(ActivityScope::Global),
        _ => activities(ActivityScope::Projects {
            ids: &[7, 8],
            includes_global: true,
        }),
    };
    let name = entity.strip_prefix("activities").map_or_else(
        || format!("{entity}_{who}_{selection}"),
        |of| format!("activities_{who}_{selection}{of}"),
    );
    assert_recorded(&ENTITIES["choices"][&name], &builder.unwrap());
}

/// What the forms of a customer, a project and an activity let a user select.
#[rstest]
fn entity_form_choices(
    viewer: Viewer,
    member: Viewer,
    #[values("no_team", "member", "super_admin")] who: &str,
    #[values("other_customers", "other_projects", "other_activities", "teams")] entity: &str,
) {
    let viewer = Viewer {
        sees_all_data: who == "super_admin",
        ..if who == "member" { member } else { viewer }
    };
    let manager = manager();
    let builder = match entity {
        "teams" => choices::teams(&manager, &viewer),
        "other_projects" => choices::projects(&manager, &viewer, &[], &[], None, Some(4)),
        "other_activities" => {
            let scope = ActivityScope::Projects {
                ids: &[7],
                includes_global: true,
            };
            choices::activities(&manager, &viewer, &[], scope, Some(4))
        }
        _ => choices::customers(&manager, &viewer, &[], Some(4)),
    };
    let name = format!("{entity}_{who}");
    assert_recorded(&ENTITIES["choices"][&name], &builder.unwrap());
}

#[test]
fn invoice_template_choices() {
    let builder = choices::invoice_templates(&manager()).unwrap();
    assert_recorded(&ENTITIES["choices"]["invoice_templates"], &builder);
}

#[test]
fn tag_choices() {
    let builder = choices::tags(&manager()).unwrap();
    assert_recorded(&ENTITIES["choices"]["tags"], &builder);
}

/// The page with the own records shows them also when their project is given
/// to a team of other users.
#[rstest]
fn own_records_have_no_team_limit() {
    let query = TimesheetQuery {
        users: vec![2],
        ..TimesheetQuery::new(None)
    };
    assert_query("default", &query, &ALL_ENTITIES);
}

#[rstest]
fn changed_records(viewer: Viewer) {
    let zone = DateTimeZone::new("UTC").unwrap();
    let time = DateTimeImmutable::new("2026-03-01 12:00", Some(&zone)).unwrap();
    let query = TimesheetQuery {
        modified_after: Some(time),
        ..own(viewer)
    };
    assert_query("modified_after", &query, &[]);
}

/// With users in the query, the teams of the user do not add more users.
#[rstest]
fn selected_users(mut viewer: Viewer) {
    viewer.id = 3;
    viewer.teams = vec![Team {
        id: 10,
        is_led: true,
        members: vec![3, 2],
    }];
    let query = TimesheetQuery {
        users: vec![4, 5],
        ..TimesheetQuery::new(Some(viewer))
    };
    assert_query("two_users_teamlead", &query, &ALL_ENTITIES);
}

fn default_base() -> BaseQuery {
    TimesheetQuery::new(None).base
}

fn with_base(base: BaseQuery) -> TimesheetQuery {
    TimesheetQuery {
        base,
        ..TimesheetQuery::new(None)
    }
}

#[rstest]
#[case::nothing(TimesheetQuery::new(None), 0)]
#[case::page(with_base(BaseQuery { page: 3, ..default_base() }), 0)]
#[case::size(with_base(BaseQuery { page_size: 10, ..default_base() }), 1)]
#[case::order(with_base(BaseQuery::new("end", Order::Ascending)), 2)]
#[case::entities(TimesheetQuery { customers: vec![1], tags: vec![1, 2], ..TimesheetQuery::new(None) }, 2)]
#[case::state(TimesheetQuery { state: Some(State::Running), ..TimesheetQuery::new(None) }, 1)]
fn number_of_filters(#[case] query: TimesheetQuery, #[case] expected: i64) {
    assert_eq!(query.count_filter(), expected);
}
