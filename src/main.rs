//! The program without plugins.

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    kimai_rs::program::run(Vec::new())
}
