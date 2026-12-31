//! `Service/SupportHoursSettings.php` and `Service/SupportCatalog.php`: the
//! recipients and what counts as support, with the choices for them.

use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::text;
use kimai_rs::doctrine::mapping::{CUSTOMER, PROJECT};
use kimai_rs::repository::configuration;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::filter::{FILTER_VALIDATE_EMAIL, filter_var};
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;

/// The characters that `trim()` removes.
const SPACES: [char; 6] = [' ', '\n', '\r', '\t', '\u{b}', '\0'];

pub(crate) const RECIPIENTS: &str = "support_hours.recipients";
pub(crate) const PROJECT_NAMES: &str = "support_hours.project_names";
pub(crate) const PROJECT_IDS: &str = "support_hours.project_ids";
pub(crate) const CUSTOMER_IDS: &str = "support_hours.customer_ids";

pub(crate) fn trim(text: &str) -> &str {
    text.trim_matches(SPACES)
}

/// `isEmail($value)`.
pub(crate) fn is_email(address: &str) -> bool {
    let result = filter_var(&address.into(), FILTER_VALIDATE_EMAIL, &Value::Int(0));
    result.is_ok_and(|address| address.is_truthy())
}

/// The items, each one time.
fn unique<T: PartialEq>(items: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut all = Vec::new();
    for item in items {
        if !all.contains(&item) {
            all.push(item);
        }
    }
    all
}

/// `splitList($value)`.
pub(crate) fn split_list(list: &str) -> Vec<String> {
    let items = list.split([',', ';', '\r', '\n']).map(trim);
    unique(items.filter(|item| !item.is_empty()).map(str::to_owned))
}

/// The texts that are a number without a sign.
pub(crate) fn ids(texts: impl IntoIterator<Item = String>) -> Vec<i64> {
    let is_number = |text: &String| {
        !text.is_empty() && text.bytes().all(|character| character.is_ascii_digit())
    };
    let numbers = texts.into_iter().filter(is_number);
    unique(numbers.map(|text| text.parse().unwrap_or(i64::MAX)))
}

pub(crate) fn list(ids: &[i64]) -> PhpArray {
    PhpArray::list(ids.iter().copied().map(Value::Int))
}

/// The settings.
#[derive(Debug, Clone, Default)]
pub(crate) struct Settings {
    pub(crate) recipients: Vec<String>,
    /// Each project with one of these names counts as support.
    pub(crate) names: Vec<String>,
    pub(crate) projects: Vec<i64>,
    /// All projects of these customers count as support.
    pub(crate) customers: Vec<i64>,
}

impl Settings {
    /// The stored settings.
    pub(crate) fn of(services: &Services) -> Self {
        let get = |name| {
            let list = text(&services.configuration.find(name));
            split_list(&list.unwrap_or_default())
        };
        let mut recipients = get(RECIPIENTS);
        recipients.retain(|address| is_email(address));
        Self {
            recipients,
            names: get(PROJECT_NAMES),
            projects: ids(get(PROJECT_IDS)),
            customers: ids(get(CUSTOMER_IDS)),
        }
    }

    /// `hasCriterion()`: without one, no record is support.
    pub(crate) const fn has_criterion(&self) -> bool {
        !(self.names.is_empty() && self.projects.is_empty() && self.customers.is_empty())
    }

    /// `save(…)`.
    pub(crate) fn save(&self, database: &RequestDatabase) -> Result<(), Thrown> {
        let numbers = |ids: &[i64]| {
            let ids: Vec<_> = ids.iter().map(ToString::to_string).collect();
            Value::from(ids.join(","))
        };
        // An empty text, because the application deletes a setting without a
        // value.
        let values = [
            (RECIPIENTS, self.recipients.join(",").into()),
            (PROJECT_NAMES, self.names.join(",").into()),
            (PROJECT_IDS, numbers(&self.projects)),
            (CUSTOMER_IDS, numbers(&self.customers)),
        ];
        configuration::save(database.manager()?, &values)
    }

    /// What the fields of the page have.
    pub(crate) fn value(&self) -> PhpArray {
        php_array![
            "recipients" => self.recipients.join("\n"),
            "project_names" => self.names.join(", "),
            "project_ids" => list(&self.projects),
            "customer_ids" => list(&self.customers),
        ]
    }
}

/// A project or a customer that a person can select.
pub(crate) struct Choice {
    pub(crate) id: i64,
    label: String,
    is_visible: bool,
}

impl Choice {
    pub(crate) fn value(&self) -> Value {
        let value = php_array![
            "id" => self.id,
            "label" => self.label.as_str(),
            "visible" => self.is_visible,
        ];
        value.into()
    }
}

/// `getCustomerOptions()`.
pub(crate) fn customers(database: &RequestDatabase) -> Result<Vec<Choice>, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec![
            "c.id AS id, c.name AS name, c.visible AS visible".into(),
        ])?
        .from(CUSTOMER, "c", None)?
        .order_by("c.name", Some("ASC".into()))?;
    let rows = run_now(builder.get_query()?.get_array_result())?;
    let rows = rows.as_array().into_iter().flat_map(PhpArray::values);
    let choices = rows.filter_map(Value::as_array).map(|row| Choice {
        id: to_int(&field(row, "id")),
        label: words(row, "name"),
        is_visible: field(row, "visible").is_truthy(),
    });
    Ok(choices.collect())
}

fn field(row: &PhpArray, name: &str) -> Value {
    row.get(&Key::from(name)).cloned().unwrap_or_default()
}

fn words(row: &PhpArray, name: &str) -> String {
    text(&field(row, name)).unwrap_or_default()
}

/// A project with what the criterion reads.
pub(crate) struct Project {
    pub(crate) choice: Choice,
    name: String,
    customer: i64,
}

/// `getProjectOptions()`.
pub(crate) fn projects(database: &RequestDatabase) -> Result<Vec<Project>, Thrown> {
    let mut builder = database.manager()?.create_query_builder();
    builder
        .select(vec![
            "p.id AS id, p.name AS name, p.visible AS projectVisible".into(),
            "c.id AS customerId, c.name AS customer, c.visible AS customerVisible".into(),
        ])?
        .from(PROJECT, "p", None)?
        .join("p.customer", "c", None, None, None)?
        .order_by("c.name", Some("ASC".into()))?
        .add_order_by("p.name", Some("ASC".into()))?;
    let rows = run_now(builder.get_query()?.get_array_result())?;
    let rows = rows.as_array().into_iter().flat_map(PhpArray::values);
    let projects = rows.filter_map(Value::as_array).map(|row| {
        let name = words(row, "name");
        let visible = ["projectVisible", "customerVisible"];
        Project {
            choice: Choice {
                id: to_int(&field(row, "id")),
                label: format!("{name} [{}]", words(row, "customer")),
                is_visible: visible.iter().all(|name| field(row, name).is_truthy()),
            },
            customer: to_int(&field(row, "customerId")),
            name,
        }
    });
    Ok(projects.collect())
}

/// `getMatchingProjects()`: the projects that count as support, with the
/// reasons.
pub(crate) fn matching(settings: &Settings, projects: &[Project]) -> PhpArray {
    let names: Vec<_> = settings
        .names
        .iter()
        .map(|name| name.to_lowercase())
        .collect();
    let rows = projects.iter().filter_map(|project| {
        let reasons = [
            (names.contains(&project.name.to_lowercase()), "name"),
            (settings.projects.contains(&project.choice.id), "project"),
            (settings.customers.contains(&project.customer), "customer"),
        ];
        let reasons = reasons.into_iter().filter(|(applies, _)| *applies);
        let reasons: Vec<_> = reasons
            .map(|(_, reason)| Value::from(format!("support_hours.settings.reason.{reason}")))
            .collect();
        let row = php_array![
            "label" => project.choice.label.as_str(),
            "visible" => project.choice.is_visible,
            "reasons" => PhpArray::list(reasons.iter().cloned()),
        ];
        (!reasons.is_empty()).then(|| row.into())
    });
    PhpArray::list(rows)
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::{ids, split_list};

    /// Answers of PHP.
    #[rstest]
    #[case::empty("", &[])]
    #[case::separators(" a ;b,\r\n c,,a ", &["a", "b", "c"])]
    #[case::inner_space("Support, Second line", &["Support", "Second line"])]
    fn reads_lists(#[case] list: &str, #[case] items: &[&str]) {
        assert_eq!(split_list(list), items);
    }

    #[rstest]
    #[case::numbers(&["3", "03", "12"], &[3, 12])]
    #[case::other_texts(&["-3", "", "1.5", "x", " 4"], &[])]
    #[case::too_large(&["99999999999999999999"], &[i64::MAX])]
    fn reads_ids(#[case] texts: &[&str], #[case] numbers: &[i64]) {
        assert_eq!(ids(texts.iter().map(|&text| text.to_owned())), numbers);
    }
}
