//! The QR codes (`src/qr_code.rs`), with those that Kimai made
//! (`tests/recorded/record_qr_code.php`).

use std::io::Cursor;
use std::sync::LazyLock;

use kimai_rs::qr_code::{Correction, Picture};
use rstest::rstest;
use serde_json::Value as Json;

static CODES: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/qr_code.json")).unwrap());

fn number(code: &Json, name: &str) -> usize {
    usize::try_from(code[name].as_u64().unwrap()).unwrap()
}

fn picture(code: &Json) -> Result<Picture, String> {
    let correction = match code["level"].as_str().unwrap() {
        "ErrorCorrectionLevelHigh" => Correction::High,
        _ => Correction::Medium,
    };
    let text = code["text"].as_str().unwrap();
    let picture = Picture::new(
        text,
        correction,
        number(code, "size"),
        number(code, "margin"),
    );
    picture.map_err(|error| error.to_string())
}

#[rstest]
#[case::app("app")]
#[case::login("login")]
#[case::digits("digits")]
#[case::capitals("capitals")]
#[case::accents("accents")]
#[case::long("long")]
fn the_code_is_that_of_kimai(#[case] name: &str) {
    let code = &CODES[name];
    let picture = picture(code).unwrap();
    let rows = picture.rows().iter().map(|row| {
        let blocks = row.iter().map(|&is_dark| if is_dark { '1' } else { '0' });
        blocks.collect::<String>()
    });
    let place = [picture.width, picture.left, picture.block];
    let recorded = ["width", "left", "block"].map(|name| number(code, name));
    let recorded_rows = code["rows"].as_array().unwrap().iter();
    let recorded_rows = recorded_rows.map(|row| row.as_str().unwrap().to_owned());
    assert_eq!(
        (place, rows.collect::<Vec<_>>()),
        (recorded, recorded_rows.collect())
    );
}

#[test]
fn a_long_text_needs_a_large_picture() {
    let code = &CODES["too long for the size"];
    assert_eq!(picture(code).unwrap_err(), code["error"].as_str().unwrap());
}

#[test]
fn the_file_has_the_blocks_at_their_place() {
    let picture = picture(&CODES["app"]).unwrap();
    let file = picture.png().unwrap();
    let mut decoder = png::Decoder::new(Cursor::new(file));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut pixels).unwrap();
    let is_dark = |row: usize, column: usize| {
        let middle = |place: usize| picture.left + place * picture.block + picture.block / 2;
        pixels[middle(row) * picture.width + middle(column)] == 0
    };
    let blocks = 0..picture.rows().len();
    let rows = blocks
        .clone()
        .map(|row| blocks.clone().map(|column| is_dark(row, column)).collect());
    assert_eq!(rows.collect::<Vec<Vec<bool>>>(), picture.rows());
}
