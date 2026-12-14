//! Exportación del tablero a SVG: los mismos trazos que se pintan en pantalla y el texto como
//! contornos de letra, de modo que se ve igual sin la fuente instalada.

use std::fmt::Write;

use tiny_skia::{Path, PathSegment};
use ttf_parser::{Face, GlyphId, OutlineBuilder};

use crate::glyphs::{Glyphs, KALAM};
use crate::{Op, PAPER, label_spec, shapes};

/// Margen alrededor del contenido, en unidades del mundo.
const MARGIN: f32 = 20.0;

/// SVG del tablero (o solo de los elementos `only`), o `None` si no hay nada que dibujar.
pub fn svg(doc: &pliego_core::Doc, only: Option<&[String]>) -> Option<String> {
    let items: Vec<_> = doc
        .items
        .iter()
        .filter(|item| only.is_none_or(|ids| ids.contains(&item.id)))
        .collect();
    let (x0, y0, x1, y1) = items
        .iter()
        .filter_map(|item| shapes::bounds(doc, item))
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))?;
    let (x, y, w, h) = (x0 - MARGIN, y0 - MARGIN, x1 - x0 + 2.0 * MARGIN, y1 - y0 + 2.0 * MARGIN);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\" width=\"{}\" height=\"{}\">\n",
        num(x),
        num(y),
        num(w),
        num(h),
        num(w),
        num(h)
    );
    let _ = writeln!(
        out,
        "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#{PAPER:06x}\"/>",
        num(x),
        num(y),
        num(w),
        num(h)
    );
    let glyphs = Glyphs::default();
    let face = Face::parse(KALAM, 0).expect("la fuente embebida es válida");
    for item in items {
        for op in shapes::build(doc, item) {
            op_path(&mut out, &op);
        }
        let Some(l) = label_spec(doc, item) else { continue };
        if l.boxed {
            let (rx, ry, rw, rh) = glyphs.backdrop(l.text, l.x, l.y, l.size);
            let _ = writeln!(
                out,
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#{PAPER:06x}\"/>",
                num(rx),
                num(ry),
                num(rw),
                num(rh)
            );
        }
        let mut d = String::new();
        for (line, left, baseline) in glyphs.layout(l.text, l.x, l.y, l.size, l.at) {
            line_outline(&mut d, &face, line, left, baseline, l.size);
        }
        if !d.is_empty() {
            let _ = writeln!(out, "<path d=\"{d}\" fill=\"#{:06x}\"/>", l.color);
        }
    }
    out.push_str("</svg>\n");
    Some(out)
}

/// Escribe un trazo o relleno como `<path>`.
fn op_path(out: &mut String, op: &Op) {
    match op {
        Op::Fill(path, color, alpha) => {
            let opacity = if *alpha < 255 {
                format!(" fill-opacity=\"{}\"", num(*alpha as f32 / 255.0))
            } else {
                String::new()
            };
            let _ = writeln!(out, "<path d=\"{}\" fill=\"#{color:06x}\"{opacity}/>", path_d(path));
        }
        Op::Stroke(path, width, color, dash) => {
            let dash = dash.as_ref().map_or(String::new(), |d| {
                let d: Vec<_> = d.iter().map(|n| num(*n)).collect();
                format!(" stroke-dasharray=\"{}\"", d.join(" "))
            });
            let _ = writeln!(
                out,
                "<path d=\"{}\" fill=\"none\" stroke=\"#{color:06x}\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{dash}/>",
                path_d(path),
                num(*width)
            );
        }
    }
}

/// Atributo `d` de un camino de tiny-skia.
fn path_d(path: &Path) -> String {
    let mut d = String::new();
    for seg in path.segments() {
        match seg {
            PathSegment::MoveTo(p) => put(&mut d, 'M', &[p.x, p.y]),
            PathSegment::LineTo(p) => put(&mut d, 'L', &[p.x, p.y]),
            PathSegment::QuadTo(a, p) => put(&mut d, 'Q', &[a.x, a.y, p.x, p.y]),
            PathSegment::CubicTo(a, b, p) => put(&mut d, 'C', &[a.x, a.y, b.x, b.y, p.x, p.y]),
            PathSegment::Close => d.push('Z'),
        }
    }
    d
}

fn put(d: &mut String, cmd: char, nums: &[f32]) {
    d.push(cmd);
    let nums: Vec<_> = nums.iter().map(|n| num(*n)).collect();
    d.push_str(&nums.join(" "));
}

/// Número con dos decimales como máximo y sin ceros de sobra.
fn num(n: f32) -> String {
    let s = format!("{n:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// Contornos de una línea de texto con su esquina izquierda y su línea base.
fn line_outline(d: &mut String, face: &Face, line: &str, left: f32, baseline: f32, size: f32) {
    let scale = size / face.units_per_em() as f32;
    let mut pen = left;
    for c in line.chars() {
        let id = face.glyph_index(c).unwrap_or(GlyphId(0));
        let mut b = Outline {
            d,
            x: pen,
            y: baseline,
            scale,
        };
        face.outline_glyph(id, &mut b);
        pen += face.glyph_hor_advance(id).unwrap_or(0) as f32 * scale;
    }
}

/// Convierte el contorno de una letra a `d`, escalado y con el eje Y invertido.
struct Outline<'a> {
    d: &'a mut String,
    x: f32,
    y: f32,
    scale: f32,
}

impl Outline<'_> {
    fn pt(&self, x: f32, y: f32) -> [f32; 2] {
        [self.x + x * self.scale, self.y - y * self.scale]
    }
}

impl OutlineBuilder for Outline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        put(self.d, 'M', &self.pt(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        put(self.d, 'L', &self.pt(x, y));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, p) = (self.pt(x1, y1), self.pt(x, y));
        put(self.d, 'Q', &[a[0], a[1], p[0], p[1]]);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, p) = (self.pt(x1, y1), self.pt(x2, y2), self.pt(x, y));
        put(self.d, 'C', &[a[0], a[1], b[0], b[1], p[0], p[1]]);
    }
    fn close(&mut self) {
        self.d.push('Z');
    }
}
