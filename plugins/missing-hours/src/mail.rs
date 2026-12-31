//! `Service/MissingHoursNotifier.php`: the mails to the supervisors and to the
//! users.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use kimai_rs::doctrine::mapping::USER;
use kimai_rs::locales;
use kimai_rs::mail::{exception, invalid};
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use kimai_rs::user::language_of;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::intl_format::IntlDateFormatter;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_mime::Email;
use symfony_mime::part::Body;
use symfony_routing::url_generator::ReferenceType;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::controller::NAME;
use crate::period::Period;
use crate::row::{Row, hours};

/// A mail with what the dry-run shows of it.
pub(crate) struct Mail {
    pub(crate) message: Email,
    pub(crate) locale: String,
    pub(crate) to: Vec<String>,
    pub(crate) subject: String,
    pub(crate) text: String,
}

/// `hours($seconds)`: always with two places.
fn amount(seconds: i64) -> String {
    // PHP writes no sign before a zero.
    format!("{:.2}", hours(seconds) + 0.0)
}

/// The texts of a mail in one language.
struct Texts<'a> {
    services: &'a Services,
    locale: &'a str,
    translator: RequestTranslator,
}

impl<'a> Texts<'a> {
    fn new(services: &'a Services, locale: &'a str) -> Self {
        Self {
            services,
            locale,
            translator: RequestTranslator::new(locale.to_owned()),
        }
    }

    /// The text `missing_hours.NAME`.
    fn get(&self, name: &str, values: &PhpArray) -> Result<String, Thrown> {
        let key = format!("missing_hours.{name}");
        let text = self
            .translator
            .trans(Some(key.as_bytes()), values, Some("email"), None)?;
        Ok(text.to_string_lossy().into_owned())
    }

    fn date(&self, date: &DateTimeImmutable) -> Result<String, Thrown> {
        let error = |text: String| Thrown::new("IntlException", text, 0);
        let formatter = IntlDateFormatter::new(
            Some(self.locale),
            IntlDateFormatter::MEDIUM,
            IntlDateFormatter::NONE,
            Some(&date.get_timezone().get_name()),
            None,
            None,
        );
        let formatter = formatter.map_err(|failure| error(failure.to_string()))?;
        let text = formatter.format_datetime(date);
        text.map_err(|failure| error(failure.to_string()))
    }

    fn dates(&self, period: &Period) -> Result<PhpArray, Thrown> {
        Ok(php_array![
            "%from%" => self.date(&period.from)?,
            "%to%" => self.date(&period.to)?,
        ])
    }

    /// The address of a page as the value of a text.
    fn link(&self, route: &str, mut parameters: PhpArray) -> Result<PhpArray, Thrown> {
        parameters.insert("_locale", self.locale.into());
        let kind = ReferenceType::AbsoluteUrl;
        let url = self
            .services
            .router
            .generate(route.as_bytes(), parameters, kind);
        Ok(php_array!["%url%" => Value::String(url.map_err(exception)?)])
    }

    fn mail(&self, to: &[String], subject: String, lines: &[String]) -> Result<Mail, Thrown> {
        let text = lines.join("\n");
        let mut message = Email::new(None, None);
        let body = Some(Body::String(text.clone().into_bytes()));
        message
            .to(to.iter().map(String::as_str))
            .and_then(|message| message.subject(&subject))
            .and_then(|message| message.text(body, "utf-8"))
            .map_err(invalid)?;
        Ok(Mail {
            message,
            locale: self.locale.to_owned(),
            to: to.to_vec(),
            subject,
            text,
        })
    }
}

/// `localeForAddress($address)`.
fn locale_of(database: &RequestDatabase, address: &str) -> Result<String, Thrown> {
    let users = database.manager()?.get_repository(USER)?;
    let user = run_now(users.find_one_by(&php_array!["email" => address], None))?;
    user.as_ref()
        .map_or_else(|| Ok(locales::DEFAULT.to_owned()), locale_of_user)
}

/// `buildSummaries($rows, $period, $supervisors)`: one mail for each language.
pub(crate) fn summaries(
    services: &Services,
    rows: &[Row],
    period: &Period,
    supervisors: &[String],
) -> Result<Vec<Mail>, Thrown> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for address in supervisors {
        let locale = locale_of(&services.database, address)?;
        match groups.iter_mut().find(|(known, _)| *known == locale) {
            Some((_, addresses)) => addresses.push(address.clone()),
            None => groups.push((locale, vec![address.clone()])),
        }
    }
    let summary = |(locale, addresses): (String, Vec<String>)| {
        summary(&Texts::new(services, &locale), rows, period, &addresses)
    };
    groups.into_iter().map(summary).collect()
}

/// `buildSummary($rows, $period, $supervisors, $locale)`.
fn summary(
    texts: &Texts<'_>,
    rows: &[Row],
    period: &Period,
    supervisors: &[String],
) -> Result<Mail, Thrown> {
    let (none, blank) = (PhpArray::new(), String::new);
    let dates = texts.dates(period)?;
    let mut lines = vec![
        texts.get("summary.heading", &dates)?,
        blank(),
        texts.get("summary.intro", &none)?,
        blank(),
    ];
    for row in rows {
        let email = match &row.email {
            Some(email) => email.clone(),
            None => texts.get("summary.no_email", &none)?,
        };
        let values = php_array![
            "%name%" => row.name.as_str(),
            "%email%" => email,
            "%expected%" => amount(row.expected),
            "%actual%" => amount(row.actual),
            "%difference%" => amount(row.difference()),
        ];
        lines.push(texts.get("summary.line", &values)?);
    }
    let [from, to] = period.days();
    let link = texts.link(NAME, php_array!["from" => from, "to" => to])?;
    lines.extend([blank(), texts.get("summary.report_link", &link)?]);
    let subject = texts.get("summary.subject", &dates)?;
    texts.mail(supervisors, subject, &lines)
}

/// `buildReminder($row, $period, $supervisors)`: nothing for a user without an
/// address. The supervisors get a blind copy.
pub(crate) fn reminder(
    services: &Services,
    row: &Row,
    period: &Period,
    supervisors: &[String],
) -> Result<Option<Mail>, Thrown> {
    let Some(address) = row.email.clone().filter(|address| !address.is_empty()) else {
        return Ok(None);
    };
    let locale = locale_of_user(&row.user)?;
    let texts = Texts::new(services, &locale);
    let (none, blank) = (PhpArray::new(), String::new);
    let hours = |seconds| php_array!["%hours%" => amount(seconds)];
    let lines = [
        texts.get(
            "reminder.greeting",
            &php_array!["%name%" => row.name.as_str()],
        )?,
        blank(),
        texts.get("reminder.intro", &texts.dates(period)?)?,
        blank(),
        texts.get("reminder.expected", &hours(row.expected))?,
        texts.get("reminder.actual", &hours(row.actual))?,
        texts.get("reminder.difference", &hours(row.difference()))?,
        blank(),
        texts.get("reminder.action", &none)?,
        texts.get("reminder.contact", &none)?,
        blank(),
        texts.get("reminder.thanks", &none)?,
        blank(),
        texts.get("reminder.link", &texts.link("timesheet", PhpArray::new())?)?,
    ];
    let subject = texts.get("reminder.subject", &none)?;
    let mut mail = texts.mail(&[address], subject, &lines)?;
    if !supervisors.is_empty() {
        let copies = supervisors.iter().map(String::as_str);
        mail.message.bcc(copies).map_err(invalid)?;
    }
    Ok(Some(mail))
}

/// `localeForUser($user)`.
fn locale_of_user(user: &Object) -> Result<String, Thrown> {
    let language = language_of(user)?;
    Ok(text(&language.into())
        .filter(|language| !language.is_empty())
        .unwrap_or_else(|| locales::DEFAULT.to_owned()))
}
