//! Which texts are distinguished names: the answers of `Dn::checkDn()` of
//! laminas/laminas-ldap. `compare/ldap.py` compares the sign-in.

use kimai_rs::ldap::connection::is_dn;
use serde_json::{Map, Value as Json};

#[test]
fn distinguished_names() {
    let recorded = include_str!("recorded/distinguished_names.json");
    let recorded: Map<String, Json> = serde_json::from_str(recorded).unwrap();
    let actual = recorded
        .keys()
        .map(|name| (name.clone(), is_dn(name).into()));
    assert_eq!(actual.collect::<Map<_, _>>(), recorded);
}
