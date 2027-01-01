//! `ParamFetcher` of `FOSRestBundle`: the parameters of a request, with the
//! rules of `#[Rest\QueryParam]` and `#[Rest\RequestParam]`.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};

/// `BaseApiController::DATE_FORMAT_PHP`.
pub const DATE_FORMAT: &str = "Y-m-d\\TH:i:s";

/// The values that a parameter can have. An empty text breaks no rule.
#[derive(Debug, Clone, Copy)]
pub enum Rule {
    /// Each text.
    Any,
    /// `\d+`, which has the digits of all scripts.
    Digits,
    /// `\d+`, or this word.
    DigitsOr(&'static str),
    /// One of these words.
    OneOf(&'static [&'static str]),
    /// `new DateTime(format: 'Y-m-d\TH:i:s')`.
    DateTime,
    /// The same, or `Y-m-d`.
    DateOrDateTime,
    /// `new DateTime(format: 'Y-m-d')`.
    Date,
    /// `\d{4}-\d{2}-\d{2}`.
    Day,
}

impl Rule {
    /// If a text breaks no rule.
    pub fn accepts(self, text: &str) -> bool {
        // `$` of a regular expression also matches before a last line break.
        let line = text.strip_suffix('\n').unwrap_or(text);
        let is_number = || !line.is_empty() && line.chars().all(char::is_numeric);
        match self {
            _ if text.is_empty() => true,
            Self::Any => true,
            Self::Digits => is_number(),
            Self::DigitsOr(word) => line == word || is_number(),
            Self::OneOf(words) => words.contains(&line),
            Self::Day => {
                let parts = line.split('-').map(|part| {
                    let is_number = part.chars().all(char::is_numeric);
                    is_number.then(|| part.chars().count())
                });
                parts.eq([Some(4), Some(2), Some(2)])
            }
            Self::Date => is_date(text, "Y-m-d"),
            Self::DateTime => is_date(text, DATE_FORMAT),
            Self::DateOrDateTime => is_date(text, DATE_FORMAT) || is_date(text, "Y-m-d"),
        }
    }
}

fn is_date(text: &str, format: &str) -> bool {
    DateTimeImmutable::create_from_format_with_errors(format, text, None)
        .is_ok_and(|(_, errors)| errors.warning_count == 0)
}

/// The parameters of one request.
pub struct Parameters(PhpArray);

impl Parameters {
    /// The parameters of the address (`QueryParam`).
    pub fn of_query(request: &RequestHandle) -> Self {
        Self(request.with(|request| request.query().all().clone()))
    }

    /// The parameters of the body (`RequestParam`).
    pub fn of_body(request: &RequestHandle) -> Self {
        Self(request.with(|request| request.request().all().clone()))
    }

    /// If the request has a value for the parameter.
    pub fn has(&self, name: &str) -> bool {
        let value = self.0.get(&Key::from(name));
        value.is_some_and(|value| !value.is_null())
    }

    /// The text of a parameter. An empty text is also a text.
    ///
    /// # Errors
    ///
    /// The value breaks the rule.
    pub fn text(&self, name: &str, rule: Rule) -> Result<Option<String>, Throwable> {
        match self.0.get(&Key::from(name)) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => match accepted(value, rule) {
                Some(text) => Ok(Some(text)),
                // Without a rule, the controllers ignore a list.
                None if matches!(rule, Rule::Any) => Ok(None),
                None => Err(refuse(name)),
            },
        }
    }

    /// The parameters `name` and `value` of an own field.
    ///
    /// # Errors
    ///
    /// The name is not a text, or one of the two is not there.
    pub fn field(&self) -> Result<(String, Value), Throwable> {
        let name = self.text("name", Rule::Any)?;
        let name = name.ok_or_else(|| refuse("name"))?;
        match self.0.get(&Key::from("value")) {
            None | Some(Value::Null) => Err(refuse("value")),
            Some(value) => Ok((name, value.clone())),
        }
    }

    /// The text of a parameter that is not empty.
    ///
    /// # Errors
    ///
    /// The value breaks the rule.
    pub fn filled(&self, name: &str, rule: Rule) -> Result<Option<String>, Throwable> {
        Ok(self.text(name, rule)?.filter(|text| !text.is_empty()))
    }

    /// The number of a parameter.
    ///
    /// # Errors
    ///
    /// The value is not a number.
    pub fn number(&self, name: &str) -> Result<Option<i64>, Throwable> {
        Ok(self.filled(name, Rule::Digits)?.as_deref().map(number))
    }

    /// A parameter with the value 0 or 1.
    ///
    /// # Errors
    ///
    /// It has another value.
    pub fn flag(&self, name: &str) -> Result<Option<bool>, Throwable> {
        let text = self.filled(name, Rule::OneOf(&["0", "1"]))?;
        Ok(text.map(|text| text.starts_with('1')))
    }

    /// The texts of a parameter that is a list (`map: true`).
    ///
    /// # Errors
    ///
    /// The value is not a list, or one of its values breaks the rule.
    pub fn list(&self, name: &str, rule: Rule) -> Result<Vec<String>, Throwable> {
        let values = match self.0.get(&Key::from(name)) {
            None | Some(Value::Null) => return Ok(Vec::new()),
            Some(Value::Array(values)) => values,
            // Without a rule, the controllers ignore a value that is no list.
            Some(_) if matches!(rule, Rule::Any) => return Ok(Vec::new()),
            Some(_) => return Err(refuse(name)),
        };
        let texts = values.values().map(|value| accepted(value, rule));
        texts
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| refuse(name))
    }

    /// The ids of the parameter for one entity and of that for a list, each
    /// one time. The id 0 is of no entity.
    ///
    /// # Errors
    ///
    /// A value is not a number.
    pub fn ids(&self, one: &str, many: &str) -> Result<Vec<i64>, Throwable> {
        let many = self.list(many, Rule::Digits)?;
        let one = self.filled(one, Rule::Digits)?;
        Ok(Self::ids_of(many.iter().chain(&one)))
    }

    /// The ids of the texts of parameters, each one time.
    pub fn ids_of<'a>(texts: impl IntoIterator<Item = &'a String>) -> Vec<i64> {
        let mut ids = Vec::new();
        for id in texts.into_iter().map(|text| number(text)) {
            if id > 0 && !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids
    }
}

fn accepted(value: &Value, rule: Rule) -> Option<String> {
    let Value::String(text) = value else {
        return None;
    };
    let text = text.to_string_lossy();
    rule.accepts(&text).then(|| text.into_owned())
}

/// `(int) $digits`: other digits than those of ASCII give no number, and a
/// number that is too large becomes the last one.
fn number(digits: &str) -> i64 {
    let end = digits.find(|digit: char| !digit.is_ascii_digit());
    let digits = &digits[..end.unwrap_or(digits.len())];
    if digits.is_empty() {
        return 0;
    }
    digits.parse().unwrap_or(i64::MAX)
}

/// `InvalidParameterException`.
fn refuse(name: &str) -> Throwable {
    let text = format!("Parameter \"{name}\" of value is not valid.");
    HttpException::bad_request(HttpArgs::message(text)).throwable()
}
