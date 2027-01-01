//! What the build script of the application and those of the plugins do with
//! templates and translations.
//!
//! The environment has the extensions that the templates use, so an unknown
//! function or filter is a build error. The compiler reads only the
//! extensions' declarations; the services given to them are never called.

#[path = "../../src/twig/callables.rs"]
mod callables;

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
#[expect(
    clippy::disallowed_types,
    reason = "twig's Environment takes its extensions as Rc, as PHP shares them"
)]
use std::rc::Rc;
use std::sync::Arc;
use std::{env, fs};

use symfony_asset::Packages;
use symfony_routing::request_context::RequestContext;
use symfony_routing::route_collection::RouteCollection;
use symfony_routing::url_generator::UrlGenerator;
use symfony_security_http::logout::LogoutUrlGenerator;
use symfony_twig_bridge::extension::{
    AssetExtension, CsrfExtension, FormExtension, HttpKernelExtension, LogoutUrlExtension,
    RoutingExtension, SecurityExtension, TranslationExtension,
};
pub use twig::TwigCallable;
use twig::environment::Autoescape;
use twig::extension::Extension;
pub use twig::util::callable_arguments::Parameter;
use twig::{Environment, EnvironmentOptions, compiler};
use twig_cssinliner_extra::CssInlinerExtension;
use twig_inky_extra::InkyExtension;
use twig_intl_extra::IntlExtension;
use twig_string_extra::StringExtension;

/// A text about the wrong file, or the error of Twig.
pub type BuildResult<T> = Result<T, Box<dyn Error>>;

/// A template: its name and its source.
type Source = (Vec<u8>, Vec<u8>);

/// The functions and filters of the application and of the theme, and the
/// functions of a plugin.
struct AppCallables(Vec<TwigCallable>);

impl Extension for AppCallables {
    fn name(&self) -> &'static str {
        callables::EXTENSION
    }

    fn functions(&self) -> Vec<TwigCallable> {
        [callables::functions(), self.0.clone()].concat()
    }

    fn filters(&self) -> Vec<TwigCallable> {
        callables::filters()
    }

    fn tests(&self) -> Vec<TwigCallable> {
        callables::tests()
    }
}

/// Compiles the templates of a plugin to `$OUT_DIR/templates.rs`, and lists its
/// translations in `$OUT_DIR/translations.rs` and the files of `public` in
/// `$OUT_DIR/files.rs`. The file `NAME` of the directory `templates` is
/// `@NAMESPACE/NAME`.
///
/// # Errors
///
/// A template or the name of a translation file is not valid.
pub fn plugin(namespace: &str) -> BuildResult<()> {
    plugin_with_functions(namespace, Vec::new())
}

/// The directory with the templates that a plugin has in place of those of the
/// application. The rest of the path is the name of the template.
const OVERRIDES: &str = "overrides/";

/// [`plugin`] for templates that call functions of the plugin. The path of the
/// Rust function begins with `crate::`.
///
/// # Errors
///
/// See [`plugin`].
#[expect(clippy::print_stdout, reason = "Cargo reads this output of `build.rs`")]
pub fn plugin_with_functions(namespace: &str, functions: Vec<TwigCallable>) -> BuildResult<()> {
    println!("cargo::rerun-if-changed=templates");
    println!("cargo::rerun-if-changed=translations");
    println!("cargo::rerun-if-changed=public");
    let names = |path: &str| {
        let core = path.strip_prefix(OVERRIDES);
        vec![core.map_or_else(|| format!("@{namespace}/{path}"), str::to_owned)]
    };
    write_templates(Path::new("templates"), names, functions)?;
    let messages = messages(&walk(Path::new("translations"))?)?;
    write("translations.rs", &format!("{messages}\n"))?;
    let files = public_files(Path::new("public"))?;
    write("files.rs", &format!("{files}\n"))
}

/// The source of a table with the name and the content of each file for the
/// browser.
fn public_files(root: &Path) -> BuildResult<String> {
    let mut rows = String::new();
    for path in walk(root)? {
        let name = path
            .strip_prefix(root)?
            .to_string_lossy()
            .replace('\\', "/");
        let path = path.canonicalize()?;
        let path = path.to_str().ok_or("a path is not UTF-8")?;
        writeln!(rows, "    ({name:?}, include_bytes!({path:?})),")?;
    }
    Ok(format!("&[\n{rows}]"))
}

/// Writes a file for `include!`.
///
/// # Errors
///
/// The file cannot be written.
pub fn write(name: &str, code: &str) -> BuildResult<()> {
    let directory = PathBuf::from(env::var("OUT_DIR")?);
    Ok(fs::write(directory.join(name), code)?)
}

/// Compiles the templates of a directory to `$OUT_DIR/templates.rs`. `names`
/// gives the names that Twig has for a file, and the first file has a name
/// that two files want. `functions` are more functions for the templates.
///
/// # Errors
///
/// A template is not valid.
pub fn write_templates(
    root: &Path,
    names: impl Fn(&str) -> Vec<String>,
    functions: Vec<TwigCallable>,
) -> BuildResult<()> {
    let mut sources = BTreeMap::new();
    for path in walk(root)? {
        let source = fs::read(&path)?;
        let relative = path
            .strip_prefix(root)?
            .to_string_lossy()
            .replace('\\', "/");
        for name in names(&relative) {
            let name = name.into_bytes();
            sources.entry(name).or_insert_with(|| source.clone());
        }
    }
    let sources: Vec<Source> = sources.into_iter().collect();
    write(
        "templates.rs",
        &compiler::compile_set(&environment(functions)?, &sources)?,
    )
}

/// The environment that compiles the templates.
#[expect(clippy::disallowed_types, reason = "see the import")]
fn environment(functions: Vec<TwigCallable>) -> BuildResult<Environment> {
    let urls = UrlGenerator::new(
        RouteCollection::default(),
        RequestContext::default(),
        None,
        None,
    );
    let extensions: Vec<Rc<dyn Extension>> = vec![
        Rc::new(AppCallables(functions)),
        Rc::new(AssetExtension::new(Arc::new(Packages::new(None, [])))),
        Rc::new(CsrfExtension),
        Rc::new(FormExtension::new(None)),
        Rc::new(HttpKernelExtension),
        Rc::new(CssInlinerExtension::new()),
        Rc::new(InkyExtension::new()),
        Rc::new(IntlExtension::new()),
        Rc::new(StringExtension::new()),
        Rc::new(LogoutUrlExtension::new(Arc::new(LogoutUrlGenerator::new(
            None, None, None,
        )))),
        Rc::new(RoutingExtension::new(Box::new(urls))),
        Rc::new(SecurityExtension::default()),
        Rc::new(TranslationExtension::new(None)),
    ];
    let options = EnvironmentOptions {
        autoescape: Autoescape::Name,
        ..EnvironmentOptions::default()
    };
    Ok(Environment::with_options(extensions, options)?)
}

/// The paths of all files below a directory, sorted.
///
/// # Errors
///
/// A directory cannot be read.
pub fn walk(root: &Path) -> BuildResult<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut directories: Vec<_> = root.is_dir().then(|| root.to_owned()).into_iter().collect();
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                directories.push(entry.path());
            } else {
                found.push(entry.path());
            }
        }
    }
    found.sort();
    Ok(found)
}

/// The source of a table with the format, the locale, the domain and the text
/// of each translation file.
///
/// # Errors
///
/// The name of a file is not `<domain>.<locale>.<format>`.
pub fn messages(paths: &[PathBuf]) -> BuildResult<String> {
    let mut rows = String::new();
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let [domain, locale, format @ ("xlf" | "yml")] = name.split('.').collect::<Vec<_>>()[..]
        else {
            return Err(format!("{name} is not <domain>.<locale>.xlf").into());
        };
        let path = path.canonicalize()?;
        let path = path.to_str().ok_or("a path is not UTF-8")?;
        writeln!(
            rows,
            "    ({format:?}, {locale:?}, {domain:?}, include_str!({path:?})),"
        )?;
    }
    Ok(format!("&[\n{rows}]"))
}
