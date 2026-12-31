//! The application with the example plugin.

use std::error::Error;

use example_plugin::Example;

fn main() -> Result<(), Box<dyn Error>> {
    kimai_rs::program::run(vec![Box::new(Example)])
}
