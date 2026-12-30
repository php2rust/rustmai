//! What the page frame shows: `src/Utils/Color.php`, `src/Utils/Duration.php`,
//! `User::getInitials()` and the texts of the application.

use std::fs;
use std::path::Path;

use kimai_rs::{color, timesheet, user};
use rstest::rstest;

use crate::RECORDED;

#[rstest]
fn color_for_text(
    #[values(
        "",
        "a",
        "boss",
        "Zoë",
        "日本語",
        "Ärger & Co",
        "a longer name with 123"
    )]
    text: &str,
) {
    assert_eq!(RECORDED["colors"][text], color::for_text(text));
}

#[rstest]
fn font_contrast(
    #[values(
        "#000000", "#ffffff", "#fff", "#d2d6de", "#0074D9", "#7f8080", "#808080", "red", "#12",
        "#zz00ff", ""
    )]
    background: &str,
) {
    let recorded = &RECORDED["contrasts"][background];
    assert_eq!(*recorded, color::font_contrast(background));
}

#[rstest]
fn duration(#[values(0, 59, 60, 3599, 3600, 36000, 360_059, -1, -59, -60, -3661)] seconds: i64) {
    let durations = RECORDED["durations"].as_array().unwrap();
    let recorded = durations.iter().find(|entry| entry["seconds"] == seconds);
    assert_eq!(
        recorded.unwrap()["text"],
        timesheet::duration::format(seconds)
    );
}

#[rstest]
fn initials(
    #[values(
        "boss",
        "x",
        "Anna Bee",
        "Anna Bee Cee",
        "anna.bee",
        "Zoë Ünal",
        "日本 語",
        "anna-bee",
        " a b ",
        "anna@example.com"
    )]
    name: &str,
) {
    assert_eq!(RECORDED["initials"][name], user::initials(name).unwrap());
}

/// "Kimai" is a trademark, so the texts have the placeholder `%software%`.
#[test]
fn texts_do_not_name_kimai() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("translations");
    let names_kimai = |text: &str| {
        text.split("<target")
            .skip(1)
            .filter_map(|target| target.split("</target>").next())
            .any(|target| target.contains("Kimai"))
    };
    let files: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .filter(|path| names_kimai(&fs::read_to_string(path).unwrap()))
        .collect();
    assert_eq!(files, Vec::<std::path::PathBuf>::new());
}
