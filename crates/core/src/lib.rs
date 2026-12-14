//! Modelo del tablero y formato `.pliego`.

mod format;
mod model;

pub use format::{ParseError, parse, write};
pub use model::*;
