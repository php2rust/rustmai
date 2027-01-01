//! `Service/PdfExporter.php`, `Service/TimesheetViewBuilder.php`: the
//! timesheet as a PDF.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kimai_rs::date_time_factory::modify;
use kimai_rs::error::throwable;
use kimai_rs::format::date_formatter;
use kimai_rs::pdf::{self, Margins, Options, Space};
use kimai_rs::services::Services;
use kimai_rs::theme::Theme;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::twig::{Client, Page};
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::numeric::round;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_http_kernel::exception::Throwable;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::domain::azv::AzvBalance;
use crate::domain::day::DayResult;
use crate::domain::names::{PdfOption, RoundingMode};
use crate::domain::pdf_options::PdfOptions;
use crate::domain::period::Period;
use crate::domain::rounding::Rounding;
use crate::domain::rules::Ruleset;
use crate::domain::sums::{PeriodSums, owns_weekly};
use crate::domain::units::{hm, hours, key, money, number, percent};
use crate::domain::week::{FreeDay, WeekResult};
use crate::film::{Account, Drafts, Film};
use crate::model::{Engagement, Signature};
use crate::views::shown_days;

const TEMPLATE: &str = "@Drehzettel/pdf/timesheet.html.twig";
/// The format of a day in the name of a file.
const FILE_DAY: &str = "Ymd";
/// The largest picture of a signature, in millimetres.
const SIGNATURE: [f64; 2] = [60.0, 14.0];
const SEPARATOR: &str = " \u{b7} ";

const TEXTS: [&str; 20] = [
    "title",
    "period",
    "name",
    "project",
    "role",
    "date",
    "begin",
    "end",
    "break",
    "work",
    "night",
    "under",
    "catering",
    "day_type",
    "pay",
    "notes",
    "production",
    "crew",
    "total",
    "week",
];

/// `PdfDocument`.
pub(crate) struct Sheet {
    pub(crate) name: String,
    pub(crate) content: Vec<u8>,
}

/// The language of a sheet.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Language {
    German,
    English,
}

/// `Labels`: the texts of the plugin in a language.
pub(crate) fn label(locale: &str, name: &str, values: &PhpArray) -> Result<String, Thrown> {
    let name = format!("drehzettel.{name}");
    let translator = RequestTranslator::new(locale.to_owned());
    let text = translator.trans(Some(name.as_bytes()), values, None, None)?;
    Ok(text.to_string_lossy().into_owned())
}

/// What the parts of the sheet need.
struct Builder<'a> {
    engagement: &'a Engagement,
    period: &'a Period,
    rules: Ruleset,
    options: &'a PdfOptions,
    language: Language,
    shows_pay: bool,
}

fn percent_text(basis_points: i64, language: Language) -> String {
    let text = format!("{:.2}", percent(basis_points));
    let text = text.trim_end_matches('0').trim_end_matches('.');
    let text = match language {
        Language::German => text.replace('.', ","),
        Language::English => text.to_owned(),
    };
    format!("{text}%")
}

/// `signatureSize($dataUri)`.
fn signature_size(signature: &Signature) -> Value {
    let size = STANDARD
        .decode(&signature.data)
        .ok()
        .and_then(|bytes| imagesize::blob_size(&bytes).ok())
        .filter(|size| size.width > 0 && size.height > 0);
    let Some(size) = size else {
        return Value::Null;
    };
    let side = |pixels: usize| f64::from(u32::try_from(pixels).unwrap_or(u32::MAX));
    let (width, height) = (side(size.width), side(size.height));
    let scale = (SIGNATURE[0] / width).min(SIGNATURE[1] / height);
    php_array![
        "width" => round(width * scale, 2),
        "height" => round(height * scale, 2),
    ]
    .into()
}

impl Builder<'_> {
    const fn locale(&self) -> &'static str {
        match self.language {
            Language::German => "de",
            Language::English => "en",
        }
    }

    fn text(&self, name: &str, values: &PhpArray) -> Result<String, Thrown> {
        label(self.locale(), name, values)
    }

    fn plain(&self, name: &str) -> Result<String, Thrown> {
        self.text(name, &PhpArray::new())
    }

    fn money(&self, cents: i64) -> Result<String, Thrown> {
        money(cents, self.locale(), &self.engagement.project.currency)
    }

    /// The money, if the sheet shows the pay.
    fn pay(&self, cents: Option<i64>) -> Result<String, Thrown> {
        let cents = cents.filter(|_| self.shows_pay);
        let text = cents.map(|cents| self.money(cents)).transpose()?;
        Ok(text.unwrap_or_default())
    }

    /// `dateLabel($date, $locale)`.
    fn day(&self, date: &DateTimeImmutable) -> Result<String, Thrown> {
        let pattern = match self.language {
            Language::German => "EEEE, d. MMMM y",
            Language::English => "EEEE, d MMMM y",
        };
        let zone = date.get_timezone().get_name();
        let formatter = date_formatter(self.locale(), &zone, pattern)?;
        let text = formatter.format_datetime(date);
        text.map_err(|error| Thrown::new("IntlException", error.to_string(), 0))
    }

    fn short_day(&self, date: &DateTimeImmutable) -> String {
        date.format(match self.language {
            Language::German => "d.m.Y",
            Language::English => "j M Y",
        })
    }

    /// `azvLine($azv, $locale)`.
    fn azv_line(&self, azv: &AzvBalance) -> Result<Option<String>, Thrown> {
        if !azv.is_eligible {
            return Ok(None);
        }
        let (name, days) = match azv.taken_days {
            0 => ("azv.pdf_line", azv.days()),
            taken => ("azv.pdf_line_taken", taken),
        };
        let values = php_array![
            "%date%" => self.short_day(&azv.until),
            "%hours%" => hm(azv.minutes()),
            "%shooting%" => azv.shooting_days,
            "%days%" => self.text("azv.days", &php_array!["%count%" => days])?,
            "%left%" => hm(azv.remaining()),
        ];
        self.text(name, &values).map(Some)
    }

    /// `accountLine($account, $locale, $showPay)`.
    fn account_line(&self, account: &Account) -> Result<String, Thrown> {
        let value = match account.cents.filter(|_| self.shows_pay) {
            Some(cents) => format!(" = {}", self.money(cents)?),
            None => String::new(),
        };
        let values = php_array![
            "%date%" => self.short_day(&account.until),
            "%balance%" => format!("{}{value}", hours(account.minutes)),
        ];
        let line = self.text("account.pdf_line", &values)?;
        Ok(format!("{line} {}", self.plain("account.included")?))
    }

    /// `dates($shown, $period, $options)`.
    fn days(&self, shown: Vec<DateTimeImmutable>) -> Result<Vec<DateTimeImmutable>, Thrown> {
        let [first, ..] = shown.as_slice() else {
            return Ok(shown);
        };
        if !self.options.has(PdfOption::AllWeekdays) {
            return Ok(shown);
        }
        let monday = modify(first, "monday this week")?;
        let mut days = Vec::new();
        for offset in 0..7 {
            let date = modify(&monday, &format!("+{offset} days"))?;
            if self.period.contains(&date) {
                days.push(date);
            }
        }
        Ok(days)
    }

    /// `row($day, $rules, $locale, $showPay)`.
    fn row(&self, day: &DayResult) -> Result<PhpArray, Thrown> {
        let input = &day.input;
        let numbered = |name: &str, number: i64| {
            self.text(&format!("{name}.label"), &php_array!["%number%" => number])
        };
        let shooting_day = input.shooting_day.map(|day| numbered("shooting_day", day));
        let day_number = day.shows_number().then_some(day.number);
        let day_number = day_number.map(|number| numbered("production_day", number));
        let has_extra_pay = self.shows_pay && input.extra_pay_cents > 0;
        let extra_pay = has_extra_pay.then(|| {
            let amount = self.money(input.extra_pay_cents)?;
            self.text("pdf.extra_pay", &php_array!["%amount%" => amount])
        });
        let catering = if input.has_catering {
            "pdf.yes"
        } else {
            "pdf.no"
        };
        let tiers = day
            .daily_shares
            .iter()
            .map(|share| hours(share.minutes).into());
        Ok(php_array![
            "empty" => false,
            "key" => key(&input.begin),
            "date" => self.day(&input.begin)?,
            "shooting_day" => shooting_day.transpose()?.unwrap_or_default(),
            "day_number" => day_number.transpose()?.unwrap_or_default(),
            "begin" => input.begin.format("H:i"),
            "end" => input.end.format("H:i"),
            "break" => hm(day.break_minutes),
            "work" => hours(day.work),
            "tiers" => PhpArray::list(tiers),
            "night" => hours(day.night),
            "under" => hours(day.under),
            "catering" => self.plain(catering)?,
            "day_type" => self.plain(&format!("day_type.{}", input.kind.name()))?,
            "pay" => self.pay(day.amount_cents)?,
            "extra_pay" => extra_pay.transpose()?.unwrap_or_default(),
        ])
    }

    /// `emptyRow($date, $azvDay, $locale, $showPay)`.
    fn empty_row(
        &self,
        date: &DateTimeImmutable,
        free_day: Option<&FreeDay>,
    ) -> Result<PhpArray, Thrown> {
        let name = free_day.map(|_| self.plain("azv.day")).transpose()?;
        Ok(php_array![
            "empty" => true,
            "key" => key(date),
            "date" => self.day(date)?,
            "azv_day" => name.unwrap_or_default(),
            "pay" => self.pay(free_day.map(|day| day.cents))?,
        ])
    }

    /// `formatSums($sums, $locale, $showPay)`.
    fn sums(&self, sums: &PeriodSums) -> Result<PhpArray, Thrown> {
        let tiers = sums.tiers.iter().map(|minutes| hours(*minutes).into());
        Ok(php_array![
            "work" => hours(sums.work),
            "tiers" => PhpArray::list(tiers),
            "night" => hours(sums.night),
            "under" => hours(sums.under),
            "catering" => format!("{}x", sums.catering),
            "pay" => self.pay(Some(sums.cents))?,
        ])
    }

    /// `weeklyLine($week, $rules, $locale)`.
    fn weekly_line(&self, week: &WeekResult) -> Result<Option<String>, Thrown> {
        if self.rules.weekly_tiers.is_empty() {
            return Ok(None);
        }
        let mut parts = Vec::new();
        for (slot, tier) in self.rules.weekly_tiers.iter().enumerate() {
            let share = week.weekly_shares.get(slot);
            let values = php_array![
                "%time%" => hours(share.map_or(0, |share| share.minutes)),
                "%percent%" => percent_text(tier.basis_points, self.language),
            ];
            parts.push(self.text("pdf.weekly_part", &values)?);
        }
        let values = php_array!["%parts%" => parts.join(", ")];
        self.text("pdf.weekly_overtime", &values).map(Some)
    }

    /// The line below the days of a week.
    fn week_line(&self, week: &WeekResult, sums: &PeriodSums) -> Result<Value, Thrown> {
        let owns = owns_weekly(week, self.period);
        let shows_overtime = self.options.has(PdfOption::WeeklyOvertime);
        let mut parts = Vec::new();
        if owns && shows_overtime {
            parts.extend(self.weekly_line(week)?);
        }
        if (self.shows_pay || shows_overtime) && sums.short > 0 {
            let values = php_array!["%time%" => hm(sums.short)];
            parts.push(self.text("week.short_counted", &values)?);
        }
        if owns && self.shows_pay && week.fill != 0 {
            let values = php_array![
                "%time%" => hm(week.fill),
                "%amount%" => self.money(week.fill_cents)?,
            ];
            parts.push(self.text("week.filled", &values)?);
        }
        Ok(if parts.is_empty() {
            Value::Null
        } else {
            parts.join(SEPARATOR).into()
        })
    }

    /// `weekBlock()`.
    fn week(&self, week: &WeekResult, shown: Vec<DateTimeImmutable>) -> Result<PhpArray, Thrown> {
        let days = week.days_in(self.period);
        let free_days = week.free_days_in(self.period);
        let mut rows = Vec::new();
        for date in self.days(shown)? {
            let name = key(&date);
            let mut worked = days.iter().rev();
            let row = match worked.find(|day| key(&day.input.begin) == name) {
                Some(day) => self.row(day)?,
                None => {
                    let mut free_days = free_days.iter();
                    let free_day = free_days.find(|day| key(&day.date) == name);
                    self.empty_row(&date, free_day.copied())?
                }
            };
            rows.push(Value::from(row));
        }
        let sums = PeriodSums::of_week(week, self.period, &self.rules);
        Ok(php_array![
            "rows" => PhpArray::list(rows),
            "weekly" => self.week_line(week, &sums)?,
            "sums" => self.sums(&sums)?,
        ])
    }

    /// `columns($rules, $options, $showPay)`.
    fn columns(&self) -> PhpArray {
        let has = |option| self.options.has(option);
        let tiers = self
            .rules
            .daily_tiers
            .iter()
            .filter(|_| has(PdfOption::Tiers));
        let tiers = tiers.map(|tier| {
            let percent = percent_text(tier.basis_points, Language::English);
            Value::from(format!("+ {percent}"))
        });
        php_array![
            "break" => has(PdfOption::Break),
            "tiers" => PhpArray::list(tiers),
            "night" => has(PdfOption::Night),
            "under" => has(PdfOption::Under),
            "catering" => has(PdfOption::Catering),
            "day_type" => has(PdfOption::DayType),
            "pay" => self.shows_pay,
            "night_percent" => percent_text(self.rules.night.basis_points, Language::English),
        ]
    }

    /// `notes($weeks, $period, $locale)`.
    fn notes(&self, weeks: &[WeekResult]) -> Result<PhpArray, Thrown> {
        let mut notes = Vec::new();
        for day in weeks.iter().flat_map(|week| week.days_in(self.period)) {
            let note = day.input.note.as_deref().unwrap_or_default().trim();
            if !note.is_empty() {
                let date = self.day(&day.input.begin)?;
                notes.push(Value::from(php_array!["date" => date, "text" => note]));
            }
        }
        Ok(PhpArray::list(notes))
    }

    /// `roundingLabel($unit, $mode, $locale)`.
    fn rounding(&self, rounding: Rounding) -> Result<String, Thrown> {
        if rounding.unit == 1 {
            return self.plain("rounding.exact");
        }
        let mode = RoundingMode::name(rounding.mode);
        let values = php_array![
            "%unit%" => self.plain(&format!("rounding.unit.{}", rounding.unit))?,
            "%mode%" => self.plain(&format!("rounding.mode.{mode}"))?,
        ];
        self.text("rounding.rule", &values)
    }

    /// `roundingNote($rules, $locale)`.
    fn rounding_note(&self) -> Result<String, Thrown> {
        let values = php_array![
            "%work%" => self.rounding(self.rules.work_rounding)?,
            "%surcharge%" => self.rounding(self.rules.surcharge_rounding)?,
        ];
        self.text("pdf.rounding", &values)
    }

    /// `texts($locale, $name, $project, $role)`.
    fn texts(&self) -> Result<PhpArray, Thrown> {
        let mut texts = PhpArray::new();
        for name in TEXTS {
            texts.insert(name, self.plain(&format!("pdf.{name}"))?.into());
        }
        for (name, value) in [
            ("name_line", self.engagement.user.display_name()),
            ("project_line", &self.engagement.project.name),
            ("role_line", &self.engagement.role),
        ] {
            let values = php_array!["%value%" => value];
            texts.insert(name, self.text(&format!("pdf.{name}"), &values)?.into());
        }
        Ok(texts)
    }

    /// `periodLabel($from, $to, $locale)`.
    fn period_label(
        &self,
        from: &DateTimeImmutable,
        to: &DateTimeImmutable,
    ) -> Result<String, Thrown> {
        let prefix = match self.language {
            Language::German => "KW",
            Language::English => "CW",
        };
        let (first, last) = (number(from, "W"), number(to, "W"));
        let weeks = if first == last {
            format!("{prefix} {first}")
        } else {
            format!("{prefix} {first}-{last}")
        };
        Ok(format!("{} - {} / {weeks}", self.day(from)?, self.day(to)?))
    }
}

/// The text of a template outside of a page.
pub(crate) fn render(
    services: &Services,
    template: &str,
    values: PhpArray,
    locale: &str,
) -> Result<String, Throwable> {
    let page = Page {
        theme: Theme::new(locale, "auto"),
        locale: locale.to_owned(),
        route: None,
        user: None,
        client: Client::Browser,
        format_locale: None,
        is_embedded: false,
        query: PhpArray::new(),
    };
    let text = services.renderer.render(template, values, page);
    let text = text.map_err(throwable)?;
    Ok(String::from_utf8_lossy(&text).into_owned())
}

/// `filename()`: the last name, the project and the days.
fn file_name(engagement: &Engagement, from: &DateTimeImmutable, to: &DateTimeImmutable) -> String {
    let name = engagement.user.display_name();
    let last_name = match name.split_once(',') {
        Some((last_name, _)) => last_name.trim(),
        None => name.split_whitespace().next_back().unwrap_or_default(),
    };
    let (from, to) = (from.format(FILE_DAY), to.format(FILE_DAY));
    let (last_name, project) = (slug(last_name), slug(&engagement.project.name));
    format!("Timesheet_{last_name}_{project}_{from}-{to}.pdf")
}

/// `slug($text)`.
fn slug(text: &str) -> String {
    let mut plain = String::new();
    for letter in text.chars() {
        match letter {
            'ä' => plain.push_str("ae"),
            'ö' => plain.push_str("oe"),
            'ü' => plain.push_str("ue"),
            'Ä' => plain.push_str("Ae"),
            'Ö' => plain.push_str("Oe"),
            'Ü' => plain.push_str("Ue"),
            'ß' => plain.push_str("ss"),
            letter => plain.push(letter),
        }
    }
    let words = plain.split(|letter: char| !letter.is_ascii_alphanumeric());
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    if words.is_empty() {
        "x".to_owned()
    } else {
        words.join("-")
    }
}

impl Film<'_> {
    /// `view($engagement, $period, $options, $locale)`, with the first and the
    /// last day.
    fn sheet_values(
        &self,
        engagement: &Engagement,
        period: &Period,
        options: &PdfOptions,
        locale: &str,
    ) -> Result<(PhpArray, [DateTimeImmutable; 2]), Thrown> {
        let builder = Builder {
            engagement,
            period,
            rules: engagement.ruleset()?,
            options,
            language: if locale == "de" {
                Language::German
            } else {
                Language::English
            },
            shows_pay: engagement.has_pay() && options.has(PdfOption::Pay),
        };
        let end = period.end()?;
        let weeks = self.weeks(engagement, (&period.from, &end))?;
        let (mut blocks, mut first, mut last) = (Vec::new(), None, None);
        for week in &weeks {
            let days = shown_days(week, period)?;
            if days.is_empty() {
                continue;
            }
            first = first.or_else(|| days.first().cloned());
            last = days.last().cloned();
            blocks.push(Value::from(builder.week(week, days)?));
        }
        let from = first.unwrap_or_else(|| period.from.clone());
        let to = last.unwrap_or_else(|| period.to.clone());

        let has_total = blocks.len() > 1;
        let sums = has_total.then(|| PeriodSums::of_weeks(&weeks, period, &builder.rules));
        let total = sums.map(|sums| builder.sums(&sums)).transpose()?;
        let notes = options.has(PdfOption::Notes).then(|| builder.notes(&weeks));
        let rounding = options.has(PdfOption::RoundingNote);
        let rounding = rounding.then(|| builder.rounding_note()).transpose()?;
        let signature = if options.has(PdfOption::SignatureImage) {
            self.store.signature(engagement.user.id())?
        } else {
            None
        };
        let image = signature.as_ref().map(|signature| signature.data_uri());
        let account = self.account(engagement, &end, None)?;
        let account = account.map(|account| builder.account_line(&account));
        let azv = self.azv(engagement, &end, &Drafts::new())?;
        let or_null = |text: Option<String>| text.map_or(Value::Null, Value::from);
        let values = php_array![
            "locale" => builder.locale(),
            "t" => builder.texts()?,
            "period" => builder.period_label(&from, &to)?,
            "columns" => builder.columns(),
            "weeks" => PhpArray::list(blocks),
            "total" => total.map_or(Value::Null, Value::from),
            "notes" => notes.transpose()?.unwrap_or_default(),
            "rounding" => or_null(rounding),
            "signature_lines" => options.has(PdfOption::SignatureLines),
            "signature_image" => or_null(image),
            "signature_size" => signature.as_ref().map_or(Value::Null, signature_size),
            "azv" => or_null(builder.azv_line(&azv)?),
            "account" => or_null(account.transpose()?),
        ];
        Ok((values, [from, to]))
    }

    /// `export($engagement, $period, $options, $locale)`. Without a locale, the
    /// sheet has the language of the user of the engagement.
    pub(crate) fn sheet(
        &self,
        services: &Services,
        engagement: &Engagement,
        period: &Period,
        options: &PdfOptions,
        locale: Option<&str>,
    ) -> Result<Sheet, Throwable> {
        let locale = locale.unwrap_or_else(|| engagement.user.language());
        let (values, [from, to]) = self
            .sheet_values(engagement, period, options, locale)
            .map_err(throwable)?;
        let html = render(services, TEMPLATE, php_array!["v" => values], locale)?;
        let options = Options {
            format: "A4".to_owned(),
            is_landscape: true,
            margins: Margins {
                top: 12.0,
                bottom: 12.0,
                side: 14.0,
                ..Margins::default()
            },
            space: Space::Fixed,
        };
        Ok(Sheet {
            name: file_name(engagement, &from, &to),
            content: pdf::convert(&html, &options).map_err(throwable)?,
        })
    }
}
