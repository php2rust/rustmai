//! The members of a team (`src/team`), with answers that Kimai gave
//! (`tests/recorded/record_entities.php`).

use kimai_rs::doctrine::Database;
use kimai_rs::doctrine::entity::{id, items, read, related, write};
use kimai_rs::doctrine::mapping::{TEAM, TEAM_MEMBER, USER};
use kimai_rs::team::{add_teamlead, has_teamleads};
use php2rs_compatibility_tools::value::{Object, PhpArray, Value};
use php2rs_doctrine_orm::collection_object::ArrayCollectionObject;
use php2rs_doctrine_orm::object::{EntityObject, construct};
use rstest::{fixture, rstest};
use serde_json::{Value as Json, json};

use crate::{DATABASE_URL, ENTITIES};

/// Two users without a team, with the ids 2 and 3.
#[fixture]
fn users() -> [Object; 2] {
    // This declares the entities.
    Database::new(DATABASE_URL).unwrap();
    [2, 3].map(|id| {
        let user = EntityObject::object(USER).unwrap();
        write(&user, "id", Value::Int(id)).unwrap();
        let none = ArrayCollectionObject::new(PhpArray::new());
        write(&user, "memberships", Value::Object(none)).unwrap();
        user
    })
}

fn call(object: &Object, method: &str, argument: &Object) {
    let argument = Value::Object(argument.clone());
    object.call_method(method, &[argument]).unwrap().unwrap();
}

/// The same change as the method of the original.
fn change(team: &Object, method: &str, user: &Object) {
    match method {
        "addTeamlead" => add_teamlead(team, user).unwrap(),
        "addUser" => {
            let member = construct(TEAM_MEMBER, &[]).unwrap();
            call(&member, "setUser", user);
            call(team, "addMember", &member);
        }
        _ => {
            let user = id(user).unwrap();
            let members = items(team, "members").unwrap();
            let is_of_user = |member: &&Object| {
                let owner = related(member, "user").unwrap().unwrap();
                id(&owner).unwrap() == user
            };
            if let Some(member) = members.iter().find(is_of_user) {
                call(team, "removeMember", member);
            }
        }
    }
}

/// The id of each member, and if it leads the team.
fn members(team: &Object) -> Vec<Json> {
    let members = items(team, "members").unwrap().into_iter().map(|member| {
        let user = related(&member, "user").unwrap().unwrap();
        let leads = read(&member, "teamlead").unwrap().is_truthy();
        json!([id(&user).unwrap(), leads])
    });
    members.collect()
}

#[rstest]
fn members_after_each_change(users: [Object; 2]) {
    let team = construct(TEAM, &["changed".into()]).unwrap();
    let recorded = ENTITIES["members"].as_array().unwrap();
    let after = |entry: &Json| {
        let user = &users[usize::from(entry[1] == 3)];
        change(&team, entry[0].as_str().unwrap(), user);
        let memberships = users
            .each_ref()
            .map(|user| items(user, "memberships").unwrap().len());
        let has_leads = has_teamleads(&team).unwrap();
        json!([entry[0], entry[1], members(&team), has_leads, memberships])
    };
    let actual: Vec<Json> = recorded.iter().map(after).collect();
    assert_eq!(*recorded, actual);
}

#[rstest]
fn a_member_of_another_team_is_refused(users: [Object; 2]) {
    let [team, other] = ["one", "two"].map(|name| construct(TEAM, &[name.into()]).unwrap());
    add_teamlead(&team, &users[0]).unwrap();
    let member = items(&team, "members").unwrap().remove(0);
    let refused = other.call_method("addMember", &[Value::Object(member)]);
    let error = refused.unwrap().unwrap_err();
    assert_eq!(
        "Cannot set foreign team membership",
        error.message.to_string_lossy()
    );
}
