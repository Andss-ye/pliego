//! Estado de la app: tablero, vista, editor e interfaz, y su respuesta a teclas y mouse.

use std::io::{self, Write as _};
use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use crossterm::terminal;
use pliego_core::{Doc, parse};
use pliego_render::{Renderer, View, board_bounds};
use tiny_skia::Pixmap;

use crate::braille;
use crate::editor::Editor;

pub struct App {
    pub path: PathBuf,
    pub doc: Doc,
    pub error: Option<String>,
    pub view: View,
    pub renderer: Renderer,
    pub pixmap: Option<Pixmap>,
    pub cell: (f32, f32),
    pub size: (u16, u16),
    /// Sin gráficos Kitty: el tablero va en caracteres Braille y sin barra ni panel.
    pub braille: bool,
    pub editor: Editor,
    /// Último texto leído o escrito: un aviso del archivo con este mismo texto es nuestro.
    last_text: String,
}

impl App {
    pub fn new(path: PathBuf) -> Self {
        App {
            path,
            doc: Doc::default(),
            error: None,
            view: View {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            },
            renderer: Renderer::default(),
            pixmap: None,
            cell: (8.0, 16.0),
            size: (0, 0),
            braille: false,
            editor: Editor::default(),
            last_text: String::new(),
        }
    }

    /// Lee el archivo. Devuelve si hay que volver a dibujar.
    pub fn reload(&mut self) -> bool {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(e) => {
                self.error = Some(e.to_string());
                return true;
            }
        };
        if text == self.last_text && self.error.is_none() {
            return false;
        }
        match parse(&text) {
            Ok(doc) => {
                self.doc = doc;
                self.last_text = text;
                self.error = None;
            }
            // Si el archivo está a medio escribir o tiene un error, se sigue mostrando el último tablero válido.
            Err(e) => self.error = Some(e.to_string()),
        }
        true
    }

    pub fn resize(&mut self) {
        let Ok(size) = terminal::window_size() else { return };
        self.size = (size.columns, size.rows);
        if self.braille {
            self.cell = (2.0, 4.0);
        }
        let (w, h) = self.pixels();
        if self.braille && self.pixmap.as_ref().is_none_or(|p| (p.width(), p.height()) != (w, h)) {
            self.pixmap = Pixmap::new(w.max(1), h.max(1));
        }
    }

    /// Tamaño en píxeles del área del tablero: todo el pane menos la línea de estado.
    fn pixels(&self) -> (u32, u32) {
        (
            (self.size.0 as f32 * self.cell.0) as u32,
            (self.size.1 as f32 * self.cell.1) as u32,
        )
    }

    pub fn fit(&mut self) {
        let (w, h) = self.pixels();
        let Some((x0, y0, x1, y1)) = board_bounds(&self.doc) else {
            self.view = View {
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
            };
            return;
        };
        let zoom = (w as f32 / (x1 - x0)).min(h as f32 / (y1 - y0)).clamp(0.1, 2.0);
        let x = (x0 + x1) / 2.0 - w as f32 / zoom / 2.0;
        let y = (y0 + y1) / 2.0 - h as f32 / zoom / 2.0;
        self.view = View { x, y, zoom };
    }

    /// `None` para salir, `Some(true)` si hay que volver a dibujar.
    pub fn key(&mut self, key: KeyEvent) -> Option<bool> {
        let ctrl = crate::editor::primary(key.modifiers, self.editor.mac);
        // Ctrl+C sale en todo sistema; ⌘C en Mac es copiar, no salir.
        let quit = (key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c'))
            || (!ctrl && key.code == KeyCode::Char('q'));
        if quit {
            return None;
        }
        Some(false)
    }

    pub fn draw(&mut self, out: &mut io::Stdout) -> io::Result<()> {
        let screen = self.pixels();
        if screen.0 == 0 || screen.1 == 0 {
            return Ok(());
        }
        if let Some(pixmap) = self.pixmap.as_mut().filter(|_| self.braille) {
            self.renderer.render(&self.doc, pixmap, self.view);
            let mut text = format!("\x1b[?2026h{}", braille::frame(pixmap, self.size.0, self.size.1));
            text.push_str("\x1b[?2026l");
            out.write_all(text.as_bytes())?;
            return out.flush();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;

    fn app() -> App {
        let mut app = App::new(PathBuf::from("x.pliego"));
        app.view.zoom = 2.0;
        app
    }

    #[test]
    fn cmd_c_on_a_mac_does_not_quit() {
        let mut app = app();
        app.editor.mac = true;
        assert!(
            app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::SUPER))
                .is_some()
        );
        assert!(
            app.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL))
                .is_none(),
            "Ctrl+C sí sale"
        );
    }
}
