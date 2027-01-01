//! `src/Plugin/` and the events of `src/Event/`: the plugins of this program.
//!
//! A plugin of Kimai is a PHP bundle, which cannot run here. A plugin for this
//! program is a crate with a type that implements [`Plugin`]. A small program
//! gives it to [`crate::program::run`], and then it is a part of that program.
//! `plugins/example` is an example that uses each part.

mod event;

/// The translations that `build.rs` of a plugin listed with
/// `plugin_build::plugin`: the static `TRANSLATIONS`.
#[macro_export]
macro_rules! plugin_translations {
    () => {
        /// The files of `translations/`.
        static TRANSLATIONS: &[$crate::twig::translator::Messages] =
            include!(concat!(env!("OUT_DIR"), "/translations.rs"));
    };
}

/// The files for the browser that `build.rs` of a plugin listed with
/// `plugin_build::plugin`: the static `FILES`.
#[macro_export]
macro_rules! plugin_files {
    () => {
        /// The files of `public/`.
        static FILES: &[$crate::plugin::PublicFile] =
            include!(concat!(env!("OUT_DIR"), "/files.rs"));
    };
}

/// The templates that `build.rs` of a plugin compiled with
/// `plugin_build::plugin`: the module `templates`. The package needs the
/// dependency `twig`.
#[macro_export]
macro_rules! plugin_templates {
    () => {
        /// What `build.rs` made of `templates/`.
        #[expect(clippy::all, reason = "generated code")]
        mod templates {
            include!(concat!(env!("OUT_DIR"), "/templates.rs"));
        }
    };
}

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use serde_json::{Map, Value as Json};
use symfony_console::ConsoleError;
use symfony_console::application::SharedCommand;
use symfony_event_dispatcher::EventDispatcherInterface;
use symfony_form::form_interface::FormRef;
use symfony_form::form_type_extension_interface::FormTypeExtensionRef;
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_foundation::request_matcher_interface::RequestMatcherInterface;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_mime::Email;
use symfony_routing::url_generator::ReferenceType;
use symfony_security_core::user::user_provider_interface::UserProviderInterface;
use symfony_security_http::authentication::authenticator_manager::AuthenticatorInterface;
use symfony_validator::constraint_validator::ConstraintValidatorInterface;
use symfony_validator::context::execution_context::ExecutionContext;
use symfony_validator::exception::Error as ValidatorError;
use symfony_validator::mapping::class_metadata::ClassMetadata;
use twig::Error;
use twig::environment::Environment;
use twig::loader::CompiledEntry;

pub use self::event::{Event, Kind, Moment, Subject, dispatch};
use crate::budget::{self, Statistic};
use crate::calendar::{CalendarSource, DragSource};
use crate::configuration::SystemConfiguration;
use crate::doctrine::RequestDatabase;
use crate::export::OwnExporter;
use crate::form::FormContext;
use crate::invoice::calculator::Calculator;
use crate::invoice::document::{Document, OwnRenderer};
use crate::invoice::entry::Entry;
use crate::invoice::item::Item;
use crate::invoice::model::Model;
use crate::invoice::number::NumberGenerator;
use crate::invoice::picture::Picture;
use crate::json;
use crate::mail::Mail;
use crate::menu::{Badge, Checker, MainMenu, MenuItem};
use crate::migrations::Migrations;
use crate::own_field::{self, FieldContext, OwnField, Owner};
use crate::page_actions::{Actions, Buttons};
use crate::reporting::Report;
use crate::repository::project_report::Period;
use crate::repository::query::TimesheetQuery;
use crate::routing::Router;
use crate::security::permissions::RolePermissionManager;
pub use crate::security::voter::OwnVoter;
use crate::services::Services;
use crate::system_setting::Section;
use crate::timesheet::PluginMode;
use crate::timesheet::calculators::RecordCalculator;
use crate::timesheet::record::Timesheet;
use crate::timesheet::rounding::RoundingMode;
use crate::twig::object::view_object;
use crate::twig::translator::Messages;
use crate::user::User;
use crate::user::preference::Field;
use crate::validator::RuleContext;
use crate::widget::dashboard::Usual;
use crate::widget::{self, Widget};
use crate::wizard::Step;
use crate::working_time::mode::WorkingTimeMode;
use crate::working_time::summary::YearSummary;
use crate::working_time::year::Year;

/// A page with the details of something, to which a plugin can add boxes.
#[derive(Debug, Clone, Copy)]
pub enum DetailsPage<'a> {
    Activity(&'a Object),
    Customer(&'a Object),
    Project(&'a Object),
    /// The working times of a user.
    Contract(&'a Year),
}

/// The controllers of the boxes in such a page.
pub(crate) fn boxes(page: &DetailsPage<'_>) -> PhpArray {
    let boxes = plugins().iter().flat_map(|plugin| plugin.boxes(page));
    PhpArray::list(boxes.map(Value::from))
}

/// `PluginMetadata`.
#[derive(Debug, Clone, Copy)]
pub struct Metadata {
    /// A name that no other plugin has, such as that of the bundle.
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub version: &'static str,
    pub homepage: &'static str,
}

/// A file for the browser: its name below `public/`, and its content.
pub type PublicFile = (&'static str, &'static [u8]);

impl Metadata {
    /// The address of a file, as `assets:install` of Symfony makes it:
    /// `/bundles/example/js/list.js` for the plugin `ExampleBundle`.
    pub fn public_path(&self, file: &str) -> String {
        let name = self.id.to_lowercase();
        let name = name.strip_suffix("bundle").unwrap_or(&name);
        format!("/bundles/{name}/{file}")
    }

    /// The object for a template.
    pub fn view(&self) -> Value {
        let metadata = view_object(
            "App\\Plugin\\PluginMetadata",
            [
                ("name", self.name.into()),
                ("description", self.description.into()),
                ("version", self.version.into()),
                ("homepage", self.homepage.into()),
            ],
        );
        view_object(
            "App\\Plugin\\Plugin",
            [
                ("id", self.id.into()),
                ("name", self.name.into()),
                ("metadata", metadata),
            ],
        )
    }
}

/// The place in a page to which a plugin adds HTML: `ThemeEvent`,
/// `ThemeEventMenuStart` and `ThemeEventMenuEnd`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Javascript,
    Stylesheet,
    HtmlHead,
    ContentBefore,
    ContentStart,
    Toolbar,
    ContentEnd,
    ContentAfter,
    MenuStart,
    MenuEnd,
}

impl Place {
    /// The place with the name that a template gives.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name.trim_start_matches('\\') {
            "app.theme.javascript" => Self::Javascript,
            "app.theme.css" => Self::Stylesheet,
            "app.theme.html_head" => Self::HtmlHead,
            "app.theme.content_before" => Self::ContentBefore,
            "app.theme.content_start" => Self::ContentStart,
            "app.theme.toolbar" => Self::Toolbar,
            "app.theme.content_end" => Self::ContentEnd,
            "app.theme.content_after" => Self::ContentAfter,
            "App\\Event\\ThemeEventMenuStart" => Self::MenuStart,
            "App\\Event\\ThemeEventMenuEnd" => Self::MenuEnd,
            _ => return None,
        })
    }
}

/// A page for which a plugin gives HTML.
pub struct PageView<'a> {
    pub router: &'a Router,
    /// Answers if the user has a right.
    pub is_granted: Checker<'a, Error>,
    /// The user who is signed in.
    pub user: Option<&'a User>,
    pub locale: &'a str,
    pub configuration: &'a SystemConfiguration,
    pub database: &'a RequestDatabase,
    /// What the roles permit. It also knows the teams of the user.
    pub permissions: &'a RolePermissionManager,
    /// `DATA_DIR`.
    pub data: &'a Path,
    /// The name of the route.
    pub route: Option<&'a str>,
    /// `twig` of the page.
    pub twig: &'a Environment,
}

impl PageView<'_> {
    /// `renderView($template)`: the HTML of a template, which has the same
    /// global values as the page.
    ///
    /// # Errors
    ///
    /// What the template throws.
    pub fn render(&self, template: &str, parameters: PhpArray) -> Result<String, Error> {
        let html = self.twig.render(template.as_bytes(), parameters)?;
        Ok(String::from_utf8_lossy(&html).into_owned())
    }

    /// The path of a route, in the language of the page.
    ///
    /// # Errors
    ///
    /// The route does not exist, or a parameter is missing.
    pub fn path(&self, route: &str, parameters: PhpArray) -> Result<String, Error> {
        let reference = ReferenceType::AbsolutePath;
        let path = self
            .router
            .generate(route.as_bytes(), parameters, reference);
        let path = path.map_err(|error| Error::runtime(error.to_string(), -1, None))?;
        Ok(path.to_string_lossy().into_owned())
    }

    /// A value for a script in the page: JSON without the characters that end
    /// the script.
    ///
    /// # Errors
    ///
    /// JSON does not have the value.
    pub fn script_value(value: &Value) -> Result<String, Error> {
        json::script_value(value)
            .ok_or_else(|| Error::runtime("The value is not valid JSON.", -1, None))
    }
}

/// A way to sign in for the API that belongs to a plugin.
pub struct ApiFirewall {
    /// `request_matcher`.
    pub matcher: Arc<dyn RequestMatcherInterface>,
    /// `custom_authenticators`.
    pub authenticator: Arc<dyn AuthenticatorInterface>,
}

/// A class of `Entity/`, with a table of the plugin.
pub struct EntityClass {
    /// The name of the class in PHP.
    pub class: &'static str,
    /// The `#[ORM\...]` attributes, with [`crate::doctrine::mapping::property`].
    pub mapping: fn(),
    /// The methods for the forms and the templates, with
    /// [`crate::doctrine::methods`].
    pub methods: fn(),
    /// The `#[Assert\...]` attributes.
    pub rules: fn(&mut ClassMetadata) -> Result<(), ValidatorError>,
}

/// The part of the settings file that belongs to a plugin.
pub struct OwnPart {
    /// The key in the file, such as `demo`.
    pub name: &'static str,
    /// Refuses values that are not valid. A part that is not in the file is
    /// `null`.
    pub check: fn(&Value) -> Result<(), String>,
}

/// A plugin. Each method has an answer for a plugin that does not need it.
pub trait Plugin: Send + Sync {
    /// The name and the version.
    fn metadata(&self) -> Metadata;

    /// `prepend()`: settings in the form of `SETTINGS_FILE`, such as the
    /// permissions of the plugin and the roles that have them. The settings of
    /// the installation replace them.
    fn settings(&self) -> &'static str {
        ""
    }

    /// `registerBundleConfiguration()`: the own settings with their first
    /// values. A name starts with that of the plugin, as in `demo.color`.
    fn configuration(&self) -> Vec<(&'static str, Value)> {
        Vec::new()
    }

    /// `configure()`: the part of `SETTINGS_FILE` that belongs to the plugin,
    /// next to `kimai`. [`crate::settings::current`] has its values.
    fn own_part(&self) -> Option<OwnPart> {
        None
    }

    /// The routes, in the form of `config/routes.json`.
    fn routes(&self) -> &'static str {
        "{}"
    }

    /// The controllers of the routes.
    fn controllers(&self, _: &Arc<Services>) -> Vec<Class> {
        Vec::new()
    }

    /// The templates that the crate `plugin-build` compiled.
    fn templates(&self) -> &'static [CompiledEntry] {
        &[]
    }

    /// The files of `translations/` that the crate `plugin-build` found.
    fn translations(&self) -> &'static [Messages] {
        &[]
    }

    /// The files for the browser, from [`plugin_files!`](crate::plugin_files).
    /// See [`Metadata::public_path`] for their address.
    fn files(&self) -> &'static [PublicFile] {
        &[]
    }

    /// The changes of the database. `kimai:install` executes them after those
    /// of the program.
    fn migrations(&self) -> Option<Migrations> {
        None
    }

    /// The classes of `Entity/`.
    fn entities(&self) -> &'static [EntityClass] {
        &[]
    }

    /// The console commands.
    ///
    /// # Errors
    ///
    /// A definition is not valid.
    fn commands(&self) -> Result<Vec<SharedCommand>, ConsoleError> {
        Ok(Vec::new())
    }

    /// The boxes for the dashboard.
    fn widgets(&self) -> Vec<Arc<dyn Widget>> {
        Vec::new()
    }

    /// `setOption($name, $value)`: first values for the options of a box, also
    /// one of the program. The options that the user stored replace them.
    ///
    /// # Errors
    ///
    /// A voter does not answer.
    fn widget_options(&self, _: &widget::Context<'_>, _id: &str) -> Result<PhpArray, Thrown> {
        Ok(PhpArray::new())
    }

    /// `DashboardEvent`: changes the boxes of a user who selected none.
    fn change_dashboard(&self, _user: i64, _boxes: &mut Usual) {}

    /// `PermissionSectionsEvent`: titles for the page with the permissions,
    /// each with a part of the names of its permissions.
    fn permission_sections(&self) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    /// `SystemConfigurationEvent`: changes the sections of the system settings.
    ///
    /// # Errors
    ///
    /// A rule is not valid.
    fn change_system_settings(&self, _: &mut Vec<Section>) -> Result<(), ValidatorError> {
        Ok(())
    }

    /// `UserPreferenceEvent`: the names of more preferences of a user, with
    /// their first values.
    fn preference_values(&self, _: &SystemConfiguration) -> Vec<(&'static str, Option<String>)> {
        Vec::new()
    }

    /// The fields of the preferences of a user, for the user who is signed in.
    ///
    /// # Errors
    ///
    /// A rule is not valid, or a voter does not answer.
    fn preferences(&self, _: &Services, _user: &Object) -> Result<Vec<Field>, Throwable> {
        Ok(Vec::new())
    }

    /// `UserPreferenceDisplayEvent`: the preferences that the list of the users
    /// or a file has as columns. Only the name, the type and the options of the
    /// fields count.
    ///
    /// # Errors
    ///
    /// A rule is not valid.
    fn preference_columns(&self, _: own_field::Location) -> Result<Vec<Field>, ValidatorError> {
        Ok(Vec::new())
    }

    /// `CustomerMetaDefinitionEvent`, `TimesheetMetaDefinitionEvent` and others:
    /// the own fields of an entity. The entity can be new.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn own_fields(
        &self,
        _: &FieldContext<'_>,
        _: Owner,
        _: &Object,
    ) -> Result<Vec<OwnField>, Thrown> {
        Ok(Vec::new())
    }

    /// The priority of the listener for [`Plugin::own_fields`]: a plugin with a
    /// larger number comes first, and equal numbers keep the order of the
    /// plugins. Most of the plugins for Kimai have this one.
    fn own_fields_priority(&self) -> i32 {
        200
    }

    /// `CustomerMetaDisplayEvent`, `TimesheetMetaDisplayEvent` and others: the
    /// own fields that a list has as columns.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn own_columns(&self, _: Owner, _: own_field::Location) -> Result<Vec<OwnField>, Thrown> {
        Ok(Vec::new())
    }

    /// `InvoiceItemRepositoryInterface::getInvoiceItemsForQuery($query)`: more
    /// things that an invoice bills, such as expenses.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn invoice_entries(
        &self,
        _: &RequestDatabase,
        _: &TimesheetQuery,
    ) -> Result<Vec<Entry>, Thrown> {
        Ok(Vec::new())
    }

    /// `InvoiceItemRepositoryInterface::setExported($invoiceItems)`: the
    /// entries of an invoice, also those of the program and of other plugins.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn export_invoice_entries(&self, _: &RequestDatabase, _: &[Entry]) -> Result<(), Thrown> {
        Ok(())
    }

    /// `CalculatorInterface` of the invoices: more ways to make the lines of an
    /// invoice.
    fn invoice_calculators(&self) -> &'static [&'static dyn Calculator] {
        &[]
    }

    /// `NumberGeneratorInterface`.
    fn invoice_number_generators(&self) -> &'static [&'static dyn NumberGenerator] {
        &[]
    }

    /// `RendererInterface`: more kinds of documents for invoices.
    fn invoice_renderers(&self) -> &'static [&'static dyn OwnRenderer] {
        &[]
    }

    /// The templates for invoices in the `templates` directory of the plugin.
    fn invoice_documents(&self) -> Vec<Document> {
        Vec::new()
    }

    /// `InvoiceDocumentsEvent`: changes the list in the page for uploads, and
    /// how many documents there can be.
    fn change_invoice_documents(&self, _: &mut Vec<Document>, _maximum: &mut usize) {}

    /// `InvoiceModelHydrator`: more values for the templates of an invoice. A
    /// value replaces the one of the program with the same name.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn invoice_values(&self, _: &Model<'_>) -> Result<PhpArray, Thrown> {
        Ok(PhpArray::new())
    }

    /// The pictures for the Word documents and the workbooks of an invoice.
    ///
    /// # Errors
    ///
    /// The plugin cannot make them. The page shows the error.
    fn invoice_pictures(&self, _: &Model<'_>) -> Result<Vec<Picture>, Thrown> {
        Ok(Vec::new())
    }

    /// `InvoiceItemHydrator`: more values for a line of an invoice.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn invoice_line_values(&self, _: &Model<'_>, _: &Item) -> Result<PhpArray, Thrown> {
        Ok(PhpArray::new())
    }

    /// Changes the lines and the sums of a new invoice.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn change_invoice_sums(&self, _: &mut Model<'_>) -> Result<(), Thrown> {
        Ok(())
    }

    /// `InvoicePreRenderEvent`: before the program makes the file of an
    /// invoice. An error stops it.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn before_invoice(&self, _: &mut Model<'_>, _: &Document) -> Result<(), Thrown> {
        Ok(())
    }

    /// `InvoicePostRenderEvent`: can change the content of the file.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn after_invoice(
        &self,
        _: &Model<'_>,
        _: &Document,
        _content: &mut Vec<u8>,
    ) -> Result<(), Thrown> {
        Ok(())
    }

    /// `CalendarConfigurationEvent`: changes the values for the script of the
    /// calendar.
    fn change_calendar_configuration(&self, _: &User, _: &mut PhpArray) {}

    /// `CalendarGoogleSourceEvent`: more calendars of Google. The page shows
    /// them only when the settings have a key for Google.
    fn google_calendars(&self, _: &User) -> Vec<CalendarSource> {
        Vec::new()
    }

    /// `CalendarSourceEvent`: more calendars.
    ///
    /// # Errors
    ///
    /// A route does not exist, or a voter does not answer.
    fn calendar_sources(&self, _: &Services, _: &User) -> Result<Vec<CalendarSource>, Throwable> {
        Ok(Vec::new())
    }

    /// `CalendarDragAndDropSourceEvent`: changes the boxes with entries that
    /// the user can drag into the calendar.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn change_drag_sources(
        &self,
        _: &User,
        _maximum: i64,
        _: &mut Vec<DragSource>,
    ) -> Result<(), Thrown> {
        Ok(())
    }

    /// `RecentActivityEvent`: changes the list of the newest records of a user,
    /// in the calendar and in the API.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn change_recent_activities(&self, _: &User, _: &mut Vec<Object>) -> Result<(), Thrown> {
        Ok(())
    }

    /// `CustomerDetailControllerEvent`, `ProjectDetailControllerEvent`,
    /// `ActivityDetailControllerEvent` and `WorkContractDetailControllerEvent`:
    /// the controllers of more boxes, such as `Example::box`. A controller gets
    /// the attributes `customer`, `project` or `activity` and `page`, or `year`
    /// and `boxConfiguration`.
    fn boxes(&self, _: &DetailsPage<'_>) -> Vec<&'static str> {
        Vec::new()
    }

    /// `ReportingEvent`: more reports.
    fn reports(&self) -> &'static [Report] {
        &[]
    }

    /// The priority of the listener for `ReportingEvent`: a plugin with a
    /// higher one adds its reports first.
    fn reports_priority(&self) -> i32 {
        0
    }

    /// Changes the order of the reports that the user can see, or removes some.
    fn change_reports(&self, _: &mut Vec<Report>) {}

    /// The days of the records that the report about a project sums up. The
    /// plugin adds a field to the form, which the user sent.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn project_period(
        &self,
        _: &Services,
        _form: &FormRef,
        _project: &Value,
    ) -> Result<Option<Period>, Throwable> {
        Ok(None)
    }

    /// `RevenueStatisticEvent`, and `UserRevenueStatisticEvent` with the id of
    /// a user: amounts with their currencies that the boxes of the dashboard
    /// add to those of the records. Without dates, it is for all time.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn revenue(
        &self,
        _: &RequestDatabase,
        _: Option<&(DateTimeImmutable, DateTimeImmutable)>,
        _user: Option<i64>,
    ) -> Result<Vec<(String, f64)>, Thrown> {
        Ok(Vec::new())
    }

    /// `TimeReportSummaryEvent` of the plugin `FortnoxBundle`: lines above the
    /// records in the report of a project.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn time_report_lines(
        &self,
        _: &RequestDatabase,
        _project: &Object,
        _: (&DateTimeImmutable, &DateTimeImmutable),
    ) -> Result<Vec<String>, Thrown> {
        Ok(Vec::new())
    }

    /// `ActivityStatisticEvent`, `CustomerStatisticEvent`,
    /// `ProjectStatisticEvent`, `ActivityBudgetStatisticEvent` and
    /// `ProjectBudgetStatisticEvent`: changes what the records of some entities
    /// between two dates add up to. The program calls it for each period, by
    /// the ids of the entities.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn change_statistics(
        &self,
        _: &RequestDatabase,
        _: budget::Owner,
        _: (Option<&DateTimeImmutable>, Option<&DateTimeImmutable>),
        _: &mut BTreeMap<i64, Statistic>,
    ) -> Result<(), Thrown> {
        Ok(())
    }

    /// `TimesheetStatisticsQueryEvent`: changes the query for the sums of the
    /// records in the reports. The records have the alias `t`.
    ///
    /// # Errors
    ///
    /// What the query reports.
    fn change_statistics_query(&self, _: &mut QueryBuilder) -> Result<(), Thrown> {
        Ok(())
    }

    /// `ExportItemsQueryEvent`: the largest number of records that a user can
    /// export at one time.
    fn maximum_export_items(&self) -> Option<i64> {
        None
    }

    /// `WorkingTimeMode`: more kinds of contracts.
    fn contract_modes(&self) -> Vec<Arc<dyn WorkingTimeMode>> {
        Vec::new()
    }

    /// `WorkingTimeYearEvent`: changes the working times of a user, for example
    /// with the holidays. The days after the given moment have no times yet.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn change_working_times(
        &self,
        _: &RequestDatabase,
        _: &User,
        _: &mut Year,
        _until: &DateTimeImmutable,
    ) -> Result<(), Thrown> {
        Ok(())
    }

    /// `WorkingTimeYearSummaryEvent`: rows for the table above the working
    /// times.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn year_summaries(
        &self,
        _: &RequestDatabase,
        _: &User,
        _: &Year,
        _until: &DateTimeImmutable,
    ) -> Result<Vec<YearSummary>, Thrown> {
        Ok(Vec::new())
    }

    /// `CalculatorInterface` of the records.
    fn record_calculators(&self) -> &'static [&'static dyn RecordCalculator] {
        &[]
    }

    /// `RoundingInterface`: more modes for the roundings in the settings.
    fn rounding_modes(&self) -> &'static [&'static dyn RoundingMode] {
        &[]
    }

    /// The minutes to which the duration of this record is rounded, in place of
    /// the number in the settings. With 0, the duration is not rounded.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn duration_step(&self, _: &Timesheet) -> Result<Option<i64>, Thrown> {
        Ok(None)
    }

    /// `TrackingModeInterface`: more ways to record the time.
    fn tracking_modes(&self) -> &'static [&'static dyn PluginMode] {
        &[]
    }

    /// `TimesheetConstraint`: a rule for a record. [`violate`] refuses it.
    ///
    /// [`violate`]: crate::validator::violate
    ///
    /// # Errors
    ///
    /// The rule cannot be checked.
    fn check_record(
        &self,
        _: &RuleContext,
        _: &Timesheet,
        _: &mut ExecutionContext,
    ) -> Result<(), ValidatorError> {
        Ok(())
    }

    /// `ProjectConstraint`: a rule for a project.
    ///
    /// # Errors
    ///
    /// The rule cannot be checked.
    fn check_project(
        &self,
        _: &RuleContext,
        _: &Object,
        _: &mut ExecutionContext,
    ) -> Result<(), ValidatorError> {
        Ok(())
    }

    /// `EmailEvent`, `UserEmailEvent`, `EmailSelfRegistrationEvent` and
    /// `EmailPasswordResetEvent`: changes a mail before the program sends it.
    /// An error stops it.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn before_mail(&self, _: Mail<'_>, _: &mut Email) -> Result<(), Thrown> {
        Ok(())
    }

    /// `PermissionsEvent`: changes the rows of the page with the permissions.
    /// Each section has a title and the names of its permissions.
    fn change_permissions(&self, _: &mut Vec<(String, Vec<&'static str>)>) {}

    /// The validators of the own constraints. Each has the name of its class.
    fn validators(
        &self,
        _: &Arc<RuleContext>,
    ) -> Vec<(String, Arc<dyn ConstraintValidatorInterface>)> {
        Vec::new()
    }

    /// `ThemeJavascriptTranslationsEvent`: texts for the scripts, each with its
    /// name in the scripts, its key and its translation domain.
    fn script_texts(&self) -> &'static [(&'static str, &'static str, &'static str)] {
        &[]
    }

    /// `WizardEvent`: more pages that a new user sees first.
    fn wizard_steps(&self) -> &'static [Step] {
        &[]
    }

    /// `ConfigureMainMenuEvent`: adds items to the menu of a user.
    ///
    /// # Errors
    ///
    /// What a voter reports.
    fn change_menu(&self, _: &mut MainMenu, _: Checker<'_, Error>) -> Result<(), Error> {
        Ok(())
    }

    /// The priority of the listener for `ConfigureMainMenuEvent`: a plugin
    /// with a higher one changes the menu first. Most plugins for Kimai use
    /// this number.
    fn menu_priority(&self) -> i32 {
        100
    }

    /// `UserDetailsEvent`: changes the links in the menu of the account.
    ///
    /// # Errors
    ///
    /// What a voter reports.
    fn change_user_links(
        &self,
        _: &Services,
        _: &mut Vec<MenuItem>,
        _: Checker<'_, Error>,
    ) -> Result<(), Error> {
        Ok(())
    }

    /// The badges for items of the main menu, by the name of the item. This is
    /// not in [`Self::change_menu`], because only a page shows them.
    ///
    /// # Errors
    ///
    /// What a voter or the database reports.
    fn menu_badges(&self, _: &PageView<'_>) -> Result<Vec<(&'static str, Badge)>, Error> {
        Ok(Vec::new())
    }

    /// `PageActionsEvent`: changes the buttons of a page or a record.
    ///
    /// # Errors
    ///
    /// What a voter or a route reports.
    fn change_actions(&self, _: &Buttons<'_>, _: &mut Actions) -> Result<(), Error> {
        Ok(())
    }

    /// `tabler_bundle.icons`, which a compiler pass of a plugin changes: the
    /// names of icons, with `_` in place of `-`, and their CSS classes.
    fn icons(&self) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    /// `ThemeEvent`: HTML for a place in a page.
    ///
    /// # Errors
    ///
    /// The HTML cannot be made.
    fn content(&self, _: Place, _: &PageView<'_>) -> Result<String, Error> {
        Ok(String::new())
    }

    /// The priority of the listener for a [`Place`]: a plugin with a larger
    /// number comes first, and equal numbers keep the order of the plugins.
    fn content_priority(&self) -> i32 {
        0
    }

    /// `Form/`: the types of the forms of the plugin.
    fn form_types(&self, _: &Arc<FormContext>) -> Vec<Arc<dyn FormTypeInterface>> {
        Vec::new()
    }

    /// The classes of the forms with the interface `ApiFormInterface`: those for
    /// the data that a client of the API sends.
    fn api_forms(&self) -> &'static [&'static str] {
        &[]
    }

    /// `twig.form_themes`: the templates with the blocks of those types.
    fn form_themes(&self) -> &'static [&'static str] {
        &[]
    }

    /// The extensions of forms (`AbstractTypeExtension`).
    fn form_extensions(&self, _: &Arc<FormContext>) -> Vec<FormTypeExtensionRef> {
        Vec::new()
    }

    /// Changes the formats of a language (`kimai.languages`), such as `time`.
    fn change_locale(&self, _: &mut Map<String, Json>) {}

    /// The text of a duration in the pages, in place of the hours and minutes:
    /// a Twig filter with the name `duration`.
    fn duration(&self, _seconds: i64) -> Option<String> {
        None
    }

    /// `TimesheetExportInterface`: more file formats for a list of time
    /// records. A format with the id of another one takes its place.
    fn timesheet_exporters(&self) -> Vec<Arc<dyn OwnExporter>> {
        Vec::new()
    }

    /// `ExportRendererInterface`: more file formats for the export page. A
    /// format with the id of another one takes its place.
    fn exporters(&self) -> Vec<Arc<dyn OwnExporter>> {
        Vec::new()
    }

    /// Ways to sign in, for the pages. The program tries them after its own.
    /// `internal` has only the users of the database.
    ///
    /// # Errors
    ///
    /// A setting is not valid.
    fn authenticators(
        &self,
        _: &Arc<Services>,
        _internal: &Arc<dyn UserProviderInterface>,
    ) -> Result<Vec<Arc<dyn AuthenticatorInterface>>, Throwable> {
        Ok(Vec::new())
    }

    /// Ways to sign in for one request of a client of the API. The first one
    /// that matches the request takes the place of the access tokens.
    ///
    /// # Errors
    ///
    /// A setting is not valid.
    fn api_firewalls(&self, _: &Arc<Services>) -> Result<Vec<ApiFirewall>, Throwable> {
        Ok(Vec::new())
    }

    /// `serializer.pre_serialize`: the API writes an entity. The plugin can
    /// change the entity, which is not stored.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn before_api_answer(&self, _: &Object) -> Result<(), Thrown> {
        Ok(())
    }

    /// `serializer.post_serialize`: changes the values that the API writes
    /// for an entity.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn change_api_answer(&self, _: &Object, _: &mut PhpArray) -> Result<(), Thrown> {
        Ok(())
    }

    /// Listeners for the events of Symfony, such as `kernel.request`,
    /// `kernel.controller` or `LoginFailureEvent`. See [`listen`]. The method
    /// runs for each request, one time for the pages and one time for the
    /// sign-in with a token of the API, which has its own dispatcher.
    ///
    /// [`listen`]: crate::event_subscriber::listen
    ///
    /// # Errors
    ///
    /// The dispatcher refuses a listener.
    fn listeners(
        &self,
        _: &Arc<Services>,
        _: &dyn EventDispatcherInterface,
    ) -> Result<(), Throwable> {
        Ok(())
    }

    /// Decides what a user can do with the entities of this plugin.
    fn voters(&self) -> &'static [&'static dyn OwnVoter] {
        &[]
    }

    /// `postPersist` and `postUpdate` of `Configuration`: a setting has
    /// another value now.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn setting_stored(&self, _: &EntityManager, _name: &str, _: &Value) -> Result<(), Thrown> {
        Ok(())
    }

    /// Something happens to a record. An error stops it.
    ///
    /// # Errors
    ///
    /// What the plugin reports.
    fn on_event(&self, _: &Event<'_>) -> Result<(), Thrown> {
        Ok(())
    }
}

/// The plugins of this program.
static PLUGINS: OnceLock<Vec<Box<dyn Plugin>>> = OnceLock::new();

/// Names the plugins of this program. Call it before everything else, because
/// the program reads the routes, the settings and the templates only one time.
///
/// # Errors
///
/// The program has its plugins already, or two of them have the same id.
pub fn install(plugins: Vec<Box<dyn Plugin>>) -> Result<(), String> {
    let mut ids: Vec<_> = plugins.iter().map(|plugin| plugin.metadata().id).collect();
    ids.sort_unstable();
    if let Some([id, _]) = ids.array_windows().find(|[one, other]| one == other) {
        return Err(format!("two plugins have the id {id}"));
    }
    PLUGINS
        .set(plugins)
        .map_err(|_| "the plugins are installed already".to_owned())
}

/// The entities of all plugins.
pub(crate) fn plugin_entities() -> impl Iterator<Item = &'static EntityClass> {
    plugins().iter().flat_map(|plugin| plugin.entities())
}

/// `PluginManager::getPlugins()`.
pub fn plugins() -> &'static [Box<dyn Plugin>] {
    PLUGINS.get().map_or(&[], Vec::as_slice)
}

/// The names and versions of the plugins.
pub fn metadata() -> impl Iterator<Item = Metadata> {
    plugins().iter().map(|plugin| plugin.metadata())
}
