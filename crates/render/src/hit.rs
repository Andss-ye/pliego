//! Qué elemento hay bajo un punto del mundo, y la caja exacta de cada uno.

use pliego_core::{Doc, Item, RectKind, Shape};

use crate::{font_size, shapes, stroke_width};

/// Caja exacta de un elemento en el mundo (x0, y0, x1, y1), sin márgenes.
pub fn extent(doc: &Doc, item: &Item) -> Option<(f32, f32, f32, f32)> {
    match &item.shape {
        Shape::Rect { x, y, w, h, .. } => Some((*x, *y, x + w, y + h)),
        Shape::Text { x, y } => {
            let label = item.label.as_deref().unwrap_or("");
            let size = font_size(item.look.size);
            let longest = label.lines().map(|l| l.chars().count()).max().unwrap_or(0).max(1) as f32;
            let lines = label.lines().count().max(1) as f32;
            Some((*x, *y, x + longest * size * 0.55, y + lines * size * 1.3))
        }
        Shape::Path { points, .. } => points.iter().fold(None, |b, &(px, py)| {
            let (x0, y0, x1, y1) = b.unwrap_or((px, py, px, py));
            Some((x0.min(px), y0.min(py), x1.max(px), y1.max(py)))
        }),
        Shape::Arrow { .. } => {
            let (a, b) = shapes::ends(doc, item)?;
            Some((a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)))
        }
    }
}

/// Índice del elemento más alto bajo (x, y), con `tol` unidades de margen para trazos finos.
/// El interior de un marco está vacío: se elige por su borde o su título.
pub fn hit(doc: &Doc, x: f32, y: f32, tol: f32) -> Option<usize> {
    hit_except(doc, x, y, tol, "")
}

/// Como `hit`, pero sin ver el elemento `skip`: el que se está dibujando no se tapa a sí mismo.
pub fn hit_except(doc: &Doc, x: f32, y: f32, tol: f32, skip: &str) -> Option<usize> {
    doc.items.iter().rposition(|item| {
        if item.id == skip {
            return false;
        }
        let tol = tol + stroke_width(item.look.size) / 2.0;
        match &item.shape {
            Shape::Rect {
                kind: RectKind::Frame,
                x: fx,
                y: fy,
                w,
                h,
            } => {
                let near_border = inside((x, y), (fx - tol, fy - tol, fx + w + tol, fy + h + tol))
                    && !inside((x, y), (fx + tol, fy + tol, fx + w - tol, fy + h - tol));
                let title = inside((x, y), (*fx, fy - 36.0, fx + w, *fy));
                near_border || title
            }
            Shape::Rect { .. } | Shape::Text { .. } => extent(doc, item)
                .is_some_and(|(x0, y0, x1, y1)| inside((x, y), (x0 - tol, y0 - tol, x1 + tol, y1 + tol))),
            Shape::Path { points, .. } => points.windows(2).any(|s| distance((x, y), s[0], s[1]) <= tol),
            Shape::Arrow { .. } => shapes::ends(doc, item).is_some_and(|(a, b)| distance((x, y), a, b) <= tol),
        }
    })
}

fn inside(p: (f32, f32), (x0, y0, x1, y1): (f32, f32, f32, f32)) -> bool {
    p.0 >= x0 && p.0 <= x1 && p.1 >= y0 && p.1 <= y1
}

/// Distancia de `p` al segmento `a`–`b`.
fn distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}
