//! Texto rasterizado con fontdue y guardado por letra y tamaño: Kalam (OFL) para el tablero,
//! Inter (OFL) para la interfaz. Las dos van recortadas a letras latinas.

use std::collections::HashMap;
use std::sync::OnceLock;

use fontdue::{Font, FontSettings, Metrics};
use tiny_skia::Pixmap;

pub(crate) const KALAM: &[u8] = include_bytes!("../fonts/Kalam-Regular.ttf");
const INTER: &[u8] = include_bytes!("../fonts/Inter-Medium.ttf");

pub struct Glyphs {
    /// La fuente se lee una sola vez por programa: cada `Glyphs` solo guarda su caché.
    font: &'static Font,
    cache: HashMap<(char, u32), (Metrics, Vec<u8>)>,
}

impl Default for Glyphs {
    fn default() -> Self {
        static FONT: OnceLock<Font> = OnceLock::new();
        Glyphs::with(&FONT, KALAM)
    }
}

impl Glyphs {
    /// Letra de la interfaz: menú, avisos y números de la barra.
    pub fn ui() -> Self {
        static FONT: OnceLock<Font> = OnceLock::new();
        Glyphs::with(&FONT, INTER)
    }

    fn with(once: &'static OnceLock<Font>, bytes: &[u8]) -> Self {
        let font = once
            .get_or_init(|| Font::from_bytes(bytes, FontSettings::default()).expect("la fuente embebida es válida"));
        Glyphs {
            font,
            cache: HashMap::new(),
        }
    }

    /// Si la fuente tiene la letra `c`; sin ella se dibujaría un hueco.
    pub fn has(&self, c: char) -> bool {
        self.font.lookup_glyph_index(c) != 0
    }

    /// Ancho de una línea en píxeles.
    pub fn width(&self, line: &str, size: f32) -> f32 {
        line.chars().map(|c| self.font.metrics(c, size).advance_width).sum()
    }

    /// Escribe `text` desde (x, y) arriba a la izquierda o, con `centered`, centrado en (x, y).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, pixmap: &mut Pixmap, text: &str, x: f32, y: f32, size: f32, color: u32, centered: bool) {
        let at = if centered { (0.5, 0.5) } else { (0.0, 0.0) };
        self.draw_at(pixmap, text, x, y, size, color, at);
    }

    /// Líneas de `text` con su esquina izquierda y su línea base, para que (x, y) caiga en el punto
    /// `at` de la caja: (0, 0) arriba a la izquierda, (0,5, 0,5) el centro, (1, 1) abajo a la derecha.
    /// Pantalla y SVG usan esta misma cuenta.
    pub(crate) fn layout<'a>(
        &self,
        text: &'a str,
        x: f32,
        y: f32,
        size: f32,
        at: (f32, f32),
    ) -> Vec<(&'a str, f32, f32)> {
        if size < 4.0 {
            return Vec::new();
        }
        let line_height = size * 1.25;
        let lines: Vec<&str> = text.split('\n').collect();
        let top = y - line_height * lines.len() as f32 * at.1;
        let ascent = self.font.horizontal_line_metrics(size).map_or(size * 0.8, |m| m.ascent);
        lines
            .into_iter()
            .enumerate()
            .map(|(i, line)| {
                let left = x - self.width(line, size) * at.0;
                (line, left, top + line_height * i as f32 + ascent)
            })
            .collect()
    }

    /// Recuadro (x, y, ancho, alto) que tapa el fondo detrás de un texto centrado en (x, y).
    pub(crate) fn backdrop(&self, text: &str, x: f32, y: f32, size: f32) -> (f32, f32, f32, f32) {
        let lines = text.split('\n');
        let w = lines.clone().map(|l| self.width(l, size)).fold(0.0, f32::max) + size * 0.6;
        let h = size * 1.25 * lines.count() as f32 + size * 0.2;
        (x - w / 2.0, y - h / 2.0, w, h)
    }

    /// Escribe `text` con (x, y) en el punto `at` de su caja. Cada línea se alinea igual.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_at(&mut self, pixmap: &mut Pixmap, text: &str, x: f32, y: f32, size: f32, color: u32, at: (f32, f32)) {
        for (line, left, baseline) in self.layout(text, x, y, size, at) {
            self.line(pixmap, line, left, baseline, size, color);
        }
    }

    /// Como `draw` centrado, sobre un fondo del color `paper` para que se lea encima de una línea.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_boxed(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        x: f32,
        y: f32,
        size: f32,
        color: u32,
        paper: tiny_skia::Color,
    ) {
        if size < 4.0 {
            return;
        }
        let (rx, ry, w, h) = self.backdrop(text, x, y, size);
        if let Some(rect) = tiny_skia::Rect::from_xywh(rx, ry, w, h) {
            let mut paint = tiny_skia::Paint::default();
            paint.set_color(paper);
            pixmap.fill_rect(rect, &paint, tiny_skia::Transform::identity(), None);
        }
        self.draw(pixmap, text, x, y, size, color, true);
    }

    fn line(&mut self, pixmap: &mut Pixmap, line: &str, mut x: f32, baseline: f32, size: f32, color: u32) {
        let (pw, ph) = (pixmap.width() as i32, pixmap.height() as i32);
        let (r, g, b) = (
            ((color >> 16) & 255) as f32,
            ((color >> 8) & 255) as f32,
            (color & 255) as f32,
        );
        let px = (size * 4.0).round() / 4.0;
        for c in line.chars() {
            // Cada zoom crea tamaños nuevos: la caché se vacía antes de crecer demasiado.
            if self.cache.len() > 1024 && !self.cache.contains_key(&(c, px.to_bits())) {
                self.cache.clear();
            }
            let font = self.font;
            let (m, bitmap) = self
                .cache
                .entry((c, px.to_bits()))
                .or_insert_with(|| font.rasterize(c, px));
            let gx = (x + m.xmin as f32).round() as i32;
            let gy = (baseline - m.height as f32 - m.ymin as f32).round() as i32;
            let data = pixmap.data_mut();
            for row in 0..m.height as i32 {
                let ty = gy + row;
                if ty < 0 || ty >= ph {
                    continue;
                }
                for col in 0..m.width as i32 {
                    let tx = gx + col;
                    let a = bitmap[(row * m.width as i32 + col) as usize] as f32 / 255.0;
                    if tx < 0 || tx >= pw || a == 0.0 {
                        continue;
                    }
                    let at = ((ty * pw + tx) * 4) as usize;
                    data[at] = (data[at] as f32 + (r - data[at] as f32) * a) as u8;
                    data[at + 1] = (data[at + 1] as f32 + (g - data[at + 1] as f32) * a) as u8;
                    data[at + 2] = (data[at + 2] as f32 + (b - data[at + 2] as f32) * a) as u8;
                }
            }
            x += m.advance_width;
        }
    }
}
