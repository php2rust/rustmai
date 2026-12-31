//! Compiles the Twig templates of `templates/` to Rust
//! (`$OUT_DIR/templates.rs`) and lists the files of `translations/`
//! (`$OUT_DIR/translations.rs`).
//!
//! The environment has the extensions that the templates use, so an unknown
//! function or filter is a build error. The compiler reads only the
//! extensions' declarations; the services given to them are never called.

#[path = "src/twig/callables.rs"]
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
use twig::environment::Autoescape;
use twig::extension::Extension;
use twig::{Environment, EnvironmentOptions, TwigCallable, compiler};
use twig_cssinliner_extra::CssInlinerExtension;
use twig_inky_extra::InkyExtension;
use twig_intl_extra::IntlExtension;
use twig_string_extra::StringExtension;

type BuildResult<T> = Result<T, Box<dyn Error>>;

/// A template: its name and its source.
type Source = (Vec<u8>, Vec<u8>);

/// The functions and filters of the application and of the theme.
struct AppCallables;

impl Extension for AppCallables {
    fn name(&self) -> &'static str {
        callables::EXTENSION
    }

    fn functions(&self) -> Vec<TwigCallable> {
        callables::functions()
    }

    fn filters(&self) -> Vec<TwigCallable> {
        callables::filters()
    }

    fn tests(&self) -> Vec<TwigCallable> {
        callables::tests()
    }
}

fn main() -> BuildResult<()> {
    println!("cargo::rerun-if-changed=templates");
    println!("cargo::rerun-if-changed=translations");
    println!("cargo::rerun-if-changed=src/twig/callables.rs");

    let out = PathBuf::from(env::var("OUT_DIR")?);
    let code = compiler::compile_set(&environment()?, &templates()?)?;
    fs::write(out.join("templates.rs"), code)?;
    fs::write(out.join("translations.rs"), translations()?)?;
    Ok(())
}

/// The environment that compiles the templates.
#[expect(clippy::disallowed_types, reason = "see the import")]
fn environment() -> BuildResult<Environment> {
    let urls = UrlGenerator::new(
        RouteCollection::default(),
        RequestContext::default(),
        None,
        None,
    );
    let extensions: Vec<Rc<dyn Extension>> = vec![
        Rc::new(AppCallables),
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

/// The names that Twig gives to a file of `templates/`.
///
/// `app` has no namespace, but its `bundles/TwigBundle` is `@Twig`. `theme`
/// has two namespaces: a file of `app/bundles/TablerBundle` replaces the one
/// in `@Tabler`, and `@theme` always has the file of the theme.
fn template_names(path: &str) -> Vec<String> {
    if let Some(name) = path.strip_prefix("app/bundles/TwigBundle/") {
        return vec![format!("@Twig/{name}")];
    }
    if let Some(name) = path.strip_prefix("app/bundles/TablerBundle/") {
        return vec![format!("@Tabler/{name}")];
    }
    if let Some(name) = path.strip_prefix("theme/") {
        return vec![format!("@Tabler/{name}"), format!("@theme/{name}")];
    }
    path.strip_prefix("app/")
        .map(str::to_owned)
        .into_iter()
        .collect()
}

/// Every template under each of its names, sorted by name.
fn templates() -> BuildResult<Vec<Source>> {
    let root = Path::new("templates");
    let mut sources = BTreeMap::new();
    for path in walk(root)? {
        let source = fs::read(&path)?;
        let relative = path
            .strip_prefix(root)?
            .to_string_lossy()
            .replace('\\', "/");
        // The files of `app` come first, so a file of the theme does not
        // replace them.
        for name in template_names(&relative) {
            let name = name.into_bytes();
            sources.entry(name).or_insert_with(|| source.clone());
        }
    }
    Ok(sources.into_iter().collect())
}

/// The paths of all files below a directory.
fn walk(root: &Path) -> BuildResult<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut directories = vec![root.to_owned()];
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

/// The source of `THEME` and `APPLICATION`, the messages of the two
/// directories: locale, domain and the text of each XLIFF file.
fn translations() -> BuildResult<String> {
    // The files of the application replace those of the bundles.
    let bundles = ["translations/scheb", "translations/tabler"];
    let (bundle_files, application_files): (Vec<_>, Vec<_>) = walk(Path::new("translations"))?
        .into_iter()
        .partition(|path| bundles.iter().any(|bundle| path.starts_with(bundle)));
    let mut code = String::new();
    for (table, paths) in [
        ("BUNDLES", bundle_files),
        ("APPLICATION", application_files),
    ] {
        let mut rows = String::new();
        for path in &paths {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let [domain, locale, format @ ("xlf" | "yml")] =
                name.split('.').collect::<Vec<_>>()[..]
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
        writeln!(code, "pub static {table}: &[Messages] = &[\n{rows}];")?;
    }
    Ok(code)
}
