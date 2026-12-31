//! The codes of an authenticator app (`src/security/two_factor/totp.rs`),
//! with what Kimai accepts (`tests/recorded/record_totp.php`).

use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use kimai_rs::security::two_factor::totp::{
    check_code, generate_secret, is_valid_at, provisioning_uri,
};
use rstest::rstest;
use serde_json::{Value as Json, json};
use totp_rs::{Builder, Secret};

static TOTP: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("recorded/totp.json")).unwrap());

#[rstest]
#[case::now("now")]
#[case::with_spaces("with spaces")]
#[case::no_break_space("a no-break space")]
#[case::one_period_before("one period before")]
#[case::one_period_after("one period after")]
#[case::two_periods_before("two periods before")]
#[case::two_periods_after("two periods after")]
#[case::before_first_second("the period before, first second")]
#[case::before_last_second("the period before, last second")]
#[case::after_first_second("the period after, first second")]
#[case::after_last_second("the period after, last second")]
#[case::small_secret("a small secret")]
#[case::secret_with_padding("a secret with padding")]
#[case::too_short("too short")]
#[case::too_long("too long")]
#[case::no_digits("no digits")]
#[case::nothing("nothing")]
#[case::only_spaces("only spaces")]
#[case::not_base32("not Base32")]
fn a_code_is_valid_when_kimai_accepts_it(#[case] name: &str) {
    let recorded = &TOTP["codes"][name];
    let text = |name: &str| recorded[name].as_str().unwrap();
    let answer = is_valid_at(
        text("secret"),
        text("code"),
        recorded["time"].as_i64().unwrap(),
    );
    let (key, answer) = match answer {
        Ok(is_valid) => ("valid", json!(is_valid)),
        Err(error) => ("error", json!(error.message.to_string_lossy())),
    };
    assert_eq!(recorded[key], answer);
}

#[rstest]
#[case::plain(0)]
#[case::accents(1)]
#[case::mail_address(2)]
#[case::punctuation(3)]
fn the_app_reads_the_address_of_kimai(#[case] index: usize) {
    let recorded = &TOTP["addresses"][index];
    let secret = TOTP["secret"].as_str().unwrap();
    let address = provisioning_uri(recorded["user"].as_str().unwrap(), secret);
    assert_eq!(recorded["address"], address);
}

#[test]
fn a_user_can_send_a_code_one_time() {
    let secret = generate_secret().unwrap();
    let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let app = Builder::new().with_secret(Secret::try_from_base32(&secret).unwrap());
    let code = app
        .build_noncompliant()
        .generate(time.as_secs())
        .to_string();
    let data = tempfile::tempdir().unwrap();
    let send = |user: &str, code: &str| check_code(data.path(), user, &secret, code).unwrap();
    let with_a_space = format!("{} {}", &code[..3], &code[3..]);
    let answers = [
        send("first", &code),
        send("first", &with_a_space),
        send("second", &code),
    ];
    assert_eq!(answers, [true, false, true]);
}
