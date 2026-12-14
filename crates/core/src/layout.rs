//! Agregar elementos sin coordenadas: `right-of=api`, `below=api`, `left-of=`, `above=`,
//! y marcos con `around=api,db`.
//!
//! El agente escribe `box db "Postgres" right-of=api` y aquí se calcula dónde va y de
//! qué tamaño, para que nunca tenga que pensar en píxeles. El archivo guarda coordenadas
//! absolutas; el texto que ya existía no se toca y lo nuevo va al final.

use crate::format::{ParseError, Token, item, line, parse, tokenize};
use crate::model::*;

/// Separación a los lados: deja sitio a la etiqueta de una flecha.
const GAP_X: f32 = 140.0;
/// Separación arriba y abajo.
const GAP_Y: f32 = 80.0;
/// Aire entre un marco y lo que rodea.
const PAD: f32 = 40.0;
const HINTS: [&str; 5] = ["right-of", "left-of", "below", "above", "around"];

#[derive(Debug, Clone, PartialEq)]
pub struct Added {
    /// El texto completo del tablero con lo nuevo al final.
    pub text: String,
    /// Los ids de lo agregado, en orden.
    pub ids: Vec<String>,
}

#[derive(Clone, Copy)]
enum Dir {
    Right,
    Left,
    Below,
    Above,
    /// Rodear: el valor es una lista de ids separada por comas.
    Around,
}

type Bounds = (f32, f32, f32, f32);

/// Agrega a `text` las líneas de `input`. Los errores nombran la línea de `input`.
pub fn add(text: &str, input: &str) -> Result<Added, ParseError> {
    let mut doc = parse(text).map_err(|e| ParseError {
        line: 0,
        message: format!("el tablero actual tiene un error en la {e}"),
    })?;
    let mut out = text.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    let first_new = out.lines().count() + 1;
    let mut origin = Vec::new();
    let mut ids = Vec::new();
    let mut previous: Option<String> = None;
    for (index, raw) in input.lines().enumerate() {
        let number = index + 1;
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let fail = |message: String| ParseError { line: number, message };
        let mut tokens = tokenize(trimmed).map_err(fail)?;
        let hint = take_hint(&mut tokens).map_err(fail)?;
        let auto = fill_in(&mut tokens, &doc);
        let mut new = item(&tokens).map_err(fail)?;
        if auto {
            let anchor = hint
                .map(|(dir, id)| (id, dir))
                .or_else(|| previous.clone().map(|id| (id, Dir::Right)));
            place(&mut new, &doc, anchor).map_err(fail)?;
        } else if hint.is_some() {
            return Err(fail("con coordenadas no hace falta right-of, below…".into()));
        }
        let frame = matches!(
            new.shape,
            Shape::Rect {
                kind: RectKind::Frame,
                ..
            }
        );
        if !frame && matches!(new.shape, Shape::Rect { .. } | Shape::Text { .. }) {
            previous = Some(new.id.clone());
        }
        line(&mut out, &new);
        out.push('\n');
        origin.push(number);
        ids.push(new.id.clone());
        doc.items.push(new);
    }
    // La validación completa (ids repetidos, flechas a elementos que no existen) es la de `parse`.
    parse(&out).map_err(|e| ParseError {
        line: e
            .line
            .checked_sub(first_new)
            .and_then(|i| origin.get(i).copied())
            .unwrap_or(0),
        message: e.message,
    })?;
    Ok(Added { text: out, ids })
}

/// Saca de la línea la indicación de posición, si la hay.
fn take_hint(tokens: &mut Vec<Token>) -> Result<Option<(Dir, String)>, String> {
    let mut found = None;
    let mut error = None;
    tokens.retain(|t| {
        let Token::Word(word) = t else { return true };
        let Some((key, value)) = word.split_once('=') else {
            return true;
        };
        let Some(dir) = HINTS.iter().position(|h| *h == key) else {
            return true;
        };
        if found.is_some() {
            error = Some("solo una indicación de posición por línea".to_string());
        }
        found = Some((
            [Dir::Right, Dir::Left, Dir::Below, Dir::Above, Dir::Around][dir],
            value.to_string(),
        ));
        false
    });
    match error {
        Some(e) => Err(e),
        None => Ok(found),
    }
}

/// Completa lo que el agente puede omitir: coordenadas de formas y textos, e id de flechas.
/// Devuelve si las coordenadas son provisionales y hay que colocar el elemento.
fn fill_in(tokens: &mut Vec<Token>, doc: &Doc) -> bool {
    let word = |t: Option<&Token>| match t {
        Some(Token::Word(w)) => Some(w.clone()),
        _ => None,
    };
    let Some(kind) = word(tokens.first()) else {
        return false;
    };
    if kind == "arrow" && word(tokens.get(2)).as_deref() == Some("->") {
        tokens.insert(1, Token::Word(free_arrow_id(doc)));
        return false;
    }
    let count = match kind.as_str() {
        "box" | "ellipse" | "diamond" | "frame" | "note" => 4,
        "text" => 2,
        _ => return false,
    };
    let mut at = 2;
    if matches!(tokens.get(at), Some(Token::Quoted(_))) {
        at += 1;
    }
    let has_numbers = word(tokens.get(at)).is_some_and(|w| !w.contains('='));
    if has_numbers {
        return false;
    }
    for _ in 0..count {
        tokens.insert(at, Token::Word("0".into()));
    }
    true
}

fn free_arrow_id(doc: &Doc) -> String {
    (1..)
        .map(|n| format!("a{n}"))
        .find(|id| doc.items.iter().all(|i| &i.id != id))
        .expect("siempre hay un id libre")
}

/// Da tamaño y lugar a un elemento sin coordenadas.
fn place(new: &mut Item, doc: &Doc, anchor: Option<(String, Dir)>) -> Result<(), String> {
    if let Some((ids, Dir::Around)) = &anchor {
        let (x, y, w, h) = around(doc, ids)?;
        set(new, x - PAD, y - PAD, w + 2.0 * PAD, h + 2.0 * PAD);
        return Ok(());
    }
    let (w, h) = natural_size(new);
    let (mut x, mut y, dir) = match &anchor {
        Some((id, dir)) => {
            let target = doc
                .items
                .iter()
                .find(|i| &i.id == id)
                .ok_or(format!("«{id}» no existe"))?;
            let (ax, ay, aw, ah) = bounds(target).ok_or(format!("no se puede colocar junto a la flecha «{id}»"))?;
            match dir {
                Dir::Right | Dir::Around => (ax + aw + GAP_X, ay + (ah - h) / 2.0, Dir::Right),
                Dir::Left => (ax - GAP_X - w, ay + (ah - h) / 2.0, *dir),
                Dir::Below => (ax + (aw - w) / 2.0, ay + ah + GAP_Y, *dir),
                Dir::Above => (ax + (aw - w) / 2.0, ay - GAP_Y - h, *dir),
            }
        }
        None => match board(doc) {
            Some((bx, by, _, bh)) => (bx, by + bh + GAP_Y, Dir::Right),
            None => (0.0, 0.0, Dir::Right),
        },
    };
    // Si el lugar está ocupado, se sigue en la misma dirección hasta encontrar espacio.
    // Un marco no estorba: lo nuevo puede ir dentro de él.
    let obstacles = || {
        doc.items
            .iter()
            .filter(|i| {
                !matches!(
                    i.shape,
                    Shape::Rect {
                        kind: RectKind::Frame,
                        ..
                    }
                )
            })
            .filter_map(bounds)
    };
    while obstacles().any(|b| overlaps(b, (x, y, w, h))) {
        match dir {
            Dir::Right | Dir::Around => x += w + GAP_X,
            Dir::Left => x -= w + GAP_X,
            Dir::Below => y += h + GAP_Y,
            Dir::Above => y -= h + GAP_Y,
        }
    }
    set(new, x, y, w, h);
    Ok(())
}

fn set(item: &mut Item, x: f32, y: f32, w: f32, h: f32) {
    match &mut item.shape {
        Shape::Rect {
            x: sx,
            y: sy,
            w: sw,
            h: sh,
            ..
        } => (*sx, *sy, *sw, *sh) = (x, y, w, h),
        Shape::Text { x: sx, y: sy } => (*sx, *sy) = (x, y),
        _ => {}
    }
}

/// Lo que ocupan juntos los elementos de una lista `a,b,c`.
fn around(doc: &Doc, ids: &str) -> Result<Bounds, String> {
    ids.split(',')
        .map(|id| {
            let item = doc
                .items
                .iter()
                .find(|i| i.id == id)
                .ok_or(format!("«{id}» no existe"))?;
            bounds(item).ok_or(format!("una flecha no ocupa lugar («{id}»)"))
        })
        .reduce(|a, b| Ok(union(a?, b?)))
        .unwrap_or(Err("around necesita ids".into()))
}

fn union(a: Bounds, b: Bounds) -> Bounds {
    let (x0, y0) = (a.0.min(b.0), a.1.min(b.1));
    let (x1, y1) = ((a.0 + a.2).max(b.0 + b.2), (a.1 + a.3).max(b.1 + b.3));
    (x0, y0, x1 - x0, y1 - y0)
}

/// Tamaño según la etiqueta: lo justo para que el texto quepa con aire.
fn natural_size(item: &Item) -> (f32, f32) {
    // Tamaño de letra de cada tamaño de trazo, el mismo que usa el dibujo.
    let font = match item.look.size {
        Size::S => 16.0,
        Size::M => 20.0,
        Size::L => 28.0,
        Size::Xl => 40.0,
    };
    let label = item.label.as_deref().unwrap_or("");
    let longest = label.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32;
    let lines = label.lines().count().max(1) as f32;
    let text_w = longest * font * 0.55;
    let text_h = (lines - 1.0) * font * 1.3;
    match &item.shape {
        Shape::Rect { kind, .. } => {
            let (w, h) = ((text_w + 48.0).max(160.0), 30.0 + font * 2.5 + text_h);
            match kind {
                RectKind::Box => (w, h),
                RectKind::Ellipse => ((w * 1.15).round(), (h * 1.15).round()),
                RectKind::Diamond => ((w * 1.4).round(), (h * 1.4).round()),
                RectKind::Note => (w.max(200.0), h.max(120.0)),
                RectKind::Frame => (w.max(400.0), h.max(300.0)),
            }
        }
        _ => (text_w, font * 1.3 + text_h),
    }
}

/// Lo que ocupa un elemento; las flechas no ocupan lugar.
fn bounds(item: &Item) -> Option<Bounds> {
    match &item.shape {
        Shape::Rect { x, y, w, h, .. } => Some((*x, *y, *w, *h)),
        Shape::Text { x, y } => {
            let (w, h) = natural_size(item);
            Some((*x, *y, w, h))
        }
        Shape::Path { points, .. } => {
            let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for &(x, y) in points {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
            Some((x0, y0, x1 - x0, y1 - y0))
        }
        Shape::Arrow { .. } => None,
    }
}

fn board(doc: &Doc) -> Option<Bounds> {
    doc.items.iter().filter_map(bounds).reduce(union)
}

/// Se tocan si están a menos de medio marco: dos formas pegadas también cuentan.
fn overlaps(a: Bounds, b: Bounds) -> bool {
    let m = PAD / 2.0 - 0.5;
    a.0 < b.0 + b.2 + m && b.0 < a.0 + a.2 + m && a.1 < b.1 + b.3 + m && b.1 < a.1 + a.3 + m
}
