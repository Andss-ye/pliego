//! Estado de la app: tablero, vista, editor e interfaz, y su respuesta a teclas y mouse.

use std::io::{self, Write as _};
use std::path::PathBuf;
use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind};
use crossterm::terminal;
use pliego_core::{Change, Doc, Shape, apply, parse, write};
use pliego_render::{Glyphs, Renderer, View, board_bounds, extent};
use tiny_skia::Pixmap;

use crate::braille;
use crate::cli::{self, Host};
use crate::editor::{Editor, Outcome};
use crate::tiles::{self, Tiles, UiLayer};
use crate::ui::{self, Command, Overlay, Tool, UiAction, UiState};

pub struct App {
    pub path: PathBuf,
    pub doc: Doc,
    pub error: Option<String>,
    pub view: View,
    pub renderer: Renderer,
    pub pixmap: Option<Pixmap>,
    pub cell: (f32, f32),
    pub size: (u16, u16),
    /// Desplazamiento en curso con la mano o el botón del medio, en píxeles de pantalla.
    pub drag: Option<(f32, f32)>,
    /// La terminal manda la posición del mouse en píxeles (modo 1016), no en celdas.
    pub pixel_mouse: bool,
    /// Panel del agente al que la tecla @ manda los pedidos.
    pub agent: Option<Host>,
    /// Pedido que se está escribiendo tras pulsar @.
    pub prompt: Option<String>,
    /// Aviso corto en la burbuja hasta la próxima tecla o hasta `notice_until`.
    pub notice: Option<String>,
    notice_until: Option<Instant>,
    /// Menú ☰ abierto.
    menu: bool,
    /// Menú del clic derecho abierto.
    context: Option<ui::Context>,
    /// Se eligió «Salir» con el mouse.
    pub wants_quit: bool,
    /// Sin gráficos Kitty: el tablero va en caracteres Braille y sin barra ni panel.
    pub braille: bool,
    /// Colocar las imágenes solo en celdas enteras (herdr).
    pub whole_cells: bool,
    /// Encajar el tablero con cada cambio del archivo, hasta que el usuario mueva la vista o dibuje.
    follow: bool,
    /// Letra de la interfaz.
    glyphs: Glyphs,
    pub editor: Editor,
    /// Opción de la interfaz bajo el mouse.
    ui_hover: Option<UiAction>,
    /// El clic empezó sobre la barra o el panel: su arrastre no dibuja.
    on_ui: bool,
    /// Último texto leído o escrito: un aviso del archivo con este mismo texto es nuestro.
    last_text: String,
    /// Cambios que no se pudieron guardar (el archivo tenía un error); se reintentan.
    pending: Vec<Change>,
    /// Se pulsó q con cambios sin guardar: la próxima q sale igual.
    quit_armed: bool,
    cursor: &'static str,
    /// Con `PLIEGO_TRACE=<archivo>`, una línea por cuadro: ms de dibujo, ms de envío y bytes.
    trace: Option<std::fs::File>,
    /// Lo que la terminal ya tiene del tablero y de la interfaz.
    tiles: Tiles,
    ui_layer: UiLayer,
}

impl App {
    pub fn new(path: PathBuf, pixel_mouse: bool) -> Self {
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
            drag: None,
            pixel_mouse,
            agent: None,
            prompt: None,
            notice: None,
            notice_until: None,
            menu: false,
            context: None,
            wants_quit: false,
            braille: false,
            whole_cells: false,
            follow: true,
            glyphs: Glyphs::ui(),
            editor: Editor::default(),
            ui_hover: None,
            on_ui: false,
            last_text: String::new(),
            pending: Vec::new(),
            quit_armed: false,
            cursor: "default",
            trace: std::env::var_os("PLIEGO_TRACE").and_then(|p| std::fs::File::create(p).ok()),
            tiles: Tiles::default(),
            ui_layer: UiLayer::default(),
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
            Ok(mut doc) => {
                // Lo que se dibuja o se escribe vive solo en memoria: pasa al tablero nuevo.
                for id in self.editor.in_progress() {
                    let Some(old) = self.doc.items.iter().find(|i| i.id == id).cloned() else {
                        continue;
                    };
                    match doc.items.iter_mut().find(|i| i.id == id) {
                        Some(item) => item.label = old.label,
                        None => doc.items.push(old),
                    }
                }
                self.doc = doc;
                self.last_text = text;
                self.error = None;
                self.editor
                    .selected
                    .retain(|id| self.doc.items.iter().any(|i| &i.id == id));
                if !self.pending.is_empty() {
                    self.save(None);
                }
                if self.follow {
                    self.fit();
                }
            }
            // Si el archivo está a medio escribir o tiene un error, se sigue mostrando el último tablero válido.
            Err(e) => self.error = Some(e.to_string()),
        }
        true
    }

    /// Guarda `change` (y lo pendiente) sobre lo que hay ahora en el archivo, sin pisar cambios ajenos.
    fn save(&mut self, change: Option<Change>) {
        self.pending.extend(change);
        let pending = self.pending.clone();
        let mut refused: Option<String> = None;
        let result = cli::commit(&self.path, |text| {
            let base = parse(text).map_err(|e| format!("not saved: the file has an error on {e}"))?;
            refused = None;
            let mut doc = base.clone();
            for change in &pending {
                apply(&mut doc, change);
            }
            if write(&doc).is_err() {
                // Algún cambio no se puede escribir: se aplican uno por uno y se deja fuera solo ese.
                doc = base;
                for change in &pending {
                    let mut next = doc.clone();
                    apply(&mut next, change);
                    match write(&next) {
                        Ok(_) => doc = next,
                        Err(e) => refused = Some(format!("one change was not saved: {e}")),
                    }
                }
            }
            let text = write(&doc).map_err(|e| e.to_string())?;
            Ok((text.clone(), (text, doc)))
        });
        match result {
            Ok((text, doc)) => {
                self.pending.clear();
                // Ocupado (arrastrando o escribiendo), el tablero en memoria no cambia; sin marcar el
                // texto como propio, el aviso del archivo lo recarga con lo que se mezcló.
                if !self.editor.busy() {
                    self.last_text = text;
                    self.doc = doc;
                }
                if let Some(e) = refused {
                    self.error = Some(e);
                }
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Salir con q, Ctrl+C o el menú. Con cambios sin guardar avisa la primera vez.
    fn wants_to_quit(&mut self) -> bool {
        if self.pending.is_empty() || std::mem::take(&mut self.quit_armed) {
            return true;
        }
        self.quit_armed = true;
        self.notice = Some("unsaved changes (the file has an error): press q again to quit and lose them".into());
        self.notice_until = None;
        false
    }

    fn handle(&mut self, outcome: Outcome) -> bool {
        match outcome {
            Outcome::Nothing => false,
            Outcome::Redraw => true,
            Outcome::Commit(change) => {
                self.save(Some(change));
                true
            }
        }
    }

    pub fn resize(&mut self) {
        let Ok(size) = terminal::window_size() else { return };
        self.size = (size.columns, size.rows);
        if self.braille {
            self.cell = (2.0, 4.0);
        } else if size.width > 0 && size.height > 0 && size.columns > 0 && size.rows > 0 {
            self.cell = tiles::cell_size((size.width, size.height), (size.columns, size.rows));
        }
        let (w, h) = self.pixels();
        // Solo el modo Braille dibuja la pantalla entera; con Kitty se dibuja por mosaicos.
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

    /// Muestra un aviso en la burbuja; se va solo a los 3 segundos.
    pub fn notify(&mut self, text: impl Into<String>) {
        self.notice = Some(text.into());
        self.notice_until = Some(Instant::now() + std::time::Duration::from_secs(3));
    }

    /// Cuándo hay que despertar para quitar el aviso; `None` si no hay nada que esperar.
    pub fn deadline(&self) -> Option<Instant> {
        self.notice.as_ref().and(self.notice_until)
    }

    /// Quita el aviso si ya pasó su tiempo; devuelve si hay que volver a dibujar.
    pub fn expire(&mut self, now: Instant) -> bool {
        if self.notice_until.is_some_and(|t| now >= t) {
            self.notice_until = None;
            return self.notice.take().is_some();
        }
        false
    }

    /// Píxeles de pantalla por punto de interfaz: una celda mide unos 17 puntos de alto.
    fn scale(&self) -> f32 {
        (self.cell.1 / 17.0).max(1.0)
    }

    fn ui_state(&self) -> UiState {
        let (w, h) = self.pixels();
        UiState {
            width: w as f32,
            height: h as f32,
            scale: self.scale(),
            tool: self.editor.tool,
            panel: self.editor.panel(&self.doc),
            hover: self.ui_hover,
            menu: self.menu,
            context: self.context.clone(),
            toast: match (&self.notice, &self.error) {
                (Some(text), _) => Some(ui::Toast {
                    text: text.clone(),
                    error: false,
                }),
                (_, Some(e)) => Some(ui::Toast {
                    text: e.clone(),
                    error: true,
                }),
                _ if self.editor.label_mode.is_some() => Some(ui::Toast {
                    text: "drag the text into place".into(),
                    error: false,
                }),
                _ => None,
            },
            prompt: self.prompt.clone(),
            zoom: self.view.zoom,
            mac: self.editor.mac,
        }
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

    /// Acerca o aleja manteniendo quieto el punto (px, py) de la pantalla.
    fn zoom_at(&mut self, factor: f32, px: f32, py: f32) {
        self.follow = false;
        let zoom = (self.view.zoom * factor).clamp(0.1, 8.0);
        let wx = self.view.x + px / self.view.zoom;
        let wy = self.view.y + py / self.view.zoom;
        self.view = View {
            x: wx - px / zoom,
            y: wy - py / zoom,
            zoom,
        };
    }

    fn pan(&mut self, dx: f32, dy: f32) {
        self.follow = false;
        self.view.x += dx / self.view.zoom;
        self.view.y += dy / self.view.zoom;
    }

    fn world(&self, px: f32, py: f32) -> (f32, f32) {
        (self.view.x + px / self.view.zoom, self.view.y + py / self.view.zoom)
    }

    /// Margen para tocar trazos finos: 6 puntos de pantalla, en unidades del mundo.
    fn tolerance(&self) -> f32 {
        6.0 * self.scale() / self.view.zoom
    }

    /// `None` para salir, `Some(true)` si hay que volver a dibujar.
    pub fn key(&mut self, key: KeyEvent) -> Option<bool> {
        if self.prompt.is_some() {
            return Some(self.prompt_key(key));
        }
        let ctrl = crate::editor::primary(key.modifiers, self.editor.mac);
        // Ctrl+C sale en todo sistema; ⌘C en Mac es copiar, no salir.
        let quit = (key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c'))
            || (!ctrl && key.code == KeyCode::Char('q') && self.editor.editing.is_none());
        if quit {
            return if self.wants_to_quit() { None } else { Some(true) };
        }
        self.quit_armed = false;
        if key.code == KeyCode::Esc && (self.menu || self.context.is_some() || self.editor.label_mode.is_some()) {
            self.menu = false;
            self.context = None;
            self.editor.label_mode = None;
            return Some(true);
        }
        if self.editor.editing.is_some() {
            let outcome = self.editor.key(&mut self.doc, key).unwrap_or(Outcome::Nothing);
            return Some(self.handle(outcome));
        }
        let had_notice = self.notice.take().is_some();
        self.notice_until = None;
        let (w, h) = self.pixels();
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let step = 60.0 * self.scale();
        match key.code {
            KeyCode::Char('+' | '=') => self.zoom_at(1.25, cx, cy),
            KeyCode::Char('-') => self.zoom_at(0.8, cx, cy),
            KeyCode::Char('0') if ctrl => self.zoom_at(1.0 / self.view.zoom, cx, cy),
            KeyCode::Char('f' | 'F' | '!') if !ctrl => self.fit(),
            KeyCode::Char('c' | 'C' | 'ç' | 'Ç')
                if key.modifiers.contains(KeyModifiers::ALT) && key.modifiers.contains(KeyModifiers::SHIFT) =>
            {
                self.run(Command::CopyPng);
            }
            KeyCode::Char('@') => match self.agent {
                Some(_) => self.prompt = Some(String::new()),
                None => self.notify("to talk to the agent, run `pliego open` from its pane"),
            },
            KeyCode::Left if self.editor.selected.is_empty() => self.pan(-step, 0.0),
            KeyCode::Right if self.editor.selected.is_empty() => self.pan(step, 0.0),
            KeyCode::Up if self.editor.selected.is_empty() => self.pan(0.0, -step),
            KeyCode::Down if self.editor.selected.is_empty() => self.pan(0.0, step),
            _ => {
                let outcome = self.editor.key(&mut self.doc, key);
                return Some(outcome.map_or(had_notice, |o| self.handle(o) || had_notice));
            }
        }
        Some(true)
    }

    /// Teclas mientras se escribe un pedido: Enter lo manda, Esc lo cancela.
    fn prompt_key(&mut self, key: KeyEvent) -> bool {
        let Some(text) = self.prompt.as_mut() else { return false };
        match key.code {
            KeyCode::Char(c) => text.push(c),
            KeyCode::Backspace => {
                text.pop();
            }
            KeyCode::Esc => self.prompt = None,
            KeyCode::Enter => {
                let text = self.prompt.take().unwrap_or_default();
                if !text.trim().is_empty() {
                    match self.send(&text) {
                        Ok(()) => self.notify("sent to the agent"),
                        Err(e) => {
                            // El pedido queda escrito para volver a enviarlo con Enter.
                            self.prompt = Some(text);
                            self.notify(e);
                        }
                    }
                }
            }
            _ => return false,
        }
        true
    }

    /// El pedido tal como llega al agente: el archivo y la selección primero, para que sepa qué mirar.
    pub fn request(&self, text: &str) -> String {
        let selection = match self.editor.selected.as_slice() {
            [] => String::new(),
            ids => format!(" · selection: {}", ids.join(", ")),
        };
        format!("[pliego {}{selection}] {}", self.path.display(), text.trim())
    }

    fn send(&self, text: &str) -> Result<(), String> {
        let host = self.agent.as_ref().ok_or("no agent pane")?;
        for cmd in host.send_commands(&self.request(text)) {
            cli::run(&cmd)?;
        }
        Ok(())
    }

    pub fn mouse(&mut self, kind: MouseEventKind, column: u16, row: u16, modifiers: KeyModifiers) -> bool {
        let (px, py) = if self.pixel_mouse {
            (column as f32, row as f32)
        } else {
            (column as f32 * self.cell.0, row as f32 * self.cell.1)
        };
        let (x, y) = self.world(px, py);
        let tol = self.tolerance();
        // Cada paso de la rueda es pequeño: el trackpad manda muchos y el movimiento queda continuo.
        let step = self.cell.1;
        // La rueda no trae ⌘: en macOS el zoom es ⌥ o Ctrl + rueda; en Linux y Windows, Ctrl.
        let zoom =
            modifiers.contains(KeyModifiers::CONTROL) || (self.editor.mac && modifiers.contains(KeyModifiers::ALT));
        let shift = modifiers.contains(KeyModifiers::SHIFT);
        if matches!(kind, MouseEventKind::Down(_)) {
            self.follow = false;
        }
        match kind {
            MouseEventKind::ScrollUp if zoom => self.zoom(1.05, px, py),
            MouseEventKind::ScrollDown if zoom => self.zoom(1.0 / 1.05, px, py),
            MouseEventKind::ScrollUp if shift => self.scroll(-step, 0.0),
            MouseEventKind::ScrollDown if shift => self.scroll(step, 0.0),
            MouseEventKind::ScrollUp => self.scroll(0.0, -step),
            MouseEventKind::ScrollDown => self.scroll(0.0, step),
            MouseEventKind::ScrollLeft => self.scroll(-step, 0.0),
            MouseEventKind::ScrollRight => self.scroll(step, 0.0),
            MouseEventKind::Down(MouseButton::Left) => {
                let ui = self.ui_state();
                self.on_ui = !self.braille && ui::covers(&ui, px, py);
                let open = self.menu || self.context.is_some();
                let action = ui::hit(&ui, px, py).filter(|_| !self.braille);
                // Un clic fuera de un menú abierto solo lo cierra.
                if open && !matches!(action, Some(UiAction::Run(_) | UiAction::Menu)) {
                    self.menu = false;
                    self.context = None;
                    self.on_ui = true;
                    return true;
                }
                if self.on_ui {
                    return match action {
                        Some(UiAction::Menu) => {
                            self.menu = !self.menu;
                            self.context = None;
                            true
                        }
                        Some(UiAction::Run(cmd)) => {
                            self.menu = false;
                            self.context = None;
                            self.run(cmd);
                            true
                        }
                        Some(a) => {
                            let outcome = self.editor.style(&mut self.doc, a);
                            self.handle(outcome)
                        }
                        None => false,
                    };
                }
                if self.editor.tool == Tool::Hand {
                    self.drag = Some((px, py));
                    return self.set_cursor("grabbing");
                }
                let outcome = self.editor.down(&mut self.doc, x, y, tol, shift, Instant::now());
                self.handle(outcome)
            }
            MouseEventKind::Down(MouseButton::Right) => {
                self.menu = false;
                self.context = None;
                let Some(i) = pliego_render::hit(&self.doc, x, y, tol) else {
                    return true;
                };
                let id = self.doc.items[i].id.clone();
                if !self.editor.selected.contains(&id) {
                    self.editor.selected = vec![id];
                }
                let mut items = Vec::new();
                if let [only] = self.editor.selected.as_slice()
                    && self
                        .doc
                        .items
                        .iter()
                        .any(|i| &i.id == only && pliego_render::label_box(i).is_some())
                {
                    items.push(Command::MoveLabel);
                }
                items.extend([Command::CopyPng, Command::CopySvg, Command::Duplicate, Command::Delete]);
                self.context = Some(ui::Context { x: px, y: py, items });
                true
            }
            MouseEventKind::Down(MouseButton::Middle) => {
                self.drag = Some((px, py));
                false
            }
            MouseEventKind::Drag(_) if self.drag.is_some() => {
                let Some((lx, ly)) = self.drag.replace((px, py)) else {
                    return false;
                };
                self.pan(lx - px, ly - py);
                true
            }
            MouseEventKind::Drag(MouseButton::Left) if !self.on_ui => {
                let outcome = self.editor.drag(&mut self.doc, x, y, tol);
                self.handle(outcome)
            }
            MouseEventKind::Up(_) => {
                self.on_ui = false;
                if self.drag.take().is_some() {
                    return self.set_cursor(self.cursor_for(px, py));
                }
                let outcome = self.editor.up(&mut self.doc);
                self.handle(outcome)
            }
            MouseEventKind::Moved => {
                let ui = self.ui_state();
                let hover = ui::hit(&ui, px, py).filter(|_| !self.braille);
                let changed = std::mem::replace(&mut self.ui_hover, hover) != hover;
                let over_board = !(!self.braille && ui::covers(&ui, px, py));
                let changed = changed | (over_board && self.editor.hover(&self.doc, x, y, tol));
                let cursor = self.cursor_for(px, py);
                self.set_cursor(cursor) | changed
            }
            _ => false,
        }
    }

    /// Hace lo que se eligió en un menú.
    pub fn run(&mut self, cmd: Command) {
        // Un menú cierra la escritura en curso: lo escrito se guarda antes de actuar.
        if self.editor.editing.is_some() {
            let outcome = self.editor.finish_editing(&mut self.doc);
            self.handle(outcome);
        }
        let selection = (!self.editor.selected.is_empty()).then(|| self.editor.selected.clone());
        match cmd {
            Command::Fit => self.fit(),
            Command::ZoomReset => {
                let (w, h) = self.pixels();
                self.zoom_at(1.0 / self.view.zoom, w as f32 / 2.0, h as f32 / 2.0);
            }
            Command::ExportPng | Command::ExportSvg | Command::ExportExcalidraw => {
                let ext = match cmd {
                    Command::ExportPng => "png",
                    Command::ExportSvg => "svg",
                    _ => "excalidraw",
                };
                // Nunca sobre el `.excalidraw` original del que se importó: puede tener lo que pliego no lee.
                let stem = self.path.file_stem().unwrap_or_default().to_string_lossy();
                let out = if ext == "excalidraw" {
                    self.path.with_file_name(format!("{stem}-pliego.excalidraw"))
                } else {
                    self.path.with_extension(ext)
                };
                let notice = match cli::export(&self.doc, &out) {
                    Ok(()) => format!("exported to {}", out.display()),
                    Err(e) => e,
                };
                self.notify(notice);
            }
            Command::CopyPng | Command::CopySvg => {
                let (clip, name) = match cmd {
                    Command::CopyPng => (cli::Clip::Png, "PNG"),
                    _ => (cli::Clip::Svg, "SVG"),
                };
                let notice = match cli::copy(&self.doc, selection.as_deref(), clip) {
                    Ok(()) => format!("copied as {name}"),
                    Err(e) => e,
                };
                self.notify(notice);
            }
            Command::Agent => match self.agent {
                Some(_) => self.prompt = Some(String::new()),
                None => self.notify("to talk to the agent, run `pliego open` from its pane"),
            },
            Command::Quit => self.wants_quit = self.wants_to_quit(),
            Command::MoveLabel => self.editor.label_mode = self.editor.selected.first().cloned(),
            Command::Duplicate => {
                let outcome = self.editor.duplicate(&mut self.doc);
                self.handle(outcome);
            }
            Command::Delete => {
                self.editor
                    .key(&mut self.doc, KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE))
                    .map(|o| self.handle(o));
            }
        }
    }

    fn zoom(&mut self, factor: f32, px: f32, py: f32) -> bool {
        self.zoom_at(factor, px, py);
        true
    }

    fn scroll(&mut self, dx: f32, dy: f32) -> bool {
        self.pan(dx, dy);
        true
    }

    /// Forma del puntero según la herramienta y lo que hay debajo (OSC 22).
    fn cursor_for(&self, px: f32, py: f32) -> &'static str {
        let ui = self.ui_state();
        if !self.braille && ui::covers(&ui, px, py) {
            return if ui::hit(&ui, px, py).filter(|_| !self.braille).is_some() {
                "pointer"
            } else {
                "default"
            };
        }
        if self.editor.label_mode.is_some() {
            return "move";
        }
        match self.editor.tool {
            Tool::Hand => "grab",
            Tool::Text => "text",
            Tool::Select if self.editor.hover.is_some() => "move",
            Tool::Select | Tool::Eraser => "default",
            _ => "crosshair",
        }
    }

    fn set_cursor(&mut self, name: &'static str) -> bool {
        if self.cursor == name {
            return false;
        }
        self.cursor = name;
        let mut out = io::stdout();
        let _ = write!(out, "\x1b]22;{name}\x1b\\");
        let _ = out.flush();
        false
    }

    /// Marcas de selección en píxeles de pantalla.
    fn overlay(&self) -> Overlay {
        let screen = |(x0, y0, x1, y1): (f32, f32, f32, f32)| {
            let (v, z) = (self.view, self.view.zoom);
            ((x0 - v.x) * z, (y0 - v.y) * z, (x1 - v.x) * z, (y1 - v.y) * z)
        };
        let item_box = |id: &String| {
            let item = self.doc.items.iter().find(|i| &i.id == id)?;
            extent(&self.doc, item).map(screen)
        };
        Overlay {
            selected: self.editor.selected.iter().filter_map(item_box).collect(),
            handles: self
                .editor
                .handles(&self.doc)
                .into_iter()
                .map(|(x, y)| {
                    let (sx, sy, ..) = screen((x, y, x, y));
                    (sx, sy)
                })
                .collect(),
            marquee: self.editor.marquee().map(screen),
            hover: self
                .editor
                .hover
                .as_ref()
                .filter(|id| !self.editor.selected.contains(id))
                .and_then(item_box),
        }
    }

    pub fn draw(&mut self, out: &mut io::Stdout) -> io::Result<()> {
        let overlay = self.overlay();
        let ui = self.ui_state();
        let scale = self.scale();
        // Mientras se escribe una etiqueta se ve el cursor de texto al final.
        let mut doc = std::borrow::Cow::Borrowed(&self.doc);
        if let Some(editing) = &self.editor.editing
            && let Some(item) = doc.to_mut().items.iter_mut().find(|i| i.id == editing.id)
        {
            let label = item.label.get_or_insert_with(String::new);
            label.push('|');
            if matches!(item.shape, Shape::Text { .. }) && label.len() == 1 {
                *label = "|".into();
            }
        }
        let start = Instant::now();
        let screen = self.pixels();
        if screen.0 == 0 || screen.1 == 0 {
            return Ok(());
        }
        if let Some(pixmap) = self.pixmap.as_mut().filter(|_| self.braille) {
            self.renderer.render(&doc, pixmap, self.view);
            ui::draw_overlay(pixmap, &overlay, scale);
            let mut text = format!("\x1b[?2026h{}", braille::frame(pixmap, self.size.0, self.size.1));
            // Sin barra ni burbuja dibujadas: el aviso va como texto en la primera fila.
            if let Some(t) = &ui.toast {
                let line: String = t.text.chars().take(self.size.0 as usize).collect();
                text.push_str(&format!("\x1b[1;1H\x1b[30;47m {line} \x1b[0m"));
            }
            text.push_str("\x1b[?2026l");
            out.write_all(text.as_bytes())?;
            return out.flush();
        }
        // Solo lo que cambió: los mosaicos sucios del tablero y las piezas de la interfaz.
        let mut bytes = b"\x1b[?2026h".to_vec();
        let frame = tiles::Frame {
            doc: &doc,
            view: self.view,
            overlay: &overlay,
            scale,
            screen,
            cell: self.cell,
            whole_cells: self.whole_cells,
        };
        self.tiles.frame(&frame, &mut self.renderer, &mut bytes);
        self.ui_layer
            .frame(&ui, &mut self.glyphs, screen, self.cell, self.whole_cells, &mut bytes);
        let drawn = Instant::now();
        if bytes.len() == 8 {
            return Ok(());
        }
        bytes.extend_from_slice(b"\x1b[?2026l");
        out.write_all(&bytes)?;
        out.flush()?;
        if let Some(trace) = &mut self.trace {
            let ms = |a: Instant, b: Instant| b.duration_since(a).as_secs_f32() * 1000.0;
            let done = Instant::now();
            writeln!(trace, "{:.2} {:.2} {}", ms(start, drawn), ms(drawn, done), bytes.len())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;

    fn app() -> App {
        let mut app = App::new(PathBuf::from("x.pliego"), true);
        app.view.zoom = 2.0;
        app.editor.tool = Tool::Hand;
        app
    }

    #[test]
    fn dragging_three_pixels_moves_the_view_three_pixels() {
        let mut app = app();
        app.mouse(MouseEventKind::Down(MouseButton::Left), 100, 100, KeyModifiers::NONE);
        assert!(app.mouse(MouseEventKind::Drag(MouseButton::Left), 103, 101, KeyModifiers::NONE));
        assert_eq!((app.view.x, app.view.y), (-1.5, -0.5));
    }

    fn press(app: &mut App, code: KeyCode) -> Option<bool> {
        app.key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    #[test]
    fn at_writes_a_request_for_the_agent_and_q_does_not_quit_meanwhile() {
        let mut app = app();
        app.path = PathBuf::from("/tmp/auth.pliego");
        app.agent = Some(Host::None);
        assert_eq!(press(&mut app, KeyCode::Char('@')), Some(true));
        for c in "aqui".chars() {
            assert_eq!(press(&mut app, KeyCode::Char(c)), Some(true));
        }
        press(&mut app, KeyCode::Backspace);
        assert_eq!(app.prompt.as_deref(), Some("aqu"));
        assert_eq!(app.request("conecta esto"), "[pliego /tmp/auth.pliego] conecta esto");
        app.editor.selected = vec!["api".into(), "db".into()];
        assert_eq!(
            app.request("join"),
            "[pliego /tmp/auth.pliego · selection: api, db] join"
        );
        assert_eq!(press(&mut app, KeyCode::Esc), Some(true));
        assert_eq!(app.prompt, None);
    }

    #[test]
    fn at_without_an_agent_explains_how_to_get_one() {
        let mut app = app();
        press(&mut app, KeyCode::Char('@'));
        assert_eq!(app.prompt, None);
        assert!(app.notice.as_deref().unwrap_or("").contains("pliego open"));
    }

    #[test]
    fn without_pixel_mouse_a_cell_is_the_unit() {
        let mut app = App::new(PathBuf::from("x.pliego"), false);
        app.editor.tool = Tool::Hand;
        app.mouse(MouseEventKind::Down(MouseButton::Left), 10, 10, KeyModifiers::NONE);
        app.mouse(MouseEventKind::Drag(MouseButton::Left), 11, 10, KeyModifiers::NONE);
        assert_eq!(app.view.x, -8.0);
    }

    #[test]
    fn drawing_a_box_saves_it_without_losing_what_the_agent_wrote() {
        let dir = std::env::temp_dir().join(format!("pliego-app-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.pliego");
        std::fs::write(&path, "pliego 1\nbox a 0 0 100 50\n").unwrap();
        let mut app = App::new(path.clone(), true);
        app.size = (100, 40);
        app.follow = false;
        app.reload();
        assert!(!app.reload(), "el mismo texto no vuelve a dibujar");
        // El agente agrega una caja y el aviso del archivo aún no llegó.
        std::fs::write(&path, "pliego 1\nbox a 0 0 100 50\nbox agente 0 200 10 10\n").unwrap();
        app.editor.tool = Tool::Box;
        app.mouse(MouseEventKind::Down(MouseButton::Left), 300, 20, KeyModifiers::NONE);
        app.mouse(MouseEventKind::Drag(MouseButton::Left), 400, 120, KeyModifiers::NONE);
        app.mouse(MouseEventKind::Up(MouseButton::Left), 400, 120, KeyModifiers::NONE);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("box agente"), "{text}");
        assert!(text.contains("box box1 300 20 100 100"), "{text}");
        assert!(app.doc.items.iter().any(|i| i.id == "agente"));
        assert!(!app.reload(), "el aviso de la propia escritura no recarga");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_broken_file_keeps_the_change_pending_until_it_is_fixed() {
        let dir = std::env::temp_dir().join(format!("pliego-pending-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.pliego");
        std::fs::write(&path, "pliego 1\nbox a 0 0 100 50\n").unwrap();
        let mut app = App::new(path.clone(), true);
        app.size = (100, 40);
        app.reload();
        std::fs::write(&path, "pliego 1\nbox roto\n").unwrap();
        app.editor.selected = vec!["a".into()];
        app.key(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "pliego 1\nbox roto\n");
        assert!(app.error.is_some());
        std::fs::write(&path, "pliego 1\nbox a 0 0 100 50\nbox b 0 100 10 10\n").unwrap();
        app.reload();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "pliego 1\nbox b 0 100 10 10\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pliego-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("t.pliego")
    }

    #[test]
    fn the_board_frames_itself_while_the_agent_draws_until_the_user_takes_over() {
        use MouseEventKind::{Down, ScrollDown};
        let path = scratch("follow");
        let agent = |n: usize| {
            let boxes: String = (0..n).map(|k| format!("box b{k} {} 0 100 50\n", k * 1000)).collect();
            std::fs::write(&path, format!("pliego 1\n{boxes}")).unwrap();
        };
        type Take = (&'static str, fn(&mut App));
        let takes: [Take; 4] = [
            ("rueda", |a| {
                a.mouse(ScrollDown, 10, 10, KeyModifiers::NONE);
            }),
            ("zoom", |a| {
                a.key(KeyEvent::new(KeyCode::Char('+'), KeyModifiers::NONE));
            }),
            ("flechas", |a| {
                a.key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
            }),
            ("clic", |a| {
                a.mouse(Down(MouseButton::Left), 300, 300, KeyModifiers::NONE);
            }),
        ];
        for (name, take_over) in takes {
            agent(0);
            let mut app = App::new(path.clone(), true);
            app.size = (100, 40);
            app.reload();
            app.fit();
            for n in [1, 3] {
                agent(n);
                app.reload();
                let shown = (app.view.x, app.view.y, app.view.zoom);
                app.fit();
                assert_eq!(
                    shown,
                    (app.view.x, app.view.y, app.view.zoom),
                    "{n} cajas se ven enteras"
                );
            }
            take_over(&mut app);
            let mine = (app.view.x, app.view.y, app.view.zoom);
            agent(5);
            app.reload();
            assert_eq!(app.doc.items.len(), 5);
            assert_eq!(
                mine,
                (app.view.x, app.view.y, app.view.zoom),
                "{name}: la vista es del usuario"
            );
        }
    }

    #[test]
    fn a_new_text_being_typed_survives_a_reload() {
        let path = scratch("typing");
        std::fs::write(&path, "pliego 1\nbox a 0 0 100 50\n").unwrap();
        let mut app = App::new(path.clone(), true);
        app.size = (100, 40);
        app.reload();
        app.editor.tool = Tool::Text;
        app.mouse(MouseEventKind::Down(MouseButton::Left), 300, 300, KeyModifiers::NONE);
        app.mouse(MouseEventKind::Up(MouseButton::Left), 300, 300, KeyModifiers::NONE);
        app.key(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE));
        std::fs::write(&path, "pliego 1\nbox a 0 0 100 50\nbox agente 0 200 10 10\n").unwrap();
        app.reload();
        app.key(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));
        app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"hi\""), "{text}");
        assert!(text.contains("box agente"), "{text}");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn q_with_unsaved_changes_asks_once_before_quitting() {
        let path = scratch("quit");
        std::fs::write(&path, "pliego 1\nbox a 0 0 100 50\n").unwrap();
        let mut app = App::new(path.clone(), true);
        app.size = (100, 40);
        app.reload();
        std::fs::write(&path, "pliego 1\nbox roto\n").unwrap();
        app.editor.selected = vec!["a".into()];
        app.key(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE));
        assert_eq!(press(&mut app, KeyCode::Char('q')), Some(true));
        assert!(app.notice.as_deref().unwrap_or("").contains("unsaved"));
        assert_eq!(press(&mut app, KeyCode::Char('q')), None);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_change_the_writer_refuses_does_not_block_later_saves() {
        let path = scratch("refused");
        std::fs::write(&path, "pliego 1\nbox a 0 0 100 50\n").unwrap();
        let mut app = App::new(path.clone(), true);
        app.size = (100, 40);
        app.reload();
        // Un texto sin etiqueta no se puede escribir.
        let mut bad = app.doc.items[0].clone();
        bad.id = "t".into();
        bad.shape = Shape::Text { x: 0.0, y: 0.0 };
        bad.label = None;
        app.save(Some(Change {
            put: vec![bad],
            ..Default::default()
        }));
        assert!(app.error.is_some());
        app.editor.selected = vec!["a".into()];
        app.key(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "pliego 1\n");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn number_keys_pick_tools_like_excalidraw() {
        let mut app = app();
        for (key, tool) in [
            ('1', Tool::Select),
            ('2', Tool::Box),
            ('3', Tool::Diamond),
            ('4', Tool::Ellipse),
            ('5', Tool::Arrow),
            ('6', Tool::Line),
            ('7', Tool::Pen),
            ('8', Tool::Text),
            ('9', Tool::Note),
            ('0', Tool::Eraser),
            ('h', Tool::Hand),
        ] {
            press(&mut app, KeyCode::Char(key));
            assert_eq!(app.editor.tool, tool, "tecla {key}");
        }
        let zoom = app.view.zoom;
        press(&mut app, KeyCode::Char('0'));
        assert_eq!(app.view.zoom, zoom, "0 ya no cambia el zoom");
        press(&mut app, KeyCode::Char('r'));
        assert_eq!(app.editor.tool, Tool::Eraser, "las letras ya no cambian de herramienta");
    }

    #[test]
    fn f_and_shift_1_fit_the_whole_board() {
        for key in ['f', '!'] {
            let mut app = app();
            app.doc = parse("pliego 1\nbox a 0 0 100 50\n").unwrap();
            app.view = View {
                x: 5000.0,
                y: 5000.0,
                zoom: 1.0,
            };
            press(&mut app, KeyCode::Char(key));
            assert!(app.view.x < 100.0, "tecla {key}");
        }
    }

    #[test]
    fn cmd_works_like_ctrl_on_a_mac() {
        let mut app = app();
        app.editor.mac = true;
        app.doc = parse("pliego 1\nbox a 0 0 100 50\n").unwrap();
        app.key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::SUPER));
        assert_eq!(app.editor.selected, vec!["a".to_string()]);
        let zoom = app.view.zoom;
        app.key(KeyEvent::new(KeyCode::Char('0'), KeyModifiers::SUPER));
        assert_eq!(app.view.zoom, 1.0);
        assert_ne!(zoom, 1.0);
        assert_eq!(app.editor.tool, Tool::Hand, "⌘0 es zoom, no borrador");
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

    #[test]
    fn a_frame_offers_no_move_text() {
        let mut app = app();
        app.size = (100, 40);
        app.view = View {
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        };
        app.doc = parse("pliego 1\nframe f \"Backend\" 0 0 400 300\n").unwrap();
        app.mouse(MouseEventKind::Down(MouseButton::Right), 1, 150, KeyModifiers::NONE);
        let items = app.context.as_ref().map(|c| c.items.clone()).unwrap_or_default();
        assert!(!items.is_empty(), "se abre el menú");
        assert!(!items.contains(&Command::MoveLabel), "{items:?}");
    }

    #[test]
    fn on_linux_super_does_nothing_and_ctrl_is_the_main_key() {
        let mut app = app();
        app.editor.mac = false;
        app.doc = parse("pliego 1\nbox a 0 0 100 50\n").unwrap();
        app.key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::SUPER));
        assert!(app.editor.selected.is_empty(), "Super+A no selecciona en Linux");
        app.key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL));
        assert_eq!(app.editor.selected, vec!["a".to_string()]);
    }

    #[test]
    fn option_wheel_zooms_on_mac_and_pans_elsewhere() {
        let mut app = app();
        app.editor.mac = true;
        let zoom = app.view.zoom;
        app.mouse(MouseEventKind::ScrollUp, 100, 100, KeyModifiers::ALT);
        assert!(app.view.zoom > zoom, "⌥+rueda hace zoom en Mac");
        app.mouse(MouseEventKind::ScrollUp, 100, 100, KeyModifiers::CONTROL);
        assert!(app.view.zoom > zoom * 1.06, "Ctrl+rueda también");
        let mut app = super::tests::app();
        app.editor.mac = false;
        let (zoom, y) = (app.view.zoom, app.view.y);
        app.mouse(MouseEventKind::ScrollUp, 100, 100, KeyModifiers::ALT);
        assert_eq!(app.view.zoom, zoom, "Alt+rueda no hace zoom en Linux");
        assert_ne!(app.view.y, y, "mueve el tablero");
        app.mouse(MouseEventKind::ScrollUp, 100, 100, KeyModifiers::CONTROL);
        assert!(app.view.zoom > zoom);
    }

    #[test]
    fn a_request_that_could_not_be_sent_stays_to_retry() {
        let mut app = app();
        // `cmux` no está en el PATH de las pruebas: el envío falla.
        app.agent = Some(Host::Cmux("nadie".into()));
        press(&mut app, KeyCode::Char('@'));
        for c in "hola".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.prompt.as_deref(), Some("hola"));
        assert!(app.notice.as_deref().unwrap_or("").contains("cmux"));
    }

    #[test]
    fn the_prompt_shows_where_you_type() {
        let mut app = app();
        app.agent = Some(Host::None);
        press(&mut app, KeyCode::Char('@'));
        for c in "hola".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        assert_eq!(app.ui_state().prompt.as_deref(), Some("hola"));
    }

    fn click(app: &mut App, x: u16, y: u16) -> bool {
        let a = app.mouse(MouseEventKind::Down(MouseButton::Left), x, y, KeyModifiers::NONE);
        app.mouse(MouseEventKind::Up(MouseButton::Left), x, y, KeyModifiers::NONE) | a
    }

    #[test]
    fn the_menu_opens_and_fit_all_fits() {
        let mut app = App::new(PathBuf::from("x.pliego"), true);
        app.size = (150, 50);
        app.cell = (8.0, 17.0);
        app.doc = parse("pliego 1\nbox a 0 0 100 50\n").unwrap();
        app.view = View {
            x: 9000.0,
            y: 9000.0,
            zoom: 1.0,
        };
        click(&mut app, 30, 30);
        assert!(app.ui_state().menu, "el botón ☰ abre el menú");
        let fit = (0..1200u16)
            .step_by(4)
            .flat_map(|y| (0..300u16).step_by(4).map(move |x| (x, y)))
            .find(|&(x, y)| ui::hit(&app.ui_state(), x as f32, y as f32) == Some(UiAction::Run(Command::Fit)))
            .expect("«Fit all» está en el menú");
        click(&mut app, fit.0, fit.1);
        assert!(app.view.x < 100.0, "encajó el tablero");
        assert!(!app.ui_state().menu, "el menú se cierra al elegir");
    }

    #[test]
    fn a_notice_goes_away_by_itself_and_an_error_stays() {
        let mut app = app();
        app.notify("copied as PNG");
        assert_eq!(app.ui_state().toast.map(|t| t.text), Some("copied as PNG".into()));
        let at = app.deadline().expect("hay que despertar para quitarlo");
        assert!(!app.expire(at - std::time::Duration::from_millis(1)));
        assert!(app.expire(at));
        assert!(app.ui_state().toast.is_none());
        assert!(app.deadline().is_none(), "sin aviso no se despierta: CPU 0 en reposo");
        app.error = Some("not saved: error on line 3".into());
        let toast = app.ui_state().toast.unwrap();
        assert!(toast.error && toast.text.contains("line 3"));
        assert!(app.deadline().is_none());
    }

    #[test]
    fn right_click_on_a_shape_offers_its_actions() {
        let mut app = app();
        app.editor.tool = Tool::Select;
        app.doc = parse("pliego 1\nbox a \"API\" 0 0 100 50\n").unwrap();
        app.view = View {
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        };
        app.mouse(MouseEventKind::Down(MouseButton::Right), 50, 25, KeyModifiers::NONE);
        let context = app.ui_state().context.expect("se abre el menú");
        assert_eq!(context.items[0], Command::MoveLabel);
        assert!(context.items.contains(&Command::CopySvg));
        assert_eq!(app.editor.selected, vec!["a".to_string()]);
        press(&mut app, KeyCode::Esc);
        assert!(app.ui_state().context.is_none());
    }

    #[test]
    fn quit_and_delete_from_a_menu_work_while_typing() {
        let path = scratch("menu-quit");
        std::fs::write(&path, "pliego 1\nbox a \"API\" 0 0 100 50\n").unwrap();
        let mut app = App::new(path.clone(), true);
        app.size = (100, 40);
        app.reload();
        app.editor.selected = vec!["a".into()];
        app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.editor.editing.is_some());
        app.run(Command::Delete);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "pliego 1\n");
        app.run(Command::Quit);
        assert!(app.wants_quit);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn the_unsaved_warning_does_not_vanish_with_an_old_timer() {
        let path = scratch("warn");
        std::fs::write(&path, "pliego 1\nbox a 0 0 100 50\n").unwrap();
        let mut app = App::new(path.clone(), true);
        app.size = (100, 40);
        app.reload();
        app.notify("exportado");
        press(&mut app, KeyCode::Char('+'));
        std::fs::write(&path, "pliego 1\nbox roto\n").unwrap();
        app.editor.selected = vec!["a".into()];
        app.key(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE));
        press(&mut app, KeyCode::Char('q'));
        assert!(
            !app.expire(Instant::now() + std::time::Duration::from_secs(60)),
            "el aviso de salir no se va solo"
        );
        assert!(app.notice.as_deref().unwrap_or("").contains("unsaved"));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_refused_change_does_not_drop_the_good_ones_waiting() {
        let path = scratch("partial");
        std::fs::write(&path, "pliego 1\nbox a 0 0 100 50\n").unwrap();
        let mut app = App::new(path.clone(), true);
        app.size = (100, 40);
        app.reload();
        std::fs::write(&path, "pliego 1\nbox a 0 0 100 50\nbox roto\n").unwrap();
        app.editor.selected = vec!["a".into()];
        app.key(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE));
        let mut bad = app
            .doc
            .items
            .first()
            .cloned()
            .unwrap_or_else(|| parse("pliego 1\nbox t 0 0 1 1\n").unwrap().items[0].clone());
        bad.id = "t".into();
        bad.shape = Shape::Text { x: 0.0, y: 0.0 };
        bad.label = None;
        app.pending.push(Change {
            put: vec![bad],
            ..Default::default()
        });
        std::fs::write(&path, "pliego 1\nbox a 0 0 100 50\nbox b 0 100 10 10\n").unwrap();
        app.reload();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "pliego 1\nbox b 0 100 10 10\n",
            "el borrado de a se guardó"
        );
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn what_the_agent_wrote_shows_up_after_a_save_while_busy() {
        let path = scratch("busy");
        std::fs::write(&path, "pliego 1\nbox a \"API\" 0 0 100 50\n").unwrap();
        let mut app = App::new(path.clone(), true);
        app.size = (100, 40);
        app.reload();
        app.editor.tool = Tool::Select;
        app.editor.selected = vec!["a".into()];
        app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        app.key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        std::fs::write(&path, "pliego 1\nbox a \"API\" 0 0 100 50\nbox z 0 200 10 10\n").unwrap();
        // Clic en vacío: termina de escribir (guarda) y empieza un recuadro de selección.
        app.mouse(MouseEventKind::Down(MouseButton::Left), 700, 500, KeyModifiers::NONE);
        app.mouse(MouseEventKind::Up(MouseButton::Left), 700, 500, KeyModifiers::NONE);
        app.reload();
        assert!(app.doc.items.iter().any(|i| i.id == "z"), "z se ve");
        assert!(std::fs::read_to_string(&path).unwrap().contains("APIx"));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
