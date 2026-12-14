//! Herramientas del editor: crear, seleccionar, mover, cambiar tamaño, borrar y escribir.
//!
//! Trabaja en coordenadas del mundo. Mientras dura un gesto cambia el tablero en memoria
//! para que se vea al instante; al soltar devuelve un `Change` que la app guarda en el archivo.

use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use pliego_core::{Change, Doc, End, Item, Look, PathKind, RectKind, Shape, apply};
use pliego_render::{extent, hit, hit_except, label_align, label_box};

use crate::ui::{Panel, Tool, UiAction};

/// Qué pasó después de un evento.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Nothing,
    Redraw,
    /// Algo cambió para siempre: hay que guardarlo.
    Commit(Change),
}

/// Etiqueta que se está escribiendo.
#[derive(Debug, Clone, PartialEq)]
pub struct Editing {
    pub id: String,
    before: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

enum Gesture {
    Move {
        from: (f32, f32),
        ids: Vec<String>,
    },
    Resize {
        id: String,
        corner: Corner,
    },
    Create {
        id: String,
        from: (f32, f32),
    },
    Marquee {
        from: (f32, f32),
        to: (f32, f32),
    },
    Erase,
    /// `grab` es dónde, dentro del recuadro del texto, está el puntero: el texto no salta al cursor.
    Label {
        id: String,
        grab: (f32, f32),
    },
}

pub struct Editor {
    pub tool: Tool,
    pub selected: Vec<String>,
    /// Estilo para lo próximo que se dibuje.
    pub look: Look,
    pub editing: Option<Editing>,
    pub hover: Option<String>,
    /// «Mover texto»: el próximo arrastre lleva la etiqueta de esta figura.
    pub label_mode: Option<String>,
    gesture: Option<(Gesture, Doc)>,
    undo: Vec<Change>,
    redo: Vec<Change>,
    last_down: Option<(Instant, f32, f32)>,
    /// Atajos de macOS (⌘, ⌥ + rueda) o de Linux y Windows (Ctrl).
    pub mac: bool,
}

const HISTORY: usize = 100;
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

impl Default for Editor {
    fn default() -> Self {
        Editor {
            tool: Tool::Select,
            selected: Vec::new(),
            look: Look::default(),
            editing: None,
            hover: None,
            label_mode: None,
            gesture: None,
            undo: Vec::new(),
            redo: Vec::new(),
            last_down: None,
            mac: cfg!(target_os = "macos"),
        }
    }
}

impl Editor {
    /// Si hay un gesto en curso, el tablero en memoria tiene cambios sin guardar.
    pub fn busy(&self) -> bool {
        self.gesture.is_some() || self.editing.is_some()
    }

    /// Elementos que existen solo en memoria mientras se dibujan o se escriben.
    pub fn in_progress(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.editing.iter().map(|e| e.id.clone()).collect();
        if let Some((Gesture::Create { id, .. }, _)) = &self.gesture {
            ids.push(id.clone());
        }
        ids
    }

    /// Recuadro de selección en curso, en el mundo.
    pub fn marquee(&self) -> Option<(f32, f32, f32, f32)> {
        match &self.gesture {
            Some((Gesture::Marquee { from, to }, _)) => Some(rect(*from, *to)),
            _ => None,
        }
    }

    /// Esquinas con asa: solo con una forma seleccionada.
    pub fn handles(&self, doc: &Doc) -> Vec<(f32, f32)> {
        let [id] = self.selected.as_slice() else {
            return Vec::new();
        };
        match doc.items.iter().find(|i| &i.id == id) {
            Some(
                item @ Item {
                    shape: Shape::Rect { .. },
                    ..
                },
            ) => {
                let Some((x0, y0, x1, y1)) = extent(doc, item) else {
                    return Vec::new();
                };
                vec![(x0, y0), (x1, y0), (x0, y1), (x1, y1)]
            }
            _ => Vec::new(),
        }
    }

    pub fn down(&mut self, doc: &mut Doc, x: f32, y: f32, tol: f32, shift: bool, now: Instant) -> Outcome {
        let mut out = self.finish_editing(doc);
        let double = self
            .last_down
            .is_some_and(|(t, lx, ly)| now.duration_since(t) < DOUBLE_CLICK && (lx - x).hypot(ly - y) <= tol);
        self.last_down = Some((now, x, y));
        let start = doc.clone();
        if let Some(id) = self.label_mode.take()
            && find(doc, &id).is_some_and(|i| matches!(i.shape, Shape::Rect { .. }))
        {
            // Sin el puntero sobre el texto, este se centra en él.
            let grab = grab_in_label(doc, &id, x, y)
                .or_else(|| {
                    find(doc, &id)
                        .and_then(label_box)
                        .map(|b| ((b.2 - b.0) / 2.0, (b.3 - b.1) / 2.0))
                })
                .unwrap_or_default();
            set_align(doc, &id, x, y, grab);
            self.gesture = Some((Gesture::Label { id, grab }, start));
            return merge(out, Outcome::Redraw);
        }
        let under = hit(doc, x, y, tol).map(|i| doc.items[i].id.clone());
        let gesture = match self.tool {
            Tool::Hand => return out,
            Tool::Select => {
                if double && let Some(id) = &under {
                    self.selected = vec![id.clone()];
                    self.start_editing(doc, id);
                    return merge(out, Outcome::Redraw);
                }
                if let Some(corner) = self.corner_at(doc, x, y, tol) {
                    let id = self.selected[0].clone();
                    Gesture::Resize { id, corner }
                } else if let Some((id, grab)) = self.label_under(doc, x, y) {
                    Gesture::Label { id, grab }
                } else if let Some(id) = under {
                    if shift {
                        toggle(&mut self.selected, &id);
                    } else if !self.selected.contains(&id) {
                        self.selected = vec![id];
                    }
                    let ids = with_frame_contents(doc, &self.selected);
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
            Tool::Eraser => {
                erase_at(doc, x, y, tol);
                Gesture::Erase
            }
            tool => {
                let item = self.new_item(doc, tool, x, y, under.as_deref());
                let id = item.id.clone();
                doc.items.push(item);
                // Mientras se dibuja no hay recuadro de selección.
                self.selected.clear();
                if tool == Tool::Text {
                    self.selected = vec![id.clone()];
                    self.start_editing(doc, &id);
                    self.tool = Tool::Select;
                    self.editing.as_mut().expect("recién creada").before = None;
                    return merge(out, Outcome::Redraw);
                }
                Gesture::Create { id, from: (x, y) }
            }
        };
        self.gesture = Some((gesture, start));
        out = merge(out, Outcome::Redraw);
        out
    }

    pub fn drag(&mut self, doc: &mut Doc, x: f32, y: f32, tol: f32) -> Outcome {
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
            Gesture::Resize { id, corner } => {
                let (Some(orig), Some(now)) = (find(start, id), doc.items.iter_mut().find(|i| &i.id == id)) else {
                    return Outcome::Nothing;
                };
                if let Shape::Rect { x: ox, y: oy, w, h, .. } = orig.shape {
                    let fixed = match corner {
                        Corner::TopLeft => (ox + w, oy + h),
                        Corner::TopRight => (ox, oy + h),
                        Corner::BottomLeft => (ox + w, oy),
                        Corner::BottomRight => (ox, oy),
                    };
                    set_rect(now, rect(fixed, (x, y)));
                }
            }
            Gesture::Label { id, grab } => {
                let (id, grab) = (id.clone(), *grab);
                set_align(doc, &id, x, y, grab);
            }
            Gesture::Create { id, from } => {
                let from = *from;
                let target = hit_except(doc, x, y, tol, id)
                    .map(|i| doc.items[i].id.clone())
                    .filter(|t| !matches!(find(doc, t).map(|i| &i.shape), Some(Shape::Arrow { .. })));
                let Some(item) = doc.items.iter_mut().find(|i| &i.id == id) else {
                    return Outcome::Nothing;
                };
                match &mut item.shape {
                    Shape::Rect { .. } => set_rect(item, rect(from, (x, y))),
                    Shape::Arrow { to, .. } => *to = target.map_or(End::Point(x, y), End::Item),
                    Shape::Path {
                        kind: PathKind::Line,
                        points,
                    } => points[1] = (x, y),
                    Shape::Path { points, .. } => {
                        if points.last().is_some_and(|p| (p.0 - x).hypot(p.1 - y) >= tol / 3.0) {
                            points.push((x, y));
                        }
                    }
                    Shape::Text { .. } => {}
                }
            }
            Gesture::Marquee { to, .. } => *to = (x, y),
            Gesture::Erase => {
                erase_at(doc, x, y, tol);
            }
        }
        Outcome::Redraw
    }

    pub fn up(&mut self, doc: &mut Doc) -> Outcome {
        let Some((gesture, start)) = self.gesture.take() else {
            return Outcome::Nothing;
        };
        let touched: Vec<String> = match gesture {
            Gesture::Move { ids, .. } => ids,
            Gesture::Resize { id, .. } | Gesture::Label { id, .. } => vec![id],
            Gesture::Create { id, .. } => {
                self.finish_create(doc, &id);
                // El lápiz sigue activo para el próximo trazo, como en Excalidraw.
                if self.tool != Tool::Pen && find(doc, &id).is_some() {
                    self.selected = vec![id.clone()];
                    self.tool = Tool::Select;
                }
                vec![id]
            }
            Gesture::Marquee { from, to } => {
                let area = rect(from, to);
                for item in &doc.items {
                    if extent(doc, item).is_some_and(|e| contains(area, e)) && !self.selected.contains(&item.id) {
                        self.selected.push(item.id.clone());
                    }
                }
                return Outcome::Redraw;
            }
            Gesture::Erase => {
                let gone: Vec<String> = start
                    .items
                    .iter()
                    .filter(|i| find(doc, &i.id).is_none())
                    .map(|i| i.id.clone())
                    .collect();
                // Sin nada borrado no se toca el tablero: puede traer lo que el agente escribió mientras.
                if gone.is_empty() {
                    return Outcome::Redraw;
                }
                // El borrado se rehace como cambio para que las flechas sueltas queden bien.
                *doc = start.clone();
                let change = Change {
                    remove: gone,
                    ..Default::default()
                };
                return self.commit(doc, change);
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

    /// Figura seleccionada (la única) cuyo texto está bajo (x, y), y dónde del texto se agarra.
    fn label_under(&self, doc: &Doc, x: f32, y: f32) -> Option<(String, (f32, f32))> {
        let [id] = self.selected.as_slice() else {
            return None;
        };
        // Un texto que llena la figura no tiene adónde ir: agarrarlo mueve la figura.
        if !pliego_render::label_movable(find(doc, id)?) {
            return None;
        }
        Some((id.clone(), grab_in_label(doc, id, x, y)?))
    }

    /// Marca la figura bajo el mouse; devuelve si cambió.
    pub fn hover(&mut self, doc: &Doc, x: f32, y: f32, tol: f32) -> bool {
        let now = match self.tool {
            Tool::Select | Tool::Eraser => hit(doc, x, y, tol).map(|i| doc.items[i].id.clone()),
            _ => None,
        };
        std::mem::replace(&mut self.hover, now) != self.hover
    }

    /// Teclas del editor. `None` si la tecla no es suya.
    pub fn key(&mut self, doc: &mut Doc, key: KeyEvent) -> Option<Outcome> {
        let ctrl = primary(key.modifiers, self.mac);
        if let Some(editing) = &self.editing {
            let id = editing.id.clone();
            let Some(item) = doc.items.iter_mut().find(|i| i.id == id) else {
                self.editing = None;
                return Some(Outcome::Redraw);
            };
            let label = item.label.get_or_insert_with(String::new);
            match key.code {
                KeyCode::Char(c) if !ctrl => label.push(c),
                KeyCode::Backspace => {
                    label.pop();
                }
                KeyCode::Enter | KeyCode::Esc => return Some(self.finish_editing(doc)),
                _ => return Some(Outcome::Nothing),
            }
            return Some(Outcome::Redraw);
        }
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        Some(match key.code {
            KeyCode::Char('z') if ctrl && shift => self.redo(doc),
            KeyCode::Char('Z') if ctrl => self.redo(doc),
            KeyCode::Char('z') if ctrl => self.undo(doc),
            KeyCode::Char('y') if ctrl => self.redo(doc),
            KeyCode::Char('a') if ctrl => {
                self.selected = doc.items.iter().map(|i| i.id.clone()).collect();
                Outcome::Redraw
            }
            KeyCode::Char('d') if ctrl => self.duplicate(doc),
            KeyCode::Delete | KeyCode::Backspace if !self.selected.is_empty() => {
                let change = Change {
                    remove: std::mem::take(&mut self.selected),
                    ..Default::default()
                };
                self.commit(doc, change)
            }
            KeyCode::Enter if self.selected.len() == 1 => {
                let id = self.selected[0].clone();
                self.start_editing(doc, &id);
                Outcome::Redraw
            }
            KeyCode::Esc => {
                self.tool = Tool::Select;
                self.selected.clear();
                Outcome::Redraw
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down if !self.selected.is_empty() => {
                let step = if shift { 10.0 } else { 1.0 };
                let (dx, dy) = match key.code {
                    KeyCode::Left => (-step, 0.0),
                    KeyCode::Right => (step, 0.0),
                    KeyCode::Up => (0.0, -step),
                    _ => (0.0, step),
                };
                let ids = with_frame_contents(doc, &self.selected);
                let put = ids
                    .iter()
                    .filter_map(|id| find(doc, id))
                    .map(|i| translated(i, dx, dy))
                    .collect();
                self.commit(
                    doc,
                    Change {
                        put,
                        ..Default::default()
                    },
                )
            }
            KeyCode::Char(c) if !ctrl => {
                self.tool = tool_for(c)?;
                Outcome::Redraw
            }
            _ => return None,
        })
    }

    /// Aplica una opción del panel a la selección y al estilo de lo próximo que se dibuje.
    pub fn style(&mut self, doc: &mut Doc, action: UiAction) -> Outcome {
        if let UiAction::Tool(tool) = action {
            self.tool = tool;
            return Outcome::Redraw;
        }
        set_look(&mut self.look, action);
        // Lo que se está escribiendo aún no está en el archivo: cambia en memoria y se guarda al terminar.
        let typing = self.editing.as_ref().map(|e| e.id.clone());
        if let Some(item) = typing
            .as_ref()
            .and_then(|id| doc.items.iter_mut().find(|i| &i.id == id))
        {
            set_look(&mut item.look, action);
        }
        let put: Vec<Item> = self
            .selected
            .iter()
            .filter(|id| Some(*id) != typing.as_ref())
            .filter_map(|id| find(doc, id))
            .map(|item| {
                let mut item = item.clone();
                set_look(&mut item.look, action);
                item
            })
            .collect();
        if put.is_empty() {
            return Outcome::Redraw;
        }
        self.commit(
            doc,
            Change {
                put,
                ..Default::default()
            },
        )
    }

    /// Lo que muestra el panel: el estilo de la primera figura seleccionada o el de la herramienta.
    pub fn panel(&self, doc: &Doc) -> Option<Panel> {
        let chosen: Vec<&Item> = self.selected.iter().filter_map(|id| find(doc, id)).collect();
        if chosen.is_empty() && !self.tool.draws() {
            return None;
        }
        let look = chosen.first().map_or(&self.look, |i| &i.look);
        let arrows = chosen.iter().any(|i| matches!(i.shape, Shape::Arrow { .. })) || self.tool == Tool::Arrow;
        let text = chosen
            .iter()
            .any(|i| i.label.is_some() || matches!(i.shape, Shape::Text { .. }))
            || matches!(self.tool, Tool::Text | Tool::Note);
        Some(Panel {
            color: match look.color {
                pliego_core::Color::Named(p) => p,
                pliego_core::Color::Rgb(_) => pliego_core::Palette::Black,
            },
            fill: look.fill,
            dash: look.dash,
            size: look.size,
            style: look.style.unwrap_or(doc.style),
            font: look.font,
            head: look.head,
            arrows,
            text,
            label: match chosen.as_slice() {
                [item] if item.label.is_some() && matches!(item.shape, Shape::Rect { .. }) => Some((
                    match item.look.text {
                        Some(pliego_core::Color::Named(p)) => Some(p),
                        _ => None,
                    },
                    item.look.align,
                )),
                _ => None,
            },
        })
    }

    pub fn undo(&mut self, doc: &mut Doc) -> Outcome {
        let Some(change) = self.undo.pop() else {
            return Outcome::Nothing;
        };
        self.redo.push(apply(doc, &change));
        self.selected.retain(|id| find(doc, id).is_some());
        Outcome::Commit(change)
    }

    pub fn redo(&mut self, doc: &mut Doc) -> Outcome {
        let Some(change) = self.redo.pop() else {
            return Outcome::Nothing;
        };
        self.undo.push(apply(doc, &change));
        self.selected.retain(|id| find(doc, id).is_some());
        Outcome::Commit(change)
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

    pub fn duplicate(&mut self, doc: &mut Doc) -> Outcome {
        let mut put = Vec::new();
        let mut taken: Vec<String> = Vec::new();
        for id in &self.selected {
            let Some(item) = find(doc, id) else { continue };
            if matches!(
                item.shape,
                Shape::Arrow { from: End::Item(_), .. } | Shape::Arrow { to: End::Item(_), .. }
            ) {
                continue;
            }
            let mut copy = translated(item, 20.0, 20.0);
            copy.id = fresh_id(doc, prefix(&item.shape), &taken);
            taken.push(copy.id.clone());
            put.push((usize::MAX, copy));
        }
        let outcome = self.commit(
            doc,
            Change {
                insert: put,
                ..Default::default()
            },
        );
        self.selected = taken;
        outcome
    }

    fn start_editing(&mut self, doc: &mut Doc, id: &str) {
        let Some(item) = doc.items.iter().find(|i| i.id == id) else {
            return;
        };
        if matches!(item.shape, Shape::Path { .. }) {
            return;
        }
        self.editing = Some(Editing {
            id: id.to_string(),
            before: item.label.clone(),
        });
    }

    /// Termina de escribir una etiqueta: la guarda, o quita un texto que quedó vacío.
    pub fn finish_editing(&mut self, doc: &mut Doc) -> Outcome {
        let Some(editing) = self.editing.take() else {
            return Outcome::Nothing;
        };
        let Some(item) = doc.items.iter_mut().find(|i| i.id == editing.id) else {
            return Outcome::Redraw;
        };
        if item.label.as_deref().is_some_and(|l| l.trim().is_empty()) {
            item.label = None;
        }
        let item = item.clone();
        let mut before = doc.clone();
        // Un texto siempre tiene etiqueta en el archivo: sin etiqueta previa, es nuevo.
        let created = editing.before.is_none() && matches!(item.shape, Shape::Text { .. });
        if let Some(b) = before.items.iter_mut().find(|i| i.id == item.id) {
            b.label = editing.before.clone();
        }
        if matches!(item.shape, Shape::Text { .. }) && item.label.is_none() {
            doc.items.retain(|i| i.id != item.id);
            self.selected.retain(|id| id != &item.id);
            if created {
                return Outcome::Redraw;
            }
            return self.commit_from(before, doc, vec![item.id]);
        }
        if created {
            before.items.retain(|i| i.id != item.id);
        } else if item.label == editing.before {
            return Outcome::Redraw;
        }
        self.commit_from(before, doc, vec![item.id])
    }

    /// Guarda lo que cambió en `ids` entre `before` y `doc`.
    fn commit_from(&mut self, mut before: Doc, doc: &Doc, ids: Vec<String>) -> Outcome {
        let change = diff(&before, doc, &ids);
        if change.is_empty() {
            return Outcome::Redraw;
        }
        self.push_undo(apply(&mut before, &change));
        Outcome::Commit(change)
    }

    /// Al soltar: una forma de un clic toma su tamaño natural; un trazo muy corto se descarta.
    fn finish_create(&mut self, doc: &mut Doc, id: &str) {
        let Some(at) = doc.items.iter().position(|i| i.id == id) else {
            return;
        };
        let item = &mut doc.items[at];
        let tiny = match &mut item.shape {
            Shape::Rect { kind, x, y, w, h } if *w < 8.0 && *h < 8.0 => {
                let (nw, nh) = match kind {
                    RectKind::Note => (200.0, 200.0),
                    RectKind::Frame => (400.0, 300.0),
                    _ => (160.0, 80.0),
                };
                (*x, *y, *w, *h) = (*x - nw / 2.0, *y - nh / 2.0, nw, nh);
                false
            }
            Shape::Path { points, .. } => {
                points.len() < 2
                    || points
                        .windows(2)
                        .map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1))
                        .sum::<f32>()
                        < 4.0
            }
            Shape::Arrow { .. } => doc_arrow_too_short(doc, at),
            _ => false,
        };
        if tiny {
            doc.items.remove(at);
            self.selected.retain(|s| s != id);
        }
    }

    fn corner_at(&self, doc: &Doc, x: f32, y: f32, tol: f32) -> Option<Corner> {
        let corners = [
            Corner::TopLeft,
            Corner::TopRight,
            Corner::BottomLeft,
            Corner::BottomRight,
        ];
        self.handles(doc)
            .into_iter()
            .zip(corners)
            .find(|((hx, hy), _)| (hx - x).abs() <= tol * 1.5 && (hy - y).abs() <= tol * 1.5)
            .map(|(_, c)| c)
    }

    fn new_item(&self, doc: &Doc, tool: Tool, x: f32, y: f32, under: Option<&str>) -> Item {
        let (x, y) = (x.round(), y.round());
        let rect = |kind| Shape::Rect {
            kind,
            x,
            y,
            w: 0.0,
            h: 0.0,
        };
        let shape = match tool {
            Tool::Box => rect(RectKind::Box),
            Tool::Ellipse => rect(RectKind::Ellipse),
            Tool::Diamond => rect(RectKind::Diamond),
            Tool::Note => rect(RectKind::Note),
            Tool::Frame => rect(RectKind::Frame),
            Tool::Text => Shape::Text { x, y },
            Tool::Arrow => {
                let from = under
                    .filter(|id| !matches!(find(doc, id).map(|i| &i.shape), Some(Shape::Arrow { .. })))
                    .map_or(End::Point(x, y), |id| End::Item(id.to_string()));
                Shape::Arrow {
                    from,
                    to: End::Point(x, y),
                }
            }
            Tool::Line => Shape::Path {
                kind: PathKind::Line,
                points: vec![(x, y), (x, y)],
            },
            _ => Shape::Path {
                kind: PathKind::Ink,
                points: vec![(x, y)],
            },
        };
        let mut look = self.look.clone();
        if matches!(tool, Tool::Frame) {
            look = Look::default();
        }
        Item {
            id: fresh_id(doc, prefix(&shape), &[]),
            shape,
            label: None,
            look,
        }
    }
}

fn merge(a: Outcome, b: Outcome) -> Outcome {
    match a {
        Outcome::Nothing => b,
        other => other,
    }
}

fn doc_arrow_too_short(doc: &Doc, at: usize) -> bool {
    match &doc.items[at].shape {
        Shape::Arrow {
            from: End::Point(ax, ay),
            to: End::Point(bx, by),
        } => (bx - ax).hypot(by - ay) < 8.0,
        // Un clic sin arrastrar sobre una figura deja la otra punta dentro de ella.
        Shape::Arrow {
            from: End::Item(id),
            to: End::Point(x, y),
        }
        | Shape::Arrow {
            from: End::Point(x, y),
            to: End::Item(id),
        } => find(doc, id)
            .and_then(|item| extent(doc, item))
            .is_some_and(|(x0, y0, x1, y1)| (x0..=x1).contains(x) && (y0..=y1).contains(y)),
        Shape::Arrow { from, to } => from == to,
        _ => false,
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

/// Los ids elegidos más lo que está dentro de los marcos elegidos: un marco lleva su contenido.
fn with_frame_contents(doc: &Doc, ids: &[String]) -> Vec<String> {
    let mut out = ids.to_vec();
    for id in ids {
        let Some(
            frame @ Item {
                shape: Shape::Rect {
                    kind: RectKind::Frame, ..
                },
                ..
            },
        ) = find(doc, id)
        else {
            continue;
        };
        let Some(area) = extent(doc, frame) else { continue };
        for item in &doc.items {
            if !out.contains(&item.id)
                && !matches!(
                    item.shape,
                    Shape::Arrow {
                        from: End::Item(_),
                        to: End::Item(_)
                    }
                )
                && extent(doc, item).is_some_and(|e| contains(area, e))
            {
                out.push(item.id.clone());
            }
        }
    }
    out
}

/// Quita del tablero en memoria lo que está bajo (x, y); se guarda al soltar.
fn erase_at(doc: &mut Doc, x: f32, y: f32, tol: f32) {
    if let Some(at) = hit(doc, x, y, tol) {
        doc.items.remove(at);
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

fn set_rect(item: &mut Item, (x0, y0, x1, y1): (f32, f32, f32, f32)) {
    if let Shape::Rect { x, y, w, h, .. } = &mut item.shape {
        (*x, *y, *w, *h) = (x0, y0, x1 - x0, y1 - y0);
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

fn prefix(shape: &Shape) -> &'static str {
    match shape {
        Shape::Rect { kind, .. } => match kind {
            RectKind::Box => "box",
            RectKind::Ellipse => "ellipse",
            RectKind::Diamond => "diamond",
            RectKind::Note => "note",
            RectKind::Frame => "frame",
        },
        Shape::Text { .. } => "text",
        Shape::Path {
            kind: PathKind::Line, ..
        } => "line",
        Shape::Path { .. } => "ink",
        Shape::Arrow { .. } => "a",
    }
}

fn fresh_id(doc: &Doc, prefix: &str, taken: &[String]) -> String {
    (1..)
        .map(|n| format!("{prefix}{n}"))
        .find(|id| find(doc, id).is_none() && !taken.contains(id))
        .expect("siempre hay un id libre")
}

/// Herramienta de cada tecla, con los números de Excalidraw. El marco solo se elige en la barra.
fn tool_for(c: char) -> Option<Tool> {
    Some(match c {
        'h' | 'H' => Tool::Hand,
        '1' => Tool::Select,
        '2' => Tool::Box,
        '3' => Tool::Diamond,
        '4' => Tool::Ellipse,
        '5' => Tool::Arrow,
        '6' => Tool::Line,
        '7' => Tool::Pen,
        '8' => Tool::Text,
        '9' => Tool::Note,
        '0' => Tool::Eraser,
        _ => return None,
    })
}

/// Cmd en macOS o Ctrl: los dos sirven para los atajos.
/// La tecla de los atajos: ⌘ en macOS (y Ctrl, porque la terminal se queda con algunos ⌘);
/// solo Ctrl en Linux y Windows, donde Super es del sistema.
pub fn primary(mods: KeyModifiers, mac: bool) -> bool {
    mods.contains(KeyModifiers::CONTROL) || (mac && mods.contains(KeyModifiers::SUPER))
}

fn set_look(look: &mut Look, action: UiAction) {
    match action {
        UiAction::Color(c) => look.color = pliego_core::Color::Named(c),
        UiAction::Fill(f) => look.fill = f,
        UiAction::Dash(d) => look.dash = d,
        UiAction::Size(s) => look.size = s,
        UiAction::Style(s) => look.style = Some(s),
        UiAction::Font(f) => look.font = f,
        UiAction::Head(h) => look.head = h,
        UiAction::TextColor(c) => look.text = c.map(pliego_core::Color::Named),
        UiAction::Align(a) => look.align = a,
        UiAction::Tool(_) | UiAction::Menu | UiAction::Run(_) => {}
    }
}

/// Dónde del recuadro del texto de `id` cae (x, y), o `None` si queda fuera de él.
fn grab_in_label(doc: &Doc, id: &str, x: f32, y: f32) -> Option<(f32, f32)> {
    let (x0, y0, x1, y1) = label_box(find(doc, id)?)?;
    ((x0..=x1).contains(&x) && (y0..=y1).contains(&y)).then_some((x - x0, y - y0))
}

/// Mueve el texto de `id` para que el punto `grab` de su recuadro quede bajo (x, y), dentro de la figura.
fn set_align(doc: &mut Doc, id: &str, x: f32, y: f32, grab: (f32, f32)) {
    let Some(item) = doc.items.iter_mut().find(|i| i.id == id) else {
        return;
    };
    if let Some(align) = label_align(item, x - grab.0, y - grab.1) {
        item.look.align = align;
    }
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
    fn dragging_with_the_box_tool_creates_a_box() {
        let mut doc = parse("pliego 1\n").unwrap();
        let mut ed = Editor {
            tool: Tool::Box,
            ..Editor::default()
        };
        let Outcome::Commit(change) = drag(&mut ed, &mut doc, (10.0, 10.0), (110.0, 60.0)) else {
            panic!("debía guardar");
        };
        assert_eq!(write(&doc).unwrap(), "pliego 1\nbox box1 10 10 100 50\n");
        assert_eq!(change.insert.len(), 1, "lo nuevo nunca reemplaza");
        assert!(change.put.is_empty());
        assert_eq!(ed.tool, Tool::Select);
        assert_eq!(ed.selected, ["box1"]);
    }

    #[test]
    fn saved_coordinates_are_whole_numbers() {
        let mut doc = parse("pliego 1\n").unwrap();
        let mut ed = Editor {
            tool: Tool::Box,
            ..Editor::default()
        };
        drag(&mut ed, &mut doc, (10.4, 10.6), (110.7, 60.2));
        assert_eq!(write(&doc).unwrap(), "pliego 1\nbox box1 10 11 100 50\n");
    }

    #[test]
    fn a_click_with_the_box_tool_makes_a_default_box() {
        let mut doc = parse("pliego 1\n").unwrap();
        let mut ed = Editor {
            tool: Tool::Box,
            ..Editor::default()
        };
        drag(&mut ed, &mut doc, (100.0, 100.0), (100.0, 100.0));
        assert_eq!(write(&doc).unwrap(), "pliego 1\nbox box1 20 60 160 80\n");
    }

    #[test]
    fn moving_a_shape_keeps_its_arrows_bound_and_undo_restores_the_text() {
        let mut doc = parse(BOARD).unwrap();
        let mut ed = Editor::default();
        let Outcome::Commit(change) = drag(&mut ed, &mut doc, (50.0, 25.0), (60.0, 125.0)) else {
            panic!("debía guardar");
        };
        assert_eq!(change.put.len(), 1, "solo cambia la caja");
        assert!(write(&doc).unwrap().contains("box a 10 100 100 50"));
        assert!(write(&doc).unwrap().contains("arrow a1 a -> b"));
        assert!(matches!(ed.undo(&mut doc), Outcome::Commit(_)));
        assert_eq!(write(&doc).unwrap(), BOARD);
        assert!(matches!(ed.redo(&mut doc), Outcome::Commit(_)));
        assert!(write(&doc).unwrap().contains("box a 10 100 100 50"));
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
    fn an_arrow_drawn_from_shape_to_shape_binds_both_ends() {
        let mut doc = parse("pliego 1\nbox a 0 0 100 50\nbox b 300 0 100 50\n").unwrap();
        let mut ed = Editor {
            tool: Tool::Arrow,
            ..Editor::default()
        };
        drag(&mut ed, &mut doc, (50.0, 25.0), (350.0, 25.0));
        assert!(write(&doc).unwrap().contains("arrow a1 a -> b"));
    }

    #[test]
    fn delete_removes_the_selection_and_undo_brings_it_back() {
        let mut doc = parse(BOARD).unwrap();
        let mut ed = Editor {
            selected: vec!["b".into()],
            ..Editor::default()
        };
        let key = |c| KeyEvent::new(c, KeyModifiers::NONE);
        assert!(matches!(
            ed.key(&mut doc, key(KeyCode::Delete)),
            Some(Outcome::Commit(_))
        ));
        assert!(doc.items.iter().all(|i| i.id != "b"));
        ed.key(&mut doc, KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
        assert!(doc.items.iter().any(|i| i.id == "b"));
        assert!(parse(&write(&doc).unwrap()).is_ok());
    }

    #[test]
    fn typing_a_label_saves_once_when_done() {
        let mut doc = parse(BOARD).unwrap();
        let mut ed = Editor {
            selected: vec!["a".into()],
            ..Editor::default()
        };
        let key = |c| KeyEvent::new(c, KeyModifiers::NONE);
        assert_eq!(ed.key(&mut doc, key(KeyCode::Enter)), Some(Outcome::Redraw));
        for c in "API".chars() {
            assert_eq!(ed.key(&mut doc, key(KeyCode::Char(c))), Some(Outcome::Redraw));
        }
        let Some(Outcome::Commit(change)) = ed.key(&mut doc, key(KeyCode::Enter)) else {
            panic!("debía guardar");
        };
        assert_eq!(change.put[0].label.as_deref(), Some("API"));
        ed.undo(&mut doc);
        assert_eq!(write(&doc).unwrap(), BOARD);
    }

    #[test]
    fn an_empty_new_text_leaves_nothing() {
        let mut doc = parse("pliego 1\n").unwrap();
        let mut ed = Editor {
            tool: Tool::Text,
            ..Editor::default()
        };
        ed.down(&mut doc, 10.0, 10.0, 4.0, false, t0());
        let out = ed.key(&mut doc, KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(out, Some(Outcome::Redraw));
        assert!(doc.items.is_empty());
    }

    #[test]
    fn a_new_text_is_saved_and_undo_removes_it() {
        let mut doc = parse("pliego 1\n").unwrap();
        let mut ed = Editor {
            tool: Tool::Text,
            ..Editor::default()
        };
        ed.down(&mut doc, 10.0, 10.0, 4.0, false, t0());
        ed.key(&mut doc, KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE));
        let out = ed.key(&mut doc, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(out, Some(Outcome::Commit(_))));
        assert_eq!(write(&doc).unwrap(), "pliego 1\ntext text1 \"h\" 10 10\n");
        ed.undo(&mut doc);
        assert!(doc.items.is_empty());
    }

    #[test]
    fn style_changes_the_selection_and_the_next_shape() {
        let mut doc = parse(BOARD).unwrap();
        let mut ed = Editor {
            selected: vec!["a".into()],
            ..Editor::default()
        };
        let out = ed.style(&mut doc, UiAction::Color(pliego_core::Palette::Blue));
        assert!(matches!(out, Outcome::Commit(_)));
        assert!(write(&doc).unwrap().contains("box a 0 0 100 50 color=blue"));
        assert_eq!(ed.look.color, pliego_core::Color::Named(pliego_core::Palette::Blue));
    }

    #[test]
    fn a_marquee_selects_what_is_fully_inside() {
        let mut doc = parse(BOARD).unwrap();
        let mut ed = Editor::default();
        drag(&mut ed, &mut doc, (-10.0, -10.0), (120.0, 70.0));
        assert_eq!(ed.selected, ["a"]);
    }

    #[test]
    fn moving_a_frame_carries_what_is_inside() {
        let mut doc = parse("pliego 1\nframe f -50 -50 300 200\nbox a 0 0 100 50\n").unwrap();
        let mut ed = Editor::default();
        drag(&mut ed, &mut doc, (-50.0, 0.0), (-40.0, 0.0));
        assert!(write(&doc).unwrap().contains("box a 10 0 100 50"));
    }

    #[test]
    fn an_arrow_drawn_slowly_still_binds_to_the_shape_it_ends_on() {
        let mut doc = parse("pliego 1\nbox a 0 0 100 50\nbox b 300 0 100 50\n").unwrap();
        let mut ed = Editor {
            tool: Tool::Arrow,
            ..Editor::default()
        };
        ed.down(&mut doc, 50.0, 25.0, 7.0, false, t0());
        for step in 1..=100 {
            ed.drag(&mut doc, 50.0 + step as f32 * 3.0, 25.0, 7.0);
        }
        ed.up(&mut doc);
        assert!(
            write(&doc).unwrap().contains("arrow a1 a -> b"),
            "{}",
            write(&doc).unwrap()
        );
    }

    #[test]
    fn undo_of_a_text_that_reuses_an_old_id_removes_it_cleanly() {
        let mut doc = parse("pliego 1\n").unwrap();
        let mut ed = Editor::default();
        let key = |c| KeyEvent::new(c, KeyModifiers::NONE);
        let new_text = |ed: &mut Editor, doc: &mut Doc, c: char| {
            ed.tool = Tool::Text;
            ed.down(doc, 10.0, 10.0, 4.0, false, t0() + Duration::from_secs(5));
            ed.key(doc, key(KeyCode::Char(c)));
            ed.key(doc, key(KeyCode::Enter));
        };
        new_text(&mut ed, &mut doc, 'a');
        ed.selected = vec!["text1".into()];
        ed.key(&mut doc, key(KeyCode::Delete));
        new_text(&mut ed, &mut doc, 'b');
        assert_eq!(write(&doc).unwrap(), "pliego 1\ntext text1 \"b\" 10 10\n");
        ed.undo(&mut doc);
        assert_eq!(write(&doc).unwrap(), "pliego 1\n");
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

    #[test]
    fn if_the_item_being_typed_vanishes_the_keyboard_still_works() {
        let mut doc = parse(BOARD).unwrap();
        let mut ed = Editor {
            selected: vec!["a".into()],
            ..Editor::default()
        };
        let key = |c| KeyEvent::new(c, KeyModifiers::NONE);
        ed.key(&mut doc, key(KeyCode::Enter));
        doc.items.retain(|i| i.id != "a");
        assert_eq!(ed.key(&mut doc, key(KeyCode::Char('x'))), Some(Outcome::Redraw));
        assert!(ed.editing.is_none());
    }

    #[test]
    fn drawing_by_hand_shows_no_selection_and_keeps_the_pen() {
        let mut doc = parse("pliego 1\n").unwrap();
        let mut ed = Editor {
            tool: Tool::Pen,
            ..Editor::default()
        };
        ed.down(&mut doc, 0.0, 0.0, 4.0, false, t0());
        ed.drag(&mut doc, 30.0, 10.0, 4.0);
        assert!(ed.selected.is_empty(), "sin recuadro mientras se dibuja");
        ed.drag(&mut doc, 60.0, 40.0, 4.0);
        ed.up(&mut doc);
        assert!(ed.selected.is_empty(), "sin recuadro al terminar");
        assert_eq!(ed.tool, Tool::Pen);
    }

    #[test]
    fn a_new_box_is_selected_only_when_released() {
        let mut doc = parse("pliego 1\n").unwrap();
        let mut ed = Editor {
            tool: Tool::Box,
            ..Editor::default()
        };
        ed.down(&mut doc, 0.0, 0.0, 4.0, false, t0());
        ed.drag(&mut doc, 100.0, 60.0, 4.0);
        assert!(ed.selected.is_empty());
        ed.up(&mut doc);
        assert_eq!(ed.selected.len(), 1);
        assert_eq!(ed.tool, Tool::Select);
    }

    const LABELLED: &str = "pliego 1\nbox a \"API\" 0 0 300 150\n";

    fn label_x0(doc: &Doc) -> (f32, f32) {
        let b = pliego_render::label_box(&doc.items[0]).unwrap();
        (b.0, b.1)
    }

    #[test]
    fn dragging_the_label_follows_the_pointer_pixel_by_pixel() {
        let mut doc = parse(LABELLED).unwrap();
        let mut ed = Editor {
            selected: vec!["a".into()],
            label_mode: Some("a".into()),
            ..Editor::default()
        };
        let (x0, y0) = label_x0(&doc);
        ed.down(&mut doc, 150.0, 75.0, 4.0, false, t0());
        ed.drag(&mut doc, 150.0 + 37.0, 75.0 + 20.0, 4.0);
        let (x1, y1) = label_x0(&doc);
        assert!(
            (x1 - x0 - 37.0).abs() < 0.01 && (y1 - y0 - 20.0).abs() < 0.01,
            "{x0},{y0} -> {x1},{y1}"
        );
        let Outcome::Commit(change) = ed.up(&mut doc) else {
            panic!("debía guardar")
        };
        assert_eq!(change.put.len(), 1);
        assert!(ed.label_mode.is_none());
        ed.undo(&mut doc);
        assert_eq!(write(&doc).unwrap(), LABELLED);
    }

    #[test]
    fn grabbing_the_label_does_not_make_it_jump_to_the_pointer() {
        let mut doc = parse(LABELLED).unwrap();
        let mut ed = Editor {
            selected: vec!["a".into()],
            ..Editor::default()
        };
        let (x0, y0) = label_x0(&doc);
        // Se agarra por una esquina del texto, no por el centro.
        ed.down(&mut doc, x0 + 2.0, y0 + 2.0, 4.0, false, t0());
        ed.drag(&mut doc, x0 + 2.0 + 10.0, y0 + 2.0, 4.0);
        let (x1, y1) = label_x0(&doc);
        assert!((x1 - x0 - 10.0).abs() < 0.01 && (y1 - y0).abs() < 0.01);
        ed.up(&mut doc);
        assert!(write(&doc).unwrap().contains("align=0."));
    }

    #[test]
    fn dragging_the_label_far_outside_keeps_it_inside_at_the_edge() {
        let mut doc = parse(LABELLED).unwrap();
        let mut ed = Editor {
            selected: vec!["a".into()],
            label_mode: Some("a".into()),
            ..Editor::default()
        };
        ed.down(&mut doc, 150.0, 75.0, 4.0, false, t0());
        ed.drag(&mut doc, 5000.0, -5000.0, 4.0);
        ed.up(&mut doc);
        let b = pliego_render::label_box(&doc.items[0]).unwrap();
        assert!((b.2 - 288.0).abs() < 0.01 && (b.1 - 12.0).abs() < 0.01, "{b:?}");
        assert!(write(&doc).unwrap().contains("align=top-right"));
    }

    #[test]
    fn mouse_down_on_the_label_of_the_selected_shape_moves_the_label_not_the_shape() {
        let mut doc = parse(LABELLED).unwrap();
        let mut ed = Editor {
            selected: vec!["a".into()],
            ..Editor::default()
        };
        let (x0, y0) = label_x0(&doc);
        drag(&mut ed, &mut doc, (x0 + 5.0, y0 + 5.0), (x0 + 5.0 + 30.0, y0 + 5.0));
        assert!(
            write(&doc)
                .unwrap()
                .starts_with("pliego 1\nbox a \"API\" 0 0 300 150 align=")
        );
    }

    #[test]
    fn mouse_down_on_the_shape_away_from_the_label_moves_the_shape() {
        let mut doc = parse(LABELLED).unwrap();
        let mut ed = Editor {
            selected: vec!["a".into()],
            ..Editor::default()
        };
        drag(&mut ed, &mut doc, (280.0, 140.0), (300.0, 140.0));
        assert_eq!(write(&doc).unwrap(), "pliego 1\nbox a \"API\" 20 0 300 150\n");
    }

    #[test]
    fn the_label_of_an_unselected_shape_is_not_grabbed() {
        let mut doc = parse(LABELLED).unwrap();
        let mut ed = Editor::default();
        let (x0, y0) = label_x0(&doc);
        drag(&mut ed, &mut doc, (x0 + 5.0, y0 + 5.0), (x0 + 35.0, y0 + 5.0));
        assert_eq!(write(&doc).unwrap(), "pliego 1\nbox a \"API\" 30 0 300 150\n");
    }

    #[test]
    fn the_nine_old_names_still_work() {
        let doc = parse("pliego 1\nbox a \"A\" 0 0 300 150 align=bottom-right\n").unwrap();
        assert_eq!(doc.items[0].look.align, pliego_core::Align::BOTTOM_RIGHT);
        let mut ed = Editor {
            selected: vec!["a".into()],
            ..Editor::default()
        };
        let mut doc = doc;
        ed.style(&mut doc, UiAction::Align(pliego_core::Align::TOP));
        assert!(write(&doc).unwrap().contains("align=top\n"));
    }

    #[test]
    fn the_panel_sets_text_color_and_position() {
        let mut doc = parse("pliego 1\nbox a \"API\" 0 0 300 150\n").unwrap();
        let mut ed = Editor {
            selected: vec!["a".into()],
            ..Editor::default()
        };
        assert_eq!(ed.panel(&doc).unwrap().label, Some((None, pliego_core::Align::CENTER)));
        ed.style(&mut doc, UiAction::TextColor(Some(pliego_core::Palette::Red)));
        ed.style(&mut doc, UiAction::Align(pliego_core::Align::BOTTOM));
        assert!(write(&doc).unwrap().contains("text=red align=bottom"));
    }

    #[test]
    fn styling_a_new_text_while_typing_saves_it_once() {
        let mut doc = parse("pliego 1\n").unwrap();
        let mut ed = Editor {
            tool: Tool::Text,
            ..Editor::default()
        };
        let key = |c| KeyEvent::new(c, KeyModifiers::NONE);
        ed.down(&mut doc, 10.0, 10.0, 4.0, false, t0());
        ed.key(&mut doc, key(KeyCode::Char('h')));
        let styled = ed.style(&mut doc, UiAction::Color(pliego_core::Palette::Blue));
        assert!(!matches!(styled, Outcome::Commit(_)), "no se guarda a medio escribir");
        ed.key(&mut doc, key(KeyCode::Char('i')));
        let Some(Outcome::Commit(change)) = ed.key(&mut doc, key(KeyCode::Enter)) else {
            panic!("debía guardar")
        };
        let mut file = parse("pliego 1\n").unwrap();
        pliego_core::apply(&mut file, &change);
        assert_eq!(write(&file).unwrap(), "pliego 1\ntext text1 \"hi\" 10 10 color=blue\n");
    }

    #[test]
    fn a_click_with_the_arrow_on_a_shape_saves_nothing() {
        let mut doc = parse("pliego 1\nbox a 0 0 100 50\n").unwrap();
        let mut ed = Editor {
            tool: Tool::Arrow,
            ..Editor::default()
        };
        ed.down(&mut doc, 50.0, 25.0, 4.0, false, t0());
        assert!(!matches!(ed.up(&mut doc), Outcome::Commit(_)));
        assert_eq!(write(&doc).unwrap(), "pliego 1\nbox a 0 0 100 50\n");
    }

    #[test]
    fn an_eraser_drag_that_erases_nothing_keeps_what_the_agent_added_meanwhile() {
        let mut doc = parse("pliego 1\nbox a 0 0 100 50\n").unwrap();
        let mut ed = Editor {
            tool: Tool::Eraser,
            ..Editor::default()
        };
        ed.down(&mut doc, 500.0, 500.0, 4.0, false, t0());
        doc = parse("pliego 1\nbox a 0 0 100 50\nbox z 0 200 10 10\n").unwrap();
        ed.drag(&mut doc, 510.0, 500.0, 4.0);
        ed.up(&mut doc);
        assert!(write(&doc).unwrap().contains("box z"));
    }

    #[test]
    fn grabbing_the_middle_of_a_small_labeled_box_moves_the_box() {
        let mut doc = parse("pliego 1\nbox a \"Database\" 0 0 80 40\n").unwrap();
        let mut ed = Editor {
            selected: vec!["a".into()],
            ..Default::default()
        };
        ed.down(&mut doc, 40.0, 20.0, 2.0, false, Instant::now());
        ed.drag(&mut doc, 140.0, 20.0, 2.0);
        ed.up(&mut doc);
        assert!(
            matches!(doc.items[0].shape, Shape::Rect { x, .. } if x == 100.0),
            "{:?}",
            doc.items[0].shape
        );
    }
}
