//! `Controller/WorkingTimeLockController.php`: the page with the months of a
//! user.

use std::sync::Arc;

use kimai_rs::controller::page_setup::PageSetup;
use kimai_rs::controller::{
    action, deny_access_unless_granted, flash, locale, redirect_to, redirect_to_route, render,
    signed_in, url,
};
use kimai_rs::doctrine::entity::{id, text};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use kimai_rs::twig::translator::RequestTranslator;
use php2rs_compatibility_tools::value::{Object, PhpArray, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;
use symfony_security_csrf::CsrfToken;
use symfony_translation_contracts::TranslatorInterface as _;

use crate::lock::{Failure, Lock, MonthState, select, selectable};

const CLASS: &str = "KimaiPlugin\\WorkingTimeLockBundle\\Controller\\WorkingTimeLockController";
/// The route, the right and the token have the same name.
pub(crate) const NAME: &str = "working_time_lock";
/// The characters that `trim()` removes.
const BLANKS: [char; 6] = [' ', '\n', '\r', '\t', '\u{b}', '\0'];

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "index", vec![], index))
        .with_method(action(services, CLASS, "lock", vec![], lock))
        .with_method(action(services, CLASS, "unlock", vec![], unlock))
}

/// The user and the months of a request.
#[derive(Default)]
struct Fields {
    user: String,
    from: String,
    through: String,
}

impl Fields {
    fn read(read: impl Fn(&str) -> Result<Value, Throwable>) -> Result<Self, Throwable> {
        let field = |name| Ok::<_, Throwable>(text(&read(name)?).unwrap_or_default());
        let month = |name| field(name).map(|text| text.trim_matches(BLANKS).to_owned());
        Ok(Self {
            user: field("user")?,
            from: month("from")?,
            through: month("through")?,
        })
    }
}

fn lock_of<'a>(services: &'a Services, target: &Object) -> Result<Lock<'a>, Throwable> {
    let is_own = signed_in(services)?.id() == id(target).map_err(throwable)?;
    let configuration = is_own.then_some(&services.configuration);
    Lock::new(&services.database, target, configuration).map_err(throwable)
}

/// The two lists of the page and why the first one cannot be approved.
#[derive(Default)]
struct Preview {
    lock: Vec<MonthState>,
    unlock: Vec<MonthState>,
    blocked: Option<Failure>,
}

fn preview(lock: &Lock<'_>, fields: &Fields) -> Result<Preview, Failure> {
    let range = lock.range(&fields.from, &fields.through)?;
    Ok(Preview {
        lock: lock.preview(&range)?,
        unlock: lock.preview_unlock(&range[0])?,
        blocked: lock.check_range(&range).err(),
    })
}

/// `index($request)`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, NAME)?;
    let query = |name: &str| {
        let value = request.with(|request| request.query().get(name, Value::Null));
        value.map_err(throwable)
    };
    let fields = Fields::read(query)?;
    let users = selectable(&services.database).map_err(throwable)?;
    let target = select(&users, &fields.user).map_err(throwable)?;

    let translate = |failure: Failure| failure.text(&locale(request)).map_err(throwable);
    let mut found = Preview::default();
    let mut error = None;
    let mut is_shown = false;
    if let Some(target) = &target
        && !fields.from.is_empty()
        && !fields.through.is_empty()
    {
        match preview(&lock_of(services, target)?, &fields) {
            Ok(preview) => {
                found = preview;
                is_shown = true;
            }
            Err(failure) => error = Some(translate(failure)?),
        }
    }
    let is_lockable = is_shown && found.blocked.is_none();
    let blocked = found.blocked.map(translate).transpose()?;
    let rows = |states: &[MonthState]| PhpArray::list(states.iter().map(MonthState::value));
    let page = PageSetup::new("working_time_lock.title").with_actions(NAME);
    let parameters = php_array![
        "page_setup" => page.value(),
        "users" => PhpArray::list(users.into_iter().map(Value::Object)),
        "target" => target.map_or(Value::Null, Value::Object),
        "from" => fields.from,
        "through" => fields.through,
        "lock_rows" => rows(&found.lock),
        "unlock_rows" => rows(&found.unlock),
        "lockable" => is_lockable,
        "blocked_reason" => blocked.map_or(Value::Null, Value::from),
        "error" => error.map_or(Value::Null, Value::from),
    ];
    render(
        services,
        request,
        "@WorkingTimeLock/index.html.twig",
        parameters,
    )
}

/// What a button does with the months, and the texts for the result.
struct Change {
    token: &'static str,
    run: fn(&Lock<'_>, &Services, &Fields) -> Result<i64, Failure>,
    done: &'static str,
    nothing: &'static str,
}

/// The approver is the signed-in user.
fn approver(services: &Services) -> Result<kimai_rs::user::User, Failure> {
    let missing = |error: Throwable| {
        use php2rs_compatibility_tools::value::Thrown;
        Failure::Thrown(Thrown::new("LogicException", error.to_string(), 0))
    };
    signed_in(services).map_err(missing)
}

const LOCK: Change = Change {
    token: NAME,
    run: |lock, services, fields| {
        let range = lock.range(&fields.from, &fields.through)?;
        lock.lock(&approver(services)?, &range)
    },
    done: "working_time_lock.flash.locked",
    nothing: "working_time_lock.flash.nothing_to_lock",
};
const UNLOCK: Change = Change {
    token: "working_time_unlock",
    run: |lock, services, fields| {
        let from = lock.month(&fields.from)?;
        lock.unlock(&approver(services)?, &from)
    },
    done: "working_time_lock.flash.unlocked",
    nothing: "working_time_lock.flash.nothing_to_unlock",
};

fn change(
    services: &Services,
    request: &RequestHandle,
    change: &Change,
) -> Result<Response, Throwable> {
    deny_access_unless_granted(services, NAME)?;
    let sent = |name: &str| {
        let value = request.with(|request| request.request().get(name, Value::Null));
        value.map_err(throwable)
    };
    let token = text(&sent("_token")?).unwrap_or_default();
    let token = CsrfToken::new(change.token, Some(&token));
    let is_valid = services.csrf_tokens.is_token_valid(&token);
    if !is_valid.map_err(throwable)? {
        flash(request, "error", "action.csrf.error")?;
        return redirect_to_route(services, request, NAME);
    }
    let fields = Fields::read(sent)?;
    // An address with another id finds no user.
    let users = selectable(&services.database).map_err(throwable)?;
    let Some(target) = select(&users, &fields.user).map_err(throwable)? else {
        flash(request, "error", "working_time_lock.flash.invalid_user")?;
        return redirect_to_route(services, request, NAME);
    };
    let lock = lock_of(services, &target)?;
    match (change.run)(&lock, services, &fields) {
        Ok(0) => flash(request, "warning", change.nothing)?,
        Ok(count) => {
            let translator = RequestTranslator::new(locale(request));
            let values = php_array!["%count%" => count, "%user%" => lock.target.display_name()];
            let (key, domain) = (Some(change.done.as_bytes()), Some("flashmessages"));
            let text = translator.trans(key, &values, domain, None);
            let text = text.map_err(throwable)?;
            flash(request, "success", &text.to_string_lossy())?;
        }
        Err(failure) => {
            let text = failure.text(&locale(request)).map_err(throwable)?;
            flash(request, "error", &text)?;
        }
    }
    let parameters = php_array![
        "user" => lock.target.id(),
        "from" => fields.from,
        "through" => fields.through,
    ];
    let address = url(services, NAME, parameters)?;
    redirect_to(address.to_php_string().unwrap_or_default(), 302)
}

/// `lock($request)`.
fn lock(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    change(services, request, &LOCK)
}

/// `unlock($request)`.
fn unlock(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    change(services, request, &UNLOCK)
}
