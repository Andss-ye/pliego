//! Conversión entre el tablero y el JSON de Excalidraw (`.excalidraw`).

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use crate::model::*;

type Obj = Map<String, Value>;
type Geom = (f64, f64, f64, f64);

/// Los mismos hex que la paleta de Excalidraw.
const PALETTE_HEX: [(Palette, u32); 8] = [
    (Palette::Black, 0x1e1e1e),
    (Palette::Grey, 0x868e96),
    (Palette::Red, 0xe03131),
    (Palette::Orange, 0xf08c00),
    (Palette::Yellow, 0xe8b10b),
    (Palette::Green, 0x2f9e44),
    (Palette::Blue, 0x1971c2),
    (Palette::Violet, 0x6741d9),
];
const NOTE_BG: u32 = 0xfff3bf;
const STROKE_WIDTHS: [f64; 4] = [1.0, 2.0, 4.0, 6.0];
const FONT_SIZES: [f64; 4] = [16.0, 20.0, 28.0, 36.0];
const SIZES: [Size; 4] = [Size::S, Size::M, Size::L, Size::Xl];
const LINE_HEIGHT: f64 = 1.25;
const PADDING: f64 = 5.0;
const HORIZONTAL: [&str; 3] = ["left", "center", "right"];
const VERTICAL: [&str; 3] = ["top", "middle", "bottom"];

fn rgb(color: Color) -> u32 {
    match color {
        Color::Rgb(rgb) => rgb,
        Color::Named(p) => PALETTE_HEX.iter().find(|(n, _)| *n == p).map_or(0, |(_, v)| *v),
    }
}

fn hex(color: Color) -> String {
    format!("#{:06x}", rgb(color))
}

/// Tono claro del color: cada canal c pasa a c + (255 - c) * amount.
fn tint(color: Color, amount: f64) -> Color {
    let v = rgb(color);
    let lift = |shift: u32| {
        let c = f64::from((v >> shift) & 255);
        (c + (255.0 - c) * amount).round() as u32
    };
    Color::Rgb(lift(16) << 16 | lift(8) << 8 | lift(0))
}

fn size_index(size: Size) -> usize {
    SIZES.iter().position(|s| *s == size).unwrap_or(1)
}

fn hash(text: &str) -> u32 {
    text.bytes()
        .fold(0x811c_9dc5, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

/// Tamaño aproximado de un texto: Excalidraw lo recalcula al abrirlo.
fn text_box(text: &str, font: f64) -> (f64, f64) {
    let cols = text.split('\n').map(|l| l.chars().count()).max().unwrap_or(0);
    (
        cols as f64 * font * 0.6,
        text.split('\n').count() as f64 * font * LINE_HEIGHT,
    )
}

fn object(value: Value) -> Obj {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// Campos comunes a todo elemento de Excalidraw.
fn common(id: &str, kind: &str, (x, y, w, h): Geom, look: &Look, stroke: Color, (fill, bg): (&str, String)) -> Obj {
    let seed = hash(id);
    object(json!({
        "id": id,
        "type": kind,
        "x": x,
        "y": y,
        "width": w,
        "height": h,
        "angle": f64::from(look.angle).to_radians(),
        "strokeColor": hex(stroke),
        "backgroundColor": bg,
        "fillStyle": fill,
        "strokeWidth": STROKE_WIDTHS[size_index(look.size)],
        "strokeStyle": match look.dash { Dash::Solid => "solid", Dash::Dashed => "dashed", Dash::Dotted => "dotted" },
        "roughness": look.rough,
        "opacity": 100,
        "seed": seed,
        "version": 1,
        "versionNonce": seed.rotate_left(16),
        "isDeleted": false,
        "groupIds": [],
        "frameId": null,
        "boundElements": null,
        "updated": 1,
        "link": null,
        "locked": false,
        "roundness": null,
    }))
}

/// Relleno de Excalidraw: estilo y color de fondo. Sin `bg`, `Semi` y `Solid` se exportan
/// como sólido en el mismo tono claro con que se pintan; `customData` los distingue al volver.
fn fill_of(look: &Look) -> (&'static str, String) {
    let bg = |default: Color| hex(look.bg.unwrap_or(default));
    match look.fill {
        Fill::None => ("solid", "transparent".into()),
        Fill::Hachure => ("hachure", bg(look.color)),
        Fill::Cross => ("cross-hatch", bg(look.color)),
        Fill::Solid => ("solid", bg(tint(look.color, 0.55))),
        Fill::Semi => ("solid", bg(tint(look.color, 0.82))),
    }
}

/// Texto de Excalidraw, suelto o dentro de un contenedor.
fn text_element(id: &str, text: &str, look: &Look, container: Option<&str>, g: Geom, align: (&str, &str)) -> Obj {
    let stroke = look.text.unwrap_or(look.color);
    let mut el = common(id, "text", g, look, stroke, ("solid", "transparent".into()));
    el.insert("strokeStyle".into(), json!("solid"));
    el.insert("text".into(), json!(text));
    el.insert("originalText".into(), json!(text));
    el.insert("fontSize".into(), json!(FONT_SIZES[size_index(look.size)]));
    el.insert(
        "fontFamily".into(),
        json!(match look.font {
            Font::Hand => 1,
            Font::Sans => 2,
            Font::Mono => 3,
        }),
    );
    el.insert("textAlign".into(), json!(align.0));
    el.insert("verticalAlign".into(), json!(align.1));
    el.insert("containerId".into(), json!(container));
    el.insert("autoResize".into(), json!(true));
    el.insert("lineHeight".into(), json!(LINE_HEIGHT));
    el
}

/// Id libre para el texto de una figura o flecha.
fn fresh(used: &mut HashSet<String>, base: &str) -> String {
    let mut id = format!("{base}-texto");
    while !used.insert(id.clone()) {
        id.push('_');
    }
    id
}

/// Escribe el tablero como un archivo `.excalidraw` completo.
pub fn to_excalidraw(doc: &Doc) -> String {
    let mut used: HashSet<String> = doc.items.iter().map(|i| i.id.clone()).collect();

    let mut elements = Vec::new();
    for item in &doc.items {
        let look = &item.look;
        let has_label = match &item.shape {
            Shape::Rect { kind, .. } => *kind != RectKind::Frame && item.label.is_some(),
            Shape::Arrow { .. } => item.label.is_some(),
            _ => false,
        };
        let label_id = has_label.then(|| fresh(&mut used, &item.id));
        let bound: Vec<Value> = label_id.iter().map(|l| json!({"id": l, "type": "text"})).collect();

        let (mut el, geom) = match &item.shape {
            Shape::Rect { kind, x, y, w, h } => {
                let g = (f64::from(*x), f64::from(*y), f64::from(*w), f64::from(*h));
                let paint = if *kind == RectKind::Note {
                    ("solid", hex(look.bg.unwrap_or(Color::Rgb(NOTE_BG))))
                } else {
                    fill_of(look)
                };
                let (name, roundness) = match kind {
                    RectKind::Box | RectKind::Note => ("rectangle", json!({"type": 3})),
                    RectKind::Ellipse => ("ellipse", Value::Null),
                    RectKind::Diamond => ("diamond", json!({"type": 2})),
                    RectKind::Frame => ("frame", Value::Null),
                };
                let mut el = common(&item.id, name, g, look, look.color, paint);
                el.insert("roundness".into(), roundness);
                if *kind == RectKind::Frame {
                    el.insert("name".into(), json!(item.label));
                }
                (el, g)
            }
            Shape::Text { x, y } => {
                let text = item.label.as_deref().unwrap_or("");
                let (w, h) = text_box(text, FONT_SIZES[size_index(look.size)]);
                let g = (f64::from(*x), f64::from(*y), w, h);
                (text_element(&item.id, text, look, None, g, ("left", "top")), g)
            }
            Shape::Path { .. } | Shape::Arrow { .. } => continue,
        };
        el.insert(
            "boundElements".into(),
            if bound.is_empty() {
                Value::Null
            } else {
                Value::Array(bound)
            },
        );
        elements.push(Value::Object(el));

        if let (Some(label_id), Some(text)) = (label_id, &item.label) {
            let (tw, th) = text_box(text, FONT_SIZES[size_index(look.size)]);
            let (col, row) = look.align.cell();
            let (gx, gy, gw, gh) = geom;
            let x = gx + PADDING + (gw - 2.0 * PADDING - tw) * f64::from(look.align.x);
            let y = gy + PADDING + (gh - 2.0 * PADDING - th) * f64::from(look.align.y);
            let align = (HORIZONTAL[usize::from(col)], VERTICAL[usize::from(row)]);
            let g = (x, y, tw, th);
            elements.push(Value::Object(text_element(
                &label_id,
                text,
                look,
                Some(&item.id),
                g,
                align,
            )));
        }
    }

    let app_state = object(json!({"viewBackgroundColor": "#fbfaf7"}));
    json!({
        "type": "excalidraw",
        "version": 2,
        "source": "pliego",
        "elements": elements,
        "appState": app_state,
        "files": {},
    })
    .to_string()
}
