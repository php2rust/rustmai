//! `src/Entity/Team.php`, `src/Entity/TeamMember.php` and
//! `src/User/TeamService.php`: the methods that change a team, and the
//! service that stores it.

pub mod members;
pub mod service;

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::collection_object::ArrayCollectionObject;
use php2rs_doctrine_orm::object::{construct, method, register_method, void_method};

use crate::doctrine::entity::{change, items, read, related, write};
use crate::doctrine::mapping::{TEAM, TEAM_MEMBER, USER};
use crate::doctrine::methods::{entity, getter, setter};
use crate::{activity, customer, project};

/// Gives a team access to an entity, or removes it.
pub type Link = fn(&Object, &Object, bool) -> Result<(), Thrown>;

/// The collections of a team with the entities that its members can see.
const LINKS: [(&str, Link); 3] = [
    ("customers", customer::link),
    ("projects", project::link),
    ("activities", activity::link),
];

/// `Team::__construct($name)`.
fn construct_team(team: &Object, name: Value) -> Result<(), Thrown> {
    write(team, "name", name)?;
    for property in ["members", "customers", "projects", "activities"] {
        let empty = ArrayCollectionObject::new(PhpArray::new());
        write(team, property, Value::Object(empty))?;
    }
    Ok(())
}

/// Both are the same object, or there is none.
fn is_same(left: Option<&Object>, right: Option<&Object>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => Arc::ptr_eq(left, right),
        (left, right) => left.is_none() && right.is_none(),
    }
}

/// `findMemberByUser($user)` of a team, and `findMemberByTeam($team)` of a
/// user: the membership with `other` in the property `side`.
fn find_member(
    memberships: &[Object],
    side: &str,
    other: &Object,
) -> Result<Option<Object>, Thrown> {
    for member in memberships {
        if is_same(related(member, side)?.as_ref(), Some(other)) {
            return Ok(Some(member.clone()));
        }
    }
    Ok(None)
}

/// One of the two sides of a membership: the team or the user.
struct Side {
    /// The property of the membership.
    own: &'static str,
    /// The property of the membership with the other side.
    other: &'static str,
    /// The collection of this side.
    collection: &'static str,
    /// The message when the membership is that of another team or user.
    error: &'static str,
}

const TEAM_SIDE: Side = Side {
    own: "team",
    other: "user",
    collection: "members",
    error: "Cannot set foreign team membership",
};
const USER_SIDE: Side = Side {
    own: "user",
    other: "team",
    collection: "memberships",
    error: "Cannot set foreign user membership",
};

/// `Team::addMember($member)` and `User::addMembership($member)`: a side has
/// one membership for each entity of the other side, and both sides know it.
fn add_member(this: &Object, member: &Object, side: &Side) -> Result<(), Thrown> {
    let members = items(this, side.collection)?;
    if members.iter().any(|known| Arc::ptr_eq(known, member)) {
        return Ok(());
    }
    if related(member, side.own)?.is_none() {
        write(member, side.own, Value::Object(this.clone()))?;
    }
    if !is_same(related(member, side.own)?.as_ref(), Some(this)) {
        return Err(Thrown::new("InvalidArgumentException", side.error, 0));
    }
    let Some(other) = related(member, side.other)? else {
        return Ok(());
    };
    if find_member(&members, side.other, &other)?.is_some() {
        return Ok(());
    }
    change(this, side.collection, member, true)?;
    let opposite = if side.own == TEAM_SIDE.own {
        &USER_SIDE
    } else {
        &TEAM_SIDE
    };
    add_member(&other, member, opposite)
}

/// `Team::removeMember($member)`: the membership has no team and no user
/// after it.
fn remove_member(team: &Object, member: &Object) -> Result<(), Thrown> {
    if !change(team, "members", member, false)? {
        return Ok(());
    }
    if let Some(user) = related(member, "user")? {
        change(&user, "memberships", member, false)?;
    }
    write(member, "team", Value::Null)?;
    write(member, "user", Value::Null)
}

/// `addTeamlead($user)`: the user leads the team, also when it was only a
/// member before.
///
/// # Errors
///
/// What the database reports.
pub fn add_teamlead(team: &Object, user: &Object) -> Result<(), Thrown> {
    if let Some(member) = find_member(&items(team, "members")?, "user", user)? {
        return write(&member, "teamlead", Value::Bool(true));
    }
    let member = construct(TEAM_MEMBER, &[])?;
    write(&member, "team", Value::Object(team.clone()))?;
    write(&member, "user", Value::Object(user.clone()))?;
    write(&member, "teamlead", Value::Bool(true))?;
    add_member(team, &member, &TEAM_SIDE)
}

/// `isInTeam($team)` of a user: the membership, if there is one.
///
/// # Errors
///
/// What the database reports.
pub fn membership(team: &Object, user: &Object) -> Result<Option<Object>, Thrown> {
    find_member(&items(team, "members")?, "user", user)
}

/// `addTeam($team)` of a user.
///
/// # Errors
///
/// What the database reports.
pub fn add_team(user: &Object, team: &Object) -> Result<(), Thrown> {
    if find_member(&items(user, "memberships")?, "team", team)?.is_some() {
        return Ok(());
    }
    let member = construct(TEAM_MEMBER, &[])?;
    write(&member, "user", Value::Object(user.clone()))?;
    write(&member, "team", Value::Object(team.clone()))?;
    add_member(user, &member, &USER_SIDE)
}

/// `removeTeam($team)` of a user.
///
/// # Errors
///
/// What the database reports.
pub fn remove_team(user: &Object, team: &Object) -> Result<(), Thrown> {
    match find_member(&items(user, "memberships")?, "team", team)? {
        Some(member) => remove_member(team, &member),
        None => Ok(()),
    }
}

/// `removeUser($user)` of a team.
///
/// # Errors
///
/// What the database reports.
pub fn remove_user(team: &Object, user: &Object) -> Result<(), Thrown> {
    match membership(team, user)? {
        Some(member) => remove_member(team, &member),
        None => Ok(()),
    }
}

/// `clone $team` with another name. It has the same members, customers,
/// projects and activities. The copy is not stored.
///
/// # Errors
///
/// What the database reports.
pub fn duplicate(team: &Object, name: &str) -> Result<Object, Thrown> {
    let copy = construct(TEAM, &[Value::from(name)])?;
    write(&copy, "color", read(team, "color")?)?;
    for member in items(team, "members")? {
        let new = construct(TEAM_MEMBER, &[])?;
        write(&new, "team", Value::Object(copy.clone()))?;
        for property in ["user", "teamlead"] {
            write(&new, property, read(&member, property)?)?;
        }
        add_member(&copy, &new, &TEAM_SIDE)?;
    }
    for (property, link) in LINKS {
        for entity in items(team, property)? {
            link(&entity, &copy, true)?;
        }
    }
    Ok(copy)
}

/// `getUsers()`: the members, with those who lead the team.
///
/// # Errors
///
/// What the database reports.
pub fn users(team: &Object) -> Result<Vec<Object>, Thrown> {
    let members = items(team, "members")?;
    let users = members.iter().map(|member| related(member, "user"));
    users.filter_map(Result::transpose).collect()
}

/// `hasTeamleads()`.
///
/// # Errors
///
/// What the database reports.
pub fn has_teamleads(team: &Object) -> Result<bool, Thrown> {
    for member in items(team, "members")? {
        if read(&member, "teamlead")?.is_truthy() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Declares the methods that change a team and its members. `addCustomer()`
/// is in [`crate::customer`].
pub fn register() {
    let constructor = void_method(|this, call| construct_team(this, call.argument(0)));
    register_method(TEAM, "__construct", constructor);
    setter(TEAM, "setName", "name");
    setter(TEAM, "setColor", "color");
    let add = void_method(|this, call| add_member(this, &entity(call)?, &TEAM_SIDE));
    register_method(TEAM, "addMember", add);
    let remove = void_method(|this, call| remove_member(this, &entity(call)?));
    register_method(TEAM, "removeMember", remove);
    let get_users = method(|this, _| {
        let users = users(this)?.into_iter().map(Value::Object);
        Ok(Value::Array(PhpArray::list(users)))
    });
    register_method(TEAM, "getUsers", get_users);
    let has_leads = method(|this, _| has_teamleads(this).map(Value::Bool));
    register_method(TEAM, "hasTeamleads", has_leads);

    register_method(TEAM_MEMBER, "__construct", void_method(|_, _| Ok(())));
    getter(TEAM_MEMBER, "getId", "id");
    for (name, property) in [
        ("setUser", "user"),
        ("setTeam", "team"),
        ("setTeamlead", "teamlead"),
    ] {
        setter(TEAM_MEMBER, name, property);
    }
    let add = void_method(|this, call| add_member(this, &entity(call)?, &USER_SIDE));
    register_method(USER, "addMembership", add);
}
