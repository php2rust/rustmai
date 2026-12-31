//! `src/Invoice/*.php`: invoices for time records and for what plugins add.

pub mod archive;
pub mod calculator;
pub mod document;
pub mod docx;
pub mod entity;
pub mod entry;
pub mod hydrator;
pub mod item;
pub mod model;
pub mod number;
pub mod ods;
pub mod package;
pub mod picture;
pub mod template;
pub mod view;
pub mod xlsx;

use php2rs_compatibility_tools::value::{Object, Thrown};

/// Gives a value of an entity.
type Getter<T> = fn(&Object) -> Result<Option<T>, Thrown>;

/// Declares the methods of the entities.
pub fn register() {
    entity::register();
    template::register();
}
