//! Compiles the Twig templates of `templates/` to Rust
//! (`$OUT_DIR/templates.rs`) and lists the files of `translations/`
//! (`$OUT_DIR/translations.rs`).

use std::path::{Path, PathBuf};

use plugin_build::BuildResult;

fn main() -> BuildResult<()> {
    println!("cargo::rerun-if-changed=templates");
    println!("cargo::rerun-if-changed=translations");

    plugin_build::write_templates(Path::new("templates"), template_names, Vec::new())?;
    plugin_build::write("translations.rs", &translations()?)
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

/// The source of `BUNDLES` and `APPLICATION`, the messages of the two groups.
fn translations() -> BuildResult<String> {
    // The files of the application replace those of the bundles.
    let bundles = ["translations/scheb", "translations/tabler"];
    let (bundle_files, application_files): (Vec<PathBuf>, Vec<_>) =
        plugin_build::walk(Path::new("translations"))?
            .into_iter()
            .partition(|path| bundles.iter().any(|bundle| path.starts_with(bundle)));
    let bundles = plugin_build::messages(&bundle_files)?;
    let application = plugin_build::messages(&application_files)?;
    Ok(format!(
        "pub static BUNDLES: &[Messages] = {bundles};\npub static APPLICATION: &[Messages] = {application};\n"
    ))
}
