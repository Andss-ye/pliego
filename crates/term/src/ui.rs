//! Interfaz del editor dibujada sobre el tablero: barra de herramientas abajo al centro,
//! panel de estilo arriba a la derecha, menú ☰, menú del clic derecho, zoom, avisos
//! y marcas de selección.

use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Hand,
    Select,
    Box,
    Ellipse,
    Diamond,
    Arrow,
    Line,
    Pen,
    Text,
    Note,
    Eraser,
}

/// Marcas sobre el tablero, en píxeles de pantalla.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overlay {
    /// Recuadro de cada elemento seleccionado (x0, y0, x1, y1).
    pub selected: Vec<(f32, f32, f32, f32)>,
    /// Asas para cambiar el tamaño, en el centro de cada una.
    pub handles: Vec<(f32, f32)>,
    /// Recuadro de selección mientras se arrastra en vacío.
    pub marquee: Option<(f32, f32, f32, f32)>,
    /// Elemento bajo el mouse.
    pub hover: Option<(f32, f32, f32, f32)>,
}

const ACCENT: u32 = 0x4f46e5;

/// Dibuja las marcas de selección, las asas, el recuadro de selección y el resaltado.
pub fn draw_overlay(pixmap: &mut Pixmap, overlay: &Overlay, scale: f32) {
    let s = scale;
    let rect = |(a, b, c, d): (f32, f32, f32, f32), pad: f32| {
        let mut ic = Ic::new(0.0, 0.0, 1.0);
        ic.rect(
            a.min(c) - pad,
            b.min(d) - pad,
            (c - a).abs() + 2.0 * pad,
            (d - b).abs() + 2.0 * pad,
        );
        ic
    };
    if let Some(m) = overlay.marquee {
        fill(pixmap, rect(m, 0.0), color(ACCENT, 0.08));
        stroke(pixmap, rect(m, 0.0), s, color(ACCENT, 1.0));
    }
    if let Some(h) = overlay.hover {
        stroke(pixmap, rect(h, 4.0 * s), 1.5 * s, color(ACCENT, 0.4));
    }
    for &b in &overlay.selected {
        stroke(pixmap, rect(b, 4.0 * s), 1.5 * s, color(ACCENT, 1.0));
    }
    for &(x, y) in &overlay.handles {
        let b = (x - 4.0 * s, y - 4.0 * s, x + 4.0 * s, y + 4.0 * s);
        fill(pixmap, rect(b, 0.0), color(0xffffff, 1.0));
        stroke(pixmap, rect(b, 0.0), 1.5 * s, color(ACCENT, 1.0));
    }
}

fn color(hex: u32, alpha: f32) -> Color {
    let [_, r, g, b] = hex.to_be_bytes();
    Color::from_rgba8(r, g, b, (alpha * 255.0) as u8)
}

fn paint(c: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c);
    p.anti_alias = true;
    p
}

thread_local! {
    /// Esquina de pantalla del lienzo en que se dibuja la interfaz: (0, 0) si es la pantalla entera.
    static ORIGIN: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((0.0, 0.0)) };
}

fn shift() -> Transform {
    let (x, y) = ORIGIN.get();
    Transform::from_translate(-x, -y)
}

fn fill(pm: &mut Pixmap, ic: Ic, c: Color) {
    if let Some(path) = ic.finish() {
        pm.fill_path(&path, &paint(c), FillRule::Winding, shift(), None);
    }
}

fn stroke(pm: &mut Pixmap, ic: Ic, width: f32, c: Color) {
    let st = Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    if let Some(path) = ic.finish() {
        pm.stroke_path(&path, &paint(c), &st, shift(), None);
    }
}

/// Constructor de trazados en una cuadrícula de 20 × 20 puntos con origen (ox, oy) y escala k.
#[derive(Clone)]
struct Ic {
    pb: PathBuilder,
    ox: f32,
    oy: f32,
    k: f32,
}

impl Ic {
    fn new(ox: f32, oy: f32, k: f32) -> Self {
        Ic {
            pb: PathBuilder::new(),
            ox,
            oy,
            k,
        }
    }
    fn p(&self, x: f32, y: f32) -> (f32, f32) {
        (self.ox + x * self.k, self.oy + y * self.k)
    }
    fn m(&mut self, x: f32, y: f32) -> &mut Self {
        let (x, y) = self.p(x, y);
        self.pb.move_to(x, y);
        self
    }
    fn l(&mut self, x: f32, y: f32) -> &mut Self {
        let (x, y) = self.p(x, y);
        self.pb.line_to(x, y);
        self
    }
    fn z(&mut self) -> &mut Self {
        self.pb.close();
        self
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32) -> &mut Self {
        self.m(x, y).l(x + w, y).l(x + w, y + h).l(x, y + h).z()
    }
    fn finish(self) -> Option<Path> {
        self.pb.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dibujar_no_falla_en_pixmaps_grandes_ni_diminutos() {
        let overlay = Overlay {
            selected: vec![(10.0, 10.0, 60.0, 40.0)],
            handles: vec![(10.0, 10.0), (60.0, 40.0)],
            marquee: Some((90.0, 80.0, 20.0, 5.0)),
            hover: Some((0.0, 0.0, 5.0, 5.0)),
        };
        for (w, h) in [(1200, 800), (10, 10)] {
            let mut pm = Pixmap::new(w, h).unwrap();
            draw_overlay(&mut pm, &overlay, 2.0);
        }
    }
}
