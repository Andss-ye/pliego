//! Herramientas del editor: crear, seleccionar, mover, cambiar tamaño, borrar y escribir.
//!
//! Trabaja en coordenadas del mundo. Mientras dura un gesto cambia el tablero en memoria
//! para que se vea al instante; al soltar devuelve un `Change` que la app guarda en el archivo.

use crossterm::event::KeyModifiers;

pub struct Editor {
    /// Atajos de macOS (⌘, ⌥ + rueda) o de Linux y Windows (Ctrl).
    pub mac: bool,
}

impl Default for Editor {
    fn default() -> Self {
        Editor {
            mac: cfg!(target_os = "macos"),
        }
    }
}

/// Cmd en macOS o Ctrl: los dos sirven para los atajos.
/// La tecla de los atajos: ⌘ en macOS (y Ctrl, porque la terminal se queda con algunos ⌘);
/// solo Ctrl en Linux y Windows, donde Super es del sistema.
pub fn primary(mods: KeyModifiers, mac: bool) -> bool {
    mods.contains(KeyModifiers::CONTROL) || (mac && mods.contains(KeyModifiers::SUPER))
}
