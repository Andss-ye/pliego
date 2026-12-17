//! Capa Kitty por mosaicos: el tablero, ya con el zoom, se corta en cuadrados de `TILE` píxeles
//! fijos al tablero. Solo se dibujan y suben los que cambian; mover la vista solo los recoloca.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::Hasher as _;

use pliego_core::{Doc, Item, PathKind, Shape};
use pliego_render::{Glyphs, Renderer, View, bounds, fingerprint};
use tiny_skia::Pixmap;

use crate::kitty::{self, Place};
use crate::ui::{self, Overlay, UiState};

/// Lado de un mosaico en píxeles.
pub const TILE: u32 = 256;
const FIRST_ID: u32 = kitty::TILE_IDS;
/// Puntos del final de un trazo de tinta que todavía cambian cuando el trazo crece.
const TAIL: usize = 16;
/// Margen alrededor de la punta de un trazo: su grosor y el suavizado.
const TAIL_MARGIN: f32 = 32.0;

/// Rectángulo x0, y0, x1, y1.
type Rect = (f32, f32, f32, f32);

/// Lo que se dibujó de cada elemento en el cuadro anterior.
struct Seen {
    print: u64,
    bounds: Rect,
    /// En un trazo de tinta: huella de sus primeros puntos y bordes de la punta.
    tail: Option<Tail>,
}

struct Tail {
    kept: usize,
    print: u64,
    bounds: Rect,
}

struct Tile {
    id: u32,
    /// Sus píxeles siguen valiendo; si no, hay que dibujarlo otra vez antes de mostrarlo.
    fresh: bool,
    place: Option<Place>,
    used: u64,
}

/// Lo que hace falta para armar un cuadro.
pub struct Frame<'a> {
    pub doc: &'a Doc,
    pub view: View,
    /// Marcas de selección, en píxeles de pantalla.
    pub overlay: &'a Overlay,
    pub scale: f32,
    /// Tamaño de la pantalla en píxeles y de una celda.
    pub screen: (u32, u32),
    pub cell: (f32, f32),
    /// La terminal solo coloca bien las imágenes que ocupan celdas enteras.
    pub whole_cells: bool,
}

pub struct Tiles {
    zoom: f32,
    seen: HashMap<String, Seen>,
    /// Marcas del cuadro anterior, en píxeles del plano (el tablero por el zoom).
    overlay: Vec<Rect>,
    tiles: HashMap<(i64, i64), Tile>,
    spare: Vec<u32>,
    next_id: u32,
    clock: u64,
    buf: Pixmap,
}

impl Default for Tiles {
    fn default() -> Self {
        Tiles {
            zoom: 0.0,
            seen: HashMap::new(),
            overlay: Vec::new(),
            tiles: HashMap::new(),
            spare: Vec::new(),
            next_id: FIRST_ID,
            clock: 0,
            buf: Pixmap::new(TILE, TILE).expect("un mosaico tiene tamaño"),
        }
    }
}

impl Tiles {
    /// Agrega a `out` los bytes del cuadro y devuelve qué mosaicos se dibujaron.
    pub fn frame(&mut self, f: &Frame, renderer: &mut Renderer, out: &mut Vec<u8>) -> Vec<(i64, i64)> {
        self.clock += 1;
        let z = f.view.zoom;
        // En celdas enteras, cada mosaico lleva una celda de más: la que comparte con el siguiente.
        let extra = if f.whole_cells {
            (f.cell.0 as u32, f.cell.1 as u32)
        } else {
            (0, 0)
        };
        let size = (TILE + extra.0, TILE + extra.1);
        if z != self.zoom || size != (self.buf.width(), self.buf.height()) {
            // Lo guardado era de otro zoom o de otro tamaño de celda: no sirve.
            if let Some(buf) = Pixmap::new(size.0, size.1) {
                self.buf = buf;
            }
            for t in self.tiles.values() {
                kitty::free(out, t.id);
                self.spare.push(t.id);
            }
            self.tiles.clear();
            self.zoom = z;
        }
        let mut dirty: Vec<Rect> = self.changes(f.doc).into_iter().map(|r| scaled(r, z)).collect();
        let shift = (f.view.x * z, f.view.y * z);
        let marks: Vec<Rect> = marks(f.overlay, 10.0 * f.scale)
            .into_iter()
            .map(|r| (r.0 + shift.0, r.1 + shift.1, r.2 + shift.0, r.3 + shift.1))
            .collect();
        if marks != self.overlay {
            dirty.append(&mut self.overlay);
            dirty.extend(marks.iter().copied());
            self.overlay = marks;
        }
        for (&key, tile) in &mut self.tiles {
            if tile.fresh && dirty.iter().any(|r| touches(key, size, *r)) {
                tile.fresh = false;
            }
        }

        let origin = (shift.0.round() as i64, shift.1.round() as i64);
        let (w, h) = (f.screen.0 as i64, f.screen.1 as i64);
        let t = TILE as i64;
        let (i0, i1) = (origin.0.div_euclid(t), (origin.0 + w - 1).div_euclid(t));
        let (j0, j1) = (origin.1.div_euclid(t), (origin.1 + h - 1).div_euclid(t));
        let mut drawn = Vec::new();
        for j in j0..=j1 {
            for i in i0..=i1 {
                let key = (i, j);
                let at = if f.whole_cells {
                    place_cells(key, origin, f.screen, f.cell)
                } else {
                    Some(place(key, origin, f.screen, f.cell))
                };
                let Some(at) = at else { continue };
                if !self.tiles.get(&key).is_some_and(|t| t.fresh) {
                    self.draw(f, renderer, key, shift);
                    let id = match self.tiles.get(&key) {
                        Some(t) => t.id,
                        None => self.spare.pop().unwrap_or_else(|| {
                            self.next_id += 1;
                            self.next_id - 1
                        }),
                    };
                    kitty::upload(out, id, self.buf.data(), size.0, size.1);
                    self.tiles.insert(
                        key,
                        Tile {
                            id,
                            fresh: true,
                            place: None,
                            used: 0,
                        },
                    );
                    drawn.push(key);
                }
                let tile = self.tiles.get_mut(&key).expect("recién guardado");
                tile.used = self.clock;
                if tile.place != Some(at) {
                    kitty::place(out, tile.id, at);
                    tile.place = Some(at);
                }
            }
        }
        // Los que salieron de la vista se esconden y quedan guardados para cuando vuelvan.
        let visible = ((i1 - i0 + 1) * (j1 - j0 + 1)) as usize;
        for t in self.tiles.values_mut() {
            if t.used != self.clock && t.place.take().is_some() {
                kitty::hide(out, t.id);
            }
        }
        let cap = (3 * visible).max(64);
        while self.tiles.len() > cap {
            let Some((&key, _)) = self
                .tiles
                .iter()
                .filter(|(_, t)| t.used != self.clock)
                .min_by_key(|(_, t)| t.used)
            else {
                break;
            };
            let t = self.tiles.remove(&key).expect("existe");
            kitty::free(out, t.id);
            self.spare.push(t.id);
        }
        drawn
    }

    /// Zonas del tablero que cambiaron desde el cuadro anterior.
    fn changes(&mut self, doc: &Doc) -> Vec<Rect> {
        let mut dirty = Vec::new();
        let mut seen = HashMap::with_capacity(doc.items.len());
        let mut below = "";
        for item in &doc.items {
            let Some(b) = bounds(doc, item) else {
                continue;
            };
            // Con el id del que queda debajo, cambiar el orden también cambia la huella.
            let print = fingerprint(doc, item) ^ {
                let mut h = std::collections::hash_map::DefaultHasher::new();
                h.write(below.as_bytes());
                h.finish()
            };
            below = &item.id;
            match self.seen.remove(&item.id) {
                Some(old) if old.print == print => {}
                Some(old) => match grown(&old, item) {
                    Some(tip) => dirty.push(tip),
                    None => dirty.extend([old.bounds, b]),
                },
                None => dirty.push(b),
            }
            seen.insert(
                item.id.clone(),
                Seen {
                    print,
                    bounds: b,
                    tail: tail(item),
                },
            );
        }
        dirty.extend(self.seen.drain().map(|(_, old)| old.bounds));
        self.seen = seen;
        dirty
    }

    /// Dibuja el mosaico `key` con sus marcas en el búfer.
    fn draw(&mut self, f: &Frame, renderer: &mut Renderer, key: (i64, i64), shift: (f32, f32)) {
        let (ox, oy) = ((key.0 * TILE as i64) as f32, (key.1 * TILE as i64) as f32);
        let z = f.view.zoom;
        renderer.render(
            f.doc,
            &mut self.buf,
            View {
                x: ox / z,
                y: oy / z,
                zoom: z,
            },
        );
        ui::draw_overlay(&mut self.buf, &moved(f.overlay, shift.0 - ox, shift.1 - oy), f.scale);
    }
}

/// Si `item` es un trazo de tinta que solo creció desde `old`: la zona de su punta.
fn grown(old: &Seen, item: &Item) -> Option<Rect> {
    let tail = old.tail.as_ref()?;
    let Shape::Path { points, .. } = &item.shape else {
        return None;
    };
    if points.len() < tail.kept || prefix(item, tail.kept) != tail.print {
        return None;
    }
    Some(union(tail.bounds, around(&points[tail.kept.saturating_sub(1)..])))
}

fn tail(item: &Item) -> Option<Tail> {
    let Shape::Path {
        kind: PathKind::Ink,
        points,
    } = &item.shape
    else {
        return None;
    };
    let kept = points.len().saturating_sub(TAIL);
    Some(Tail {
        kept,
        print: prefix(item, kept),
        bounds: around(&points[kept.saturating_sub(1)..]),
    })
}

/// Huella del trazo sin sus puntos desde `kept`.
fn prefix(item: &Item, kept: usize) -> u64 {
    struct Feed(std::collections::hash_map::DefaultHasher);
    impl std::fmt::Write for Feed {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            self.0.write(s.as_bytes());
            Ok(())
        }
    }
    let mut feed = Feed(Default::default());
    if let Shape::Path { points, .. } = &item.shape {
        let _ = write!(feed, "{:?}{:?}", item.look, &points[..kept.min(points.len())]);
    }
    feed.0.finish()
}

/// Bordes de unos puntos con el margen de la punta de un trazo.
fn around(points: &[(f32, f32)]) -> Rect {
    let b = points.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| {
        (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
    });
    (
        b.0 - TAIL_MARGIN,
        b.1 - TAIL_MARGIN,
        b.2 + TAIL_MARGIN,
        b.3 + TAIL_MARGIN,
    )
}

fn union(a: Rect, b: Rect) -> Rect {
    (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
}

fn scaled(r: Rect, z: f32) -> Rect {
    (r.0 * z, r.1 * z, r.2 * z, r.3 * z)
}

/// Si el rectángulo del plano `r` toca el mosaico `key`.
fn touches(key: (i64, i64), size: (u32, u32), r: Rect) -> bool {
    let t = TILE as f32;
    let (x0, y0) = (key.0 as f32 * t, key.1 as f32 * t);
    r.0 < x0 + size.0 as f32 && r.2 > x0 && r.1 < y0 + size.1 as f32 && r.3 > y0
}

/// Rectángulos de pantalla que ocupan las marcas, con `pad` de borde.
fn marks(o: &Overlay, pad: f32) -> Vec<Rect> {
    let fix = |(a, b, c, d): Rect| (a.min(c) - pad, b.min(d) - pad, a.max(c) + pad, b.max(d) + pad);
    let mut out: Vec<Rect> = o.selected.iter().copied().map(fix).collect();
    out.extend(o.handles.iter().map(|&(x, y)| fix((x, y, x, y))));
    out.extend(o.marquee.map(fix));
    out.extend(o.hover.map(fix));
    out
}

/// Las marcas corridas `dx`, `dy` píxeles.
fn moved(o: &Overlay, dx: f32, dy: f32) -> Overlay {
    let r = |(a, b, c, d): Rect| (a + dx, b + dy, c + dx, d + dy);
    Overlay {
        selected: o.selected.iter().copied().map(r).collect(),
        handles: o.handles.iter().map(|&(x, y)| (x + dx, y + dy)).collect(),
        marquee: o.marquee.map(r),
        hover: o.hover.map(r),
    }
}

/// Tamaño de una celda en píxeles enteros: algunas terminales suman su borde a los píxeles de la
/// ventana, y un tamaño con decimales correría los mosaicos de cada columna.
pub fn cell_size(pixels: (u16, u16), cells: (u16, u16)) -> (f32, f32) {
    (
        (pixels.0 / cells.0.max(1)).max(1) as f32,
        (pixels.1 / cells.1.max(1)).max(1) as f32,
    )
}

/// Dónde va el mosaico `key` con la vista en `origin` (píxeles del plano): su parte visible.
fn place(key: (i64, i64), origin: (i64, i64), screen: (u32, u32), cell: (f32, f32)) -> Place {
    let t = TILE as i64;
    put(
        (key.0 * t - origin.0, key.1 * t - origin.1),
        (TILE, TILE),
        screen,
        cell,
        0,
    )
}

/// Como `place`, pero solo con las celdas que empiezan dentro del mosaico, completas: la última
/// se sale al margen. `None` si no empieza ninguna en la pantalla.
fn place_cells(key: (i64, i64), origin: (i64, i64), screen: (u32, u32), cell: (f32, f32)) -> Option<Place> {
    let t = TILE as i64;
    let axis = |at: i64, cell: i64, screen: i64| {
        let up = |v: i64| (v + cell - 1).div_euclid(cell);
        let (from, to) = (up(at).max(0), up(at + t).min(screen / cell));
        (to > from).then_some((from as u32, (from * cell - at) as u32, ((to - from) * cell) as u32))
    };
    let (col, x, w) = axis(key.0 * t - origin.0, cell.0 as i64, screen.0 as i64)?;
    let (row, y, h) = axis(key.1 * t - origin.1, cell.1 as i64, screen.1 as i64)?;
    Some(Place {
        cell: (col, row),
        offset: (0, 0),
        crop: (x, y, w, h),
        z: 0,
    })
}

/// Colocación de una imagen de `size` con su esquina en el píxel `at` de pantalla (puede estar
/// fuera): celda, desplazamiento dentro de ella y recorte de lo que se ve.
fn put(at: (i64, i64), size: (u32, u32), screen: (u32, u32), cell: (f32, f32), z: i32) -> Place {
    let (sx, sy) = at;
    let (cx, cy) = ((-sx).max(0), (-sy).max(0));
    let (dx, dy) = (sx.max(0), sy.max(0));
    let w = (size.0 as i64 - cx).min(screen.0 as i64 - dx).max(1);
    let h = (size.1 as i64 - cy).min(screen.1 as i64 - dy).max(1);
    let col = (dx as f32 / cell.0).floor();
    let row = (dy as f32 / cell.1).floor();
    let inside =
        |d: i64, c: f32, n: f32| ((d as f32 - n * c).round().max(0.0) as u32).min((c as u32).saturating_sub(1));
    Place {
        cell: (col as u32, row as u32),
        offset: (inside(dx, cell.0, col), inside(dy, cell.1, row)),
        crop: (cx as u32, cy as u32, w as u32, h as u32),
        z,
    }
}

const UI_ID: u32 = kitty::UI_IDS;

/// La interfaz (barra, panel, menús, burbujas) en imágenes chicas sobre los mosaicos; cada una
/// se sube solo si cambió.
#[derive(Default)]
pub struct UiLayer {
    last: Option<(UiState, (u32, u32))>,
    /// Por imagen: huella de sus píxeles y dónde está.
    slots: Vec<(u64, Place)>,
}

impl UiLayer {
    /// Dibuja `ui` en una pantalla de `screen` píxeles y agrega a `out` lo que cambió.
    pub fn frame(
        &mut self,
        ui: &UiState,
        glyphs: &mut Glyphs,
        screen: (u32, u32),
        cell: (f32, f32),
        whole_cells: bool,
        out: &mut Vec<u8>,
    ) {
        if self.last.as_ref().is_some_and(|(u, s)| u == ui && *s == screen) {
            return;
        }
        self.last = Some((ui.clone(), screen));
        let mut regions = ui::regions(ui, glyphs);
        if whole_cells {
            for r in &mut regions {
                *r = grown_to_cells(*r, cell);
            }
        }
        let rects = merged(regions, screen);
        let mut rgba = Vec::new();
        for (k, r) in rects.iter().enumerate() {
            let (x0, y0, x1, y1) = *r;
            // Cada pieza se dibuja en un lienzo de su tamaño: nunca hay uno de toda la pantalla.
            let Some(mut pm) = Pixmap::new(x1 - x0, y1 - y0) else {
                continue;
            };
            ui::draw_part(&mut pm, ui, glyphs, (x0 as f32, y0 as f32));
            rgba.clear();
            for c in pm.pixels() {
                let c = c.demultiply();
                rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
            }
            let mut h = std::collections::hash_map::DefaultHasher::new();
            h.write(&rgba);
            let print = h.finish();
            let id = UI_ID + k as u32;
            let at = put((x0 as i64, y0 as i64), (x1 - x0, y1 - y0), screen, cell, 1);
            let old = self.slots.get(k).copied();
            if old.map(|o| o.0) != Some(print) {
                kitty::upload(out, id, &rgba, x1 - x0, y1 - y0);
            }
            if old != Some((print, at)) {
                kitty::place(out, id, at);
            }
            if k < self.slots.len() {
                self.slots[k] = (print, at);
            } else {
                self.slots.push((print, at));
            }
        }
        for k in rects.len()..self.slots.len() {
            kitty::free(out, UI_ID + k as u32);
        }
        self.slots.truncate(rects.len());
    }
}

/// `r` (x, y, ancho, alto) agrandado hasta los bordes de las celdas que toca.
fn grown_to_cells(r: [f32; 4], cell: (f32, f32)) -> [f32; 4] {
    let (x, y) = ((r[0] / cell.0).floor() * cell.0, (r[1] / cell.1).floor() * cell.1);
    let x1 = ((r[0] + r[2]) / cell.0).ceil() * cell.0;
    let y1 = ((r[1] + r[3]) / cell.1).ceil() * cell.1;
    [x, y, x1 - x, y1 - y]
}

/// Une los rectángulos que se tocan (una imagen encima de otra duplicaría la sombra) y los pasa
/// a píxeles enteros dentro de la pantalla.
fn merged(rects: Vec<[f32; 4]>, screen: (u32, u32)) -> Vec<(u32, u32, u32, u32)> {
    let mut out: Vec<Rect> = rects
        .into_iter()
        .map(|r| (r[0], r[1], r[0] + r[2], r[1] + r[3]))
        .collect();
    let mut joined = true;
    while joined {
        joined = false;
        'outer: for a in 0..out.len() {
            for b in a + 1..out.len() {
                let (p, q) = (out[a], out[b]);
                if p.0 < q.2 && q.0 < p.2 && p.1 < q.3 && q.1 < p.3 {
                    out[a] = union(p, q);
                    out.swap_remove(b);
                    joined = true;
                    break 'outer;
                }
            }
        }
    }
    let clamp = |v: f32, max: u32| (v.max(0.0) as u32).min(max);
    out.into_iter()
        .map(|r| {
            (
                clamp(r.0.floor(), screen.0),
                clamp(r.1.floor(), screen.1),
                clamp(r.2.ceil(), screen.0),
                clamp(r.3.ceil(), screen.1),
            )
        })
        .filter(|r| r.2 > r.0 && r.3 > r.1)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use pliego_core::parse;

    fn frame<'a>(doc: &'a Doc, view: View, overlay: &'a Overlay) -> Frame<'a> {
        Frame {
            doc,
            view,
            overlay,
            scale: 1.0,
            screen: (1000, 600),
            cell: (10.0, 20.0),
            whole_cells: false,
        }
    }

    fn at(x: f32, y: f32) -> View {
        View { x, y, zoom: 1.0 }
    }

    #[test]
    fn the_tiles_put_together_give_the_same_pixels_as_one_picture() {
        let doc = parse(
            "pliego 1\nbox a \"API\" 30 40 300 200 fill=hachure\nellipse b 400 100 200 120\n\
             arrow x a -> b \"SQL\"\nink i 10,300 200,320 260,500\n",
        )
        .unwrap();
        for zoom in [1.0, 2.0] {
            let (w, h) = (2 * TILE, 2 * TILE);
            let view = View { x: 0.0, y: 0.0, zoom };
            let mut whole = Pixmap::new(w, h).unwrap();
            Renderer::default().render(&doc, &mut whole, view);
            let mut tiles = Tiles::default();
            let mut renderer = Renderer::default();
            let o = Overlay::default();
            let f = Frame {
                screen: (w, h),
                ..frame(&doc, view, &o)
            };
            let (mut off, mut worst) = (0, 0);
            for j in 0..2i64 {
                for i in 0..2i64 {
                    tiles.draw(&f, &mut renderer, (i, j), (0.0, 0.0));
                    for y in 0..TILE {
                        for x in 0..TILE {
                            let a = tiles.buf.pixel(x, y).unwrap();
                            let b = whole.pixel(i as u32 * TILE + x, j as u32 * TILE + y).unwrap();
                            let d = a
                                .red()
                                .abs_diff(b.red())
                                .max(a.green().abs_diff(b.green()))
                                .max(a.blue().abs_diff(b.blue()));
                            if d > 2 {
                                off += 1;
                                worst = worst.max(d);
                            }
                        }
                    }
                }
            }
            // tiny-skia recorta distinto un trazo que se sale del lienzo: cambia el suavizado de
            // píxeles sueltos, no la forma.
            assert!(
                off < (w * h / 200) as usize,
                "zoom {zoom}: {off} píxeles distintos, el peor por {worst}"
            );
        }
    }

    #[test]
    fn moving_a_box_redraws_only_where_it_was_and_where_it_is() {
        let o = Overlay::default();
        let before = parse("pliego 1\nbox a 20 20 100 60\nbox far 900 500 50 50\n").unwrap();
        let mut tiles = Tiles::default();
        let mut r = Renderer::default();
        let mut out = Vec::new();
        assert_eq!(
            tiles.frame(&frame(&before, at(0.0, 0.0), &o), &mut r, &mut out).len(),
            12
        );
        let after = parse("pliego 1\nbox a 300 20 100 60\nbox far 900 500 50 50\n").unwrap();
        let mut drawn = tiles.frame(&frame(&after, at(0.0, 0.0), &o), &mut r, &mut out);
        drawn.sort();
        assert_eq!(drawn, vec![(0, 0), (1, 0)]);
        assert!(
            tiles
                .frame(&frame(&after, at(0.0, 0.0), &o), &mut r, &mut out)
                .is_empty()
        );
    }

    #[test]
    fn panning_a_little_draws_nothing_and_only_moves_the_tiles() {
        let o = Overlay::default();
        let doc = parse("pliego 1\nbox a 20 20 100 60\n").unwrap();
        let mut tiles = Tiles::default();
        let mut r = Renderer::default();
        let mut out = Vec::new();
        tiles.frame(&frame(&doc, at(0.0, 0.0), &o), &mut r, &mut out);
        let mut out = Vec::new();
        // 1000 px de ancho caben en 4 columnas de mosaicos; 10 px más siguen en las mismas.
        assert!(
            tiles
                .frame(&frame(&doc, at(10.0, 0.0), &o), &mut r, &mut out)
                .is_empty()
        );
        let text = String::from_utf8_lossy(&out);
        assert!(!text.contains("a=t"), "no sube imágenes");
        assert!(text.contains("a=p"), "solo las recoloca");
        assert!(out.len() < 2000, "{} bytes", out.len());
        // Al bajar 200 px entra una fila nueva: solo esa se dibuja.
        let drawn = tiles.frame(&frame(&doc, at(10.0, 200.0), &o), &mut r, &mut out);
        assert!(drawn.iter().all(|k| k.1 == 3) && drawn.len() == 4, "{drawn:?}");
    }

    #[test]
    fn a_growing_ink_stroke_redraws_only_around_its_tip() {
        let o = Overlay::default();
        let pts = |n: usize| {
            (0..n)
                .map(|k| format!("{},{}", 10 + k * 9, 40))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let mut tiles = Tiles::default();
        let mut r = Renderer::default();
        let mut out = Vec::new();
        let doc = parse(&format!("pliego 1\nink i {}\n", pts(100))).unwrap();
        tiles.frame(&frame(&doc, at(0.0, 0.0), &o), &mut r, &mut out);
        let doc = parse(&format!("pliego 1\nink i {}\n", pts(102))).unwrap();
        let mut drawn = tiles.frame(&frame(&doc, at(0.0, 0.0), &o), &mut r, &mut out);
        drawn.sort();
        assert_eq!(
            drawn,
            vec![(2, 0), (3, 0)],
            "el trazo cruza 4 mosaicos y solo cambia la punta"
        );
    }

    #[test]
    fn an_arrow_bound_to_a_moved_box_is_redrawn() {
        let o = Overlay::default();
        let mut tiles = Tiles::default();
        let mut r = Renderer::default();
        let mut out = Vec::new();
        let doc = parse("pliego 1\nbox a 20 20 60 60\nbox b 20 500 60 60\narrow x a -> b\n").unwrap();
        tiles.frame(&frame(&doc, at(0.0, 0.0), &o), &mut r, &mut out);
        let doc = parse("pliego 1\nbox a 20 20 60 60\nbox b 800 500 60 60\narrow x a -> b\n").unwrap();
        let drawn = tiles.frame(&frame(&doc, at(0.0, 0.0), &o), &mut r, &mut out);
        assert!(drawn.contains(&(1, 1)), "el medio de la flecha nueva: {drawn:?}");
    }

    #[test]
    fn the_selection_marks_redraw_their_tiles() {
        let doc = parse("pliego 1\nbox a 20 20 60 60\n").unwrap();
        let mut tiles = Tiles::default();
        let mut r = Renderer::default();
        let mut out = Vec::new();
        tiles.frame(&frame(&doc, at(0.0, 0.0), &Overlay::default()), &mut r, &mut out);
        let o = Overlay {
            selected: vec![(20.0, 20.0, 80.0, 80.0)],
            ..Overlay::default()
        };
        assert_eq!(
            tiles.frame(&frame(&doc, at(0.0, 0.0), &o), &mut r, &mut out),
            vec![(0, 0)]
        );
        // Con la vista corrida, la misma selección en pantalla es otra zona del tablero.
        let o2 = Overlay {
            selected: vec![(20.0, 20.0, 80.0, 80.0)],
            ..Overlay::default()
        };
        assert!(
            tiles
                .frame(&frame(&doc, at(0.0, 0.0), &o2), &mut r, &mut out)
                .is_empty()
        );
    }

    #[test]
    fn far_away_tiles_are_freed_past_the_limit() {
        let o = Overlay::default();
        let doc = parse("pliego 1\nbox a 20 20 60 60\n").unwrap();
        let mut tiles = Tiles::default();
        let mut r = Renderer::default();
        let mut out = Vec::new();
        for k in 0..40 {
            tiles.frame(&frame(&doc, at(k as f32 * 1024.0, 0.0), &o), &mut r, &mut out);
        }
        assert!(tiles.tiles.len() <= 64, "{}", tiles.tiles.len());
        assert!(String::from_utf8_lossy(&out).contains("d=I"));
    }

    #[test]
    fn a_tile_half_off_the_screen_is_cut_and_offset_inside_its_cell() {
        // La vista empieza en 300: el mosaico 1 (256–511) se ve desde su píxel 44.
        let p = place((1, 0), (300, 0), (1000, 600), (10.0, 20.0));
        assert_eq!(p.crop, (44, 0, 212, 256));
        assert_eq!((p.cell, p.offset), ((0, 0), (0, 0)));
        // El mosaico 2 empieza en el píxel 212 de pantalla: columna 21 y 2 px dentro.
        let p = place((2, 0), (300, 0), (1000, 600), (10.0, 20.0));
        assert_eq!((p.cell, p.offset, p.crop.0), ((21, 0), (2, 0), 0));
    }

    /// Cada `a=p` de `out`: id, celda, desplazamiento y recorte.
    fn placements(out: &[u8]) -> Vec<(u32, Place)> {
        let text = String::from_utf8_lossy(out);
        let mut found = Vec::new();
        let mut at = (0, 0);
        for part in text.split('\x1b') {
            if let Some(pos) = part.strip_prefix('[').and_then(|p| p.strip_suffix('H')) {
                let (row, col) = pos.split_once(';').unwrap();
                at = (col.parse::<u32>().unwrap() - 1, row.parse::<u32>().unwrap() - 1);
            }
            let Some(keys) = part.strip_prefix("_Ga=p,") else {
                continue;
            };
            let key = |k: &str| -> i64 {
                let pair = keys.split(',').find_map(|p| p.strip_prefix(&format!("{k}=")));
                pair.unwrap().parse().unwrap()
            };
            let n = |k: &str| key(k) as u32;
            let place = Place {
                cell: at,
                offset: (n("X"), n("Y")),
                crop: (n("x"), n("y"), n("w"), n("h")),
                z: key("z") as i32,
            };
            found.push((n("i"), place));
        }
        found
    }

    #[test]
    fn in_whole_cells_every_cell_shows_its_own_pixels_once() {
        let o = Overlay::default();
        let doc = parse("pliego 1\nbox a 20 20 100 60\n").unwrap();
        for (x, y) in [(0.0, 0.0), (7.0, 13.0), (-3.0, -19.0), (250.0, 255.0), (1003.0, 517.0)] {
            let mut tiles = Tiles::default();
            let mut out = Vec::new();
            let f = Frame {
                whole_cells: true,
                ..frame(&doc, at(x, y), &o)
            };
            tiles.frame(&f, &mut Renderer::default(), &mut out);
            let keys: HashMap<u32, (i64, i64)> = tiles.tiles.iter().map(|(k, t)| (t.id, *k)).collect();
            let mut covered = HashMap::new();
            for (id, p) in placements(&out) {
                assert_eq!(p.offset, (0, 0), "nunca empieza a mitad de celda");
                assert_eq!((p.crop.2 % 10, p.crop.3 % 20), (0, 0), "ni acaba a mitad de celda");
                assert!(p.crop.0 + p.crop.2 <= tiles.buf.width() && p.crop.1 + p.crop.3 <= tiles.buf.height());
                let key = keys[&id];
                for row in 0..p.crop.3 / 20 {
                    for col in 0..p.crop.2 / 10 {
                        // El píxel del tablero que cae en la esquina de esta celda.
                        let px = key.0 * TILE as i64 + (p.crop.0 + col * 10) as i64;
                        let py = key.1 * TILE as i64 + (p.crop.1 + row * 20) as i64;
                        let cell = (p.cell.0 + col, p.cell.1 + row);
                        assert_eq!(px, x as i64 + cell.0 as i64 * 10, "vista {x},{y}");
                        assert_eq!(py, y as i64 + cell.1 as i64 * 20, "vista {x},{y}");
                        assert!(covered.insert(cell, id).is_none(), "{cell:?} va dos veces");
                    }
                }
            }
            assert_eq!(covered.len(), 100 * 30, "vista {x},{y}: quedan celdas sin dibujar");
        }
    }

    #[test]
    fn in_whole_cells_a_change_in_the_margin_redraws_both_tiles() {
        let o = Overlay::default();
        let before = parse("pliego 1\nbox far 900 500 50 50\n").unwrap();
        let after = parse("pliego 1\nbox far 900 500 50 50\nbox b 276 40 60 60\n").unwrap();
        // La caja nueva cae toda en la columna 1, pero toca los 10 px de margen de la 0.
        for (whole_cells, expected) in [(false, vec![(1, 0)]), (true, vec![(0, 0), (1, 0)])] {
            let mut tiles = Tiles::default();
            let mut r = Renderer::default();
            let mut out = Vec::new();
            let cells = |doc| Frame {
                whole_cells,
                ..frame(doc, at(0.0, 0.0), &o)
            };
            tiles.frame(&cells(&before), &mut r, &mut out);
            let mut drawn = tiles.frame(&cells(&after), &mut r, &mut out);
            drawn.sort();
            assert_eq!(drawn, expected);
        }
    }

    #[test]
    fn in_whole_cells_a_new_cell_size_draws_everything_again() {
        let o = Overlay::default();
        let doc = parse("pliego 1\nbox a 20 20 100 60\n").unwrap();
        let mut tiles = Tiles::default();
        let mut r = Renderer::default();
        let mut out = Vec::new();
        let f = |cell| Frame {
            cell,
            whole_cells: true,
            ..frame(&doc, at(0.0, 0.0), &o)
        };
        tiles.frame(&f((10.0, 20.0)), &mut r, &mut out);
        assert!(!tiles.frame(&f((20.0, 40.0)), &mut r, &mut out).is_empty());
        assert_eq!((tiles.buf.width(), tiles.buf.height()), (TILE + 20, TILE + 40));
    }

    #[test]
    fn in_whole_cells_the_interface_fills_its_cells() {
        let mut layer = UiLayer::default();
        let mut out = Vec::new();
        let mut state = ui();
        state.menu = true;
        layer.frame(&state, &mut Glyphs::ui(), (1000, 600), (10.0, 20.0), true, &mut out);
        let all = placements(&out);
        assert!(!all.is_empty());
        for (_, p) in all {
            assert_eq!(p.offset, (0, 0));
            assert_eq!((p.crop.2 % 10, p.crop.3 % 20), (0, 0));
        }
    }

    fn ui() -> UiState {
        UiState {
            width: 1000.0,
            height: 600.0,
            scale: 1.0,
            tool: crate::ui::Tool::Select,
            panel: None,
            hover: None,
            menu: false,
            context: None,
            toast: None,
            prompt: None,
            zoom: 1.0,
            mac: true,
        }
    }

    #[test]
    fn the_interface_uploads_only_the_piece_that_changed() {
        let mut layer = UiLayer::default();
        let mut glyphs = Glyphs::ui();
        let mut out = Vec::new();
        layer.frame(&ui(), &mut glyphs, (1000, 600), (10.0, 20.0), false, &mut out);
        let first = String::from_utf8_lossy(&out).matches("a=t").count();
        assert!(first >= 2, "barra, botón ☰ y zoom: {first}");
        let mut out = Vec::new();
        layer.frame(&ui(), &mut glyphs, (1000, 600), (10.0, 20.0), false, &mut out);
        assert!(out.is_empty(), "nada cambió");
        let mut zoomed = ui();
        zoomed.zoom = 1.5;
        layer.frame(&zoomed, &mut glyphs, (1000, 600), (10.0, 20.0), false, &mut out);
        assert_eq!(
            String::from_utf8_lossy(&out).matches("a=t").count(),
            1,
            "solo la píldora de zoom"
        );
    }

    #[test]
    fn touching_pieces_become_one_image() {
        let r = merged(
            vec![[0.0, 0.0, 10.0, 10.0], [5.0, 5.0, 10.0, 10.0], [50.0, 50.0, 5.0, 5.0]],
            (100, 100),
        );
        assert_eq!(r.len(), 2);
        assert!(r.contains(&(0, 0, 15, 15)));
    }

    #[test]
    fn swapping_the_order_of_two_boxes_redraws_them() {
        let o = Overlay::default();
        let mut tiles = Tiles::default();
        let mut r = Renderer::default();
        let mut out = Vec::new();
        let doc = parse("pliego 1\nbox a 20 20 100 60 fill=solid\nbox b 60 40 100 60 fill=solid color=red\n").unwrap();
        tiles.frame(&frame(&doc, at(0.0, 0.0), &o), &mut r, &mut out);
        let doc = parse("pliego 1\nbox b 60 40 100 60 fill=solid color=red\nbox a 20 20 100 60 fill=solid\n").unwrap();
        assert_eq!(
            tiles.frame(&frame(&doc, at(0.0, 0.0), &o), &mut r, &mut out),
            vec![(0, 0)]
        );
    }

    #[test]
    fn leaving_frees_every_image_even_the_hidden_ones() {
        let o = Overlay::default();
        let doc = parse("pliego 1\nbox a 20 20 60 60\n").unwrap();
        let mut tiles = Tiles::default();
        let mut r = Renderer::default();
        let mut out = Vec::new();
        tiles.frame(&frame(&doc, at(0.0, 0.0), &o), &mut r, &mut out);
        tiles.frame(&frame(&doc, at(3000.0, 0.0), &o), &mut r, &mut out);
        let ids: Vec<u32> = tiles.tiles.values().map(|t| t.id).collect();
        let text = String::from_utf8_lossy(&crate::kitty::clear()).to_string();
        for id in ids {
            assert!(
                (FIRST_ID..UI_ID).contains(&id),
                "el id {id} cae en el rango que se borra al salir: {text}"
            );
        }
        assert!(text.contains(&format!("d=R,x={FIRST_ID},y={}", UI_ID - 1)));
        assert!(text.contains(&format!("d=R,x={UI_ID}")));
    }

    #[test]
    fn a_cell_size_with_padding_is_snapped_to_whole_pixels() {
        assert_eq!(cell_size((970, 600), (120, 30)), (8.0, 20.0));
        assert_eq!(cell_size((960, 600), (120, 30)), (8.0, 20.0));
    }

    #[test]
    fn a_piece_drawn_alone_looks_like_the_same_spot_of_the_whole_screen() {
        let mut glyphs = Glyphs::ui();
        let mut state = ui();
        state.menu = true;
        state.toast = Some(crate::ui::Toast {
            text: "exportado".into(),
            error: false,
        });
        let mut whole = Pixmap::new(1000, 600).unwrap();
        ui::draw(&mut whole, &state, &mut glyphs);
        for (x0, y0, x1, y1) in merged(ui::regions(&state, &glyphs), (1000, 600)) {
            let mut part = Pixmap::new(x1 - x0, y1 - y0).unwrap();
            ui::draw_part(&mut part, &state, &mut glyphs, (x0 as f32, y0 as f32));
            let mut off = 0;
            for y in 0..part.height() {
                for x in 0..part.width() {
                    let (a, b) = (part.pixel(x, y).unwrap(), whole.pixel(x0 + x, y0 + y).unwrap());
                    if a.red().abs_diff(b.red()).max(a.alpha().abs_diff(b.alpha())) > 2 {
                        off += 1;
                    }
                }
            }
            assert!(off < 20, "pieza {:?}: {off} píxeles distintos", (x0, y0, x1, y1));
        }
    }
}
