#!/usr/bin/env python3
"""Makes the package for the port of a PHP plugin of Kimai.

    python3 -I scripts/new_plugin.py BUNDLE NAME

`BUNDLE` is the directory of the PHP plugin with the name `OWNER--REPOSITORY`, and `NAME` that of the new package
in `plugins/`, such as `custom-css`. The script copies the licence, the
templates and the translations, and writes the files that all plugins have.
The code in `src/lib.rs` is only the start of the port. Read the licence before
you begin: `plugins/CATALOG.md` has those of the known plugins. Some plugins
have no licence file, but their `composer.json` names the licence. They get the
text of MIT with the names of the authors, or that of the AGPL. Then name the
authors in `src/lib.rs`.
"""

import json
import pathlib
import re
import shutil
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
CARGO = """[package]
name = "rustmai-{name}"
version = "{version}"
edition = "2024"
license = "{license}"
publish = false
description = {description}
homepage = "{homepage}"

[lib]
# There is no unit test; `compare/` has the cases.
test = false
doctest = false
name = "{library}"

[lints]
workspace = true

[dependencies]
kimai-rs.workspace = true
{twig}{build}"""
MACROS = {"views": "templates", "translations": "translations"}
BUILD = """
[build-dependencies]
plugin-build.workspace = true
"""
SCRIPT = """//! Compiles the templates and lists the translations.

fn main() -> plugin_build::BuildResult<()> {{
    plugin_build::plugin("{namespace}")
}}
"""
CODE = """//! A port of [`{bundle}`](https://github.com/{repository}).

use kimai_rs::plugin::{{Metadata, Plugin}};
{macro}
/// The plugin.
pub struct {struct};

impl Plugin for {struct} {{
    fn metadata(&self) -> Metadata {{
        Metadata {{
            id: "{bundle}",
            name: "{title}",
            description: env!("CARGO_PKG_DESCRIPTION"),
            version: env!("CARGO_PKG_VERSION"),
            homepage: env!("CARGO_PKG_HOMEPAGE"),
        }}
    }}
}}
"""


def main() -> int:
    source, name = pathlib.Path(sys.argv[1]).resolve(), sys.argv[2]
    target = ROOT / "plugins" / name
    composer = json.loads((source / "composer.json").read_text(encoding="utf-8"))
    bundle = next(file.stem for file in source.glob("*Bundle.php"))
    namespace = bundle.removesuffix("Bundle")
    version = re.findall(r"\d+", composer.get("version", "1.0.0"))[:3]
    resources = [folder for folder in ("views", "translations") if (source / "Resources" / folder).is_dir()]
    repository = source.name.replace("--", "/", 1)
    target.mkdir()
    (target / "src").mkdir()
    for file in source.iterdir():
        if re.match(r"(?i)licen[sc]e|copying", file.name):
            shutil.copy(file, target / "LICENSE")
    if not (target / "LICENSE").exists() and composer.get("license") == "AGPL-3.0-or-later":
        shutil.copy(ROOT / "LICENSE", target / "LICENSE")
    if not (target / "LICENSE").exists():
        if composer.get("license") != "MIT":
            sys.exit("the plugin has no licence file")
        authors = ", ".join(author["name"] for author in composer.get("authors", []))
        text = (ROOT / "scripts" / "mit.txt").read_text(encoding="utf-8")
        (target / "LICENSE").write_text(text.format(authors=authors or repository), encoding="utf-8")
    for folder in resources:
        shutil.copytree(source / "Resources" / folder, target / {"views": "templates"}.get(folder, folder))
    for longer, shorter in ((".xliff", ".xlf"), (".yaml", ".yml")):
        for file in target.glob(f"translations/*{longer}"):
            file.rename(file.with_suffix(shorter))
    values = {
        "name": name,
        "library": name.replace("-", "_"),
        "version": ".".join((version + ["0", "0"])[:3]),
        "license": composer.get("license", "MIT"),
        "description": json.dumps(composer.get("description", ""), ensure_ascii=False),
        "homepage": composer.get("homepage") or f"https://github.com/{repository}",
        "repository": repository,
        "twig": "symfony_twig_bridge.workspace = true\ntwig.workspace = true\n" if "views" in resources else "",
        "build": BUILD if resources else "",
        "bundle": bundle,
        "namespace": namespace,
        "struct": namespace[0].upper() + namespace[1:],
        "title": composer.get("extra", {}).get("kimai", {}).get("name", namespace),
        "macro": "\n" + "".join(f"kimai_rs::plugin_{MACROS[folder]}!();\n" for folder in resources) if resources else "",
    }
    (target / "Cargo.toml").write_text(CARGO.format(**values).rstrip() + "\n", encoding="utf-8")
    (target / "src" / "lib.rs").write_text(CODE.format(**values), encoding="utf-8")
    if resources:
        (target / "build.rs").write_text(SCRIPT.format(**values), encoding="utf-8")
    print(target)
    return 0


if __name__ == "__main__":
    sys.exit(main())
