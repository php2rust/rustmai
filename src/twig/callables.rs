//! The Twig functions and filters of the application
//! (`src/Twig/Runtime/*.php`), of the theme (`TablerExtension`) and of
//! Webpack Encore, as the template compiler sees them. `build.rs` includes
//! this file too.

use twig::TwigCallable;
use twig::node::Attr;
use twig::util::callable_arguments::Parameter;

/// The name of the extension that has these callables.
pub const EXTENSION: &str = "App\\Twig\\Extensions";

/// The functions.
pub fn functions() -> Vec<TwigCallable> {
    [page_functions(), user_functions(), list_functions()].concat()
}

/// The functions of `functions.rs` for the user of the page.
fn user_functions() -> Vec<TwigCallable> {
    vec![
        TwigCallable::function("active_timesheets", None).rust(
            "::kimai_rs::twig::functions::active_timesheets",
            vec![Parameter::required("user")],
        ),
        TwigCallable::function("favorite_timesheets", None).rust(
            "::kimai_rs::twig::functions::favorite_timesheets",
            vec![
                Parameter::required("user"),
                Parameter::with_default("limit", Attr::Int(5)),
            ],
        ),
        TwigCallable::function("user_shortcuts", None).rust(
            "::kimai_rs::twig::functions::user_shortcuts",
            vec![Parameter::required("user")],
        ),
    ]
}

/// The other functions of `functions.rs`.
fn page_functions() -> Vec<TwigCallable> {
    vec![
        TwigCallable::function("config", None).rust(
            "::kimai_rs::twig::functions::config",
            vec![Parameter::required("name")],
        ),
        TwigCallable::function("get_title", None)
            .rust("::kimai_rs::twig::functions::get_title", vec![]),
        TwigCallable::function("trigger", None).rust(
            "::kimai_rs::twig::functions::trigger",
            vec![Parameter::required("eventName")],
        ),
        TwigCallable::function("encore_entry_link_tags", None)
            .rust(
                "::kimai_rs::twig::functions::encore_entry_link_tags",
                vec![Parameter::required("entryName")],
            )
            .safe(&["html"]),
        TwigCallable::function("encore_entry_script_tags", None)
            .rust(
                "::kimai_rs::twig::functions::encore_entry_script_tags",
                vec![Parameter::required("entryName")],
            )
            .safe(&["html"]),
        TwigCallable::function("encore_entry_css_source", None).rust(
            "::kimai_rs::twig::functions::encore_entry_css_source",
            vec![Parameter::required("packageName")],
        ),
        TwigCallable::function("tabler_icon", None)
            .rust(
                "::kimai_rs::twig::functions::tabler_icon",
                icon_parameters(),
            )
            .safe(&["html"]),
        TwigCallable::function("actions", None).rust(
            "::kimai_rs::twig::functions::actions",
            vec![
                Parameter::required("user"),
                Parameter::required("action"),
                Parameter::required("view"),
                Parameter::with_default("payload", Attr::Array(Vec::new())),
            ],
        ),
        TwigCallable::function("theme_event", None)
            .rust(
                "::kimai_rs::twig::functions::theme_event",
                vec![Parameter::required("eventName")],
            )
            .safe(&["html"]),
        TwigCallable::function("javascript_configurations", None).rust(
            "::kimai_rs::twig::functions::javascript_configurations",
            vec![
                Parameter::optional_null("user"),
                Parameter::optional_null("language"),
            ],
        ),
        TwigCallable::function("javascript_translations", None).rust(
            "::kimai_rs::twig::functions::javascript_translations",
            vec![],
        ),
        TwigCallable::function("iso_day_by_name", None).rust(
            "::kimai_rs::twig::functions::iso_day_by_name",
            vec![Parameter::required("weekDay")],
        ),
        TwigCallable::function("icon", None)
            .rust(
                "::kimai_rs::twig::functions::tabler_icon",
                icon_parameters(),
            )
            .safe(&["html"]),
        TwigCallable::function("tabler_menu", None)
            .rust("::kimai_rs::twig::functions::tabler_menu", vec![]),
        TwigCallable::function("tabler_user", None)
            .rust("::kimai_rs::twig::functions::tabler_user", vec![]),
        TwigCallable::function("tabler_notifications", None)
            .rust("::kimai_rs::twig::functions::tabler_notifications", vec![]),
        TwigCallable::function("tabler_unique_id", None).rust(
            "::kimai_rs::twig::functions::tabler_unique_id",
            vec![Parameter::with_default("prefix", Attr::Str(Vec::new()))],
        ),
        TwigCallable::function("tabler_locale", None)
            .rust("::kimai_rs::twig::functions::tabler_locale", vec![]),
        TwigCallable::function("progressbar_color", None).rust(
            "::kimai_rs::twig::functions::progressbar_color",
            vec![
                Parameter::required("percent"),
                Parameter::with_default("reverseColors", Attr::Bool(false)),
            ],
        ),
        TwigCallable::function("render_widget", None)
            .rust(
                "::kimai_rs::twig::functions::render_widget",
                vec![
                    Parameter::required("widget"),
                    Parameter::with_default("options", Attr::Array(Vec::new())),
                ],
            )
            .safe(&["html"]),
        TwigCallable::function("tabler_theme", None)
            .rust("::kimai_rs::twig::functions::tabler_theme", vec![]),
    ]
}

/// The functions of `formats.rs` and `tables.rs`.
fn list_functions() -> Vec<TwigCallable> {
    vec![
        TwigCallable::function("locale_format", None).rust(
            "::kimai_rs::twig::formats::locale_format",
            vec![Parameter::required("name")],
        ),
        TwigCallable::function("create_date", None).rust(
            "::kimai_rs::twig::formats::create_date",
            vec![
                Parameter::required("date"),
                Parameter::optional_null("user"),
            ],
        ),
        TwigCallable::function("date_range", None).rust(
            "::kimai_rs::twig::formats::date_range",
            vec![Parameter::required("begin"), Parameter::required("end")],
        ),
        TwigCallable::function("form_time_presets", None).rust(
            "::kimai_rs::twig::formats::form_time_presets",
            vec![Parameter::required("timezone")],
        ),
        TwigCallable::function("month_names", None).rust(
            "::kimai_rs::twig::formats::month_names",
            vec![Parameter::optional_null("year")],
        ),
        TwigCallable::function("report_date", None).rust(
            "::kimai_rs::twig::formats::build_report_date",
            vec![
                Parameter::required("year"),
                Parameter::with_default("month", Attr::Int(1)),
                Parameter::with_default("day", Attr::Int(1)),
            ],
        ),
        TwigCallable::function("random_color", None).rust(
            "::kimai_rs::twig::functions::random_color",
            vec![Parameter::optional_null("input")],
        ),
        TwigCallable::function("qr_code_data_uri", None).rust(
            "::kimai_rs::twig::functions::qr_code_data_uri",
            vec![Parameter::required("data")],
        ),
        TwigCallable::function("class_name", None).rust(
            "::kimai_rs::twig::functions::class_name",
            vec![Parameter::required("object")],
        ),
        TwigCallable::function("initialize_datatable", None).rust(
            "::kimai_rs::twig::tables::initialize_datatable",
            vec![
                Parameter::required("user"),
                Parameter::required("session"),
                Parameter::required("dataTable"),
                Parameter::required("defaultColumns"),
            ],
        ),
        TwigCallable::function("datatable_column_class", None).rust(
            "::kimai_rs::twig::tables::datatable_column_class",
            vec![
                Parameter::required("dataTable"),
                Parameter::required("column"),
            ],
        ),
        TwigCallable::function("pagination", None)
            .rust(
                "::kimai_rs::twig::tables::pagination",
                vec![
                    Parameter::required("pager"),
                    Parameter::with_default("options", Attr::Array(Vec::new())),
                ],
            )
            .safe(&["html"]),
    ]
}

/// The tests.
pub fn tests() -> Vec<TwigCallable> {
    ["weekend", "today"]
        .into_iter()
        .map(|name| {
            TwigCallable::test(name, None).rust(
                &format!("::kimai_rs::twig::formats::is_{name}"),
                vec![Parameter::required("dateTime")],
            )
        })
        .collect()
}

/// A filter of `formats.rs` that has only the value.
fn format(name: &str) -> TwigCallable {
    TwigCallable::filter(name, None).rust(
        &format!("::kimai_rs::twig::formats::{name}"),
        vec![Parameter::required("value")],
    )
}

/// The filters.
pub fn filters() -> Vec<TwigCallable> {
    let mut filters = vec![
        TwigCallable::filter("icon", None).rust(
            "::kimai_rs::twig::functions::tabler_icon_class",
            icon_parameters(),
        ),
        TwigCallable::filter("tabler_container", None).rust(
            "::kimai_rs::twig::functions::tabler_container",
            vec![Parameter::required("class")],
        ),
        TwigCallable::filter("sanitize_dde", None).rust(
            "::kimai_rs::twig::functions::sanitize_dde",
            vec![Parameter::required("text")],
        ),
        TwigCallable::filter("colorize", None).rust(
            "::kimai_rs::twig::functions::colorize",
            vec![
                Parameter::required("color"),
                Parameter::optional_null("identifier"),
            ],
        ),
        TwigCallable::filter("color", None).rust(
            "::kimai_rs::twig::functions::color_of",
            vec![
                Parameter::required("entity"),
                Parameter::with_default("defaultColor", Attr::Bool(false)),
            ],
        ),
        TwigCallable::filter("font_contrast", None).rust(
            "::kimai_rs::twig::functions::font_contrast",
            vec![Parameter::required("color")],
        ),
        TwigCallable::filter("date_format", None).rust(
            "::kimai_rs::twig::functions::date_format",
            vec![Parameter::required("date"), Parameter::required("format")],
        ),
        TwigCallable::filter("duration", None).rust(
            "::kimai_rs::twig::functions::duration",
            vec![
                Parameter::required("duration"),
                Parameter::with_default("decimal", Attr::Bool(false)),
            ],
        ),
        TwigCallable::filter("docu_link", None).rust(
            "::kimai_rs::twig::functions::docu_link",
            vec![
                Parameter::optional_null("url"),
                Parameter::with_default("medium", Attr::Str(b"app".to_vec())),
            ],
        ),
        TwigCallable::filter("tabler_route", None).rust(
            "::kimai_rs::twig::functions::tabler_route",
            vec![Parameter::required("routeName")],
        ),
        TwigCallable::filter("tabler_icon", None).rust(
            "::kimai_rs::twig::functions::tabler_icon_class",
            icon_parameters(),
        ),
        TwigCallable::filter("tabler_body", None).rust(
            "::kimai_rs::twig::functions::tabler_body",
            vec![Parameter::required("class")],
        ),
        TwigCallable::filter("default_color", None).rust(
            "::kimai_rs::twig::functions::default_color",
            vec![Parameter::optional_null("color")],
        ),
    ];
    filters.extend(format_filters());
    filters
}

/// The filters for dates, amounts and texts.
fn format_filters() -> Vec<TwigCallable> {
    vec![
        format("js_format"),
        format("pattern"),
        format("date_short"),
        format("date_time"),
        // The old name.
        TwigCallable::filter("date_full", None).rust(
            "::kimai_rs::twig::formats::date_time",
            vec![Parameter::required("value")],
        ),
        format("duration_decimal"),
        format("amount"),
        TwigCallable::filter("multiline_indent", None).rust(
            "::kimai_rs::twig::formats::multiline_indent",
            vec![Parameter::required("string"), Parameter::required("indent")],
        ),
        format("time"),
        format("report_date"),
        format("desc2html").safe(&["html"]),
        format("md2html").safe(&["html"]),
        TwigCallable::filter("nl2str", None)
            .rust(
                "::kimai_rs::twig::formats::nl2str",
                vec![Parameter::required("input"), Parameter::required("newline")],
            )
            .pre_escape("html")
            .safe(&["html"]),
        TwigCallable::filter("comment1line", None)
            .rust(
                "::kimai_rs::twig::formats::comment1line",
                vec![
                    Parameter::required("content"),
                    Parameter::with_default("fullLength", Attr::Bool(true)),
                ],
            )
            .pre_escape("html")
            .safe(&["html"]),
        TwigCallable::filter("comment2html", None)
            .rust(
                "::kimai_rs::twig::formats::comment2html",
                vec![
                    Parameter::required("content"),
                    Parameter::with_default("fullLength", Attr::Bool(true)),
                ],
            )
            .safe(&["html"]),
        format("chart_duration"),
        format("chart_money"),
        TwigCallable::filter("date_weekday", None)
            .rust(
                "::kimai_rs::twig::formats::date_weekday",
                vec![
                    Parameter::required("date"),
                    Parameter::with_default("spacer", Attr::Str(" ".into())),
                ],
            )
            .safe(&["html"]),
        TwigCallable::filter("day_name", None).rust(
            "::kimai_rs::twig::formats::day_name",
            vec![
                Parameter::required("dateTime"),
                Parameter::with_default("short", Attr::Bool(false)),
            ],
        ),
        TwigCallable::filter("month_name", None).rust(
            "::kimai_rs::twig::formats::month_name",
            vec![
                Parameter::required("dateTime"),
                Parameter::with_default("withYear", Attr::Bool(false)),
            ],
        ),
        TwigCallable::filter("money", None).rust(
            "::kimai_rs::twig::formats::money",
            vec![
                Parameter::required("amount"),
                Parameter::optional_null("currency"),
                Parameter::with_default("withCurrency", Attr::Bool(true)),
            ],
        ),
    ]
}

/// `string $name, bool $withIconClass = false, ?string $default = null`.
fn icon_parameters() -> Vec<Parameter> {
    vec![
        Parameter::required("name"),
        Parameter::with_default("withIconClass", Attr::Bool(false)),
        Parameter::optional_null("default"),
    ]
}
