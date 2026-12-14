//! Dibujo del tablero a píxeles, con trazo de boceto (Excalidraw), tinta (tldraw) o limpio.
//!
//! La geometría de cada elemento se calcula una vez en coordenadas del mundo y se guarda;
//! desplazar o hacer zoom solo vuelve a pintar esos trazos con otra transformación.

mod glyphs;
mod hit;
mod shapes;
mod svg;

use std::collections::HashMap;

use pliego_core::{Color, Doc, Fill, Item, Palette, RectKind, Shape, Size};
use tiny_skia::{FillRule, Paint, Path, Pixmap, Stroke, StrokeDash, Transform};

pub use glyphs::Glyphs;
pub use hit::{extent, hit, hit_except};
pub use shapes::{bounds, ends};
pub use svg::svg;

/// Qué parte del mundo se ve: su esquina superior izquierda y los píxeles por unidad.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}

pub const PAPER: u32 = 0xfbfaf7;

/// Una operación de pintura en coordenadas del mundo.
enum Op {
    Fill(Path, u32, u8),
    Stroke(Path, f32, u32, Option<Vec<f32>>),
}

struct Cached {
    key: u64,
    ops: Vec<Op>,
}

/// Huella de cómo se ve `item`: cambia si cambia él, la posición de sus extremos o el estilo
/// del tablero. Se calcula sin armar texto, para hacerlo en cada cuadro.
pub fn fingerprint(doc: &Doc, item: &Item) -> u64 {
    use std::fmt::Write as _;
    use std::hash::Hasher as _;
    struct Feed(std::collections::hash_map::DefaultHasher);
    impl std::fmt::Write for Feed {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            self.0.write(s.as_bytes());
            Ok(())
        }
    }
    let mut feed = Feed(Default::default());
    let _ = write!(feed, "{item:?}{:?}{:?}", shapes::ends(doc, item), doc.style);
    feed.0.finish()
}

#[derive(Default)]
pub struct Renderer {
    cache: HashMap<String, Cached>,
    glyphs: Glyphs,
}

impl Renderer {
    /// Pinta el tablero entero en `pixmap` y devuelve cuántos elementos quedaron a la vista.
    pub fn render(&mut self, doc: &Doc, pixmap: &mut Pixmap, view: View) -> usize {
        pixmap.fill(rgb(PAPER, 255));
        let ts = Transform::from_row(view.zoom, 0.0, 0.0, view.zoom, -view.x * view.zoom, -view.y * view.zoom);
        let (w, h) = (pixmap.width() as f32 / view.zoom, pixmap.height() as f32 / view.zoom);
        let screen = (view.x, view.y, view.x + w, view.y + h);
        let mut live = std::collections::HashSet::new();
        let mut shown = 0;
        for item in &doc.items {
            live.insert(item.id.as_str());
            let Some(bounds) = shapes::bounds(doc, item) else {
                continue;
            };
            if bounds.2 < screen.0 || bounds.0 > screen.2 || bounds.3 < screen.1 || bounds.1 > screen.3 {
                continue;
            }
            shown += 1;
            let key = fingerprint(doc, item);
            let fresh = self.cache.get(&item.id).is_none_or(|c| c.key != key);
            if fresh {
                let ops = shapes::build(doc, item);
                self.cache.insert(item.id.clone(), Cached { key, ops });
            }
            for op in &self.cache[&item.id].ops {
                paint(pixmap, op, ts);
            }
            self.label(pixmap, doc, item, view);
        }
        self.cache.retain(|id, _| live.contains(id.as_str()));
        shown
    }

    fn label(&mut self, pixmap: &mut Pixmap, doc: &Doc, item: &Item, view: View) {
        let Some(l) = label_spec(doc, item) else { return };
        let (sx, sy) = ((l.x - view.x) * view.zoom, (l.y - view.y) * view.zoom);
        let size = l.size * view.zoom;
        if l.boxed {
            self.glyphs
                .draw_boxed(pixmap, l.text, sx, sy, size, l.color, rgb(PAPER, 255));
        } else {
            self.glyphs.draw_at(pixmap, l.text, sx, sy, size, l.color, l.at);
        }
    }
}

/// Texto de un elemento ya resuelto en coordenadas del mundo: dónde, de qué tamaño y de qué color.
struct Label<'a> {
    text: &'a str,
    x: f32,
    y: f32,
    size: f32,
    color: u32,
    at: (f32, f32),
    /// Va centrado sobre un recuadro del color del papel (etiqueta de flecha).
    boxed: bool,
}

fn label_spec<'a>(doc: &Doc, item: &'a Item) -> Option<Label<'a>> {
    let text = item.label.as_deref()?;
    let size = font_size(item.look.size);
    let color = label_color_of(doc, item).0;
    let plain = |x: f32, y: f32, size: f32, color: u32, at: (f32, f32)| Label {
        text,
        x,
        y,
        size,
        color,
        at,
        boxed: false,
    };
    match &item.shape {
        Shape::Rect {
            kind: RectKind::Frame,
            x,
            y,
            ..
        } => Some(plain(
            *x,
            y - size * 1.3,
            size * 0.8,
            palette(Palette::Grey),
            (0.0, 0.0),
        )),
        Shape::Rect { x, y, w, h, .. } => {
            let (px, py) = rect_anchor((*x, *y, *w, *h), item.look.align);
            Some(plain(px, py, size, color, label_anchor(item.look.align)))
        }
        Shape::Text { x, y } => Some(plain(*x, *y, size, color, (0.0, 0.0))),
        Shape::Arrow { .. } => {
            let ((ax, ay), (bx, by)) = shapes::ends(doc, item)?;
            Some(Label {
                boxed: true,
                ..plain((ax + bx) / 2.0, (ay + by) / 2.0, size * 0.85, color, (0.5, 0.5))
            })
        }
        Shape::Path { .. } => None,
    }
}

/// Margen entre el texto y el borde de la figura.
const LABEL_MARGIN: f32 = 12.0;

/// Punto de la caja del texto que se ancla a la figura, como fracción de su ancho y su alto.
pub fn label_anchor(align: pliego_core::Align) -> (f32, f32) {
    (align.x, align.y)
}

/// Punto del mundo donde se ancla el texto de una figura (x, y, ancho, alto): la fracción `align`
/// del área que deja el margen. Con el ancla en la misma fracción de la caja, el texto cabe entero.
fn rect_anchor((x, y, w, h): (f32, f32, f32, f32), align: pliego_core::Align) -> (f32, f32) {
    let m = LABEL_MARGIN;
    (
        x + m + (w - 2.0 * m).max(0.0) * align.x,
        y + m + (h - 2.0 * m).max(0.0) * align.y,
    )
}

/// Ancho y alto del texto de una figura, medidos con la misma fuente y el mismo interlineado que al dibujar.
fn label_size(text: &str, size: f32) -> (f32, f32) {
    static GLYPHS: std::sync::OnceLock<Glyphs> = std::sync::OnceLock::new();
    let glyphs = GLYPHS.get_or_init(Glyphs::default);
    let w = text.split('\n').map(|l| glyphs.width(l, size)).fold(0.0, f32::max);
    (w, size * 1.25 * text.split('\n').count() as f32)
}

/// Recuadro del texto de una figura en el mundo (x0, y0, x1, y1); `None` sin texto o en un marco.
pub fn label_box(item: &Item) -> Option<(f32, f32, f32, f32)> {
    let Shape::Rect { kind, x, y, w, h } = &item.shape else {
        return None;
    };
    if *kind == RectKind::Frame {
        return None;
    }
    let (tw, th) = label_size(item.label.as_deref()?, font_size(item.look.size));
    let (px, py) = rect_anchor((*x, *y, *w, *h), item.look.align);
    let (ax, ay) = label_anchor(item.look.align);
    let (x0, y0) = (px - tw * ax, py - th * ay);
    Some((x0, y0, x0 + tw, y0 + th))
}

/// Si el texto de una figura tiene lugar para moverse dentro de ella en algún eje.
pub fn label_movable(item: &Item) -> bool {
    let (Some((x0, y0, x1, y1)), Shape::Rect { w, h, .. }) = (label_box(item), &item.shape) else {
        return false;
    };
    w - 2.0 * LABEL_MARGIN > x1 - x0 || h - 2.0 * LABEL_MARGIN > y1 - y0
}

/// Recuadro que ocupa el texto de un elemento al dibujarse, en el mundo, con su fondo si lo lleva.
pub(crate) fn label_extent(doc: &Doc, item: &Item) -> Option<(f32, f32, f32, f32)> {
    let l = label_spec(doc, item)?;
    let (w, h) = label_size(l.text, l.size);
    let pad = if l.boxed { 8.0 } else { 0.0 };
    let (x0, y0) = (l.x - w * l.at.0, l.y - h * l.at.1);
    Some((x0 - pad, y0 - pad, x0 + w + pad, y0 + h + pad))
}

/// Posición que deja la esquina superior izquierda del texto en (x0, y0), sin salirse de la figura.
/// En un eje donde el texto ya no cabe, la fracción no cambia. `None` en un marco: su título no se mueve.
pub fn label_align(item: &Item, x0: f32, y0: f32) -> Option<pliego_core::Align> {
    let Shape::Rect { kind, x, y, w, h } = &item.shape else {
        return None;
    };
    if *kind == RectKind::Frame {
        return None;
    }
    let (tw, th) = label_size(item.label.as_deref()?, font_size(item.look.size));
    let axis = |v: f32, start: f32, len: f32, text: f32, now: f32| {
        let free = len - 2.0 * LABEL_MARGIN - text;
        if free <= 0.0 {
            now
        } else {
            ((v - start - LABEL_MARGIN) / free).clamp(0.0, 1.0)
        }
    };
    Some(pliego_core::Align {
        x: axis(x0, *x, *w, tw, item.look.align.x),
        y: axis(y0, *y, *h, th, item.look.align.y),
    })
}

/// Caja que ocupa todo el tablero en el mundo, o `None` si está vacío.
pub fn board_bounds(doc: &Doc) -> Option<(f32, f32, f32, f32)> {
    doc.items
        .iter()
        .filter_map(|item| shapes::bounds(doc, item))
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
}

fn paint(pixmap: &mut Pixmap, op: &Op, ts: Transform) {
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    match op {
        Op::Fill(path, color, alpha) => {
            paint.set_color(rgb(*color, *alpha));
            pixmap.fill_path(path, &paint, FillRule::Winding, ts, None);
        }
        Op::Stroke(path, width, color, dash) => {
            paint.set_color(rgb(*color, 255));
            let stroke = Stroke {
                width: *width,
                line_cap: tiny_skia::LineCap::Round,
                line_join: tiny_skia::LineJoin::Round,
                dash: dash.clone().and_then(|d| StrokeDash::new(d, 0.0)),
                ..Stroke::default()
            };
            pixmap.stroke_path(path, &paint, &stroke, ts, None);
        }
    }
}

fn rgb(color: u32, alpha: u8) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8((color >> 16) as u8, (color >> 8) as u8, color as u8, alpha)
}

/// Color de trazo en 0xrrggbb.
pub fn color(color: Color) -> u32 {
    match color {
        Color::Rgb(rgb) => rgb,
        Color::Named(p) => palette(p),
    }
}

fn palette(p: Palette) -> u32 {
    match p {
        Palette::Black => 0x1e1e1e,
        Palette::Grey => 0x868e96,
        Palette::Red => 0xe03131,
        Palette::Orange => 0xf08c00,
        Palette::Yellow => 0xe8b10b,
        Palette::Green => 0x2f9e44,
        Palette::Blue => 0x1971c2,
        Palette::Violet => 0x6741d9,
    }
}

/// Tono claro de un color, para rellenos que no tapan el trazo.
fn tint(color: u32, amount: f32) -> u32 {
    let mix = |shift: u32| {
        let c = ((color >> shift) & 255) as f32;
        ((c + (255.0 - c) * amount) as u32) << shift
    };
    mix(16) | mix(8) | mix(0)
}

/// Luminancia relativa de WCAG 2.2.
fn luminance(rgb: u32) -> f32 {
    let lin = |shift: u32| {
        let c = ((rgb >> shift) & 255) as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(16) + 0.7152 * lin(8) + 0.0722 * lin(0)
}

/// Contraste de WCAG 2.2 entre dos colores, de 1 a 21.
pub fn contrast(a: u32, b: u32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Color del texto de una figura y el fondo sobre el que se lee.
/// Sin `text=`, el trazo si se lee (AA, 4,5:1); si no, un tono oscuro del mismo color;
/// si tampoco, casi negro o blanco, el que más contraste dé.
pub fn label_color_of(doc: &Doc, item: &Item) -> (u32, u32) {
    let note = matches!(
        item.shape,
        Shape::Rect {
            kind: RectKind::Note,
            ..
        }
    );
    let sketch = item.look.style.unwrap_or(doc.style) == pliego_core::Style::Sketch;
    let back = match item.look.fill {
        _ if note => fill_color(item),
        Fill::None => PAPER,
        Fill::Hachure | Fill::Cross if sketch => PAPER,
        _ if !matches!(item.shape, Shape::Rect { .. }) => PAPER,
        _ => fill_color(item),
    };
    if let Some(text) = item.look.text {
        return (color(text), back);
    }
    let stroke = color(item.look.color);
    let shade = |amount: f32| {
        let mix = |shift: u32| (((stroke >> shift) & 255) as f32 * (1.0 - amount)) as u32;
        (mix(16) << 16) | (mix(8) << 8) | mix(0)
    };
    let text = [0.0, 0.35, 0.55, 0.7]
        .into_iter()
        .map(shade)
        .find(|c| contrast(*c, back) >= 4.5)
        .unwrap_or_else(|| {
            if contrast(0x1e1e1e, back) >= contrast(0xffffff, back) {
                0x1e1e1e
            } else {
                0xffffff
            }
        });
    (text, back)
}

fn fill_color(item: &Item) -> u32 {
    match (item.look.bg, item.look.fill, &item.shape) {
        (Some(bg), _, _) => color(bg),
        (
            None,
            _,
            Shape::Rect {
                kind: RectKind::Note, ..
            },
        ) => 0xfff3bf,
        (None, Fill::Solid, _) => tint(color(item.look.color), 0.55),
        _ => tint(color(item.look.color), 0.82),
    }
}

pub fn stroke_width(size: Size) -> f32 {
    match size {
        Size::S => 1.5,
        Size::M => 2.5,
        Size::L => 4.0,
        Size::Xl => 6.0,
    }
}

pub fn font_size(size: Size) -> f32 {
    match size {
        Size::S => 16.0,
        Size::M => 20.0,
        Size::L => 28.0,
        Size::Xl => 40.0,
    }
}
