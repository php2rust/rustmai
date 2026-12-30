//! `src/Configuration/LocaleService.php`.

use kimai_rs::locales;
use rstest::rstest;

use crate::RECORDED;

#[rstest]
fn nearest_translation(
    #[values(
        "en",
        "en_GB",
        "en_US",
        "de",
        "de_AT",
        "de_LI",
        "de_CH",
        "de_XX",
        "zh_Hant_TW",
        "zh_Hant_HK",
        "zh_Hans",
        "zh_CN",
        "zh",
        "pt",
        "pt_PT",
        "pt_BR",
        "nb",
        "nb_NO",
        "no",
        "nn_NO",
        "xx",
        "xx_YY",
        "fr_CA",
        "sr_Latn",
        "",
        "EN"
    )]
    locale: &str,
) {
    let nearest = locales::nearest_translation(locale);
    assert_eq!(RECORDED["nearest"][locale], nearest);
}
