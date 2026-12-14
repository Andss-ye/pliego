//! Geometría de cada elemento: contornos, rellenos y puntas de flecha en coordenadas del mundo.

use perfect_freehand::{InputPoint, StrokeOptions, get_stroke};
use pliego_core::{Dash, Doc, End, Fill, Head, Item, PathKind, RectKind, Shape, Style};
use roughr::core::{FillStyle, OpSetType, OpType, OptionsBuilder};
use roughr::generator::Generator;
use roughr::{Point2D, Srgba};
use tiny_skia::{Path, PathBuilder, Transform};

use crate::{Op, color, fill_color, stroke_width};

type Pt = (f32, f32);

/// Caja que ocupa un elemento en el mundo, con margen para el trazo y el texto.
pub fn bounds(doc: &Doc, item: &Item) -> Option<(f32, f32, f32, f32)> {
    let (x0, y0, x1, y1) = match &item.shape {
        Shape::Rect { x, y, w, h, .. } => {
            let r = (w.hypot(*h) - w.min(*h)) / 2.0 * (item.look.angle != 0.0) as u8 as f32;
            (x - r, y - r - 40.0, x + w + r, y + h + r)
        }
        Shape::Text { x, y } => {
            let lines = item.label.as_deref().unwrap_or("").lines().count().max(1) as f32;
            let longest = item
                .label
                .as_deref()
                .unwrap_or("")
                .lines()
                .map(str::len)
                .max()
                .unwrap_or(0) as f32;
            let size = crate::font_size(item.look.size);
            (*x, *y, x + longest * size * 0.6, y + lines * size * 1.3)
        }
        Shape::Path { points, .. } => points.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| {
            (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
        }),
        Shape::Arrow { .. } => {
            let (a, b) = ends(doc, item)?;
            (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
        }
    };
    // El texto puede salirse de la figura: más ancho que su caja, el título de un marco o la
    // etiqueta en medio de una flecha.
    let (x0, y0, x1, y1) = match crate::label_extent(doc, item) {
        Some(t) => (x0.min(t.0), y0.min(t.1), x1.max(t.2), y1.max(t.3)),
        None => (x0, y0, x1, y1),
    };
    let m = 20.0;
    Some((x0 - m, y0 - m, x1 + m, y1 + m))
}

/// Extremos de una flecha ya recortados al borde de las formas que une.
pub fn ends(doc: &Doc, item: &Item) -> Option<(Pt, Pt)> {
    let Shape::Arrow { from, to } = &item.shape else {
        return None;
    };
    let target = |end: &End| match end {
        End::Point(x, y) => Some(((*x, *y), None)),
        End::Item(id) => {
            let it = doc.items.iter().find(|i| &i.id == id)?;
            match &it.shape {
                Shape::Rect { kind, x, y, w, h } => Some(((x + w / 2.0, y + h / 2.0), Some((*kind, *w, *h)))),
                Shape::Text { x, y } => Some(((*x, *y), None)),
                Shape::Path { points, .. } => points.first().map(|p| (*p, None)),
                Shape::Arrow { .. } => None,
            }
        }
    };
    let (a, ka) = target(from)?;
    let (b, kb) = target(to)?;
    let (ca, cb) = (clip(a, b, ka), clip(b, a, kb));
    // Si las formas están tan cerca que los extremos recortados se cruzan, se unen los centros.
    let forward = (cb.0 - ca.0) * (b.0 - a.0) + (cb.1 - ca.1) * (b.1 - a.1) > 0.0;
    Some(if forward { (ca, cb) } else { (a, b) })
}

/// Mueve `p`, centro de una forma, hasta su borde en dirección a `toward`, con un pequeño espacio.
fn clip(p: Pt, toward: Pt, shape: Option<(RectKind, f32, f32)>) -> Pt {
    let Some((kind, w, h)) = shape else { return p };
    let (dx, dy) = (toward.0 - p.0, toward.1 - p.1);
    let len = dx.hypot(dy);
    if len < 1e-3 {
        return p;
    }
    let (ux, uy) = (dx / len, dy / len);
    let (hw, hh) = (w / 2.0, h / 2.0);
    let t = match kind {
        RectKind::Ellipse => 1.0 / ((ux / hw).powi(2) + (uy / hh).powi(2)).sqrt(),
        RectKind::Diamond => 1.0 / (ux.abs() / hw + uy.abs() / hh),
        _ => (hw / ux.abs().max(1e-6)).min(hh / uy.abs().max(1e-6)),
    };
    let t = (t + 8.0).min(len);
    (p.0 + ux * t, p.1 + uy * t)
}

pub fn build(doc: &Doc, item: &Item) -> Vec<Op> {
    let look = &item.look;
    let style = look.style.unwrap_or(doc.style);
    let width = stroke_width(look.size);
    let ink = color(look.color);
    let dash = match look.dash {
        Dash::Solid => None,
        Dash::Dashed => Some(vec![width * 4.0, width * 3.0]),
        Dash::Dotted => Some(vec![0.01, width * 2.5]),
    };
    let seed = seed(&item.id);
    let mut ops = Vec::new();
    match &item.shape {
        Shape::Rect {
            kind: RectKind::Frame,
            x,
            y,
            w,
            h,
        } => {
            ops.push(Op::Stroke(polygon(&rect(*x, *y, *w, *h), true), 1.0, 0xadb5bd, None));
        }
        Shape::Rect { kind, x, y, w, h } => {
            let outline = match kind {
                RectKind::Ellipse => ellipse(x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0),
                RectKind::Diamond => vec![
                    (x + w / 2.0, *y),
                    (x + w, y + h / 2.0),
                    (x + w / 2.0, y + h),
                    (*x, y + h / 2.0),
                ],
                _ => rect(*x, *y, *w, *h),
            };
            let note = *kind == RectKind::Note;
            if look.fill != Fill::None || note {
                let fill = fill_color(item);
                match (style, look.fill) {
                    (Style::Sketch, Fill::Hachure | Fill::Cross) => {
                        let fs = if look.fill == Fill::Cross {
                            FillStyle::CrossHatch
                        } else {
                            FillStyle::Hachure
                        };
                        ops.extend(rough(
                            &outline,
                            *kind == RectKind::Ellipse,
                            seed,
                            look.rough,
                            width,
                            None,
                            Some((fill, fs)),
                            true,
                        ));
                    }
                    _ => ops.push(Op::Fill(polygon(&outline, true), fill, 255)),
                }
            }
            if !note {
                ops.extend(outline_ops(
                    style,
                    &outline,
                    true,
                    *kind == RectKind::Ellipse,
                    seed,
                    look.rough,
                    width,
                    ink,
                    dash,
                ));
            }
            if look.angle != 0.0 {
                let ts = Transform::from_rotate_at(look.angle, x + w / 2.0, y + h / 2.0);
                ops = ops.into_iter().filter_map(|op| rotate(op, ts)).collect();
            }
        }
        Shape::Text { .. } => {}
        Shape::Path {
            kind: PathKind::Ink,
            points,
        } => {
            ops.push(Op::Fill(freehand(points, width * 1.6, 0.5, false), ink, 255));
        }
        Shape::Path {
            kind: PathKind::Line,
            points,
        } => {
            ops.extend(outline_ops(
                style, points, false, false, seed, look.rough, width, ink, dash,
            ));
        }
        Shape::Arrow { .. } => {
            let Some((a, b)) = ends(doc, item) else { return ops };
            ops.extend(outline_ops(
                style,
                &[a, b],
                false,
                false,
                seed,
                look.rough,
                width,
                ink,
                dash,
            ));
            let head = |tip: Pt, from: Pt| {
                let ang = (tip.1 - from.1).atan2(tip.0 - from.0);
                let len = (10.0 + width * 3.0).min((tip.0 - from.0).hypot(tip.1 - from.1) / 2.0);
                let side = |d: f32| (tip.0 - len * (ang + d).cos(), tip.1 - len * (ang + d).sin());
                vec![side(0.45), tip, side(-0.45)]
            };
            let mut heads = Vec::new();
            if matches!(look.head, Head::End | Head::Both) {
                heads.push(head(b, a));
            }
            if matches!(look.head, Head::Start | Head::Both) {
                heads.push(head(a, b));
            }
            for h in heads {
                ops.extend(outline_ops(
                    style,
                    &h,
                    false,
                    false,
                    seed ^ 0x5bd1,
                    look.rough,
                    width,
                    ink,
                    None,
                ));
            }
        }
    }
    ops
}

#[allow(clippy::too_many_arguments)]
fn outline_ops(
    style: Style,
    pts: &[Pt],
    closed: bool,
    smooth: bool,
    seed: u64,
    rough_level: u8,
    width: f32,
    ink: u32,
    dash: Option<Vec<f32>>,
) -> Vec<Op> {
    match (style, &dash) {
        (Style::Sketch, _) => rough(pts, smooth, seed, rough_level, width, Some((ink, dash)), None, closed),
        (Style::Draw, None) => {
            let mut path = wobble(pts, closed, seed);
            if closed {
                path.push(path[0]);
            }
            vec![Op::Fill(freehand(&path, width * 1.5, 0.15, closed), ink, 255)]
        }
        _ => vec![Op::Stroke(polygon(pts, closed), width, ink, dash)],
    }
}

/// Trazo de boceto con roughr: contorno y, si se pide, relleno rayado.
#[allow(clippy::too_many_arguments)]
fn rough(
    pts: &[Pt],
    smooth: bool,
    seed: u64,
    level: u8,
    width: f32,
    stroke: Option<(u32, Option<Vec<f32>>)>,
    fill: Option<(u32, FillStyle)>,
    closed: bool,
) -> Vec<Op> {
    let mut builder = OptionsBuilder::default();
    builder
        .seed(seed)
        .roughness(level as f32 * 0.9 + 0.3)
        .stroke_width(width)
        .fill_weight(width * 0.6)
        .hachure_gap(width * 4.0);
    if let Some((c, fs)) = fill {
        builder.fill(srgba(c)).fill_style(fs);
    }
    let options = builder.build().ok();
    let generator = Generator::default();
    let points: Vec<Point2D<f32>> = pts.iter().map(|p| Point2D::new(p.0, p.1)).collect();
    let drawable = if smooth {
        let (x0, y0, x1, y1) = pts.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| {
            (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
        });
        generator.ellipse((x0 + x1) / 2.0, (y0 + y1) / 2.0, x1 - x0, y1 - y0, &options)
    } else if closed {
        generator.polygon(&points, &options)
    } else {
        generator.linear_path(&points, false, &options)
    };
    let mut ops = Vec::new();
    for set in &drawable.sets {
        let mut pb = PathBuilder::new();
        for op in &set.ops {
            let d = &op.data;
            match op.op {
                OpType::Move => pb.move_to(d[0], d[1]),
                OpType::LineTo => pb.line_to(d[0], d[1]),
                OpType::BCurveTo => pb.cubic_to(d[0], d[1], d[2], d[3], d[4], d[5]),
            }
        }
        let Some(path) = pb.finish() else { continue };
        match set.op_set_type {
            OpSetType::Path => {
                if let Some((c, dash)) = &stroke {
                    ops.push(Op::Stroke(path, width, *c, dash.clone()));
                }
            }
            OpSetType::FillPath => {
                if let Some((c, _)) = fill {
                    ops.push(Op::Fill(path, c, 255));
                }
            }
            OpSetType::FillSketch => {
                if let Some((c, _)) = fill {
                    ops.push(Op::Stroke(path, width * 0.6, c, None));
                }
            }
        }
    }
    ops
}

/// Contorno de tinta con perfect-freehand, como polígono para rellenar.
fn freehand(pts: &[Pt], size: f32, thinning: f32, closed: bool) -> Path {
    let input: Vec<InputPoint> = pts
        .iter()
        .map(|p| InputPoint::Array([p.0 as f64, p.1 as f64], None))
        .collect();
    let options = StrokeOptions {
        size: Some(size as f64),
        thinning: Some(thinning as f64),
        smoothing: Some(0.5),
        streamline: Some(0.5),
        simulate_pressure: Some(thinning > 0.3),
        last: Some(true),
        closed: Some(closed),
        ..StrokeOptions::default()
    };
    let outline: Vec<Pt> = get_stroke(&input, &options)
        .iter()
        .map(|p| (p[0] as f32, p[1] as f32))
        .collect();
    polygon(&outline, true)
}

/// Puntos intermedios con un leve temblor de mano, estable para un mismo id.
fn wobble(pts: &[Pt], closed: bool, seed: u64) -> Vec<Pt> {
    let mut state = seed | 1;
    let mut rand = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % 1000) as f32 / 1000.0 - 0.5
    };
    let n = pts.len();
    let segments = if closed { n } else { n.saturating_sub(1) };
    let mut out = Vec::new();
    for i in 0..segments {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let steps = ((b.0 - a.0).hypot(b.1 - a.1) / 14.0).ceil().max(1.0) as usize;
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            out.push((
                a.0 + (b.0 - a.0) * t + rand() * 1.4,
                a.1 + (b.1 - a.1) * t + rand() * 1.4,
            ));
        }
    }
    if !closed && let Some(last) = pts.last() {
        out.push(*last);
    }
    out
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Vec<Pt> {
    vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
}

fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<Pt> {
    let n = 48;
    (0..n)
        .map(|i| {
            let t = i as f32 / n as f32 * std::f32::consts::TAU;
            (cx + rx * t.cos(), cy + ry * t.sin())
        })
        .collect()
}

fn polygon(pts: &[Pt], closed: bool) -> Path {
    let mut pb = PathBuilder::new();
    for (i, p) in pts.iter().enumerate() {
        if i == 0 {
            pb.move_to(p.0, p.1)
        } else {
            pb.line_to(p.0, p.1)
        }
    }
    if closed {
        pb.close();
    }
    pb.finish()
        .unwrap_or_else(|| PathBuilder::from_rect(tiny_skia::Rect::from_xywh(0.0, 0.0, 0.0001, 0.0001).unwrap()))
}

fn rotate(op: Op, ts: Transform) -> Option<Op> {
    Some(match op {
        Op::Fill(p, c, a) => Op::Fill(p.transform(ts)?, c, a),
        Op::Stroke(p, w, c, d) => Op::Stroke(p.transform(ts)?, w, c, d),
    })
}

fn srgba(c: u32) -> Srgba {
    Srgba::new(
        ((c >> 16) & 255) as f32 / 255.0,
        ((c >> 8) & 255) as f32 / 255.0,
        (c & 255) as f32 / 255.0,
        1.0,
    )
}

/// Semilla estable por id (FNV-1a): el mismo elemento siempre tiembla igual.
fn seed(id: &str) -> u64 {
    id.bytes()
        .fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

#[cfg(test)]
mod tests {
    use pliego_core::parse;

    #[test]
    fn arrow_between_close_boxes_still_points_forward() {
        for gap in ["110", "100", "60"] {
            let doc = parse(&format!(
                "pliego 1\nbox a 0 0 100 50\nbox b {gap} 0 100 50\narrow x a -> b\n"
            ))
            .unwrap();
            let ((ax, _), (bx, _)) = super::ends(&doc, &doc.items[2]).unwrap();
            assert!(bx > ax, "gap {gap}: {ax} → {bx}");
        }
    }
}
