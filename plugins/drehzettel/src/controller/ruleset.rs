//! `Controller/RulesetController.php`.

use std::sync::Arc;

use kimai_rs::controller::action;
use kimai_rs::controller::form_page::is_sent;
use kimai_rs::doctrine::entity::text;
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_form::form_interface::FormRef;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::Parameter;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use super::{id, numbers};
use crate::domain::rules::Ruleset;
use crate::domain::rules_form::{from_form, to_form};
use crate::engagements::{PRESETS, preset};
use crate::form::{RULES_FORM, RULES_TOKEN};
use crate::model::CustomRules;
use crate::page::{After, MANAGE, Page, Target, form_view, not_found};

const CLASS: &str = "KimaiPlugin\\DrehzettelBundle\\Controller\\RulesetController";
const LIST: &str = "drehzettel_ruleset_list";
const NEW: &str = "drehzettel_ruleset_new";
const DELETE: &str = "drehzettel_ruleset_delete";
const UNKNOWN: &str = "Unknown ruleset.";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    let named = |name| vec![Parameter::new(name).typed("string")];
    Class::new(CLASS)
        .with_method(numbers(services, CLASS, "list", &[], list))
        .with_method(action(services, CLASS, "view", named("key"), view))
        .with_method(action(services, CLASS, "new", named("from"), create))
        .with_method(numbers(services, CLASS, "edit", &["id"], edit))
        .with_method(numbers(services, CLASS, "delete", &["id"], delete))
}

fn name(arguments: &[Value]) -> String {
    arguments.get(1).and_then(text).unwrap_or_default()
}

/// `list()`.
fn list(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, MANAGE)?;
    let row = |key: &str, id: Value, name: &str| {
        Value::from(php_array!["key" => key, "id" => id, "name" => name])
    };
    let presets = PRESETS.iter();
    let presets = presets.filter_map(|key| Some(row(key, Value::Null, &preset(key)?.name)));
    let mut rows: Vec<Value> = presets.collect();
    for custom in page.store().rulesets().map_err(throwable)? {
        rows.push(row(&custom.name, custom.id.into(), &custom.name));
    }
    let title = page.text("drehzettel.rulesets")?;
    let parameters = php_array![
        "page_setup" => page.setup("drehzettel_rulesets", Some(&title), PhpArray::new())?,
        "rows" => PhpArray::list(rows),
    ];
    page.render("ruleset_list", parameters)
}

/// What the page around the form shows.
#[derive(Default)]
struct Editor {
    title: String,
    context: Option<String>,
    delete: Option<Target>,
    copy: Option<Target>,
}

impl Editor {
    /// `renderEditor(…)`.
    fn show(self, page: &Page<'_>, form: &FormRef) -> Result<Response, Throwable> {
        let link = |target: Option<Target>| {
            let url = target.map(|target| page.url(target)).transpose();
            url.map(Option::unwrap_or_default)
        };
        let back = page.url(Target::plain(LIST))?;
        let payload = php_array!["back" => back.clone(), "delete" => link(self.delete)?];
        let context = self.context.map_or(Value::Null, Value::from);
        let parameters = php_array![
            "page_setup" => page.setup("drehzettel_form", Some(&self.title), payload)?,
            "form" => form_view(form)?,
            "title" => self.title,
            "context" => php_array![context],
            "back" => back,
            "copy" => link(self.copy)?,
        ];
        page.render("ruleset_form", parameters)
    }
}

/// `view($key)`.
fn view(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, MANAGE)?;
    let key = name(arguments);
    let rules = preset(&key).ok_or_else(|| not_found(UNKNOWN))?;
    let options = php_array!["disabled" => true];
    let form = page.form(RULES_FORM, to_form(&rules).into(), options)?;
    let editor = Editor {
        title: rules.name,
        context: Some(page.text("drehzettel.ruleset.read_only")?),
        copy: Some(Target::new(NEW, php_array!["from" => key])),
        ..Editor::default()
    };
    editor.show(&page, &form)
}

/// `store($ruleset, $data, $form)`: it is false if the values are not
/// possible.
fn store(
    page: &Page<'_>,
    mut custom: CustomRules,
    data: &PhpArray,
    form: &FormRef,
) -> Result<bool, Throwable> {
    let rules = match from_form(data) {
        Ok(rules) => rules,
        Err(error) => {
            tracing::error!("{}", error.message.to_string_lossy());
            page.add_error(form, None, "drehzettel.rules.invalid")?;
            return Ok(false);
        }
    };
    custom.rules = rules.to_array();
    page.store().save_rules(&mut custom).map_err(throwable)?;
    page.flash_success("action.update.success")?;
    Ok(true)
}

fn sent(form: &FormRef) -> Result<PhpArray, Throwable> {
    let data = form.get_data().map_err(throwable)?;
    Ok(data.as_array().cloned().unwrap_or_default())
}

/// `new($from)`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, MANAGE)?;
    let base = page.store().ruleset(&name(arguments)).map_err(throwable)?;
    let base = base.ok_or_else(|| not_found(UNKNOWN))?;
    let base_name = || php_array!["%name%" => base.name.as_str()];
    let mut first = to_form(&base);
    let copy = page.trans("drehzettel.ruleset.copy_name", &base_name())?;
    first.insert("name", copy.into());
    let form = page.form(RULES_FORM, first.into(), php_array!["with_name" => true])?;
    if is_sent(request, &form)? {
        let mut data = sent(&form)?;
        let name = data.get(&"name".into()).and_then(text).unwrap_or_default();
        let name = name.trim().to_owned();
        let other = || page.store().rules_named(&name).map_err(throwable);
        if PRESETS.contains(&name.as_str()) || other()?.is_some() {
            page.add_error(&form, Some("name"), "drehzettel.ruleset.name_taken")?;
        } else {
            data.insert("name", name.as_str().into());
            let custom = CustomRules {
                id: 0,
                name,
                rules: PhpArray::new(),
            };
            if store(&page, custom, &data, &form)? {
                return page.redirect(Target::plain(LIST));
            }
        }
    }
    let editor = Editor {
        title: page.text("drehzettel.ruleset.new")?,
        context: Some(page.trans("drehzettel.ruleset.based_on", &base_name())?),
        ..Editor::default()
    };
    editor.show(&page, &form)
}

fn find(page: &Page<'_>, id: i64) -> Result<CustomRules, Throwable> {
    let custom = page.store().rules(id).map_err(throwable)?;
    custom.ok_or_else(|| not_found(UNKNOWN))
}

/// `edit($id)`.
fn edit(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, MANAGE)?;
    let custom = find(&page, id(arguments))?;
    let rules = Ruleset::from_array(&custom.rules).map_err(throwable)?;
    let form = page.form(RULES_FORM, to_form(&rules).into(), PhpArray::new())?;
    let editor = Editor {
        title: custom.name.clone(),
        delete: Some(Target::of(DELETE, custom.id)),
        ..Editor::default()
    };
    if is_sent(request, &form)? {
        let mut data = sent(&form)?;
        data.insert("name", custom.name.as_str().into());
        if store(&page, custom, &data, &form)? {
            return page.redirect(Target::plain(LIST));
        }
    }
    editor.show(&page, &form)
}

/// `delete($id)`.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    arguments: &[Value],
) -> Result<Response, Throwable> {
    let page = Page::new(services, request, MANAGE)?;
    let custom = find(&page, id(arguments))?;
    let form = page.plain_form(RULES_TOKEN, Target::of(DELETE, custom.id))?;
    if is_sent(request, &form)? {
        page.store().delete_rules(custom.id).map_err(throwable)?;
        page.flash_success("action.delete.success")?;
        return page.done(Target::plain(LIST), After::Open);
    }
    let title = page.text("action.delete")?;
    let parameters = php_array![
        "page_setup" => page.setup("drehzettel_form", Some(&title), PhpArray::new())?,
        "form" => form_view(&form)?,
        "item" => custom.name,
        "message" => page.text("drehzettel.ruleset.delete_warning")?,
        "back" => page.url(Target::plain(LIST))?,
    ];
    page.render("delete", parameters)
}
