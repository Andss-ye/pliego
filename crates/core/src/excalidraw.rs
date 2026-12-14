//! Conversión entre el tablero y el JSON de Excalidraw (`.excalidraw`).

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use crate::format::valid_id;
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

fn path_bounds(points: &[(f32, f32)]) -> Geom {
    let xs = points.iter().map(|p| f64::from(p.0));
    let ys = points.iter().map(|p| f64::from(p.1));
    let (x0, x1) = xs.fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    let (y0, y1) = ys.fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    if points.is_empty() {
        (0.0, 0.0, 0.0, 0.0)
    } else {
        (x0, y0, x1 - x0, y1 - y0)
    }
}

fn bounds(item: &Item) -> Option<Geom> {
    match &item.shape {
        Shape::Rect { x, y, w, h, .. } => Some((f64::from(*x), f64::from(*y), f64::from(*w), f64::from(*h))),
        Shape::Text { x, y } => {
            let (w, h) = text_box(
                item.label.as_deref().unwrap_or(""),
                FONT_SIZES[size_index(item.look.size)],
            );
            Some((f64::from(*x), f64::from(*y), w, h))
        }
        Shape::Path { points, .. } => Some(path_bounds(points)),
        Shape::Arrow { .. } => None,
    }
}

/// Las flechas solo se unen a figuras y textos.
fn bindable(item: &Item) -> bool {
    matches!(item.shape, Shape::Rect { .. } | Shape::Text { .. })
}

/// Punto del borde de la figura por donde sale una flecha que va hacia `toward`.
fn edge(item: &Item, own: (f64, f64), toward: (f64, f64)) -> (f64, f64) {
    let Some((x, y, w, h)) = bounds(item).filter(|_| bindable(item)) else {
        return own;
    };
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (dx, dy) = (toward.0 - cx, toward.1 - cy);
    let (a, b) = (w / 2.0, h / 2.0);
    let k = match item.shape {
        Shape::Rect {
            kind: RectKind::Ellipse,
            ..
        } => ((dx / a).powi(2) + (dy / b).powi(2)).sqrt(),
        Shape::Rect {
            kind: RectKind::Diamond,
            ..
        } => dx.abs() / a + dy.abs() / b,
        _ => (dx.abs() / a).max(dy.abs() / b),
    };
    if k.is_finite() && k > 0.0 {
        (cx + dx / k, cy + dy / k)
    } else {
        (cx, cy)
    }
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

const STYLES: [(&str, Style); 3] = [
    ("sketch", Style::Sketch),
    ("draw", Style::Draw),
    ("clean", Style::Clean),
];
const FILLS: [(&str, Fill); 5] = [
    ("none", Fill::None),
    ("semi", Fill::Semi),
    ("solid", Fill::Solid),
    ("hachure", Fill::Hachure),
    ("cross", Fill::Cross),
];

fn style_name(style: Style) -> &'static str {
    STYLES.iter().find(|(_, s)| *s == style).map_or("sketch", |(n, _)| n)
}

/// Lo que Excalidraw no representa, para que la vuelta sea exacta.
fn custom_data(item: &Item) -> Option<Value> {
    let look = &item.look;
    let note = matches!(
        item.shape,
        Shape::Rect {
            kind: RectKind::Note,
            ..
        }
    );
    let synthetic = note || look.fill == Fill::Semi || (look.fill == Fill::Solid && look.bg.is_none());
    let mut p = Map::new();
    if let Some(style) = look.style {
        p.insert("style".into(), json!(style_name(style)));
    }
    if synthetic {
        let fill = FILLS.iter().find(|(_, f)| *f == look.fill).map_or("none", |(n, _)| n);
        p.insert("fill".into(), json!(fill));
        p.insert("autoBg".into(), json!(look.bg.is_none()));
    }
    if note {
        p.insert("kind".into(), json!("note"));
    }
    if look.align.name().is_none() {
        let two = |v: f32| (f64::from(v) * 100.0).round() / 100.0;
        p.insert("align".into(), json!([two(look.align.x), two(look.align.y)]));
    }
    (!p.is_empty()).then(|| json!({"pliego": p}))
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
    let by_id: HashMap<&str, &Item> = doc.items.iter().map(|i| (i.id.as_str(), i)).collect();
    let mut used: HashSet<String> = doc.items.iter().map(|i| i.id.clone()).collect();
    let mut arrows_of: HashMap<&str, Vec<&str>> = HashMap::new();
    for item in &doc.items {
        if let Shape::Arrow { from, to } = &item.shape {
            for end in [from, to] {
                if let End::Item(target) = end
                    && by_id.get(target.as_str()).is_some_and(|i| bindable(i))
                {
                    let list = arrows_of.entry(target.as_str()).or_default();
                    if list.last() != Some(&item.id.as_str()) {
                        list.push(&item.id);
                    }
                }
            }
        }
    }

    let mut elements = Vec::new();
    for item in &doc.items {
        let look = &item.look;
        let has_label = match &item.shape {
            Shape::Rect { kind, .. } => *kind != RectKind::Frame && item.label.is_some(),
            Shape::Arrow { .. } => item.label.is_some(),
            _ => false,
        };
        let label_id = has_label.then(|| fresh(&mut used, &item.id));
        let mut bound: Vec<Value> = label_id.iter().map(|l| json!({"id": l, "type": "text"})).collect();
        for arrow in arrows_of.get(item.id.as_str()).into_iter().flatten() {
            bound.push(json!({"id": arrow, "type": "arrow"}));
        }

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
            Shape::Path { kind, points } => {
                let g = path_bounds(points);
                let (x0, y0) = points.first().map_or((0.0, 0.0), |p| (f64::from(p.0), f64::from(p.1)));
                let name = if *kind == PathKind::Line { "line" } else { "freedraw" };
                let mut el = common(&item.id, name, (x0, y0, g.2, g.3), look, look.color, fill_of(look));
                let relative: Vec<_> = points
                    .iter()
                    .map(|p| [f64::from(p.0) - x0, f64::from(p.1) - y0])
                    .collect();
                el.insert("points".into(), json!(relative));
                el.insert("lastCommittedPoint".into(), Value::Null);
                if *kind == PathKind::Line {
                    for key in ["startBinding", "endBinding", "startArrowhead", "endArrowhead"] {
                        el.insert(key.into(), Value::Null);
                    }
                } else {
                    el.insert("pressures".into(), json!([]));
                    el.insert("simulatePressure".into(), json!(true));
                }
                (el, g)
            }
            Shape::Arrow { from, to } => {
                let center = |end: &End| match end {
                    End::Point(x, y) => (f64::from(*x), f64::from(*y)),
                    End::Item(id) => by_id
                        .get(id.as_str())
                        .and_then(|i| bounds(i))
                        .map_or((0.0, 0.0), |(x, y, w, h)| (x + w / 2.0, y + h / 2.0)),
                };
                let (cf, ct) = (center(from), center(to));
                let anchor = |end: &End, own, toward| match end {
                    End::Item(id) => by_id.get(id.as_str()).map_or(own, |i| edge(i, own, toward)),
                    End::Point(..) => own,
                };
                let (start, finish) = (anchor(from, cf, ct), anchor(to, ct, cf));
                let (dx, dy) = (finish.0 - start.0, finish.1 - start.1);
                let g = (start.0, start.1, dx.abs(), dy.abs());
                let binding = |end: &End| match end {
                    End::Item(id) if by_id.get(id.as_str()).is_some_and(|i| bindable(i)) => {
                        json!({"elementId": id, "focus": 0, "gap": 1})
                    }
                    _ => Value::Null,
                };
                let (at_start, at_end) = match look.head {
                    Head::None => (false, false),
                    Head::Start => (true, false),
                    Head::End => (false, true),
                    Head::Both => (true, true),
                };
                let head = |on: bool| if on { json!("arrow") } else { Value::Null };
                let mut el = common(&item.id, "arrow", g, look, look.color, fill_of(look));
                el.insert("roundness".into(), json!({"type": 2}));
                el.insert("points".into(), json!([[0.0, 0.0], [dx, dy]]));
                el.insert("lastCommittedPoint".into(), Value::Null);
                el.insert("startBinding".into(), binding(from));
                el.insert("endBinding".into(), binding(to));
                el.insert("startArrowhead".into(), head(at_start));
                el.insert("endArrowhead".into(), head(at_end));
                el.insert("elbowed".into(), json!(false));
                (el, g)
            }
        };
        if let Some(custom) = custom_data(item) {
            el.insert("customData".into(), custom);
        }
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

    let mut app_state = object(json!({"viewBackgroundColor": "#fbfaf7"}));
    if doc.style != Style::Sketch {
        app_state.insert("pliego".into(), json!({"style": style_name(doc.style)}));
    }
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

fn num(o: &Obj, key: &str) -> f64 {
    o.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

fn txt<'a>(o: &'a Obj, key: &str) -> &'a str {
    o.get(key).and_then(Value::as_str).unwrap_or("")
}

fn color_of(o: &Obj, key: &str) -> Option<Color> {
    let rgb = u32::from_str_radix(txt(o, key).strip_prefix('#')?.get(..6)?, 16).ok()?;
    Some(
        PALETTE_HEX
            .iter()
            .find(|(_, v)| *v == rgb)
            .map_or(Color::Rgb(rgb), |(p, _)| Color::Named(*p)),
    )
}

fn points(o: &Obj) -> Vec<(f64, f64)> {
    let pair = |p: &Value| Some((p.get(0)?.as_f64()?, p.get(1)?.as_f64()?));
    o.get("points")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |a| a.iter().filter_map(pair).collect())
}

/// Texto de un elemento `text`: el original, sin los saltos que añade el ajuste de línea.
fn text_of(o: &Obj) -> String {
    let original = txt(o, "originalText");
    (if original.is_empty() { txt(o, "text") } else { original }).to_string()
}

fn font_of(o: &Obj) -> Font {
    match o.get("fontFamily").and_then(Value::as_i64) {
        Some(2 | 6) => Font::Sans,
        Some(3 | 8) => Font::Mono,
        _ => Font::Hand,
    }
}

fn align_of(o: &Obj) -> Align {
    let col = match txt(o, "textAlign") {
        "left" => 0,
        "right" => 2,
        _ => 1,
    };
    let row = match txt(o, "verticalAlign") {
        "top" => 0,
        "bottom" => 2,
        _ => 1,
    };
    Align::ALL[row * 3 + col]
}

/// Id de pliego a partir de uno de Excalidraw: lo inválido pasa a `_`.
fn clean_id(id: &str) -> String {
    let id: String = id
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '_' | '-' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if id.is_empty() { "_".into() } else { id }
}

/// Un elemento de Excalidraw ya filtrado, con el texto que lo etiqueta si lo tiene.
fn convert(o: &Obj, label: Option<&Obj>, id: String, targets: &HashMap<&str, &str>) -> Item {
    let kind = txt(o, "type");
    let color = color_of(o, "strokeColor").unwrap_or(Color::Named(Palette::Black));
    let size = if kind == "text" {
        let font = num(o, "fontSize");
        let nearest = (0..4).min_by(|a, b| (FONT_SIZES[*a] - font).abs().total_cmp(&(FONT_SIZES[*b] - font).abs()));
        SIZES[nearest.unwrap_or(1)]
    } else {
        match num(o, "strokeWidth") {
            w if w <= 1.5 => Size::S,
            w if w <= 3.0 => Size::M,
            w if w <= 4.0 => Size::L,
            _ => Size::Xl,
        }
    };
    let mut look = Look {
        color,
        dash: match txt(o, "strokeStyle") {
            "dashed" => Dash::Dashed,
            "dotted" => Dash::Dotted,
            _ => Dash::Solid,
        },
        size,
        rough: num(o, "roughness").clamp(0.0, 2.0) as u8,
        angle: num(o, "angle").to_degrees() as f32,
        ..Look::default()
    };
    if kind != "text"
        && let Some(bg) = color_of(o, "backgroundColor")
    {
        look.fill = match txt(o, "fillStyle") {
            "solid" => Fill::Solid,
            "cross-hatch" => Fill::Cross,
            _ => Fill::Hachure,
        };
        look.bg = (bg != color).then_some(bg);
    }
    let custom = o
        .get("customData")
        .and_then(|c| c.get("pliego"))
        .and_then(Value::as_object);
    if let Some(p) = custom {
        look.style = STYLES.iter().find(|(n, _)| *n == txt(p, "style")).map(|(_, s)| *s);
        if let Some((_, fill)) = FILLS.iter().find(|(n, _)| *n == txt(p, "fill")) {
            look.fill = *fill;
        }
        if p.get("autoBg").and_then(Value::as_bool) == Some(true) {
            look.bg = None;
        }
    }
    let free = custom
        .and_then(|p| p.get("align"))
        .and_then(Value::as_array)
        .and_then(|a| Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?)));

    let mut text = label.map(text_of).filter(|t| !t.is_empty());
    if let Some(t) = label {
        look.font = font_of(t);
        // El punto libre guardado vale solo si en Excalidraw no se cambió la alineación.
        let named = align_of(t);
        look.align = free
            .map(|(x, y)| Align {
                x: x.clamp(0.0, 1.0) as f32,
                y: y.clamp(0.0, 1.0) as f32,
            })
            .filter(|a| a.cell() == named.cell())
            .unwrap_or(named);
        look.text = color_of(t, "strokeColor").filter(|c| *c != color);
    }

    let (x, y) = (num(o, "x"), num(o, "y"));
    let absolute: Vec<(f64, f64)> = points(o).into_iter().map(|(px, py)| (x + px, y + py)).collect();
    let shape = match kind {
        "text" => {
            look.font = font_of(o);
            text = Some(text_of(o));
            Shape::Text {
                x: x as f32,
                y: y as f32,
            }
        }
        "arrow" => {
            let end = |key: &str, at: Option<&(f64, f64)>| {
                let target = o.get(key).and_then(|b| b.get("elementId")).and_then(Value::as_str);
                let (px, py) = at.copied().unwrap_or((x, y));
                target
                    .and_then(|t| targets.get(t))
                    .map_or(End::Point(px as f32, py as f32), |t| End::Item((*t).to_string()))
            };
            let heads = |key: &str| o.get(key).is_some_and(|v| !v.is_null());
            look.head = match (heads("startArrowhead"), heads("endArrowhead")) {
                (false, false) => Head::None,
                (true, false) => Head::Start,
                (false, true) => Head::End,
                (true, true) => Head::Both,
            };
            Shape::Arrow {
                from: end("startBinding", absolute.first()),
                to: end("endBinding", absolute.last()),
            }
        }
        "line" | "freedraw" => Shape::Path {
            kind: if kind == "line" { PathKind::Line } else { PathKind::Ink },
            points: absolute.iter().map(|p| (p.0 as f32, p.1 as f32)).collect(),
        },
        _ => {
            let kind = match kind {
                "ellipse" => RectKind::Ellipse,
                "diamond" => RectKind::Diamond,
                "frame" => {
                    text = Some(txt(o, "name").to_string()).filter(|n| !n.is_empty());
                    RectKind::Frame
                }
                _ if custom.is_some_and(|p| txt(p, "kind") == "note") => RectKind::Note,
                _ => RectKind::Box,
            };
            Shape::Rect {
                kind,
                x: x as f32,
                y: y as f32,
                w: num(o, "width").abs() as f32,
                h: num(o, "height").abs() as f32,
            }
        }
    };
    Item {
        id,
        shape,
        label: text,
        look,
    }
}

/// Lee un archivo `.excalidraw`. Devuelve el tablero y cuántos elementos se saltaron:
/// borrados, imágenes, embebidos y lo que no tiene equivalente.
pub fn from_excalidraw(json: &str) -> Result<(Doc, usize), String> {
    let root: Value = serde_json::from_str(json)
        .map_err(|e| format!("JSON inválido (línea {}, columna {})", e.line(), e.column()))?;
    if let Some(kind) = root.get("type").and_then(Value::as_str)
        && kind != "excalidraw"
    {
        return Err(format!("no es un archivo de Excalidraw: el tipo es «{kind}»"));
    }
    let all = root
        .get("elements")
        .and_then(Value::as_array)
        .ok_or("no es un archivo de Excalidraw: falta la lista «elements»")?;

    let mut skipped = 0;
    let mut kept: Vec<&Obj> = Vec::new();
    for value in all {
        let supported = value.as_object().filter(|o| {
            let kind = txt(o, "type");
            let deleted = o.get("isDeleted").and_then(Value::as_bool) == Some(true);
            let known = matches!(
                kind,
                "rectangle" | "ellipse" | "diamond" | "frame" | "arrow" | "line" | "freedraw" | "text"
            );
            let short = matches!(kind, "arrow" | "line" | "freedraw") && points(o).len() < 2;
            known && !deleted && !short
        });
        match supported {
            Some(o) => kept.push(o),
            None => skipped += 1,
        }
    }

    // Ids originales; un elemento sin id recibe uno por su posición.
    let origin: Vec<String> = kept
        .iter()
        .enumerate()
        .map(|(i, o)| {
            Some(txt(o, "id"))
                .filter(|s| !s.is_empty())
                .map_or(format!("e{i}"), str::to_string)
        })
        .collect();
    // Cada contenedor toma el primer texto que lo nombra; el resto queda suelto.
    let containers: HashSet<&str> = kept
        .iter()
        .zip(&origin)
        .filter(|(o, _)| matches!(txt(o, "type"), "rectangle" | "ellipse" | "diamond" | "arrow"))
        .map(|(_, id)| id.as_str())
        .collect();
    let mut label_of: HashMap<&str, usize> = HashMap::new();
    for (i, o) in kept.iter().enumerate() {
        if txt(o, "type") == "text"
            && let Some(container) = o.get("containerId").and_then(Value::as_str)
            && containers.contains(container)
        {
            label_of.entry(container).or_insert(i);
        }
    }
    let consumed: HashSet<usize> = label_of.values().copied().collect();
    let indices: Vec<usize> = (0..kept.len()).filter(|i| !consumed.contains(i)).collect();

    // Los ids válidos se conservan; los demás se limpian sin chocar con ninguno.
    let mut used: HashSet<String> = HashSet::new();
    let mut finals: HashMap<usize, String> = HashMap::new();
    for &i in &indices {
        if valid_id(&origin[i]) && used.insert(origin[i].clone()) {
            finals.insert(i, origin[i].clone());
        }
    }
    for &i in &indices {
        finals.entry(i).or_insert_with(|| {
            let mut id = clean_id(&origin[i]);
            while !used.insert(id.clone()) {
                id.push('_');
            }
            id
        });
    }

    // Una flecha solo se une a figuras y textos que llegan como elemento.
    let mut targets: HashMap<&str, &str> = HashMap::new();
    for &i in &indices {
        if !matches!(txt(kept[i], "type"), "arrow" | "line" | "freedraw") {
            targets.entry(origin[i].as_str()).or_insert(finals[&i].as_str());
        }
    }

    let items = indices
        .iter()
        .map(|&i| {
            let label = label_of.get(origin[i].as_str()).map(|&t| kept[t]);
            convert(kept[i], label, finals[&i].clone(), &targets)
        })
        .collect();
    let style = root
        .pointer("/appState/pliego/style")
        .and_then(Value::as_str)
        .and_then(|name| STYLES.iter().find(|(n, _)| *n == name))
        .map_or(Style::default(), |(_, s)| *s);
    Ok((Doc { style, items }, skipped))
}
