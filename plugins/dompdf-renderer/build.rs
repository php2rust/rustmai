//! Compiles the templates.

fn main() -> plugin_build::BuildResult<()> {
    plugin_build::plugin("DompdfRenderer")
}
