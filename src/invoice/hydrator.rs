//! `src/Invoice/Hydrator/*.php` and `src/Invoice/DefaultInvoiceFormatter.php`:
//! the values that a document can show, by their names.

use php2rs_compatibility_tools::date::object::date_of;
use php2rs_compatibility_tools::date::{DateTimeImmutable, date_default_timezone_get};
use php2rs_compatibility_tools::value::ops::{to_float, to_int};
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use symfony_intl::countries::Countries;

use super::item::Item;
use super::model::{Model, optional};
use super::template::{address, company, vat_id};
use crate::budget::{Budget, Owner};
use crate::customer::formatted_address;
use crate::doctrine::entity::{id_of, read, read_text, related, text};
use crate::doctrine::getters::project_date;
use crate::format;
use crate::plugin::plugins;
use crate::timesheet::duration;
use crate::timesheet::record::elements;
use crate::user::{display_name_of, visible_preferences_of};

/// The format of the dates for programs.
const DATE_PROCESS_FORMAT: &str = "Y-m-d H:i:s";

/// The values with their names.
type Values = PhpArray;

/// `DefaultInvoiceFormatter`: the formats of the language of the template.
struct Formatter {
    locale: String,
    /// The time zone of the user.
    timezone: String,
}

impl Formatter {
    fn new(model: &Model<'_>) -> Result<Self, Thrown> {
        Ok(Self {
            locale: read_text(&model.template, "language")?,
            timezone: date_default_timezone_get().get_name(),
        })
    }

    fn date(&self, date: &DateTimeImmutable) -> Result<Value, Thrown> {
        format::date_short(&self.locale, &self.timezone, date).map(Value::from)
    }

    fn time(&self, date: &DateTimeImmutable) -> Result<Value, Thrown> {
        format::time(&self.locale, &self.timezone, date).map(Value::from)
    }

    fn month(&self, date: &DateTimeImmutable) -> Result<Value, Thrown> {
        format::month(&self.locale, date).map(Value::from)
    }

    fn hours(&self, seconds: i64) -> Result<Value, Thrown> {
        format::duration_decimal(&self.locale, seconds).map(Value::from)
    }

    fn plain_money(&self, amount: f64, currency: Option<&str>) -> Result<Value, Thrown> {
        let text = format::money(&self.locale, amount, currency, false)?;
        Ok(text.unwrap_or_default().into())
    }

    fn money(&self, amount: f64, currency: Option<&str>) -> Result<Value, Thrown> {
        let text = format::money(&self.locale, amount, currency, true)?;
        Ok(text.unwrap_or_default().into())
    }
}

/// Adds the values of an entity: `(name, property)`. A missing text is empty.
fn add_texts(
    values: &mut Values,
    prefix: &str,
    entity: &Object,
    properties: &[(&str, &str)],
) -> Result<(), Thrown> {
    for (name, property) in properties {
        let value = read(entity, property)?;
        let value = if value.is_null() { "".into() } else { value };
        values.insert(format!("{prefix}{name}"), value);
    }
    Ok(())
}

/// Adds the custom fields of an entity.
fn add_fields(values: &mut Values, prefix: &str, entity: &Object) -> Result<(), Thrown> {
    for field in elements(&read(entity, "meta")?)? {
        let name = read_text(&field, "name")?;
        values.insert(format!("{prefix}{name}"), read(&field, "value")?);
    }
    Ok(())
}

/// `Countries::getName($country, $language)`.
fn country_name(country: &str, language: &str) -> Result<Value, Thrown> {
    let name = Countries::get_name(country, Some(language));
    let name = name.map_err(|error| {
        let class = "Symfony\\Component\\Intl\\Exception\\MissingResourceException";
        Thrown::new(class, error.to_string(), 0)
    })?;
    Ok(name.into())
}

/// The values of a customer that both hydrators for customers have.
const CUSTOMER_TEXTS: [(&str, &str); 21] = [
    ("id", "id"),
    ("address_line1", "addressLine1"),
    ("address_line2", "addressLine2"),
    ("address_line3", "addressLine3"),
    ("postcode", "postCode"),
    ("city", "city"),
    ("name", "name"),
    ("contact", "contact"),
    ("company", "company"),
    ("vat_id", "vatId"),
    ("number", "number"),
    ("homepage", "homepage"),
    ("comment", "comment"),
    ("email", "email"),
    ("fax", "fax"),
    ("phone", "phone"),
    ("mobile", "mobile"),
    ("invoice_text", "invoiceText"),
    ("invoice_email", "invoiceEmail"),
    ("buyer_reference", "buyerReference"),
    ("country", "country"),
];

impl Model<'_> {
    /// `toArray()`: the values of the invoice.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn values(&self) -> Result<PhpArray, Thrown> {
        let formatter = Formatter::new(self)?;
        let mut values = Values::new();
        self.add_owners(&mut values, &formatter, "activity", Owner::Activity)?;
        self.add_customer(&mut values, "customer.", &self.customer)?;
        add_texts(
            &mut values,
            "customer.",
            &self.customer,
            &[("language", "language"), ("vat", "vatId")],
        )?;
        self.add_budget(
            &mut values,
            &formatter,
            "customer.",
            Owner::Customer,
            &self.customer,
        )?;
        self.add_invoice(&mut values, &formatter)?;
        self.add_template(&mut values)?;
        self.add_query(&mut values, &formatter)?;
        if let Some(issuer) = related(&self.template, "customer")? {
            self.add_customer(&mut values, "issuer.", &issuer)?;
        }
        self.add_owners(&mut values, &formatter, "project", Owner::Project)?;
        self.add_user(&mut values)?;
        for plugin in plugins() {
            add_all(&mut values, &plugin.invoice_values(self)?);
        }
        Ok(values)
    }

    /// `InvoiceModelCustomerHydrator` and `InvoiceModelIssuerHydrator`.
    fn add_customer(
        &self,
        values: &mut Values,
        prefix: &str,
        customer: &Object,
    ) -> Result<(), Thrown> {
        add_texts(values, prefix, customer, &CUSTOMER_TEXTS)?;
        let address = formatted_address(customer)?.unwrap_or_default();
        values.insert(format!("{prefix}address"), address.into());
        let country = text(&read(customer, "country")?);
        let language = read_text(&self.template, "language")?;
        let name = country
            .as_deref()
            .map(|country| country_name(country, &language));
        values.insert(
            format!("{prefix}country_name"),
            name.transpose()?.unwrap_or_default(),
        );
        values.insert(format!("{prefix}country"), optional(country));
        add_fields(values, &format!("{prefix}meta."), customer)
    }

    /// `BudgetHydratorTrait`: what is left of the budget at the end of the
    /// period.
    fn add_budget(
        &self,
        values: &mut Values,
        formatter: &Formatter,
        prefix: &str,
        owner: Owner,
        entity: &Object,
    ) -> Result<(), Thrown> {
        let Some(end) = &self.query.records.end else {
            return Ok(());
        };
        let budgets = Budget::load_all(self.database, owner, std::slice::from_ref(entity), end)?;
        let Some((_, budget)) = budgets.first() else {
            return Ok(());
        };
        let (time, amount) = budget.open(budget.period)?;
        let (time, amount) = (time.unwrap_or_default(), amount.unwrap_or_default());
        let money = formatter.money(amount, Some(&self.currency()?))?;
        values.insert(format!("{prefix}budget_open"), money);
        values.insert(format!("{prefix}budget_open_plain"), amount.into());
        values.insert(format!("{prefix}time_budget_open"), formatter.hours(time)?);
        values.insert(format!("{prefix}time_budget_open_plain"), time.into());
        Ok(())
    }

    /// `InvoiceModelActivityHydrator` and `InvoiceModelProjectHydrator`: the
    /// second entity has the prefix `project.1.`.
    fn add_owners(
        &self,
        values: &mut Values,
        formatter: &Formatter,
        name: &str,
        owner: Owner,
    ) -> Result<(), Thrown> {
        let (mut ids, mut entities) = (Vec::new(), Vec::new());
        for record in &self.records {
            let entity = match owner {
                Owner::Activity => record.activity()?,
                _ => record.project()?,
            };
            if let Some(entity) = entity {
                let id = id_of(&entity)?;
                if !ids.contains(&id) {
                    ids.push(id);
                    entities.push(entity);
                }
            }
        }
        values.insert(format!("{name}.counter"), count(entities.len()));
        for (place, entity) in entities.iter().enumerate() {
            let prefix = match place {
                0 => format!("{name}."),
                place => format!("{name}.{place}."),
            };
            let texts = [
                ("id", "id"),
                ("name", "name"),
                ("comment", "comment"),
                ("number", "number"),
                ("invoice_text", "invoiceText"),
            ];
            add_texts(values, &prefix, entity, &texts)?;
            if owner == Owner::Project {
                self.add_project(values, formatter, &prefix, entity)?;
            }
            self.add_budget(values, formatter, &prefix, owner, entity)?;
            add_fields(values, &format!("{prefix}meta."), entity)?;
        }
        Ok(())
    }

    /// The values that only a project has.
    fn add_project(
        &self,
        values: &mut Values,
        formatter: &Formatter,
        prefix: &str,
        project: &Object,
    ) -> Result<(), Thrown> {
        for (name, property) in [
            ("start_date", "start"),
            ("end_date", "end"),
            ("order_date", "orderDate"),
        ] {
            let date = date_of(&project_date(project, property)?);
            let date = date.map(|date| formatter.date(&date)).transpose()?;
            values.insert(format!("{prefix}{name}"), date.unwrap_or_else(|| "".into()));
        }
        let currency = self.currency()?;
        let budget = to_float(&read(project, "budget")?);
        let time = to_int(&read(project, "timeBudget")?);
        for (name, value) in [
            ("order_number", read(project, "orderNumber")?),
            ("budget_money", formatter.money(budget, Some(&currency))?),
            (
                "budget_money_nc",
                formatter.plain_money(budget, Some(&currency))?,
            ),
            ("budget_money_plain", budget.into()),
            ("budget_time", time.into()),
            ("budget_time_decimal", formatter.hours(time)?),
            ("budget_time_minutes", (time / 60).into()),
        ] {
            values.insert(format!("{prefix}{name}"), value);
        }
        Ok(())
    }

    /// The dates, the number and the amounts of `InvoiceModelDefaultHydrator`.
    fn add_invoice(&self, values: &mut Values, formatter: &Formatter) -> Result<(), Thrown> {
        let currency = self.currency()?;
        let sums = &self.sums;
        for (name, date) in [("due_date", self.due_date()?), ("date", self.date.clone())] {
            values.insert(format!("invoice.{name}"), formatter.date(&date)?);
            let process = date.format(DATE_PROCESS_FORMAT);
            values.insert(format!("invoice.{name}_process"), process.into());
        }
        for (name, amount) in [
            ("tax", sums.tax),
            ("total", sums.total),
            ("subtotal", sums.subtotal),
        ] {
            let money = formatter.money(amount, Some(&currency))?;
            values.insert(format!("invoice.{name}"), money);
            let money = formatter.plain_money(amount, Some(&currency))?;
            values.insert(format!("invoice.{name}_nc"), money);
            values.insert(format!("invoice.{name}_plain"), amount.into());
        }
        for (name, date) in ["first", "last"].into_iter().zip(self.period()?) {
            values.insert(format!("invoice.{name}"), formatter.date(&date)?);
            let process = date.format(DATE_PROCESS_FORMAT);
            values.insert(format!("invoice.{name}_process"), process.into());
            values.insert(format!("invoice.{name}_month"), formatter.month(&date)?);
            values.insert(format!("invoice.{name}_year"), date.format("Y").into());
        }
        let symbol = format::currency_symbol(&formatter.locale, &currency);
        let rates = sums.taxes.iter().map(|row| row.tax.rate);
        for (name, value) in [
            ("number", self.number()?.into()),
            ("currency", currency.as_str().into()),
            ("language", formatter.locale.as_str().into()),
            ("currency_symbol", symbol.into()),
            ("vat", rates.fold(0.0, |sum, rate| sum + rate).into()),
            // Only a plugin of the original can hide a tax of zero.
            ("tax_hide", false.into()),
            ("total_time", duration::format(sums.time_worked).into()),
            ("duration_decimal", formatter.hours(sums.time_worked)?),
            ("tax_rows", self.tax_rows(&currency)),
        ] {
            values.insert(format!("invoice.{name}"), value);
        }
        Ok(())
    }

    /// `invoice.tax_rows`: the taxes for a Twig template.
    fn tax_rows(&self, currency: &str) -> Value {
        let rows = self.sums.taxes.iter().enumerate().map(|(place, row)| {
            Value::from(php_array![
                "counter" => count(place + 1),
                "type" => row.tax.kind,
                "name" => row.tax.name.as_str(),
                "rate" => row.tax.rate,
                "note" => optional(row.tax.note.clone()),
                "show" => row.tax.is_shown,
                "currency" => currency,
                "amount" => row.amount,
                "base" => row.base,
            ])
        });
        PhpArray::list(rows).into()
    }

    /// The values of the template.
    fn add_template(&self, values: &mut Values) -> Result<(), Thrown> {
        let template = &self.template;
        let texts = [
            ("name", "name"),
            ("title", "title"),
            ("payment_terms", "paymentTerms"),
            ("contact", "contact"),
            ("payment_details", "paymentDetails"),
        ];
        add_texts(values, "template.", template, &texts)?;
        let sender = related(template, "customer")?;
        let country = sender.map(|sender| read(&sender, "country")).transpose()?;
        let country = country.as_ref().and_then(text);
        let language = read_text(template, "language")?;
        let name = country
            .as_deref()
            .map(|country| country_name(country, &language));
        for (name, value) in [
            ("company", company(template)?.unwrap_or_default().into()),
            ("address", address(template)?.unwrap_or_default().into()),
            ("vat_id", vat_id(template)?.unwrap_or_default().into()),
            ("due_days", read(template, "dueDays")?),
            ("country_name", name.transpose()?.unwrap_or_default()),
            ("country", optional(country)),
        ] {
            values.insert(format!("template.{name}"), value);
        }
        Ok(())
    }

    /// The values of the search.
    fn add_query(&self, values: &mut Values, formatter: &Formatter) -> Result<(), Thrown> {
        let query = &self.query;
        let dates = [("begin", &query.records.begin), ("end", &query.records.end)];
        for (name, date) in dates {
            let parts = [
                (
                    "",
                    date.as_ref().map(|date| formatter.date(date)).transpose()?,
                ),
                ("_day", date.as_ref().map(|date| date.format("d").into())),
                (
                    "_month",
                    date.as_ref()
                        .map(|date| formatter.month(date))
                        .transpose()?,
                ),
                (
                    "_month_number",
                    date.as_ref().map(|date| date.format("m").into()),
                ),
                ("_year", date.as_ref().map(|date| date.format("Y").into())),
            ];
            for (part, value) in parts {
                if name == "begin"
                    && let (Some(value), false) = (&value, part.is_empty())
                {
                    let part = part.trim_start_matches('_');
                    values.insert(format!("query.{part}"), value.clone());
                }
                let value = value.unwrap_or_else(|| "".into());
                values.insert(format!("query.{name}{part}"), value);
            }
            let process = date.as_ref().map(|date| date.format(DATE_PROCESS_FORMAT));
            values.insert(format!("query.{name}_process"), optional(process));
        }
        values.insert("user.see_others", query.records.user.is_none().into());
        let texts = [("name", "name"), ("comment", "comment")];
        if let Some(activity) = query.activity() {
            add_texts(values, "query.activity.", activity, &texts)?;
        }
        if let Some(project) = query.project() {
            add_texts(values, "query.project.", project, &texts)?;
            values.insert("query.project.order_number", read(project, "orderNumber")?);
        }
        Ok(())
    }

    /// `InvoiceModelUserHydrator`.
    fn add_user(&self, values: &mut Values) -> Result<(), Thrown> {
        let Some(user) = &self.user else {
            return Ok(());
        };
        let texts = [
            ("name", "username"),
            ("email", "email"),
            ("title", "title"),
            ("alias", "alias"),
            ("account", "accountNumber"),
        ];
        add_texts(values, "user.", user, &texts)?;
        values.insert("user.display", display_name_of(user)?.into());
        for (name, value) in visible_preferences_of(user)? {
            values.insert(format!("user.meta.{name}"), optional(value));
        }
        Ok(())
    }

    /// `itemToArray($invoiceItem)`: the values of a line.
    ///
    /// # Errors
    ///
    /// What the database reports.
    pub fn item_values(&self, item: &Item) -> Result<PhpArray, Thrown> {
        let formatter = Formatter::new(self)?;
        let mut values = Values::new();
        add_item(&mut values, &formatter, item)?;
        for (name, date) in [("begin", &item.begin), ("end", &item.end)] {
            if let Some(date) = date {
                values.insert(format!("entry.{name}"), formatter.date(date)?);
                values.insert(format!("entry.{name}_time"), formatter.time(date)?);
                values.insert(
                    format!("entry.{name}_timestamp"),
                    date.get_timestamp().into(),
                );
            }
        }
        if let Some(begin) = &item.begin {
            let week: i64 = begin.format("W").parse().unwrap_or_default();
            for (name, value) in [
                ("date", formatter.date(begin)?),
                ("date_process", begin.format(DATE_PROCESS_FORMAT).into()),
                ("week", week.into()),
                ("weekyear", begin.format("o").into()),
            ] {
                values.insert(format!("entry.{name}"), value);
            }
        }
        if let Some(user) = &item.user {
            let texts = [
                ("id", "id"),
                ("name", "username"),
                ("title", "title"),
                ("alias", "alias"),
                ("account", "accountNumber"),
            ];
            add_texts(&mut values, "entry.user_", user, &texts)?;
            values.insert("entry.user_display", display_name_of(user)?.into());
            for (name, value) in visible_preferences_of(user)? {
                values.insert(format!("entry.user_preference.{name}"), optional(value));
            }
        }
        let owners = [
            ("activity", item.activity.clone()),
            ("project", item.project.clone()),
            ("customer", customer_of(item)?),
        ];
        for (name, entity) in owners {
            if let Some(entity) = entity {
                values.insert(format!("entry.{name}"), read(&entity, "name")?);
                values.insert(format!("entry.{name}_id"), read(&entity, "id")?);
                add_fields(&mut values, &format!("entry.{name}.meta."), &entity)?;
            }
        }
        for (name, value) in &item.fields {
            values.insert(format!("entry.meta.{name}"), value.clone());
        }
        for plugin in plugins() {
            add_all(&mut values, &plugin.invoice_line_values(self, item)?);
        }
        Ok(values)
    }
}

/// `array_merge()`: a later value replaces an earlier one.
fn add_all(values: &mut Values, more: &PhpArray) {
    for (name, value) in more.iter() {
        values.insert(name.clone(), value.clone());
    }
}

/// The customer of a line.
fn customer_of(item: &Item) -> Result<Option<Object>, Thrown> {
    let project = item.project.as_ref();
    let customer = project.map(|project| related(project, "customer"));
    Ok(customer.transpose()?.flatten())
}

/// The amounts and the texts of a line.
fn add_item(values: &mut Values, formatter: &Formatter, item: &Item) -> Result<(), Thrown> {
    let customer = customer_of(item)?;
    let currency = customer
        .map(|customer| read(&customer, "currency"))
        .transpose()?;
    let currency = currency.as_ref().and_then(text);
    let currency = currency.as_deref();
    let applied = item.fixed_rate.or(item.hourly_rate).unwrap_or_default();
    let hours = formatter.hours(item.duration)?;
    let amount = match item.fixed_rate {
        Some(_) => format::amount(&formatter.locale, item.amount)?.into(),
        None => hours.clone(),
    };
    let description = item.description.clone().unwrap_or_default();
    let mut safe = Some(description.clone()).filter(|text| !text.is_empty());
    for entity in [&item.activity, &item.project].into_iter().flatten() {
        if safe.is_none() {
            safe = text(&read(entity, "name")?);
        }
    }
    for (name, amount) in [
        ("rate", applied),
        ("rate_internal", item.internal_rate),
        ("total", item.rate),
    ] {
        values.insert(format!("entry.{name}"), formatter.money(amount, currency)?);
        let plain = formatter.plain_money(amount, currency)?;
        values.insert(format!("entry.{name}_nc"), plain);
        values.insert(format!("entry.{name}_plain"), amount.into());
    }
    for (name, value) in [
        ("row", "".into()),
        ("description", description.into()),
        ("description_safe", safe.unwrap_or_default().into()),
        ("amount", amount),
        ("type", item.kind.map_or(Value::Null, Value::from)),
        ("tags", item.tags.join(", ").into()),
        ("category", item.category.clone().unwrap_or_default().into()),
        (
            "rate_fixed",
            item.fixed_rate.map_or(Value::Null, Value::Float),
        ),
        ("currency", currency.map_or(Value::Null, Value::from)),
        ("duration", item.duration.into()),
        ("duration_format", duration::format(item.duration).into()),
        ("duration_decimal", hours),
        ("duration_minutes", (item.duration / 60).into()),
        ("activity", "".into()),
    ] {
        values.insert(format!("entry.{name}"), value);
    }
    Ok(())
}

fn count(number: usize) -> Value {
    Value::Int(i64::try_from(number).unwrap_or(i64::MAX))
}
