//! Modelo del tablero y formato `.pliego`.

mod edit;
mod format;
mod model;

pub use edit::{Change, apply};
pub use format::{ParseError, parse, write};
pub use model::*;
