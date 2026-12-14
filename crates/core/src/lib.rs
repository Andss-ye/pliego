//! Modelo del tablero y formato `.pliego`.

pub mod excalidraw;

mod edit;
mod format;
mod layout;
mod model;

pub use edit::{Change, apply};
pub use format::{ParseError, parse, write};
pub use layout::{Added, add};
pub use model::*;
