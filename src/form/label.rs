//! `src/Form/Helper/*Helper.php`: the texts of the customers, projects and
//! activities in a select box. The settings have a pattern for each of them.

use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown};
use symfony_translation_contracts::TranslatorInterface;

use crate::configuration::SystemConfiguration;
use crate::doctrine::entity::{read, read_text, related, text};
use crate::format::date_short;
use crate::twig::translator::RequestTranslator;

const NAME: &str = "{name}";
const SPACER: &str = " - ";
/// The longest text, in characters.
const MAXIMUM: usize = 180;

/// The pattern of a setting, or only the name.
fn pattern(configuration: &SystemConfiguration, setting: &str) -> String {
    let configured = text(&configuration.find(setting));
    configured
        .filter(|pattern| pattern.contains('{') && pattern.contains('}'))
        .unwrap_or_else(|| NAME.to_owned())
        .replace("{spacer}", SPACER)
}

/// The text without spacers at its ends, or else the name.
fn finish(label: &str, name: &str) -> String {
    let mut label = label;
    while let Some(rest) = label.strip_prefix(SPACER) {
        label = rest;
    }
    while let Some(rest) = label.strip_suffix(SPACER) {
        label = rest;
    }
    let label = if label.is_empty() { name } else { label };
    label.chars().take(MAXIMUM).collect()
}

/// Puts properties of the entity in the pattern.
fn fill(entity: &Object, pattern: &str, places: &[(&str, &str)]) -> Result<String, Thrown> {
    let mut label = pattern.to_owned();
    for (place, property) in places {
        if label.contains(place) {
            label = label.replace(place, &read_text(entity, property)?);
        }
    }
    Ok(label)
}

/// Writes the texts for one user.
#[derive(Debug, Clone)]
pub struct Labels {
    /// `CustomerHelper::getChoicePattern()`.
    pub customer_pattern: String,
    /// `ProjectHelper::getChoicePattern()`.
    pub project_pattern: String,
    /// `ActivityHelper::getChoicePattern()`.
    pub activity_pattern: String,
    /// The locale of the dates.
    locale: String,
    timezone: String,
    translator: RequestTranslator,
}

impl Labels {
    /// The texts with the patterns of the settings, and with dates for a
    /// locale and a time zone.
    pub fn new(
        configuration: &SystemConfiguration,
        locale: &str,
        timezone: &str,
        translator: RequestTranslator,
    ) -> Self {
        let project = pattern(configuration, "project.choice_pattern");
        Self {
            customer_pattern: pattern(configuration, "customer.choice_pattern"),
            project_pattern: project.replace("{daterange}", "{start}-{end}"),
            activity_pattern: pattern(configuration, "activity.choice_pattern"),
            locale: locale.to_owned(),
            timezone: timezone.to_owned(),
            translator,
        }
    }

    /// `CustomerHelper::getChoiceLabel($customer)`.
    ///
    /// # Errors
    ///
    /// The entity is no customer.
    pub fn customer(&self, customer: &Object) -> Result<String, Thrown> {
        let places = [
            (NAME, "name"),
            ("{comment}", "comment"),
            ("{number}", "number"),
            ("{company}", "company"),
        ];
        let label = fill(customer, &self.customer_pattern, &places)?;
        Ok(finish(&label, &read_text(customer, "name")?))
    }

    /// `ActivityHelper::getChoiceLabel($activity)`.
    ///
    /// # Errors
    ///
    /// The entity is no activity.
    pub fn activity(&self, activity: &Object) -> Result<String, Thrown> {
        let places = [
            (NAME, "name"),
            ("{number}", "number"),
            ("{comment}", "comment"),
        ];
        let label = fill(activity, &self.activity_pattern, &places)?;
        Ok(finish(&label, &read_text(activity, "name")?))
    }

    /// `ProjectHelper::getChoiceLabel($project)`.
    ///
    /// # Errors
    ///
    /// The entity is no project, or it has a date that is not valid.
    pub fn project(&self, project: &Object) -> Result<String, Thrown> {
        const CUSTOMER: &str = "{parentTitle}";
        let places = [
            (NAME, "name"),
            ("{number}", "number"),
            ("{comment}", "comment"),
        ];
        let mut label = fill(project, &self.project_pattern, &places)?;
        if label.contains(CUSTOMER) {
            let customer = related(project, "customer")?;
            let customer = customer.map(|customer| read_text(&customer, "name"));
            label = label.replace(CUSTOMER, &customer.transpose()?.unwrap_or_default());
        }
        // "{ordernumber}" is the old name of the place.
        let places = [
            ("{ordernumber}", "orderNumber"),
            ("{orderNumber}", "orderNumber"),
        ];
        label = fill(project, &label, &places)?;
        for (place, property, message) in [
            ("{start}", "start", "project_start"),
            ("{end}", "end", "project_end"),
        ] {
            if label.contains(place) {
                label = label.replace(place, &self.date(project, property, message)?);
            }
        }
        Ok(finish(&label, &read_text(project, "name")?))
    }

    /// The name of a date and the date, or an empty text.
    fn date(&self, project: &Object, property: &str, message: &str) -> Result<String, Thrown> {
        let Some(date) = date_of(&read(project, property)?) else {
            return Ok(String::new());
        };
        let name = self
            .translator
            .trans(Some(message.as_bytes()), &PhpArray::new(), None, None)?;
        let date = date_short(&self.locale, &self.timezone, &date)?;
        Ok(format!("{}: {date}", name.to_string_lossy()))
    }
}
