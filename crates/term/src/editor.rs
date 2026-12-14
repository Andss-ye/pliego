//! Herramientas del editor: crear, seleccionar, mover, cambiar tamaño, borrar y escribir.
//!
//! Trabaja en coordenadas del mundo. Mientras dura un gesto cambia el tablero en memoria
//! para que se vea al instante; al soltar devuelve un `Change` que la app guarda en el archivo.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pliego_core::{Change, Doc, Item, apply};

/// Qué pasó después de un evento.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Redraw,
    /// Algo cambió para siempre: hay que guardarlo.
    Commit(Change),
}

pub struct Editor {
    pub selected: Vec<String>,
    undo: Vec<Change>,
    redo: Vec<Change>,
    /// Atajos de macOS (⌘, ⌥ + rueda) o de Linux y Windows (Ctrl).
    pub mac: bool,
}

const HISTORY: usize = 100;

impl Default for Editor {
    fn default() -> Self {
        Editor {
            selected: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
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
            KeyCode::Delete | KeyCode::Backspace if !self.selected.is_empty() => {
                let change = Change {
                    remove: std::mem::take(&mut self.selected),
                    ..Default::default()
                };
                self.commit(doc, change)
            }
            _ => return None,
        })
    }

    fn commit(&mut self, doc: &mut Doc, change: Change) -> Outcome {
        if change.is_empty() {
            return Outcome::Redraw;
        }
        let undo = apply(doc, &change);
        self.push_undo(undo);
        self.selected.retain(|id| find(doc, id).is_some());
        Outcome::Commit(change)
    }

    fn push_undo(&mut self, change: Change) {
        self.undo.push(change);
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
}

fn find<'a>(doc: &'a Doc, id: &str) -> Option<&'a Item> {
    doc.items.iter().find(|i| i.id == id)
}

/// Cmd en macOS o Ctrl: los dos sirven para los atajos.
/// La tecla de los atajos: ⌘ en macOS (y Ctrl, porque la terminal se queda con algunos ⌘);
/// solo Ctrl en Linux y Windows, donde Super es del sistema.
pub fn primary(mods: KeyModifiers, mac: bool) -> bool {
    mods.contains(KeyModifiers::CONTROL) || (mac && mods.contains(KeyModifiers::SUPER))
}
