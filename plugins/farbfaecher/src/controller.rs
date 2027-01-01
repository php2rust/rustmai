//! `Controller/FarbfaecherController.php`.

use std::sync::Arc;

use indexmap::IndexSet;
use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    Body, action, deny_access_unless_granted, flash, locale, redirect_to_route, render, signed_in,
    url,
};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::date::DateTimeImmutable;
use php2rs_compatibility_tools::value::numeric::{is_numeric, round};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Key as Name, PhpArray, PhpString, Value, php_array};
use symfony_form::form_factory_interface::FormFactoryInterface as _;
use symfony_form::form_interface::FormRef;
use symfony_form::form_view::view_object;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::header_utils::{DISPOSITION_ATTACHMENT, make_disposition};
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request_object::RequestObject;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_foundation::uploaded_file::UploadedFile;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::{HttpArgs, HttpException, Throwable};
use symfony_security_core::user::user_interface::UserInterface as _;
use symfony_security_csrf::CsrfToken;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::backup::{Backups, Failure, Written};
use crate::engine::{Clash, Engine};
use crate::form::{PLAN_FORM, SCHEME_FORM};
use crate::graph::{Colors, Graph, Key, Kind, Node};
use crate::oklab::Hex;
use crate::planner::{self, Scope};
use crate::session::Store;
use crate::settings::{Settings, Strategy};
use crate::{PERMISSION, loader, scheme, view};

const CLASS: &str = "KimaiPlugin\\FarbfaecherBundle\\Controller\\FarbfaecherController";
pub(crate) const INDEX: &str = "farbfaecher";
pub(crate) const PLAN: &str = "farbfaecher_plan";
pub(crate) const HISTORY: &str = "farbfaecher_history";
const HELP: &str = "https://github.com/shrippen/kimai-farbfaecher-bundle#readme";
const TOKEN: &str = "farbfaecher";
const MAX_CLASHES: usize = 150;
const MAX_REMAINING: usize = 30;
/// The number of colors that the field of a form shows.
const SUGGESTIONS: usize = 6;
const BAD_REQUEST: i64 = 400;

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let method = |name, parameters: &[&str], body: Body| {
        let parameters = parameters.iter();
        let parameters = parameters.map(|name| Parameter::new(*name).typed("string"));
        action(services, CLASS, name, parameters.collect(), body)
    };
    Class::new(CLASS)
        .with_method(method("index", &[], index))
        .with_method(method("plan", &[], plan))
        .with_method(method("export", &[], export))
        .with_method(method("import", &[], import))
        .with_method(method("history", &["backup"], history))
        .with_method(method("apply", &["plan"], apply))
        .with_method(method("undo", &["backup"], undo))
        .with_method(method("restore", &["backup"], restore))
        .with_method(method("suggest", &[], suggest))
}

/// One request of a user with the right for the pages.
struct Page<'a> {
    services: &'a Arc<Services>,
    request: &'a RequestHandle,
    engine: Engine<'a>,
    texts: RequestTranslator,
}

fn text(value: &Value) -> String {
    let text = value.to_php_string().unwrap_or_default();
    text.to_string_lossy().into_owned()
}

/// The parameter of the route.
fn parameter(arguments: &[Value]) -> String {
    arguments.get(1).map_or_default(text)
}

fn not_found() -> Throwable {
    HttpException::not_found(HttpArgs::message("Not Found")).throwable()
}

fn json(data: PhpArray, status: i64) -> Result<Response, Throwable> {
    JsonResponse::new(data.into(), status, Vec::<(&str, &str)>::new(), false)
        .map(Response::from)
        .map_err(throwable)
}

impl<'a> Page<'a> {
    fn new(services: &'a Arc<Services>, request: &'a RequestHandle) -> Result<Self, Throwable> {
        deny_access_unless_granted(services, PERMISSION)?;
        Ok(Self {
            engine: Engine::new(Settings(&services.configuration)),
            texts: RequestTranslator::new(locale(request)),
            services,
            request,
        })
    }

    fn graph(&self) -> Result<Graph, Throwable> {
        let days = self.engine.settings.days();
        loader::load(&self.services.database, days).map_err(throwable)
    }

    fn trans(
        &self,
        id: &str,
        values: &PhpArray,
        domain: Option<&str>,
    ) -> Result<String, Throwable> {
        let text = self.texts.trans(Some(id.as_bytes()), values, domain, None);
        Ok(text.map_err(throwable)?.to_string_lossy().into_owned())
    }

    fn text(&self, id: &str) -> Result<String, Throwable> {
        self.trans(id, &PhpArray::new(), None)
    }

    fn url(&self, route: &str) -> Result<Value, Throwable> {
        url(self.services, route, PhpArray::new())
    }

    fn sent(&self, name: &str) -> Result<Value, Throwable> {
        let value = self
            .request
            .with(|request| request.query().get(name, Value::Null));
        value.map_err(throwable)
    }

    fn backups(&self) -> Backups<'a> {
        Backups::new(self.services)
    }

    /// `createFormForGetRequest(PlanForm::class, $this->planDefaults())`.
    fn plan_form(&self, options: PhpArray) -> Result<FormRef, Throwable> {
        let user = signed_in(self.services)?;
        let values = StdClass::object(php_array![
            "scope" => Scope::Clashes.name(),
            "strategy" => self.engine.settings.strategy().name(),
        ]);
        let factory = self.services.form_factory(self.request, &user)?;
        factory
            .create_named("", PLAN_FORM, values, options)
            .map_err(throwable)
    }

    fn scheme_form(&self, options: PhpArray) -> Result<FormRef, Throwable> {
        let user = signed_in(self.services)?;
        let factory = self.services.form_factory(self.request, &user)?;
        factory
            .create(SCHEME_FORM, Value::Null, options)
            .map_err(throwable)
    }

    /// `page($title, $actionName)`.
    fn setup(&self, title: &str, actions: &'static str) -> Result<Value, Throwable> {
        let setup = PageSetup::new(self.text(title)?);
        Ok(setup.with_actions(actions).with_help(HELP).value())
    }

    /// `wantsJson($request)`.
    fn wants_json(&self) -> bool {
        let accept = self
            .request
            .with(|request| request.headers().get("Accept", None));
        accept.is_some_and(|accept| accept.to_string_lossy().contains("application/json"))
    }

    /// `fail($request, $message)`.
    fn fail(&self, message: &str) -> Result<Response, Throwable> {
        if self.wants_json() {
            return json(php_array!["message" => message], BAD_REQUEST);
        }
        flash(self.request, "error", message)?;
        redirect_to_route(self.services, self.request, INDEX)
    }

    /// The answer if the token of the form is not valid.
    fn refusal(&self) -> Result<Option<Response>, Throwable> {
        let token = self
            .request
            .with(|request| request.request().get("_token", Value::Null));
        let token = text(&token.map_err(throwable)?);
        let token = CsrfToken::new(TOKEN, Some(&token));
        let is_valid = self.services.csrf_tokens.is_token_valid(&token);
        if is_valid.map_err(throwable)? {
            return Ok(None);
        }
        let none = PhpArray::new();
        let message = self.trans("action.csrf.error", &none, Some("flashmessages"))?;
        self.fail(&message).map(Some)
    }

    /// `resultMessage($key, $result)`.
    fn message(&self, name: &str, result: &Written) -> Result<String, Throwable> {
        let text = |name: &str, count: usize| {
            let values = php_array!["%count%" => view::number(count)];
            self.trans(&format!("farbfaecher.result.{name}"), &values, None)
        };
        let mut parts = vec![text(name, result.count)?];
        for (name, count) in [("skipped", result.skipped), ("locked", result.locked)] {
            if count > 0 {
                parts.push(text(name, count)?);
            }
        }
        Ok(parts.join(" "))
    }

    /// `done($request, $message, $result)`.
    fn done(&self, message: &str, backup: Option<&str>) -> Result<Response, Throwable> {
        let undo = if let Some(backup) = backup {
            let user = signed_in(self.services)?;
            Store(self.request).allow_undo(backup, user.id())?;
            let token = self.services.csrf_tokens.get_token(TOKEN);
            php_array![
                "url" => url(self.services, "farbfaecher_undo", php_array!["backup" => backup])?,
                "token" => token.map_err(throwable)?.get_value(),
            ]
            .into()
        } else {
            Value::Null
        };
        if self.wants_json() {
            return json(php_array!["message" => message, "undo" => undo], 200);
        }
        flash(self.request, "kpu_result", message)?;
        redirect_to_route(self.services, self.request, INDEX)
    }

    /// The result of a change, or the answer for a backup that cannot be
    /// written.
    fn written(&self, result: Result<Written, Failure>) -> Result<Outcome, Throwable> {
        match result {
            Ok(written) => Ok(Outcome::Written(written)),
            Err(Failure::Other(error)) => Err(error),
            Err(Failure::Backup(message)) => {
                tracing::error!("{message}");
                let message = self.text("farbfaecher.error.backup_failed")?;
                self.fail(&message).map(Outcome::Failed)
            }
        }
    }

    /// `showPlan($plan, $label, $view)`. The user applies these colors, not
    /// those of a new plan.
    fn show(
        &self,
        graph: &Graph,
        plan: &planner::Plan<'_>,
        label: &str,
        mut variables: PhpArray,
    ) -> Result<Response, Throwable> {
        let colors = plan.changes.iter();
        let colors = colors.map(|change| {
            let color = Value::from(change.new.to_string());
            (change.node.key.to_string(), color)
        });
        let name = Store(self.request).save_plan(PhpArray::from_iter(colors), label)?;
        for (name, value) in [
            ("page_setup", self.setup("farbfaecher.title_plan", PLAN)?),
            ("plan_id", name.into()),
            ("groups", view::changes(graph, &plan.changes).into()),
            ("change_count", view::number(plan.changes.len())),
            ("clash_levels", view::levels()),
            ("before", view::count(&plan.before).into()),
            ("after", view::count(&plan.after).into()),
            ("remaining", view::clashes(&plan.after, MAX_REMAINING)),
        ] {
            variables.insert(name, value);
        }
        self.render("plan", variables)
    }

    fn render(&self, template: &str, variables: PhpArray) -> Result<Response, Throwable> {
        let template = format!("@Farbfaecher/{template}.html.twig");
        render(self.services, self.request, &template, variables)
    }
}

/// What a change gives.
enum Outcome {
    Written(Written),
    Failed(Response),
}

/// `index($request)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request)?;
    let engine = &page.engine;
    let with_hidden = engine.includes_hidden;
    let graph = page.graph()?;
    let clashes = engine.analyze(&graph, &Colors::new());
    let form = page.plan_form(php_array!["action" => page.url(PLAN)?])?;
    let form = form.create_view(None).map_err(throwable)?;
    let import = php_array!["action" => page.url("farbfaecher_import")?];
    let import = page.scheme_form(import)?;
    let import = import.create_view(None).map_err(throwable)?;
    let palette = engine.style.limited().iter();
    let palette = palette.map(|color| Value::from(color.hex.to_string()));
    let sent = page.sent("page")?;
    let number = if sent.is_null() { 1 } else { to_int(&sent) };
    let variables = php_array![
        "page_setup" => page.setup("farbfaecher.title", INDEX)?,
        "config" => view::configuration(engine),
        "version" => env!("CARGO_PKG_VERSION"),
        "themed" => engine.style.is_themed(),
        "palette" => PhpArray::list(palette),
        "graph" => view::graph(&graph),
        "form" => view_object(&form),
        "scheme_form" => view_object(&import),
        "clashes" => view::clashes(&clashes, MAX_CLASHES),
        "clash_count" => view::number(clashes.len()),
        "clash_levels" => view::levels(),
        "levels" => view::count(&clashes),
        "stats" => view::stats(&graph, with_hidden),
        "tree" => view::tree(&graph, with_hidden),
        "scatter" => view::points(&graph, with_hidden),
        "backups" => Value::new_object(page.backups().list(number)),
    ];
    page.render("index", variables)
}

/// `plan($request)`.
fn plan(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request)?;
    let form = page.plan_form(PhpArray::new())?;
    let query = request.with(|request| request.query().all().clone());
    form.submit(query.into(), false).map_err(throwable)?;
    if !form.is_valid().map_err(throwable)? {
        let errors = form.get_errors(true, true).map_err(throwable)?;
        flash(request, "error", &errors.to_string())?;
        return redirect_to_route(services, request, INDEX);
    }
    let get = |name: &str| {
        let field = form.get(name).and_then(|field| field.get_data());
        field.map(|value| text(&value)).map_err(throwable)
    };
    let (Some(scope), Some(strategy)) =
        (Scope::of(&get("scope")?), Strategy::of(&get("strategy")?))
    else {
        return redirect_to_route(services, request, INDEX);
    };
    let graph = page.graph()?;
    let plan = planner::plan(&page.engine, &graph, scope, strategy);
    let scope = page.text(&format!("farbfaecher.scope.{}", scope.name()))?;
    let strategy = page.text(&format!("farbfaecher.strategy.{}", strategy.name()))?;
    let label = format!("{scope} · {strategy}");
    let variables = php_array![
        "scope_label" => scope,
        "strategy_label" => strategy,
        "themed" => page.engine.style.is_themed(),
    ];
    page.show(&graph, &plan, &label, variables)
}

/// `export()`.
fn export(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request)?;
    let content = scheme::export(&page.graph()?).map_err(throwable)?;
    let date = DateTimeImmutable::now().format("Y-m-d");
    let name = format!("farbfaecher-{date}.yaml");
    let disposition = make_disposition(DISPOSITION_ATTACHMENT.as_bytes(), name.as_bytes(), b"");
    let content_type = PhpString::from("application/yaml; charset=utf-8");
    let headers = ResponseHeaderBag::new([
        ("Content-Type", content_type),
        ("Content-Disposition", disposition.map_err(throwable)?),
    ]);
    let headers = headers.map_err(throwable)?;
    Response::new(Some(content), 200, headers).map_err(throwable)
}

/// The content of the file that the user sends.
fn uploaded(page: &Page<'_>) -> Result<Option<PhpString>, Throwable> {
    let form = page.scheme_form(PhpArray::new())?;
    form.handle_request(&RequestObject::value(page.request.clone()))
        .map_err(throwable)?;
    if !form.is_submitted() || !form.is_valid().map_err(throwable)? {
        return Ok(None);
    }
    let file = form.get("file").and_then(|field| field.get_data());
    let file = file.map_err(throwable)?;
    let file = file.as_object();
    let file = file.and_then(|file| file.downcast_ref::<UploadedFile>());
    let content = file.map(|file| file.get_content()).transpose();
    Ok(content.map_err(throwable)?.map(PhpString::from))
}

/// `import($request)`.
fn import(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request)?;
    let Some(content) = uploaded(&page)? else {
        return page.fail(&page.text("farbfaecher.import.error.upload")?);
    };
    let graph = page.graph()?;
    let mut import = match scheme::read(content.as_bytes(), &graph) {
        Ok(import) => import,
        Err(error) => {
            let entry = error.entry.map_or(Value::Null, view::number);
            let message = page.trans(error.message, &php_array!["%number%" => entry], None)?;
            return page.fail(&message);
        }
    };
    let changes = std::mem::take(&mut import.changes);
    let colors = changes.iter().map(|change| (change.node.key, change.new));
    let colors: Colors = colors.collect();
    let plan = planner::Plan {
        changes,
        before: page.engine.analyze(&graph, &Colors::new()),
        after: page.engine.analyze(&graph, &colors),
    };
    let label = page.text("farbfaecher.history.imported")?;
    let variables = php_array![
        "context" => PhpArray::list([Value::from(label.as_str())]),
        "skipped" => view::skipped(&import),
        // The browser must not send the file again when it loads the page again.
        "reload_url" => page.url(INDEX)?,
    ];
    page.show(&graph, &plan, &label, variables)
}

/// `history($backup)`.
fn history(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request)?;
    let name = parameter(arguments);
    let preview = page.backups().preview(&name).map_err(throwable)?;
    let preview = preview.ok_or_else(not_found)?;
    let variables = php_array![
        "page_setup" => page.setup("farbfaecher.title_history", HISTORY)?,
        "preview" => view::preview(&name, &preview),
    ];
    page.render("history", variables)
}

/// `apply($plan, $request)`: stores the selected colors of a plan.
fn apply(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request)?;
    if let Some(refusal) = page.refusal()? {
        return Ok(refusal);
    }
    let (store, name) = (Store(request), parameter(arguments));
    let Some(plan) = store.plan(&name)? else {
        return page.fail(&page.text("farbfaecher.error.plan_expired")?);
    };
    let selected = request.with(|request| request.request().all_of("ids"));
    let selected: IndexSet<_> = selected.map_err(throwable)?.values().map(text).collect();
    let colors = plan.colors.into_iter();
    let colors = colors.filter(|(key, _)| selected.contains(key));
    let colors: Vec<_> = colors
        .map(|(key, color)| (key, Hex::parse(&color)))
        .collect();
    let user = signed_in(services)?;
    let result = page
        .backups()
        .apply(&colors, &plan.label, &user.get_user_identifier());
    let written = match page.written(result)? {
        Outcome::Written(written) => written,
        Outcome::Failed(response) => return Ok(response),
    };
    store.forget_plan(&name)?;
    let message = page.message("applied", &written)?;
    page.done(&message, written.backup.as_deref())
}

/// `undo($backup, $request)`: only for the own change in the same session.
fn undo(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request)?;
    if let Some(refusal) = page.refusal()? {
        return Ok(refusal);
    }
    let (store, name) = (Store(request), parameter(arguments));
    let user = signed_in(services)?;
    if !store.can_undo(&name, user.id())? {
        return page.fail(&page.text("farbfaecher.error.undo_expired")?);
    }
    let label = page.text("farbfaecher.history.undone")?;
    let result = page
        .backups()
        .restore(&name, &label, &user.get_user_identifier());
    let written = match page.written(result)? {
        Outcome::Written(written) => written,
        Outcome::Failed(response) => return Ok(response),
    };
    store.forget_undo(&name)?;
    page.done(&page.message("restored", &written)?, None)
}

/// `restore($backup, $request)`.
fn restore(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request)?;
    if let Some(refusal) = page.refusal()? {
        return Ok(refusal);
    }
    let name = parameter(arguments);
    if !page.backups().has(&name) {
        return Err(not_found());
    }
    let label = page.text("farbfaecher.history.restored")?;
    let user = signed_in(services)?;
    let result = page
        .backups()
        .restore(&name, &label, &user.get_user_identifier());
    match page.written(result)? {
        Outcome::Failed(response) => Ok(response),
        Outcome::Written(written) => {
            let message = page.message("restored", &written)?;
            page.done(&message, written.backup.as_deref())
        }
    }
}

/// `nodeFromRequest($graph, $type, $request)`: the entity of the form, which
/// can be new, with the customer or project that the form has now.
fn entity(page: &Page<'_>, graph: &Graph, kind: Kind) -> Result<Node, Throwable> {
    let id = |name: &str| {
        let value = page.sent(name)?;
        let number = value.to_php_string().unwrap_or_default();
        let is_number = !value.is_null() && is_numeric(number.as_bytes());
        Ok::<_, Throwable>(is_number.then(|| to_int(&value)))
    };
    let parent = id("parent")?;
    let parent = match kind {
        Kind::Customer => None,
        Kind::Project => parent.map(|id| Key::new(Kind::Customer, id)),
        Kind::Activity => parent.map(|id| Key::new(Kind::Project, id)),
    };
    let known = id("id")?.and_then(|id| graph.get(Key::new(kind, id)));
    let Some(known) = known else {
        return Ok(Node::new(kind, text(&page.sent("name")?), parent));
    };
    let mut node = known.clone();
    let has_parent = page.request.with(|request| request.query().has("parent"));
    if kind != Kind::Customer && has_parent {
        node.parent = parent;
    }
    Ok(node)
}

/// A clash for the script of the field.
fn clash(graph: &Graph, clash: &Clash<'_>) -> PhpArray {
    let (other, color) = (clash.entities[1], clash.colors[1]);
    php_array![
        "path" => graph.path(other),
        "color" => color.to_string(),
        "distance" => round(clash.distance, 1),
        "weeks" => i64::from(clash.weeks),
        "sibling" => clash.is_between_siblings(),
        "level" => clash.level().name(),
        "severity" => clash.severity(),
    ]
}

/// `suggest($request)`: the script of the field in the forms calls this.
fn suggest(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request)?;
    let Some(kind) = Kind::of(&text(&page.sent("type")?)) else {
        return json(php_array!["message" => "invalid type"], BAD_REQUEST);
    };
    let graph = page.graph()?;
    let node = entity(&page, &graph, kind)?;
    let current = Hex::parse(&text(&page.sent("color")?));
    let result = page.engine.suggest(&graph, &node, current, SUGGESTIONS);
    let colors = result.colors.iter();
    let colors = colors.map(|color| Value::from(color.to_string()));
    let clashes = result.clashes.iter();
    let clashes = clashes.map(|entry| Value::from(clash(&graph, entry)));
    let data: PhpArray = php_array![
        Name::from("suggestions") => PhpArray::list(colors),
        "clashes" => PhpArray::list(clashes),
        "threshold" => page.engine.threshold,
    ];
    json(data, 200)
}
