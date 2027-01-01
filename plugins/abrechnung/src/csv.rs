//! `Service/CsvExport.php`: the sums of the page, one line for each project.

use kimai_rs::export::format::{hours, sanitize, two_decimals};
use kimai_rs::format::decimal;
use php2rs_compatibility_tools::value::Thrown;
use symfony_translation::php::csv::fputcsv;

use crate::Texts;
use crate::items::Groups;

/// Excel reads umlauts only with it.
const BYTE_ORDER_MARK: &str = "\u{FEFF}";
const COLUMNS: [&str; 5] = [
    "abrechnung.csv.customer",
    "abrechnung.csv.project",
    "abrechnung.csv.hours",
    "abrechnung.amount",
    "abrechnung.csv.currency",
];

fn bytes(cells: Vec<String>) -> Vec<Vec<u8>> {
    cells.into_iter().map(String::into_bytes).collect()
}

/// `build($groups, $locale)`. A locale with a decimal comma has semicolons
/// between the columns.
pub(crate) fn build(groups: &Groups, locale: &str, texts: &Texts) -> Result<Vec<u8>, Thrown> {
    let example = decimal(locale, 1.5)?.unwrap_or_default();
    let has_comma = example.contains(',');
    let separator = if has_comma { b';' } else { b',' };
    let number = |value: f64| {
        let text = format!("{value:.2}");
        if has_comma {
            text.replace('.', ",")
        } else {
            text
        }
    };
    let mut file = BYTE_ORDER_MARK.as_bytes().to_vec();
    let mut write =
        |cells: Vec<String>| file.extend(fputcsv(&bytes(cells), separator, b'"', b"\n"));
    let titles = COLUMNS.into_iter().map(|id| texts.text(id));
    write(titles.collect::<Result<_, _>>()?);
    for customer in &groups.customers {
        for project in &customer.projects {
            let sums = &project.sums;
            let amount = if sums.hides_amount {
                String::new()
            } else {
                number(two_decimals(sums.amount))
            };
            write(vec![
                sanitize(&customer.name),
                sanitize(&project.name),
                number(hours(sums.duration)),
                amount,
                customer.currency.clone(),
            ]);
        }
    }
    Ok(file)
}
