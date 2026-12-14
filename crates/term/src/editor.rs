//! Herramientas del editor: crear, seleccionar, mover, cambiar tamaño, borrar y escribir.
//!
//! Trabaja en coordenadas del mundo. Mientras dura un gesto cambia el tablero en memoria
//! para que se vea al instante; al soltar devuelve un `Change` que la app guarda en el archivo.

use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pliego_core::{Change, Doc, End, Item, Shape, apply};
use pliego_render::{extent, hit};

use crate::ui::Tool;

/// Qué pasó después de un evento.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Nothing,
    Redraw,
    /// Algo cambió para siempre: hay que guardarlo.
    Commit(Change),
}

enum Gesture {
    Move { from: (f32, f32), ids: Vec<String> },
    Marquee { from: (f32, f32), to: (f32, f32) },
}

pub struct Editor {
    pub tool: Tool,
    pub selected: Vec<String>,
    gesture: Option<(Gesture, Doc)>,
    undo: Vec<Change>,
    redo: Vec<Change>,
    /// Atajos de macOS (⌘, ⌥ + rueda) o de Linux y Windows (Ctrl).
    pub mac: bool,
}

const HISTORY: usize = 100;

impl Default for Editor {
    fn default() -> Self {
        Editor {
            tool: Tool::Select,
            selected: Vec::new(),
            gesture: None,
            undo: Vec::new(),
            redo: Vec::new(),
            mac: cfg!(target_os = "macos"),
        }
    }
}

impl Editor {
    /// Si hay un gesto en curso, el tablero en memoria tiene cambios sin guardar.
    pub fn busy(&self) -> bool {
        self.gesture.is_some()
    }

    /// Recuadro de selección en curso, en el mundo.
    pub fn marquee(&self) -> Option<(f32, f32, f32, f32)> {
        match &self.gesture {
            Some((Gesture::Marquee { from, to }, _)) => Some(rect(*from, *to)),
            _ => None,
        }
    }

    pub fn down(&mut self, doc: &mut Doc, x: f32, y: f32, tol: f32, shift: bool, _now: Instant) -> Outcome {
        let mut out = Outcome::Nothing;
        let start = doc.clone();
        let under = hit(doc, x, y, tol).map(|i| doc.items[i].id.clone());
        let gesture = match self.tool {
            Tool::Select => {
                if let Some(id) = under {
                    if shift {
                        toggle(&mut self.selected, &id);
                    } else if !self.selected.contains(&id) {
                        self.selected = vec![id];
                    }
                    let ids = self.selected.clone();
                    Gesture::Move { from: (x, y), ids }
                } else {
                    if !shift {
                        self.selected.clear();
                    }
                    Gesture::Marquee {
                        from: (x, y),
                        to: (x, y),
                    }
                }
            }
        };
        self.gesture = Some((gesture, start));
        out = merge(out, Outcome::Redraw);
        out
    }

    pub fn drag(&mut self, doc: &mut Doc, x: f32, y: f32, _tol: f32) -> Outcome {
        let Some((gesture, start)) = &mut self.gesture else {
            return Outcome::Nothing;
        };
        match gesture {
            Gesture::Move { from, ids } => {
                let (dx, dy) = (x - from.0, y - from.1);
                for id in ids.iter() {
                    // Solo cambia la forma: lo que el agente cambió mientras tanto (texto, estilo) se queda.
                    if let (Some(orig), Some(now)) = (find(start, id), doc.items.iter_mut().find(|i| &i.id == id)) {
                        now.shape = translated(orig, dx, dy).shape;
                    }
                }
            }
            Gesture::Marquee { to, .. } => *to = (x, y),
        }
        Outcome::Redraw
    }

    pub fn up(&mut self, doc: &mut Doc) -> Outcome {
        let Some((gesture, start)) = self.gesture.take() else {
            return Outcome::Nothing;
        };
        let touched: Vec<String> = match gesture {
            Gesture::Move { ids, .. } => ids,
            Gesture::Marquee { from, to } => {
                let area = rect(from, to);
                for item in &doc.items {
                    if extent(doc, item).is_some_and(|e| contains(area, e)) && !self.selected.contains(&item.id) {
                        self.selected.push(item.id.clone());
                    }
                }
                return Outcome::Redraw;
            }
        };
        for item in doc.items.iter_mut().filter(|i| touched.contains(&i.id)) {
            round(item);
        }
        let change = diff(&start, doc, &touched);
        if change.is_empty() || change == diff(&start, &start, &touched) {
            return Outcome::Redraw;
        }
        let mut before = start;
        self.push_undo(apply(&mut before, &change));
        Outcome::Commit(change)
    }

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
            KeyCode::Esc => {
                self.tool = Tool::Select;
                self.selected.clear();
                Outcome::Redraw
            }
            KeyCode::Char(c) if !ctrl => {
                self.tool = tool_for(c)?;
                Outcome::Redraw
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

fn merge(a: Outcome, b: Outcome) -> Outcome {
    match a {
        Outcome::Nothing => b,
        other => other,
    }
}

fn find<'a>(doc: &'a Doc, id: &str) -> Option<&'a Item> {
    doc.items.iter().find(|i| i.id == id)
}

fn toggle(list: &mut Vec<String>, id: &str) {
    match list.iter().position(|s| s == id) {
        Some(at) => {
            list.remove(at);
        }
        None => list.push(id.to_string()),
    }
}

fn translated(item: &Item, dx: f32, dy: f32) -> Item {
    let mut item = item.clone();
    match &mut item.shape {
        Shape::Rect { x, y, .. } | Shape::Text { x, y } => {
            *x += dx;
            *y += dy;
        }
        Shape::Path { points, .. } => points.iter_mut().for_each(|p| *p = (p.0 + dx, p.1 + dy)),
        Shape::Arrow { from, to } => {
            for end in [from, to] {
                if let End::Point(x, y) = end {
                    (*x, *y) = (*x + dx, *y + dy);
                }
            }
        }
    }
    item
}

/// Coordenadas enteras al guardar: el archivo queda corto y legible para el agente.
fn round(item: &mut Item) {
    match &mut item.shape {
        Shape::Rect { x, y, w, h, .. } => {
            [x, y, w, h].into_iter().for_each(|v| *v = v.round());
            // Con 2 decimales, que es lo que guarda el formato.
            let cent = |v: f32| (v * 100.0).round() / 100.0;
            item.look.align = pliego_core::Align {
                x: cent(item.look.align.x),
                y: cent(item.look.align.y),
            };
        }
        Shape::Text { x, y } => [x, y].into_iter().for_each(|v| *v = v.round()),
        Shape::Path { points, .. } => points.iter_mut().for_each(|p| *p = (p.0.round(), p.1.round())),
        Shape::Arrow { from, to } => {
            for end in [from, to] {
                if let End::Point(x, y) = end {
                    (*x, *y) = (x.round(), y.round());
                }
            }
        }
    }
}

fn rect(a: (f32, f32), b: (f32, f32)) -> (f32, f32, f32, f32) {
    (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
}

fn contains(outer: (f32, f32, f32, f32), inner: (f32, f32, f32, f32)) -> bool {
    inner.0 >= outer.0 && inner.1 >= outer.1 && inner.2 <= outer.2 && inner.3 <= outer.3
}

/// El cambio que lleva `ids` de como estaban en `before` a como están en `after`.
fn diff(before: &Doc, after: &Doc, ids: &[String]) -> Change {
    let mut change = Change::default();
    for id in ids {
        match (find(before, id), find(after, id)) {
            (Some(b), Some(a)) if a == b => {}
            (Some(_), Some(a)) => change.put.push(a.clone()),
            (None, Some(a)) => change.insert.push((usize::MAX, a.clone())),
            (Some(_), None) => change.remove.push(id.clone()),
            (None, None) => {}
        }
    }
    change
}

/// Herramienta de cada tecla, con los números de Excalidraw. El marco solo se elige en la barra.
fn tool_for(c: char) -> Option<Tool> {
    Some(match c {
        '1' => Tool::Select,
        _ => return None,
    })
}

/// Cmd en macOS o Ctrl: los dos sirven para los atajos.
/// La tecla de los atajos: ⌘ en macOS (y Ctrl, porque la terminal se queda con algunos ⌘);
/// solo Ctrl en Linux y Windows, donde Super es del sistema.
pub fn primary(mods: KeyModifiers, mac: bool) -> bool {
    mods.contains(KeyModifiers::CONTROL) || (mac && mods.contains(KeyModifiers::SUPER))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pliego_core::{parse, write};

    const BOARD: &str = "pliego 1\nbox a 0 0 100 50\nbox b 300 0 100 50\narrow a1 a -> b\n";

    fn t0() -> Instant {
        Instant::now()
    }

    fn drag(ed: &mut Editor, doc: &mut Doc, from: (f32, f32), to: (f32, f32)) -> Outcome {
        let now = t0();
        ed.down(doc, from.0, from.1, 4.0, false, now);
        ed.drag(doc, (from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0, 4.0);
        ed.drag(doc, to.0, to.1, 4.0);
        ed.up(doc)
    }

    #[test]
    fn a_board_reloaded_during_a_drag_keeps_the_new_items() {
        let mut doc = parse(BOARD).unwrap();
        let mut ed = Editor::default();
        ed.down(&mut doc, 50.0, 25.0, 4.0, false, t0());
        ed.drag(&mut doc, 55.0, 25.0, 4.0);
        // El agente escribe el archivo a mitad del arrastre y el tablero se recarga.
        doc = parse(&format!("{BOARD}box z 0 300 10 10\n")).unwrap();
        ed.drag(&mut doc, 60.0, 25.0, 4.0);
        let Outcome::Commit(change) = ed.up(&mut doc) else {
            panic!("debía guardar")
        };
        assert!(doc.items.iter().any(|i| i.id == "z"));
        assert_eq!(change.remove, Vec::<String>::new());
        assert_eq!(change.put.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["a"]);
    }

    #[test]
    fn a_marquee_selects_what_is_fully_inside() {
        let mut doc = parse(BOARD).unwrap();
        let mut ed = Editor::default();
        drag(&mut ed, &mut doc, (-10.0, -10.0), (120.0, 70.0));
        assert_eq!(ed.selected, ["a"]);
    }

    #[test]
    fn dragging_keeps_what_the_agent_changed_on_the_same_shape() {
        let mut doc = parse(BOARD).unwrap();
        let mut ed = Editor::default();
        ed.down(&mut doc, 50.0, 25.0, 4.0, false, t0());
        ed.drag(&mut doc, 55.0, 25.0, 4.0);
        doc = parse(&BOARD.replace("box a 0 0", "box a \"API v2\" 0 0")).unwrap();
        ed.drag(&mut doc, 60.0, 25.0, 4.0);
        let Outcome::Commit(change) = ed.up(&mut doc) else {
            panic!("debía guardar")
        };
        assert_eq!(change.put[0].label.as_deref(), Some("API v2"));
        assert!(write(&doc).unwrap().contains("box a \"API v2\" 10 0 100 50"));
    }
}
