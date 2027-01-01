//! An example of a plugin. It writes a list of what happens to records, and
//! adds something to each part of the application that a plugin can change.
//!
//! `compare/plugin/ExampleBundle` of the repository is the same plugin for
//! Kimai.

mod calendar;
mod command;
mod controller;
mod event_log;
mod field;
mod invoice;
mod mail;
mod record;
mod statistic;
mod widget;
mod working_time;

use std::collections::BTreeMap;
use std::sync::Arc;

use kimai_rs::budget::{self, Statistic};
use kimai_rs::calendar::{CalendarSource, DragSource};
use kimai_rs::command::command;
use kimai_rs::configuration::SystemConfiguration;
use kimai_rs::doctrine::RequestDatabase;
use kimai_rs::doctrine::entity::id_of;
use kimai_rs::error::throwable;
use kimai_rs::form::fields::YES_NO_TYPE;
use kimai_rs::invoice::calculator::Calculator;
use kimai_rs::invoice::document::Document;
use kimai_rs::invoice::item::Item;
use kimai_rs::invoice::model::Model;
use kimai_rs::invoice::number::NumberGenerator;
use kimai_rs::mail::Mail;
use kimai_rs::menu::{Checker, MainMenu, MenuItem};
use kimai_rs::migrations::{Migration, Migrations};
use kimai_rs::own_field::{FieldContext, Location, OwnField, Owner};
use kimai_rs::page_actions::{Actions, Buttons};
use kimai_rs::plugin::{DetailsPage, Event, Metadata, PageView, Place, Plugin};
use kimai_rs::reporting::Report;
use kimai_rs::services::Services;
use kimai_rs::system_setting::{Section, Setting};
use kimai_rs::timesheet::PluginMode;
use kimai_rs::timesheet::calculators::RecordCalculator;
use kimai_rs::timesheet::record::Timesheet;
use kimai_rs::timesheet::rounding::RoundingMode;
use kimai_rs::twig::translator::{Messages, RequestTranslator};
use kimai_rs::user::User;
use kimai_rs::user::preference::Field;
use kimai_rs::validator::RuleContext;
use kimai_rs::widget::Widget;
use kimai_rs::widget::dashboard::Usual;
use kimai_rs::working_time::mode::WorkingTimeMode;
use kimai_rs::working_time::summary::YearSummary;
use kimai_rs::working_time::year::Year;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::html::htmlspecialchars;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_form::extension::core::types::{integer_type, text_type};
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_mime::Email;
use symfony_translation_contracts::TranslatorInterface as _;
use symfony_validator::constraints::abstract_comparison::ComparisonOptions;
use symfony_validator::constraints::comparisons::GreaterThan;
use symfony_validator::constraints::length::{Length, LengthOptions};
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error as ValidatorError;
use twig::Error;
use twig::loader::CompiledEntry;

use crate::controller::ROUTE;

const HOMEPAGE: &str = env!("CARGO_PKG_HOMEPAGE");

kimai_rs::plugin_templates!();
kimai_rs::plugin_translations!();

static MIGRATIONS: [Migration; 2] = [
    Migration::new(
        "20261231090000",
        include_str!("../migrations/Version20261231090000.sql"),
    ),
    Migration::new(
        "20261231100000",
        include_str!("../migrations/Version20261231100000.sql"),
    ),
];

/// The field of the preference.
fn mood() -> Result<Field, ValidatorError> {
    let short = Length::new(LengthOptions {
        max: Some(10),
        ..LengthOptions::default()
    })?;
    Ok(Field {
        name: "example_mood",
        section: "example",
        order: 1000,
        class: text_type::CLASS,
        options: php_array!["label" => "example.mood"],
        constraints: vec![Arc::new(short)],
        is_enabled: true,
    })
}

/// The plugin.
pub struct Example;

impl Plugin for Example {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "ExampleBundle",
            name: "Example",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: HOMEPAGE,
        }
    }

    fn settings(&self) -> &'static str {
        include_str!("../settings.yaml")
    }

    fn configuration(&self) -> Vec<(&'static str, Value)> {
        vec![
            ("example.greeting", "Good morning".into()),
            ("example.limit", 200.into()),
            ("example.note", true.into()),
        ]
    }

    fn routes(&self) -> &'static str {
        include_str!("../routes.json")
    }

    fn controllers(&self, services: &Arc<Services>) -> Vec<Class> {
        vec![controller::class(services)]
    }

    fn templates(&self) -> &'static [CompiledEntry] {
        templates::TEMPLATES
    }

    fn translations(&self) -> &'static [Messages] {
        TRANSLATIONS
    }

    fn migrations(&self) -> Option<Migrations> {
        Some(Migrations {
            table: "migration_example",
            namespace: "ExampleMigrations",
            all: &MIGRATIONS,
        })
    }

    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(vec![command(command::Count)?])
    }

    fn widgets(&self) -> Vec<Arc<dyn Widget>> {
        vec![Arc::new(widget::ExampleEvents)]
    }

    fn change_dashboard(&self, _: i64, boxes: &mut Usual) {
        boxes.add("ExampleEvents", Some(10));
        boxes.add("TotalsCustomer", None);
    }

    fn permission_sections(&self) -> &'static [(&'static str, &'static str)] {
        &[("Example", "_example")]
    }

    fn change_system_settings(&self, sections: &mut Vec<Section>) -> Result<(), ValidatorError> {
        let positive = GreaterThan::new(ComparisonOptions {
            value: 0.into(),
            ..ComparisonOptions::default()
        })?;
        sections.push(Section::new(
            "example",
            vec![
                Setting::new("example.greeting", text_type::CLASS),
                Setting::new("example.limit", integer_type::CLASS).rule(positive),
                Setting::new("example.note", YES_NO_TYPE),
            ],
        ));
        Ok(())
    }

    fn preference_values(&self, _: &SystemConfiguration) -> Vec<(&'static str, Option<String>)> {
        vec![("example_mood", Some("happy".to_owned()))]
    }

    fn preferences(&self, _: &Services, _: &Object) -> Result<Vec<Field>, Throwable> {
        mood().map(|field| vec![field]).map_err(throwable)
    }

    fn preference_columns(&self, _: Location) -> Result<Vec<Field>, ValidatorError> {
        mood().map(|field| vec![field])
    }

    fn own_fields(
        &self,
        _: &FieldContext<'_>,
        owner: Owner,
        _: &Object,
    ) -> Result<Vec<OwnField>, Thrown> {
        field::all(owner)
    }

    fn own_columns(&self, owner: Owner, location: Location) -> Result<Vec<OwnField>, Thrown> {
        field::shown(owner, location)
    }

    fn invoice_calculators(&self) -> &'static [&'static dyn Calculator] {
        &[&invoice::CategoryCalculator]
    }

    fn invoice_number_generators(&self) -> &'static [&'static dyn NumberGenerator] {
        &[&invoice::CustomerNumber]
    }

    fn invoice_documents(&self) -> Vec<Document> {
        vec![invoice::document()]
    }

    fn change_invoice_documents(&self, _: &mut Vec<Document>, maximum: &mut usize) {
        *maximum = 50;
    }

    fn invoice_values(&self, model: &Model<'_>) -> Result<PhpArray, Thrown> {
        invoice::values(model)
    }

    fn invoice_line_values(&self, model: &Model<'_>, item: &Item) -> Result<PhpArray, Thrown> {
        invoice::line_values(model, item)
    }

    fn before_invoice(&self, model: &mut Model<'_>, document: &Document) -> Result<(), Thrown> {
        invoice::before(model, document)
    }

    fn after_invoice(
        &self,
        model: &Model<'_>,
        document: &Document,
        content: &mut Vec<u8>,
    ) -> Result<(), Thrown> {
        invoice::after(model, document, content)
    }

    fn change_calendar_configuration(&self, _: &User, configuration: &mut PhpArray) {
        configuration.insert("dayLimit", 7.into());
    }

    fn google_calendars(&self, user: &User) -> Vec<CalendarSource> {
        vec![calendar::google(user)]
    }

    fn calendar_sources(
        &self,
        _: &Services,
        user: &User,
    ) -> Result<Vec<CalendarSource>, Throwable> {
        Ok(calendar::sources(user))
    }

    fn change_drag_sources(
        &self,
        user: &User,
        maximum: i64,
        sources: &mut Vec<DragSource>,
    ) -> Result<(), Thrown> {
        if user.username() == "boss" {
            sources.push(calendar::breaks(maximum));
        }
        Ok(())
    }

    fn change_recent_activities(&self, _: &User, records: &mut Vec<Object>) -> Result<(), Thrown> {
        calendar::keep_billable(records)
    }

    fn boxes(&self, page: &DetailsPage<'_>) -> Vec<&'static str> {
        vec![match page {
            DetailsPage::Contract(_) => controller::YEAR_BOX,
            _ => controller::BOX,
        }]
    }

    fn reports(&self) -> &'static [Report] {
        &statistic::REPORTS
    }

    fn revenue(
        &self,
        _: &RequestDatabase,
        dates: Option<&(DateTimeImmutable, DateTimeImmutable)>,
        user: Option<i64>,
    ) -> Result<Vec<(String, f64)>, Thrown> {
        Ok(statistic::revenue(dates.is_none(), user))
    }

    fn change_statistics(
        &self,
        _: &RequestDatabase,
        _: budget::Owner,
        _: (Option<&DateTimeImmutable>, Option<&DateTimeImmutable>),
        statistics: &mut BTreeMap<i64, Statistic>,
    ) -> Result<(), Thrown> {
        statistic::add(statistics);
        Ok(())
    }

    /// Records of more than 8 hours are not in the reports.
    fn change_statistics_query(&self, query: &mut QueryBuilder) -> Result<(), Thrown> {
        query
            .and_where(vec!["t.duration <= :example".into()])?
            .set_parameter("example", statistic::LONGEST, None);
        Ok(())
    }

    fn maximum_export_items(&self) -> Option<i64> {
        Some(100)
    }

    fn contract_modes(&self) -> Vec<Arc<dyn WorkingTimeMode>> {
        vec![Arc::new(working_time::Week)]
    }

    fn change_working_times(
        &self,
        _: &RequestDatabase,
        _: &User,
        year: &mut Year,
        until: &DateTimeImmutable,
    ) -> Result<(), Thrown> {
        working_time::add_holidays(year, until);
        Ok(())
    }

    fn year_summaries(
        &self,
        _: &RequestDatabase,
        user: &User,
        year: &Year,
        until: &DateTimeImmutable,
    ) -> Result<Vec<YearSummary>, Thrown> {
        Ok(working_time::summaries(user, year, until))
    }

    fn record_calculators(&self) -> &'static [&'static dyn RecordCalculator] {
        &[&record::Extra, &record::Pause]
    }

    fn rounding_modes(&self) -> &'static [&'static dyn RoundingMode] {
        &[&record::Short]
    }

    fn tracking_modes(&self) -> &'static [&'static dyn PluginMode] {
        &[&record::Morning]
    }

    fn check_record(
        &self,
        _: &RuleContext,
        record: &Timesheet,
        context: &mut ExecutionContext,
    ) -> Result<(), ValidatorError> {
        record::check(record, context)
    }

    fn check_project(
        &self,
        _: &RuleContext,
        project: &Object,
        context: &mut ExecutionContext,
    ) -> Result<(), ValidatorError> {
        record::check_project(project, context)
    }

    fn before_mail(&self, mail: Mail<'_>, message: &mut Email) -> Result<(), Thrown> {
        mail::change(mail, message)
    }

    fn change_permissions(&self, sections: &mut Vec<(String, Vec<&'static str>)>) {
        sections.retain(|(title, _)| title != "Tags");
        if let Some((_, export)) = sections.iter_mut().find(|(title, _)| title == "Export") {
            export.retain(|name| *name != "create_export");
        }
        sections.push(("More".to_owned(), vec!["view_tag", "manage_tag"]));
    }

    fn script_texts(&self) -> &'static [(&'static str, &'static str, &'static str)] {
        &[("example.hello", "example.hello", "messages")]
    }

    fn change_menu(
        &self,
        menu: &mut MainMenu,
        is_granted: Checker<'_, Error>,
    ) -> Result<(), Error> {
        if is_granted("view_example", &Value::Null)? {
            let page = MenuItem::page("example", "example.title", ROUTE, "fas fa-flask");
            menu.apps.add(page.with_child_routes(&["example_clear"]));
        }
        if let Some(reporting) = menu.item("reporting") {
            let page = MenuItem::page("example_report", "example", ROUTE, "reporting");
            reporting.add(page);
        }
        Ok(())
    }

    fn change_actions(&self, buttons: &Buttons<'_>, actions: &mut Actions) -> Result<(), Error> {
        let context = buttons.context;
        match buttons.name {
            "example" => {
                if (context.is_granted)("system_configuration", &Value::Null)? {
                    let section = php_array!["section" => "example"];
                    let url = context.path("system_configuration_section", section)?;
                    actions.add("settings", php_array!["url" => url, "title" => "settings"]);
                }
                actions.add_divider();
                actions.add("help", php_array!["url" => HOMEPAGE, "target" => "_blank"]);
            }
            "customer" => {
                let customer = buttons.payload.get(&Key::from("customer"));
                let Some(customer) = customer.and_then(Value::as_object) else {
                    return Ok(());
                };
                let id = id_of(customer)?.map_or(Value::Null, Value::Int);
                let url = context.path(ROUTE, php_array!["customer" => id])?;
                actions.add(
                    "example",
                    php_array!["title" => "example.title", "url" => url],
                );
                let url = context.path(ROUTE, PhpArray::new())?;
                let list = php_array!["title" => "example.events", "url" => url];
                actions.add_to_submenu("filter", "example", list);
            }
            "tags" => actions.remove("create"),
            _ => {}
        }
        Ok(())
    }

    fn content(&self, place: Place, page: &PageView<'_>) -> Result<String, Error> {
        match (place, page.user) {
            (Place::Stylesheet, _) => {
                Ok("<style>#example-note { border-style: dashed }</style>".to_owned())
            }
            (Place::ContentBefore, Some(user))
                if page.configuration.find("example.note").is_truthy() =>
            {
                let text = RequestTranslator::new(page.locale.to_owned()).trans(
                    Some(b"example.note"),
                    &php_array!["%name%" => user.display_name()],
                    None,
                    None,
                )?;
                let text = htmlspecialchars(&text);
                let text = String::from_utf8_lossy(&text);
                Ok(format!(
                    "<div class=\"alert\" id=\"example-note\">{text}</div>"
                ))
            }
            _ => Ok(String::new()),
        }
    }

    fn on_event(&self, event: &Event<'_>) -> Result<(), Thrown> {
        let id =
            |record| Ok::<_, Thrown>(id_of(record)?.map_or_else(String::new, |id| id.to_string()));
        let records: Vec<_> = event.records.iter().map(id).collect::<Result<_, _>>()?;
        let other = match (event.previous_status, event.other) {
            (Some(status), _) => status.to_owned(),
            (None, Some(other)) => id(other)?,
            (None, None) => String::new(),
        };
        event_log::add(event.database, &event.name(), &records.join(","), &other)
    }
}
