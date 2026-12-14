//! Herramientas del editor: crear, seleccionar, mover, cambiar tamaño, borrar y escribir.
//!
//! Trabaja en coordenadas del mundo. Mientras dura un gesto cambia el tablero en memoria
//! para que se vea al instante; al soltar devuelve un `Change` que la app guarda en el archivo.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pliego_core::Doc;

/// Qué pasó después de un evento.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Redraw,
}

pub struct Editor {
    pub selected: Vec<String>,
    /// Atajos de macOS (⌘, ⌥ + rueda) o de Linux y Windows (Ctrl).
    pub mac: bool,
}

impl Default for Editor {
    fn default() -> Self {
        Editor {
            selected: Vec::new(),
            mac: cfg!(target_os = "macos"),
        }
    }
}

impl Editor {
    /// Teclas del editor. `None` si la tecla no es suya.
    pub fn key(&mut self, doc: &mut Doc, key: KeyEvent) -> Option<Outcome> {
        let ctrl = primary(key.modifiers, self.mac);
        Some(match key.code {
            KeyCode::Char('a') if ctrl => {
                self.selected = doc.items.iter().map(|i| i.id.clone()).collect();
                Outcome::Redraw
            }
            _ => return None,
        })
    }
}

/// Cmd en macOS o Ctrl: los dos sirven para los atajos.
/// La tecla de los atajos: ⌘ en macOS (y Ctrl, porque la terminal se queda con algunos ⌘);
/// solo Ctrl en Linux y Windows, donde Super es del sistema.
pub fn primary(mods: KeyModifiers, mac: bool) -> bool {
    mods.contains(KeyModifiers::CONTROL) || (mac && mods.contains(KeyModifiers::SUPER))
}
