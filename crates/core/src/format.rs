//! Formato `.pliego`: una cabecera `pliego 1` y un elemento por línea.
//!
//! ```text
//! pliego 1 style=draw
//! box api "API" 0 0 160 80 color=blue fill=semi
//! arrow a1 api -> db "SQL"
//! ink i1 0,0 10,5 20,3
//! ```
//!
//! Las líneas vacías y las que empiezan con `#` se ignoran. Los atributos con su
//! valor por defecto no se escriben.

use std::collections::HashSet;
use std::fmt::{self, Write as _};

use crate::model::*;

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "línea {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug, PartialEq)]
pub(crate) enum Token {
    Word(String),
    Quoted(String),
}

pub(crate) type Result<T> = std::result::Result<T, String>;

pub fn parse(text: &str) -> std::result::Result<Doc, ParseError> {
    let mut doc: Option<Doc> = None;
    let mut seen = HashSet::new();
    let mut arrows = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let fail = |message: String| ParseError { line, message };
        let tokens = tokenize(trimmed).map_err(fail)?;
        match doc.as_mut() {
            None => doc = Some(header(&tokens).map_err(fail)?),
            Some(doc) => {
                let item = item(&tokens).map_err(fail)?;
                if !seen.insert(item.id.clone()) {
                    return Err(fail(format!("id repetido «{}»", item.id)));
                }
                if matches!(item.shape, Shape::Arrow { .. }) {
                    arrows.push((line, doc.items.len()));
                }
                doc.items.push(item);
            }
        }
    }
    let doc = doc.ok_or(ParseError {
        line: 1,
        message: "falta la cabecera «pliego 1»".into(),
    })?;
    let arrow_ids: HashSet<&str> = arrows.iter().map(|&(_, at)| doc.items[at].id.as_str()).collect();
    for &(line, at) in &arrows {
        if let Shape::Arrow { from, to } = &doc.items[at].shape {
            for end in [from, to] {
                if let End::Item(id) = end {
                    let message = if !seen.contains(id) {
                        format!("la flecha apunta a «{id}», que no existe")
                    } else if arrow_ids.contains(id.as_str()) {
                        format!("una flecha no puede apuntar a otra flecha («{id}»)")
                    } else {
                        continue;
                    };
                    return Err(ParseError { line, message });
                }
            }
        }
    }
    Ok(doc)
}

fn header(tokens: &[Token]) -> Result<Doc> {
    match tokens {
        [Token::Word(magic), Token::Word(version), rest @ ..] if magic == "pliego" => {
            if version != "1" {
                return Err(format!("versión {version} no soportada; se lee la 1"));
            }
            let mut doc = Doc::default();
            for token in rest {
                match attr(token)? {
                    ("style", value) => doc.style = style(value)?,
                    (key, _) => return Err(format!("atributo desconocido «{key}» en la cabecera")),
                }
            }
            Ok(doc)
        }
        _ => Err("falta la cabecera «pliego 1»".into()),
    }
}

pub(crate) fn item(tokens: &[Token]) -> Result<Item> {
    let (kind, rest) = match tokens {
        [Token::Word(kind), rest @ ..] => (kind.as_str(), rest),
        _ => return Err("la línea debe empezar con un tipo".into()),
    };
    let (id, mut rest) = match rest {
        [Token::Word(id), rest @ ..] if !id.contains('=') => (id.clone(), rest),
        _ => return Err(format!("{kind} necesita un id")),
    };
    if !valid_id(&id) {
        return Err(format!("id inválido «{id}»; usa letras, números, _ - ."));
    }
    let mut label = None;
    let shape = match kind {
        "box" | "ellipse" | "diamond" | "frame" | "note" => {
            label = take_quoted(&mut rest);
            let n = numbers(&mut rest, 4).map_err(|_| format!("{kind} necesita x y ancho alto"))?;
            if n[2] < 0.0 || n[3] < 0.0 {
                return Err("tamaño negativo".into());
            }
            let kind = match kind {
                "box" => RectKind::Box,
                "ellipse" => RectKind::Ellipse,
                "diamond" => RectKind::Diamond,
                "frame" => RectKind::Frame,
                _ => RectKind::Note,
            };
            Shape::Rect {
                kind,
                x: n[0],
                y: n[1],
                w: n[2],
                h: n[3],
            }
        }
        "text" => {
            label = Some(take_quoted(&mut rest).ok_or("text necesita el texto entre comillas")?);
            let n = numbers(&mut rest, 2).map_err(|_| "text necesita x y".to_string())?;
            Shape::Text { x: n[0], y: n[1] }
        }
        "line" | "ink" => {
            let mut points = Vec::new();
            while let [Token::Word(word), tail @ ..] = rest
                && !word.contains('=')
            {
                points.push(point(word)?);
                rest = tail;
            }
            if points.len() < 2 {
                return Err(format!("{kind} necesita al menos dos puntos"));
            }
            let kind = if kind == "line" { PathKind::Line } else { PathKind::Ink };
            Shape::Path { kind, points }
        }
        "arrow" => match rest {
            [Token::Word(from), Token::Word(arrow), Token::Word(to), tail @ ..] if arrow == "->" => {
                rest = tail;
                label = take_quoted(&mut rest);
                Shape::Arrow {
                    from: end(from)?,
                    to: end(to)?,
                }
            }
            _ => return Err("arrow necesita «desde -> hasta»".into()),
        },
        other => return Err(format!("tipo desconocido «{other}»")),
    };
    let mut look = Look::default();
    for token in rest {
        let (key, value) = attr(token)?;
        match key {
            "color" => look.color = color(value)?,
            "bg" => look.bg = Some(color(value)?),
            "fill" => {
                look.fill = pick(
                    key,
                    value,
                    &[
                        ("none", Fill::None),
                        ("semi", Fill::Semi),
                        ("solid", Fill::Solid),
                        ("hachure", Fill::Hachure),
                        ("cross", Fill::Cross),
                    ],
                )?
            }
            "dash" => {
                look.dash = pick(
                    key,
                    value,
                    &[
                        ("solid", Dash::Solid),
                        ("dashed", Dash::Dashed),
                        ("dotted", Dash::Dotted),
                    ],
                )?
            }
            "size" => {
                look.size = pick(
                    key,
                    value,
                    &[("s", Size::S), ("m", Size::M), ("l", Size::L), ("xl", Size::Xl)],
                )?
            }
            "style" => look.style = Some(style(value)?),
            "font" => {
                look.font = pick(
                    key,
                    value,
                    &[("hand", Font::Hand), ("sans", Font::Sans), ("mono", Font::Mono)],
                )?
            }
            "rough" => look.rough = pick(key, value, &[("0", 0), ("1", 1), ("2", 2)])?,
            "angle" => look.angle = number(value)?,
            "text" => look.text = Some(color(value)?),
            "align" => look.align = align(key, value)?,
            "head" => {
                look.head = pick(
                    key,
                    value,
                    &[
                        ("none", Head::None),
                        ("start", Head::Start),
                        ("end", Head::End),
                        ("both", Head::Both),
                    ],
                )?
            }
            other => return Err(format!("atributo desconocido «{other}»")),
        }
    }
    Ok(Item { id, shape, label, look })
}

pub(crate) fn tokenize(line: &str) -> Result<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' {
            chars.next();
            let mut text = String::new();
            loop {
                match chars.next() {
                    None => return Err("falta cerrar una comilla".into()),
                    Some('"') => break,
                    Some('\\') => match chars.next() {
                        Some('n') => text.push('\n'),
                        Some(other) => text.push(other),
                        None => return Err("falta cerrar una comilla".into()),
                    },
                    Some(other) => text.push(other),
                }
            }
            tokens.push(Token::Quoted(text));
        } else {
            let mut word = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() || c == '"' {
                    break;
                }
                word.push(c);
                chars.next();
            }
            tokens.push(Token::Word(word));
        }
    }
    Ok(tokens)
}

fn take_quoted(rest: &mut &[Token]) -> Option<String> {
    if let [Token::Quoted(text), tail @ ..] = *rest {
        *rest = tail;
        Some(text.clone())
    } else {
        None
    }
}

fn numbers(rest: &mut &[Token], count: usize) -> Result<Vec<f32>> {
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        match *rest {
            [Token::Word(word), tail @ ..] if !word.contains('=') => {
                out.push(number(word)?);
                *rest = tail;
            }
            _ => return Err("faltan números".into()),
        }
    }
    Ok(out)
}

fn number(word: &str) -> Result<f32> {
    word.parse::<f32>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("número inválido «{word}»"))
}

fn point(word: &str) -> Result<(f32, f32)> {
    let (x, y) = word
        .split_once(',')
        .ok_or_else(|| format!("punto inválido «{word}»; se escribe x,y"))?;
    Ok((number(x)?, number(y)?))
}

fn end(word: &str) -> Result<End> {
    if word.contains(',') {
        point(word).map(|(x, y)| End::Point(x, y))
    } else {
        Ok(End::Item(word.to_string()))
    }
}

fn attr(token: &Token) -> Result<(&str, &str)> {
    match token {
        Token::Word(word) => word
            .split_once('=')
            .ok_or_else(|| format!("se esperaba clave=valor y llegó «{word}»")),
        Token::Quoted(text) => Err(format!("texto «{text}» fuera de lugar")),
    }
}

fn pick<T: Copy>(key: &str, value: &str, options: &[(&str, T)]) -> Result<T> {
    options
        .iter()
        .find(|(name, _)| *name == value)
        .map(|(_, v)| *v)
        .ok_or_else(|| format!("{key} inválido «{value}»"))
}

/// Posición del texto: uno de los 9 nombres o dos fracciones `x,y` entre 0 y 1.
fn align(key: &str, value: &str) -> Result<Align> {
    if let Some(i) = Align::NAMES.iter().position(|n| *n == value) {
        return Ok(Align::ALL[i]);
    }
    let (x, y) = point(value).map_err(|_| format!("{key} inválido «{value}»"))?;
    Ok(Align {
        x: x.clamp(0.0, 1.0),
        y: y.clamp(0.0, 1.0),
    })
}

fn style(value: &str) -> Result<Style> {
    pick(
        "style",
        value,
        &[
            ("sketch", Style::Sketch),
            ("draw", Style::Draw),
            ("clean", Style::Clean),
        ],
    )
}

const PALETTE: [(&str, Palette); 8] = [
    ("black", Palette::Black),
    ("grey", Palette::Grey),
    ("red", Palette::Red),
    ("orange", Palette::Orange),
    ("yellow", Palette::Yellow),
    ("green", Palette::Green),
    ("blue", Palette::Blue),
    ("violet", Palette::Violet),
];

fn color(value: &str) -> Result<Color> {
    if let Some(hex) = value.strip_prefix('#')
        && hex.len() == 6
        && let Ok(rgb) = u32::from_str_radix(hex, 16)
    {
        return Ok(Color::Rgb(rgb));
    }
    pick("color", value, &PALETTE).map(Color::Named)
}

/// Un id es letras, números, `_`, `-` o `.`: nunca se confunde con un punto ni con `->`.
pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty() && id != "->" && id.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Escribe el tablero en su forma canónica, sin los valores por defecto. Falla si el
/// texto no se leería igual: así nunca se guarda un tablero que no se puede abrir.
pub fn write(doc: &Doc) -> std::result::Result<String, ParseError> {
    let text = render(doc);
    if parse(&text)? != *doc {
        return Err(ParseError {
            line: 0,
            message: "el tablero cambiaría al escribirlo".into(),
        });
    }
    Ok(text)
}

fn render(doc: &Doc) -> String {
    let mut out = String::from("pliego 1");
    if doc.style != Style::Sketch {
        let _ = write!(out, " style={}", style_name(doc.style));
    }
    out.push('\n');
    for item in &doc.items {
        line(&mut out, item);
        out.push('\n');
    }
    out
}

pub(crate) fn line(out: &mut String, item: &Item) {
    let quoted = |out: &mut String| {
        if let Some(label) = &item.label {
            out.push_str(" \"");
            for c in label.chars() {
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    c => out.push(c),
                }
            }
            out.push('"');
        }
    };
    match &item.shape {
        Shape::Rect { kind, x, y, w, h } => {
            let name = match kind {
                RectKind::Box => "box",
                RectKind::Ellipse => "ellipse",
                RectKind::Diamond => "diamond",
                RectKind::Frame => "frame",
                RectKind::Note => "note",
            };
            let _ = write!(out, "{name} {}", item.id);
            quoted(out);
            let _ = write!(out, " {x} {y} {w} {h}");
        }
        Shape::Text { x, y } => {
            let _ = write!(out, "text {}", item.id);
            quoted(out);
            let _ = write!(out, " {x} {y}");
        }
        Shape::Path { kind, points } => {
            let _ = write!(
                out,
                "{} {}",
                if *kind == PathKind::Line { "line" } else { "ink" },
                item.id
            );
            for (x, y) in points {
                let _ = write!(out, " {x},{y}");
            }
        }
        Shape::Arrow { from, to } => {
            let _ = write!(out, "arrow {} {} -> {}", item.id, end_text(from), end_text(to));
            quoted(out);
        }
    }
    let look = &item.look;
    let base = Look::default();
    if look.color != base.color {
        let _ = write!(out, " color={}", color_text(look.color));
    }
    if look.fill != base.fill {
        let fill = match look.fill {
            Fill::None => "none",
            Fill::Semi => "semi",
            Fill::Solid => "solid",
            Fill::Hachure => "hachure",
            Fill::Cross => "cross",
        };
        let _ = write!(out, " fill={fill}");
    }
    if let Some(bg) = look.bg {
        let _ = write!(out, " bg={}", color_text(bg));
    }
    if look.dash != base.dash {
        let _ = write!(
            out,
            " dash={}",
            if look.dash == Dash::Dashed { "dashed" } else { "dotted" }
        );
    }
    if look.size != base.size {
        let size = match look.size {
            Size::S => "s",
            Size::M => "m",
            Size::L => "l",
            Size::Xl => "xl",
        };
        let _ = write!(out, " size={size}");
    }
    if let Some(style) = look.style {
        let _ = write!(out, " style={}", style_name(style));
    }
    if look.font != base.font {
        let _ = write!(out, " font={}", if look.font == Font::Sans { "sans" } else { "mono" });
    }
    if look.rough != base.rough {
        let _ = write!(out, " rough={}", look.rough);
    }
    if look.angle != base.angle {
        let _ = write!(out, " angle={}", look.angle);
    }
    if look.head != base.head {
        let head = match look.head {
            Head::None => "none",
            Head::Start => "start",
            Head::End => "end",
            Head::Both => "both",
        };
        let _ = write!(out, " head={head}");
    }
    if let Some(text) = look.text {
        let _ = write!(out, " text={}", color_text(text));
    }
    // Con a lo sumo 2 decimales: lo que se guarda es lo que se vuelve a leer.
    let cent = |v: f32| (v * 100.0).round() / 100.0;
    let align = Align {
        x: cent(look.align.x),
        y: cent(look.align.y),
    };
    if align != base.align {
        match align.name() {
            Some(name) => {
                let _ = write!(out, " align={name}");
            }
            None => {
                let _ = write!(out, " align={},{}", align.x, align.y);
            }
        }
    }
}

fn end_text(end: &End) -> String {
    match end {
        End::Point(x, y) => format!("{x},{y}"),
        End::Item(id) => id.clone(),
    }
}

fn color_text(color: Color) -> String {
    match color {
        Color::Rgb(rgb) => format!("#{rgb:06x}"),
        Color::Named(p) => PALETTE
            .iter()
            .find(|(_, v)| *v == p)
            .map(|(n, _)| n.to_string())
            .unwrap_or_default(),
    }
}

fn style_name(style: Style) -> &'static str {
    match style {
        Style::Sketch => "sketch",
        Style::Draw => "draw",
        Style::Clean => "clean",
    }
}
