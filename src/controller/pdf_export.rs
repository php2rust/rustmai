//! `src/Export/Base/PDFRenderer.php` and `src/Export/Base/PdfTemplateRenderer.php`:
//! a PDF file with time records.

use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::{PhpArray, PhpString, Value, php_array};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::header_utils::make_disposition;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;

use super::{Locales, locale, render, render_view, render_view_in};
use crate::date_time_factory::DateTimeFactory;
use crate::error::{message, throwable};
use crate::export::columns::columns;
use crate::export::summary::Summaries;
use crate::export::{Exporter, Kind, Options, Template, pdf as table};
use crate::pdf;
use crate::services::Services;
use crate::timesheet::record::Timesheet;
use crate::user::User;

/// What a file shows.
pub(super) struct PdfExport<'a> {
    /// The name of the file without its extension.
    pub name: String,
    pub shows_rates: bool,
    /// The end of the period.
    pub end: Option<DateTimeImmutable>,
    /// The variable `query`.
    pub query: Value,
    pub records: &'a [Timesheet],
    /// If the browser shows the file or stores it.
    pub disposition: &'a str,
}

impl PdfExport<'_> {
    /// `render($exportItems, $query)`.
    pub(super) fn response(
        &self,
        services: &Services,
        request: &RequestHandle,
        user: &User,
        exporter: &Exporter,
    ) -> Result<Response, Throwable> {
        let content = match &exporter.kind {
            Kind::Pdf(template) => self.document(services, request, user, template)?,
            Kind::PdfTable(template, options) => self.table(
                services,
                request,
                user,
                (&exporter.title, template, options),
            )?,
            _ => return Err(message("the exporter makes no PDF file")),
        };
        pdf_response(content, &self.name, self.disposition)
    }

    /// The variables with the records and their sums.
    fn parameters(
        &self,
        services: &Services,
        user: &User,
        has_sums: bool,
    ) -> Result<PhpArray, Throwable> {
        let mut parameters = php_array![
            "entries" => PhpArray::list(self.records.iter().map(Timesheet::value)),
            "query" => self.query.clone(),
        ];
        if has_sums {
            let today = self.today(user)?;
            let summaries = Summaries::new(self.records).map_err(throwable)?;
            let budgets = summaries.budgets(&services.database, &today);
            parameters.insert("summaries", summaries.value());
            parameters.insert("budgets", budgets.map_err(throwable)?);
        }
        Ok(parameters)
    }

    /// `src/Export/Base/HtmlRenderer.php`: the page that the browser prints.
    pub(super) fn print(
        &self,
        services: &Services,
        request: &RequestHandle,
        user: &User,
    ) -> Result<Response, Throwable> {
        let today = self.today(user)?;
        let budgets = Summaries::new(self.records)
            .and_then(|summaries| summaries.activity_budgets(&services.database, &today));
        let mut parameters = self.parameters(services, user, true)?;
        parameters.insert("activity_budgets", budgets.map_err(throwable)?);
        parameters.insert("decimal", user.exports_decimal().into());
        for name in [
            "timesheetMetaFields",
            "customerMetaFields",
            "projectMetaFields",
            "activityMetaFields",
            "userPreferences",
        ] {
            parameters.insert(name, Value::from(PhpArray::new()));
        }
        render(services, request, "export/print.html.twig", parameters)
    }

    /// The day whose month counts for a budget: the end of the period.
    fn today(&self, user: &User) -> Result<DateTimeImmutable, Throwable> {
        if let Some(end) = &self.end {
            return Ok(end.clone());
        }
        let today = DateTimeFactory::for_user(user).and_then(|dates| dates.date("now"));
        today.map_err(throwable)
    }

    /// A file from one of the ported templates.
    fn document(
        &self,
        services: &Services,
        request: &RequestHandle,
        user: &User,
        template: &str,
    ) -> Result<Vec<u8>, Throwable> {
        let mut parameters = self.parameters(services, user, true)?;
        parameters.insert("decimal", user.exports_decimal().into());
        let html = render_view(services, request, template, parameters)?;
        convert(&html, &pdf::Options::default())
    }

    /// A file with the columns of a stored template.
    fn table(
        &self,
        services: &Services,
        request: &RequestHandle,
        user: &User,
        (title, template, options): (&str, &Template, &Options),
    ) -> Result<Vec<u8>, Throwable> {
        let has_sums = !table::summary_columns(options).is_empty();
        let mut parameters = self.parameters(services, user, has_sums)?;
        let columns = columns(&template.columns, self.shows_rates);
        let own = table::parameters(title, template, options, columns);
        for (name, value) in own.iter() {
            parameters.insert(name.clone(), value.clone());
        }
        let formats = template.locale.clone();
        let texts = formats.clone().unwrap_or_else(|| locale(request));
        let locales = Locales { texts, formats };
        let name = "export/renderer.pdf.twig";
        let html = render_view_in(services, request, locales, name, parameters)?;
        convert(&html, &table::paper(options))
    }
}

/// `convertToPdf($content, $options)`.
pub(super) fn convert(html: &[u8], options: &pdf::Options) -> Result<Vec<u8>, Throwable> {
    pdf::convert(&String::from_utf8_lossy(html), options).map_err(throwable)
}

/// `createPdfResponse($content, $context)`.
pub(super) fn pdf_response(
    content: Vec<u8>,
    name: &str,
    disposition: &str,
) -> Result<Response, Throwable> {
    let name = format!("{name}.pdf");
    let disposition = make_disposition(disposition.as_bytes(), name.as_bytes(), b"");
    let headers = ResponseHeaderBag::new([
        ("Content-Type", PhpString::from("application/pdf")),
        ("Content-Disposition", disposition.map_err(throwable)?),
    ]);
    let headers = headers.map_err(throwable)?;
    Response::new(Some(content), 200, headers).map_err(throwable)
}
