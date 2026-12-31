//! `src/Command/InvoiceCreateCommand.php`: makes the invoices of customers or
//! projects.

use php2rs_compatibility_tools::date::DateTimeZone;
use php2rs_compatibility_tools::date::object::thrown;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_console::command::command::Command;
use symfony_console::helper::table::Table;
use symfony_console::helper::table_cell::Cell;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::{VALUE_OPTIONAL, VALUE_REQUIRED};
use symfony_console::output::output::OutputInterface;
use symfony_console::style::symfony_style::SymfonyStyle;
use symfony_http_kernel::exception::Throwable;

use super::environment::Environment;
use super::information::cells;
use super::selection::{DefaultEnd, Directory, exported, period, unique_name};
use super::{
    ConsoleCommand, Definition, Result, SUCCESS, Stop, exception, filled, flag, has_flag, option,
    value,
};
use crate::controller::invoice_file::{archive, create, model, preview};
use crate::date_time_factory::DateTimeFactory;
use crate::doctrine::entity::{id, read_text, related};
use crate::doctrine::mapping::{CUSTOMER, INVOICE_TEMPLATE, PROJECT};
use crate::error::throwable;
use crate::invoice::model::Query;
use crate::repository::query::{Order, State, TimesheetQuery};
use crate::repository::timesheet;
use crate::search_term::SearchTerm;
use crate::timesheet::record::Timesheet;
use crate::user::User;

type Outcome<T> = std::result::Result<T, Stop>;

/// What gets one invoice.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Subject {
    Customer,
    Project,
}

impl Subject {
    const fn name(self) -> &'static str {
        match self {
            Self::Customer => "customer",
            Self::Project => "project",
        }
    }

    const fn class(self) -> &'static str {
        match self {
            Self::Customer => CUSTOMER,
            Self::Project => PROJECT,
        }
    }
}

/// Which customers or projects get an invoice.
enum Selection {
    /// The ids, as the user wrote them.
    Ids(Subject, Vec<String>),
    /// All that have records in the period.
    Active(Subject),
}

impl Selection {
    /// The options `customer`, `project`, `by-customer` and `by-project`.
    fn new(input: &Input) -> Outcome<Self> {
        let by_customer = has_flag(input, "by-customer")?;
        let by_project = has_flag(input, "by-project")?;
        if by_customer && by_project {
            return Err("You cannot mix \"by-customer\" and \"by-project\"".into());
        }
        for subject in [Subject::Customer, Subject::Project] {
            if let Some(ids) = filled(input, subject.name())? {
                let ids = ids.split(',').map(ToOwned::to_owned).collect();
                return Ok(Self::Ids(subject, ids));
            }
        }
        if by_customer {
            return Ok(Self::Active(Subject::Customer));
        }
        if by_project {
            return Ok(Self::Active(Subject::Project));
        }
        Err(
            "Could not determine generation mode, you need to set one of: customer, project, \
             by-customer, by-project"
                .into(),
        )
    }

    const fn subject(&self) -> Subject {
        match self {
            Self::Ids(subject, _) | Self::Active(subject) => *subject,
        }
    }

    /// The customers or the projects.
    fn entities(&self, environment: &Environment, query: &Query) -> Outcome<Vec<Object>> {
        match self {
            Self::Ids(subject, ids) => {
                let mut entities = Vec::new();
                for text in ids {
                    let entity = find(environment, subject.class(), text)?;
                    let name = subject.name();
                    let missing = || Stop::Refused(format!("Unknown {name} ID: {text}"));
                    entities.push(entity.ok_or_else(missing)?);
                }
                Ok(entities)
            }
            Self::Active(subject) => Ok(active(environment, query, *subject)?),
        }
    }
}

/// `find($id)` with an id that a person wrote.
fn find(
    environment: &Environment,
    class: &str,
    text: &str,
) -> std::result::Result<Option<Object>, Stop> {
    let id = Value::Int(to_int(&Value::from(text)));
    Ok(run_now(environment.manager()?.find(class, id))?)
}

/// `getActiveCustomers($query)` and `getActiveProjects($query)`.
fn active(
    environment: &Environment,
    query: &Query,
    subject: Subject,
) -> std::result::Result<Vec<Object>, Thrown> {
    let records = timesheet::find_all(&environment.services.database, &query.records)?;
    let (mut known, mut entities) = (Vec::new(), Vec::new());
    for record in records {
        let project = Timesheet::from_object(record).project()?;
        let entity = match (subject, project) {
            (Subject::Customer, Some(project)) => related(&project, "customer")?,
            (_, project) => project,
        };
        if let Some(entity) = entity
            && !known.contains(&id(&entity)?)
        {
            known.push(id(&entity)?);
            entities.push(entity);
        }
    }
    Ok(entities)
}

/// Where the command puts files that are no invoices.
struct Preview {
    directory: Directory,
    has_unique_names: bool,
}

impl Preview {
    /// The options `preview` and `preview-unique`.
    fn new(input: &Input) -> Outcome<Option<Self>> {
        let Some(directory) = option(input, "preview")? else {
            return Ok(None);
        };
        let preview = Self {
            directory: Directory::new(&directory),
            has_unique_names: has_flag(input, "preview-unique")?,
        };
        if !preview.directory.is_usable() {
            return Err("Invalid preview directory given".into());
        }
        Ok(Some(preview))
    }

    /// `saveInvoicePreview($response)`: gives the path of the file.
    fn store(&self, name: Option<String>, content: &[u8]) -> Result<String> {
        let name = match name {
            Some(name) if self.has_unique_names => unique_name() + &name,
            Some(name) => name,
            None => unique_name(),
        };
        self.directory.store(&name, content)
    }
}

/// The options that count for all invoices.
struct Job {
    environment: Environment,
    user: User,
    query: Query,
    /// The option `template`.
    template: Option<String>,
    preview: Option<Preview>,
}

impl Job {
    fn new(input: &Input, environment: Environment) -> Outcome<(Self, Selection)> {
        let Some(name) = filled(input, "user")? else {
            return Err("You must set a \"user\" to create invoices".into());
        };
        let user = environment.find_user(&name)?;
        let missing = || {
            Stop::Refused(format!(
                "The given username \"{name}\" could not be resolved"
            ))
        };
        let user = User::from_entity(&user.ok_or_else(missing)?)?;
        let is_exported = exported(input)?;
        let zone = option(input, "timezone")?;
        let zone = zone.unwrap_or_else(|| user.timezone().to_owned());
        let zone = DateTimeZone::new(&zone).map_err(|error| thrown(&error))?;
        let dates = DateTimeFactory::in_zone(&zone, user.first_day_of_week() == "sunday");
        if filled(input, "start")?.is_some() && filled(input, "end")?.is_none() {
            return Err("You need to supply a end date if a start date was given".into());
        }
        let selection = Selection::new(input)?;
        let [begin, end] = period(input, &dates, DefaultEnd::ThisMonth)?;
        let mut records = TimesheetQuery::new(Some(environment.services.viewer(&user)?));
        records.base.order = Order::Ascending;
        records.base.search_term = option(input, "search")?.map(|text| SearchTerm::new(&text));
        (records.begin, records.end) = (Some(begin), Some(end));
        records.state = Some(State::Stopped);
        records.is_exported = is_exported;
        records.is_billable = Some(true);
        let job = Self {
            environment,
            user,
            query: Query {
                records,
                template: None,
                prefers_customer_template: true,
                date: None,
                projects: Vec::new(),
                activities: Vec::new(),
            },
            template: option(input, "template")?,
            preview: Preview::new(input)?,
        };
        Ok((job, selection))
    }

    /// `getTemplateForCustomer($input, $customer)`: the option has the id or
    /// the name of a template.
    fn template(&self, customer: &Object) -> Outcome<Option<Object>> {
        let Some(template) = &self.template else {
            return Ok(related(customer, "invoiceTemplate")?);
        };
        if let Some(found) = find(&self.environment, INVOICE_TEMPLATE, template)? {
            return Ok(Some(found));
        }
        let repository = self
            .environment
            .manager()?
            .get_repository(INVOICE_TEMPLATE)?;
        let criteria = php_array!["name" => template.as_str()];
        Ok(run_now(repository.find_one_by(&criteria, None))?)
    }

    /// Makes one invoice, or a file that shows it. Gives `None` if there are
    /// no records.
    fn invoice(
        &self,
        query: &Query,
        customer: Object,
    ) -> std::result::Result<Option<Vec<Cell>>, Throwable> {
        let (services, request) = (&self.environment.services, &self.environment.request);
        let mut model = model(services, &self.user, query, customer)?;
        if model.records.is_empty() {
            return Ok(None);
        }
        if let Some(files) = &self.preview {
            let (name, content) = preview(services, request, &mut model)?.into_parts();
            let path = files.store(name, &content).map_err(throwable)?;
            return Ok(Some(vec![path.into()]));
        }
        let invoice = create(services, request, &mut model)?;
        let row = || -> std::result::Result<Vec<Cell>, Thrown> {
            let total = read_text(&invoice, "total")?;
            let file = read_text(&invoice, "invoiceFilename")?;
            let path = archive(services).find(&file).unwrap_or_default();
            let path = path.canonicalize().unwrap_or(path);
            Ok(vec![
                id(&invoice)?.into(),
                read_text(&model.customer, "name")?.into(),
                format!("{total} {}", model.currency()?).into(),
                path.to_string_lossy().into_owned().into(),
            ])
        };
        row().map(Some).map_err(throwable)
    }

    /// `createInvoicesForCustomer()` and `createInvoicesForProjects()`: gives
    /// the rows of the table.
    fn run(
        &self,
        subject: Subject,
        entities: Vec<Object>,
        io: &mut SymfonyStyle<'_>,
    ) -> Outcome<Vec<Vec<Cell>>> {
        let name = subject.name();
        let mut rows = Vec::new();
        for entity in entities {
            let mut query = self.query.clone();
            let customer = if subject == Subject::Project {
                query.records.projects = vec![id(&entity)?];
                let customer = related(&entity, "customer")?;
                query.projects = vec![entity];
                customer.ok_or("The project has no customer")?
            } else {
                entity
            };
            query.template = self.template(&customer)?;
            if query.template.is_none() {
                io.warning(&[&format!(
                    "Could not find invoice template for {name}, skipping."
                )])?;
                continue;
            }
            match self.invoice(&query, customer) {
                Ok(row) => rows.extend(row),
                Err(error) => {
                    let message = exception(&error).message.to_string_lossy().into_owned();
                    io.error(&[&format!(
                        "Failed to create invoice for {name} with: {message}"
                    )])?;
                }
            }
        }
        Ok(rows)
    }
}

/// `kimai:invoice:create`.
pub struct Create;

impl Create {
    fn run(input: &Input, output: &mut dyn OutputInterface) -> Outcome<i64> {
        let (job, selection) = Job::new(input, Environment::new()?)?;
        let entities = selection.entities(&job.environment, &job.query)?;
        let mut io = SymfonyStyle::new(input, output)?;
        let rows = job.run(selection.subject(), entities, &mut io)?;
        if rows.is_empty() {
            io.warning(&["No invoice was generated"])?;
            return Ok(SUCCESS);
        }
        let header: &[&str] = if job.preview.is_some() {
            &["Filename"]
        } else {
            &["ID", "Customer", "Total", "Filename"]
        };
        let title = format!("Created {} invoice(s)", rows.len());
        Table::new(output)
            .set_header_title(Some(&title))
            .set_headers(header.iter().copied())
            .set_rows(rows.into_iter().map(cells).collect())
            .render()?;
        Ok(SUCCESS)
    }
}

/// The options with a value that come before the options without a value.
const FILTERS: [(&str, &str); 5] = [
    (
        "start",
        "Start date (format: 2020-01-01, default: start of the month)",
    ),
    (
        "end",
        "End date (format: 2020-01-31, default: end of the month)",
    ),
    (
        "timezone",
        "Timezone for start and end date query (fallback: users timezone)",
    ),
    ("customer", "Comma separated list of customer IDs"),
    ("project", "Comma separated list of project IDs"),
];

/// The options without a value.
const FLAGS: [(&str, &str); 3] = [
    (
        "by-customer",
        "If set, one invoice for each active customer in the given timerange is created",
    ),
    (
        "by-project",
        "If set, one invoice for each active project in the given timerange is created",
    ),
    (
        "set-exported",
        "[DEPRECATED] this flag has no meaning any more: invoiced items are always exported",
    ),
];

/// The options with a value that come last.
const DETAILS: [(&str, &str); 4] = [
    ("template", "Invoice template"),
    ("search", "Search term to filter invoice entries"),
    (
        "exported",
        "Exported filter for invoice entries (possible values: exported, all), by default only \
         \"not exported\" items are fetched",
    ),
    (
        "preview",
        "Absolute path for a rendered preview of the invoice, which will neither be saved nor \
         the items be marked as exported.",
    ),
];

impl ConsoleCommand for Create {
    fn definition(&self) -> Definition {
        Definition::new("kimai:invoice:create", "Create invoices")
    }

    fn configure(&self, command: &mut Command) -> Result<()> {
        command.set_help("This command allows to create invoices by several different filters.");
        let text = "The user to be used for generating the invoices";
        value(command, "user", VALUE_REQUIRED, text)?;
        for (name, text) in FILTERS {
            value(command, name, VALUE_OPTIONAL, text)?;
        }
        for (name, text) in FLAGS {
            flag(command, name, text)?;
        }
        for (name, text) in DETAILS {
            value(command, name, VALUE_OPTIONAL, text)?;
        }
        flag(
            command,
            "preview-unique",
            "Adds a unique part to the filename of the generated invoice preview file, so there \
             is no chance that they get overwritten on same project name.",
        )?;
        Ok(())
    }

    fn execute(&self, input: &Input, output: &mut dyn OutputInterface) -> Result<i64> {
        Self::run(input, output).or_else(|stop| stop.report(input, output))
    }
}
