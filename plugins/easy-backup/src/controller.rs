//! `Controller/EasyBackupController.php`.
//!
//! The original makes, restores and deletes a backup when a browser opens an
//! address, so a page of another site could do it. Here these actions are
//! forms with a token.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use kimai_rs::constants::{SOFTWARE, VERSION};
use kimai_rs::controller::{
    action, deny_access_unless_granted, flash, has_token, redirect_to_route, render, send_file,
};
use kimai_rs::error::throwable;
use kimai_rs::services::Services;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller_resolver::Class;
use symfony_http_kernel::exception::Throwable;

use crate::backup::{Backups, failed, is_name};
use crate::program::{Failure, Program, reported};
use crate::{PERMISSION, ROUTE};

const CLASS: &str = "KimaiPlugin\\EasyBackupBundle\\Controller\\EasyBackupController";
const WRONG_NAME: &str = "backup.action.download.error";
/// The field with the name of a backup.
const NAME: &str = "backupFilename";

pub(crate) fn class(services: &Arc<Services>) -> Class {
    Class::new(CLASS)
        .with_method(action(services, CLASS, "indexAction", Vec::new(), index))
        .with_method(action(
            services,
            CLASS,
            "createBackupAction",
            Vec::new(),
            create,
        ))
        .with_method(action(
            services,
            CLASS,
            "downloadAction",
            Vec::new(),
            download,
        ))
        .with_method(action(
            services,
            CLASS,
            "restoreAction",
            Vec::new(),
            restore,
        ))
        .with_method(action(
            services,
            CLASS,
            "prepareRecoveryAction",
            Vec::new(),
            preview,
        ))
        .with_method(action(services, CLASS, "deleteAction", Vec::new(), delete))
}

/// The backups, for a user who can see them.
fn backups(services: &Services) -> Result<Backups, Throwable> {
    deny_access_unless_granted(services, PERMISSION)?;
    Backups::new(services).map_err(failure)
}

fn failure(message: Failure) -> Throwable {
    throwable(Thrown::new("RuntimeException", message, 0))
}

/// The name of the backup in an address or a form.
fn name(request: &RequestHandle) -> Result<String, Failure> {
    let name = request.with(|request| {
        let sent = request.request().get_string(NAME, "");
        match sent {
            Ok(sent) if !sent.as_bytes().is_empty() => Ok(sent),
            _ => request.query().get_string(NAME, ""),
        }
    });
    let name = name.map_err(|_| WRONG_NAME)?.to_string_lossy().into_owned();
    if is_name(&name) {
        Ok(name)
    } else {
        Err(WRONG_NAME.to_owned())
    }
}

/// Does the action of a form, if it is from the page of the backups.
fn submit(
    services: &Services,
    request: &RequestHandle,
    success: &str,
    act: impl FnOnce(&Backups) -> Result<(), Failure>,
) -> Result<Response, Throwable> {
    let backups = backups(services)?;
    let result = if has_token(services, request, PERMISSION)? {
        act(&backups).map(|()| success)
    } else {
        Err("action.csrf.error".to_owned())
    };
    match &result {
        Ok(message) => flash(request, "success", message)?,
        Err(message) => flash(request, "error", message)?,
    }
    redirect_to_route(services, request, ROUTE)
}

/// Shows an error above the list.
fn refuse(
    services: &Services,
    request: &RequestHandle,
    message: &str,
) -> Result<Response, Throwable> {
    flash(request, "error", message)?;
    redirect_to_route(services, request, ROUTE)
}

/// A line of the status: a text, if it is good, and what it shows.
fn line(text: String, is_good: bool, result: &str) -> Value {
    php_array!["desc" => text, "status" => is_good, "result" => result].into()
}

/// If the program can write to a folder.
fn is_writable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|data| data.is_dir() && !data.permissions().readonly())
}

/// The version of the program in a command of the settings.
fn version(command: &str) -> Value {
    let program = match Program::version(command) {
        Ok(program) => program,
        Err(error) => return line(command.to_owned(), false, &error),
    };
    match program.run(None) {
        Ok(output) if output.status.success() => {
            let text = String::from_utf8_lossy(&output.stdout);
            line(program.text(), true, text.trim())
        }
        Ok(output) => line(program.text(), false, &reported(&output)),
        Err(error) => line(program.text(), false, &error),
    }
}

/// `checkStatus()`.
fn status(backups: &Backups) -> Result<PhpArray, Failure> {
    let folder = backups.root.join("var");
    let database = backups.database()?;
    let mut lines = vec![
        line(
            format!("Path '{}' readable", folder.display()),
            fs::read_dir(&folder).is_ok(),
            "",
        ),
        line(
            format!("Path '{}' writable", folder.display()),
            is_writable(&folder),
            "",
        ),
        line(
            format!("Backup directory '{}' exists", backups.directory.display()),
            is_writable(&backups.directory),
            "",
        ),
        line(format!("{SOFTWARE} version"), true, VERSION),
        line(
            "Database".to_owned(),
            database.has_program(),
            database.scheme(),
        ),
    ];
    if database.has_program() {
        let settings = &backups.settings;
        lines.extend([&settings.dump_command, &settings.restore_command].map(|text| version(text)));
    }
    Ok(PhpArray::list(lines))
}

/// `indexAction()`.
fn index(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let backups = backups(services)?;
    // The status tells if this does not work.
    fs::create_dir_all(&backups.directory).ok();
    let existing = backups.existing().map_err(failure)?;
    let existing = existing.iter().map(|backup| {
        Value::from(php_array!["name" => backup.name.as_str(), "size" => backup.megabytes])
    });
    let parameters = php_array![
        "existingBackups" => PhpArray::list(existing),
        "_status" => status(&backups).map_err(failure)?,
        "log" => backups.last_log().unwrap_or_else(|| "empty".to_owned()),
        "software" => SOFTWARE,
        "token" => PERMISSION,
    ];
    render(services, request, "@EasyBackup/index.html.twig", parameters)
}

/// `createBackupAction()`.
fn create(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let message = "backup.action.create.success";
    submit(services, request, message, |backups| {
        backups.create().map(drop)
    })
}

/// `downloadAction($request)`.
fn download(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let backups = backups(services)?;
    let found = name(request).ok();
    let found = found.map(|name| (backups.directory.join(&name), name));
    match found.filter(|(path, _)| path.is_file()) {
        Some((path, name)) => send_file(&path, &name),
        None => refuse(services, request, WRONG_NAME),
    }
}

/// `restoreAction($request)`.
fn restore(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let message = "backup.action.restore.success";
    submit(services, request, message, |backups| {
        backups.restore(&name(request)?)
    })
}

/// `prepareRecoveryAction($request)`: the files that a backup has.
fn preview(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let backups = backups(services)?;
    let names = match name(request).and_then(|name| backups.names(&name)) {
        Ok(names) => names,
        Err(error) => return refuse(services, request, &error),
    };
    let names = names.iter().map(|name| Value::from(name.as_str()));
    let parameters = php_array!["fileOverwrites" => PhpArray::list(names)];
    render(
        services,
        request,
        "@EasyBackup/prepairRecovery.html.twig",
        parameters,
    )
}

/// `deleteAction($request)`.
fn delete(
    services: &Arc<Services>,
    request: &RequestHandle,
    _: &[Value],
) -> Result<Response, Throwable> {
    let message = "backup.action.delete.success";
    submit(services, request, message, |backups| {
        let path = backups.directory.join(name(request)?);
        fs::remove_file(&path).map_err(failed(&path))
    })
}
