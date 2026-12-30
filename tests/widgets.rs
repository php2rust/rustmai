//! The boxes of the dashboard, with the properties that they have in Kimai
//! (`tests/recorded/record_widgets.php`).

use std::collections::BTreeMap;

use kimai_rs::json;
use kimai_rs::widget::dashboard::Available;
use kimai_rs::widget::widgets;
use php2rs_compatibility_tools::value::{Value, php_array};
use rstest::rstest;
use serde_json::{Value as Json, json};

#[rstest]
fn properties() {
    let recorded: BTreeMap<String, Json> =
        serde_json::from_str(include_str!("recorded/widgets.json")).unwrap();
    let actual: BTreeMap<_, _> = widgets()
        .map(|widget| {
            let properties = json!({
                "title": widget.title(),
                "width": widget.width(),
                "height": widget.height(),
                "internal": widget.is_internal(),
                "permissions": widget.permissions(),
                "template": widget.template(),
            });
            (widget.id().to_owned(), properties)
        })
        .collect();
    assert_eq!(actual, recorded);
}

/// A user without a permission can still select a box that asks for none.
#[rstest]
fn boxes_without_a_permission() {
    let available = Available::new(|_| Ok::<_, ()>(false)).unwrap();
    let recorded: BTreeMap<String, Json> =
        serde_json::from_str(include_str!("recorded/widgets.json")).unwrap();
    let expected: Vec<_> = recorded
        .iter()
        .filter(|(_, widget)| widget["permissions"] == json!([]))
        .map(|(id, _)| id.as_str())
        .collect();
    let mut actual: Vec<_> = available.ids().collect();
    actual.sort_unstable();
    assert_eq!(actual, expected);
}

/// `json_encode()` writes a slash with a backslash.
#[rstest]
#[case::slash(php_array!["a/b"].into(), r#"["a\/b"]"#)]
#[case::umlaut(php_array!["name" => "ü"].into(), r#"{"name":"\u00fc"}"#)]
#[case::empty(php_array![].into(), "[]")]
fn stored_text(#[case] value: Value, #[case] expected: &str) {
    assert_eq!(json::encode(&value), expected);
}
