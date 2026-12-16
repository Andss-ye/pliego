//! Interfaz del editor dibujada sobre el tablero: barra de herramientas abajo al centro,
//! panel de estilo arriba a la derecha, menú ☰, menú del clic derecho, zoom, avisos
//! y marcas de selección.

use pliego_core::{Align, Dash, Fill, Font, Head, Palette, Size, Style};
use pliego_render::Glyphs;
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
    Frame,
    Eraser,
}

impl Tool {
    /// En el orden de la barra.
    pub const ALL: [Tool; 12] = [
        Tool::Hand,
        Tool::Select,
        Tool::Box,
        Tool::Diamond,
        Tool::Ellipse,
        Tool::Arrow,
        Tool::Line,
        Tool::Pen,
        Tool::Text,
        Tool::Note,
        Tool::Frame,
        Tool::Eraser,
    ];

    /// Tecla de la herramienta, como en Excalidraw; el marco no tiene.
    pub fn key(self) -> Option<char> {
        Some(match self {
            Tool::Hand => 'H',
            Tool::Select => '1',
            Tool::Box => '2',
            Tool::Diamond => '3',
            Tool::Ellipse => '4',
            Tool::Arrow => '5',
            Tool::Line => '6',
            Tool::Pen => '7',
            Tool::Text => '8',
            Tool::Note => '9',
            Tool::Eraser => '0',
            Tool::Frame => return None,
        })
    }

    /// Herramientas que crean algo: con ellas se muestra el panel de estilo.
    pub fn draws(self) -> bool {
        !matches!(self, Tool::Hand | Tool::Select | Tool::Eraser)
    }
}

/// Lo que se elige en la barra o en el panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UiAction {
    Tool(Tool),
    Color(Palette),
    Fill(Fill),
    Dash(Dash),
    Size(Size),
    Style(Style),
    Font(Font),
    Head(Head),
    /// Color del texto; `None` es automático.
    TextColor(Option<Palette>),
    Align(Align),
    /// Abre o cierra el menú ☰.
    Menu,
    Run(Command),
}

/// Lo que se hace desde el menú ☰, el menú del clic derecho o la píldora de zoom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Fit,
    ZoomReset,
    ExportPng,
    ExportSvg,
    ExportExcalidraw,
    Agent,
    Quit,
    MoveLabel,
    CopyPng,
    CopySvg,
    Duplicate,
    Delete,
}

impl Command {
    /// Lo que muestra el menú ☰, en orden.
    pub const MENU: [Command; 6] = [
        Command::Fit,
        Command::ExportPng,
        Command::ExportSvg,
        Command::ExportExcalidraw,
        Command::Agent,
        Command::Quit,
    ];

    fn label(self) -> &'static str {
        match self {
            Command::Fit => "Encajar todo",
            Command::ZoomReset => "Zoom 100 %",
            Command::ExportPng => "Exportar PNG",
            Command::ExportSvg => "Exportar SVG",
            Command::ExportExcalidraw => "Exportar .excalidraw",
            Command::Agent => "Pedir al agente",
            Command::Quit => "Salir",
            Command::MoveLabel => "Mover texto",
            Command::CopyPng => "Copiar como PNG",
            Command::CopySvg => "Copiar como SVG",
            Command::Duplicate => "Duplicar",
            Command::Delete => "Borrar",
        }
    }

    fn key(self, mac: bool) -> String {
        let cmd = if mac { "⌘" } else { "Ctrl+" };
        match self {
            Command::Fit => "F".into(),
            Command::ZoomReset => format!("{cmd}0"),
            Command::Agent => "@".into(),
            Command::Quit => "Q".into(),
            Command::CopyPng => {
                if mac {
                    "⇧⌥C".into()
                } else {
                    "Shift+Alt+C".into()
                }
            }
            Command::Duplicate => format!("{cmd}D"),
            Command::Delete => if mac { "⌫" } else { "Supr" }.into(),
            _ => String::new(),
        }
    }
}

/// Menú del clic derecho: dónde se abrió y qué ofrece.
#[derive(Debug, Clone, PartialEq)]
pub struct Context {
    pub x: f32,
    pub y: f32,
    pub items: Vec<Command>,
}

/// Aviso en una burbuja arriba al centro.
#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub text: String,
    pub error: bool,
}

/// Lo que muestra el panel de estilo: el estilo actual y qué secciones aplican.
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub color: Palette,
    pub fill: Fill,
    pub dash: Dash,
    pub size: Size,
    pub style: Style,
    pub font: Font,
    pub head: Head,
    /// Hay una flecha seleccionada o la herramienta es flecha: se muestran las puntas.
    pub arrows: bool,
    /// Hay texto o la herramienta lo crea: se muestra la letra.
    pub text: bool,
    /// Lo seleccionado es una figura con texto: color del texto y posición.
    pub label: Option<(Option<Palette>, Align)>,
}

/// Estado que la interfaz necesita para dibujarse; todo en píxeles de pantalla.
#[derive(Debug, Clone, PartialEq)]
pub struct UiState {
    pub width: f32,
    pub height: f32,
    /// Píxeles de pantalla por punto: 2 en pantallas Retina.
    pub scale: f32,
    pub tool: Tool,
    pub panel: Option<Panel>,
    /// Opción bajo el mouse, para resaltarla.
    pub hover: Option<UiAction>,
    pub menu: bool,
    pub context: Option<Context>,
    pub toast: Option<Toast>,
    /// Pedido al agente mientras se escribe.
    pub prompt: Option<String>,
    pub zoom: f32,
    /// En macOS los atajos se muestran con ⌘.
    pub mac: bool,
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

const INK: u32 = 0x1e1e1e;
const ACCENT: u32 = 0x4f46e5;
const ACCENT_BG: u32 = 0xe0e7ff;
const HOVER_BG: u32 = 0xf1f1f1;
const BORDER: u32 = 0xe5e5e5;
const MUTED: u32 = 0x8a8a8a;
const DANGER: u32 = 0xc92a2a;
/// Atajos que el menú ☰ enseña en macOS.
const SHORTCUTS_MAC: [(&str, &str); 8] = [
    ("1 – 0", "herramientas"),
    ("H", "mano"),
    ("⌘Z", "deshacer"),
    ("⌘⇧Z", "rehacer"),
    ("Enter", "escribir texto"),
    ("Rueda", "mover"),
    ("⌥ Rueda", "zoom"),
    ("Clic derecho", "más opciones"),
];
/// Los mismos atajos en Linux y Windows.
const SHORTCUTS_PC: [(&str, &str); 8] = [
    ("1 – 0", "herramientas"),
    ("H", "mano"),
    ("Ctrl+Z", "deshacer"),
    ("Ctrl+Shift+Z", "rehacer"),
    ("Enter", "escribir texto"),
    ("Rueda", "mover"),
    ("Ctrl+Rueda", "zoom"),
    ("Clic derecho", "más opciones"),
];

fn shortcuts(mac: bool) -> &'static [(&'static str, &'static str)] {
    if mac { &SHORTCUTS_MAC } else { &SHORTCUTS_PC }
}

/// Tecla y qué hace la fila `k` de los atajos.
fn shortcut(mac: bool, k: usize) -> (String, &'static str) {
    let (keys, what) = shortcuts(mac)[k];
    (keys.to_string(), what)
}

/// Texto de la píldora del pedido al agente, con el cursor al final.
fn prompt_line(text: &str) -> String {
    format!("@ {text}|")
}
const PALETTE: [(Palette, u32); 8] = [
    (Palette::Black, 0x1e1e1e),
    (Palette::Grey, 0x868e96),
    (Palette::Red, 0xe03131),
    (Palette::Orange, 0xf08c00),
    (Palette::Yellow, 0xe8b10b),
    (Palette::Green, 0x2f9e44),
    (Palette::Blue, 0x1971c2),
    (Palette::Violet, 0x6741d9),
];

/// Rectángulo en píxeles: x, y, ancho, alto.
type R = [f32; 4];

/// Tarjeta flotante: su rectángulo, sus opciones en `Layout::items` y si lleva los atajos.
struct Card {
    r: R,
    items: std::ops::Range<usize>,
    notes: bool,
}

/// Posición de la barra, del panel y de cada opción; la comparten `draw`, `hit` y `covers`.
struct Layout {
    bar: R,
    panel: Option<R>,
    /// Tarjetas que tapan el tablero: botón ☰, menú, clic derecho y zoom.
    cards: Vec<Card>,
    items: Vec<(R, UiAction)>,
    /// Filas de atajos del menú ☰: solo texto.
    notes: Vec<(R, usize)>,
}

fn has(r: R, x: f32, y: f32) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

/// Calcula dónde cae cada botón de la barra y del panel para el tamaño de pantalla dado.
fn layout(ui: &UiState) -> Layout {
    let s = ui.scale;
    let (btn, gap, pad) = (36.0 * s, 4.0 * s, 6.0 * s);
    let n = Tool::ALL.len() as f32;
    let (bw, bh) = (n * btn + (n - 1.0) * gap + 2.0 * pad, btn + 2.0 * pad);
    let bar = [(ui.width - bw) / 2.0, ui.height - 12.0 * s - bh, bw, bh];
    let mut items = Vec::with_capacity(48);
    for (i, t) in Tool::ALL.iter().enumerate() {
        let x = bar[0] + pad + i as f32 * (btn + gap);
        items.push(([x, bar[1] + pad, btn, btn], UiAction::Tool(*t)));
    }
    let mut cards = Vec::new();
    let mut notes = Vec::new();
    // Botón ☰ arriba a la izquierda y, si está abierto, su menú debajo.
    let menu_btn = [12.0 * s, 12.0 * s, btn + 2.0 * pad, btn + 2.0 * pad];
    cards.push(Card {
        r: menu_btn,
        items: items.len()..items.len() + 1,
        notes: false,
    });
    items.push(([menu_btn[0] + pad, menu_btn[1] + pad, btn, btn], UiAction::Menu));
    if ui.menu {
        let (mw, rh, nh) = (260.0 * s, 32.0 * s, 24.0 * s);
        let top = menu_btn[1] + menu_btn[3] + 8.0 * s;
        let base = 2.0 * pad + rh * Command::MENU.len() as f32 + 12.0 * s;
        // Los atajos que quepan sobre la barra; en un panel bajo, ninguno.
        let room = ((bar[1] - 8.0 * s - top - base) / nh).floor().max(0.0) as usize;
        let shown = shortcuts(ui.mac).len().min(room);
        let h = base + nh * shown as f32 - if shown == 0 { 12.0 * s } else { 0.0 };
        cards.push(Card {
            r: [12.0 * s, top, mw, h],
            items: items.len()..items.len() + Command::MENU.len(),
            notes: true,
        });
        for (k, c) in Command::MENU.iter().enumerate() {
            items.push((
                [12.0 * s + pad, top + pad + rh * k as f32, mw - 2.0 * pad, rh],
                UiAction::Run(*c),
            ));
        }
        let notes_top = top + pad + rh * Command::MENU.len() as f32 + 12.0 * s;
        for k in 0..shown {
            notes.push(([12.0 * s + pad, notes_top + nh * k as f32, mw - 2.0 * pad, nh], k));
        }
    }
    // Píldora de zoom abajo a la izquierda: un clic vuelve a 100 %.
    let zoom = [12.0 * s, bar[1], 72.0 * s, bh];
    if zoom[0] + zoom[2] + 8.0 * s <= bar[0] {
        cards.push(Card {
            r: zoom,
            items: items.len()..items.len() + 1,
            notes: false,
        });
        items.push((
            [zoom[0] + pad, zoom[1] + pad, zoom[2] - 2.0 * pad, btn],
            UiAction::Run(Command::ZoomReset),
        ));
    }
    if let Some(c) = &ui.context {
        let (cw, rh) = (220.0 * s, 32.0 * s);
        let h = 2.0 * pad + rh * c.items.len() as f32;
        let x = c.x.min(ui.width - cw - 8.0 * s).max(0.0);
        let y = c.y.min(ui.height - h - 8.0 * s).max(0.0);
        cards.push(Card {
            r: [x, y, cw, h],
            items: items.len()..items.len() + c.items.len(),
            notes: false,
        });
        for (k, cmd) in c.items.iter().enumerate() {
            items.push((
                [x + pad, y + pad + rh * k as f32, cw - 2.0 * pad, rh],
                UiAction::Run(*cmd),
            ));
        }
    }
    let Some(p) = &ui.panel else {
        return Layout {
            bar,
            panel: None,
            cards,
            items,
            notes,
        };
    };
    let colors = PALETTE.map(|(c, _)| UiAction::Color(c));
    let fills = [Fill::None, Fill::Semi, Fill::Solid, Fill::Hachure].map(UiAction::Fill);
    let dashes = [Dash::Solid, Dash::Dashed, Dash::Dotted].map(UiAction::Dash);
    let sizes = [Size::S, Size::M, Size::L, Size::Xl].map(UiAction::Size);
    let styles = [Style::Sketch, Style::Draw, Style::Clean].map(UiAction::Style);
    let fonts = [Font::Hand, Font::Sans, Font::Mono].map(UiAction::Font);
    let heads = [Head::None, Head::Start, Head::End, Head::Both].map(UiAction::Head);
    let mut text_colors = vec![UiAction::TextColor(None)];
    text_colors.extend(PALETTE.map(|(c, _)| UiAction::TextColor(Some(c))));
    let mut rows: Vec<&[UiAction]> = vec![&colors, &fills, &dashes, &sizes, &styles];
    if p.text {
        rows.push(&fonts);
    }
    if p.arrows {
        rows.push(&heads);
    }
    if p.label.is_some() {
        rows.push(&text_colors);
    }
    let (w, row_h, sep) = (176.0 * s, 26.0 * s, 6.0 * s);
    let x0 = ui.width - 12.0 * s - w;
    let mut y = 12.0 * s + pad + 2.0 * s;
    for acts in &rows {
        let n = acts.len() as f32;
        let g = if acts.len() >= 8 { 0.0 } else { gap };
        let cw = (w - 2.0 * (pad + 2.0 * s) - g * (n - 1.0)) / n;
        for (i, a) in acts.iter().enumerate() {
            let x = x0 + pad + 2.0 * s + i as f32 * (cw + g);
            items.push(([x, y, cw, row_h], *a));
        }
        y += row_h + sep;
    }
    // Posición del texto: rejilla 3×3, como la figura vista en pequeño.
    if p.label.is_some() {
        let cell = 20.0 * s;
        for (k, a) in Align::ALL.iter().enumerate() {
            let (col, row) = ((k % 3) as f32, (k / 3) as f32);
            items.push((
                [x0 + pad + 2.0 * s + col * cell, y + row * cell, cell, cell],
                UiAction::Align(*a),
            ));
        }
        y += 3.0 * cell + sep;
    }
    let top = 12.0 * s;
    let panel = [x0, top, w, y - sep + pad + 2.0 * s - top];
    Layout {
        bar,
        panel: Some(panel),
        cards,
        items,
        notes,
    }
}

/// Dibuja la barra, el panel, los menús, el zoom y los avisos.
pub fn draw(pixmap: &mut Pixmap, ui: &UiState, glyphs: &mut Glyphs) {
    let l = layout(ui);
    let s = ui.scale;
    card(pixmap, l.bar, s);
    if let Some(p) = l.panel {
        card(pixmap, p, s);
    }
    // Primero la barra y el panel; encima cada tarjeta flotante con lo suyo, la última arriba.
    let own = |k: usize| l.cards.iter().any(|c| c.items.contains(&k));
    for (k, &(r, a)) in l.items.iter().enumerate() {
        if !own(k) {
            item(pixmap, ui, glyphs, r, a);
        }
    }
    for c in &l.cards {
        card(pixmap, c.r, s);
        for &(r, a) in &l.items[c.items.clone()] {
            item(pixmap, ui, glyphs, r, a);
        }
        if c.notes {
            for &(r, n) in &l.notes {
                note(pixmap, ui, glyphs, r, n);
            }
        }
    }
    if let Some(t) = &ui.toast {
        pill(
            pixmap,
            glyphs,
            &toast_line(glyphs, ui, &t.text),
            ui.width / 2.0,
            12.0 * s,
            s,
            if t.error { DANGER } else { INK },
        );
    }
    if let Some(text) = &ui.prompt {
        let line = fit(glyphs, &prompt_line(text), pill_room(ui), 13.0 * s, true);
        pill(pixmap, glyphs, &line, ui.width / 2.0, l.bar[1] - 52.0 * s, s, INK);
    }
}

/// Rectángulos que ocupa la interfaz en pantalla, con su sombra; pueden encimarse.
pub fn regions(ui: &UiState, glyphs: &Glyphs) -> Vec<R> {
    let l = layout(ui);
    let s = ui.scale;
    let mut out = vec![l.bar];
    out.extend(l.panel);
    out.extend(l.cards.iter().map(|c| c.r));
    if let Some(t) = &ui.toast {
        out.push(pill_rect(
            glyphs,
            &toast_line(glyphs, ui, &t.text),
            ui.width,
            12.0 * s,
            s,
        ));
    }
    if let Some(text) = &ui.prompt {
        let line = fit(glyphs, &prompt_line(text), pill_room(ui), 13.0 * s, true);
        out.push(pill_rect(glyphs, &line, ui.width, l.bar[1] - 52.0 * s, s));
    }
    let e = 6.0 * s;
    out.into_iter()
        .map(|r| [r[0] - e, r[1] - e, r[2] + 2.0 * e, r[3] + 2.0 * e])
        .collect()
}

/// Ancho máximo del texto de una burbuja: la pantalla menos márgenes y relleno.
fn pill_room(ui: &UiState) -> f32 {
    ui.width - 56.0 * ui.scale
}

/// El aviso tal como cabe en pantalla: se corta el final.
fn toast_line(glyphs: &Glyphs, ui: &UiState, text: &str) -> String {
    fit(glyphs, text, pill_room(ui), 13.0 * ui.scale, false)
}

/// `text` recortado con «…» para medir como mucho `max`; con `keep_end` se ve el final
/// (donde se escribe) y si no, el principio.
fn fit(glyphs: &Glyphs, text: &str, max: f32, size: f32, keep_end: bool) -> String {
    if glyphs.width(text, size) <= max {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        if keep_end {
            chars.remove(0);
        } else {
            chars.pop();
        }
        let body: String = chars.iter().collect();
        let line = if keep_end {
            format!("…{body}")
        } else {
            format!("{body}…")
        };
        if glyphs.width(&line, size) <= max {
            return line;
        }
    }
    "…".into()
}

/// Rectángulo de una burbuja de texto centrada en la pantalla de ancho `width`.
fn pill_rect(glyphs: &Glyphs, text: &str, width: f32, y: f32, s: f32) -> R {
    let w = (glyphs.width(text, 13.0 * s) + 32.0 * s).min(width - 24.0 * s);
    [width / 2.0 - w / 2.0, y, w, 40.0 * s]
}

/// Dibuja una opción: fondo si está activa o bajo el mouse, y su icono o su texto.
fn item(pixmap: &mut Pixmap, ui: &UiState, glyphs: &mut Glyphs, r: R, a: UiAction) {
    let s = ui.scale;
    let on = is_active(ui, a);
    let swatch = matches!(a, UiAction::Color(_) | UiAction::TextColor(_));
    let bg = if on && !swatch {
        Some(ACCENT_BG)
    } else if ui.hover == Some(a) {
        Some(HOVER_BG)
    } else {
        None
    };
    if let Some(c) = bg {
        let mut ic = Ic::new(0.0, 0.0, 1.0);
        ic.rr(r[0], r[1], r[2], r[3], 8.0 * s);
        fill(pixmap, ic, color(c, 1.0));
    }
    let (cx, cy) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    match a {
        UiAction::Run(Command::ZoomReset) => {
            let text = format!("{:.0}%", ui.zoom * 100.0);
            text_at(glyphs, pixmap, &text, cx, cy, 13.0 * s, INK, (0.5, 0.5));
        }
        UiAction::Run(cmd) => {
            let tone = if cmd == Command::Delete { DANGER } else { INK };
            text_at(
                glyphs,
                pixmap,
                cmd.label(),
                r[0] + 10.0 * s,
                cy,
                13.0 * s,
                tone,
                (0.0, 0.5),
            );
            let key = cmd.key(ui.mac);
            text_at(
                glyphs,
                pixmap,
                &key,
                r[0] + r[2] - 10.0 * s,
                cy,
                12.0 * s,
                MUTED,
                (1.0, 0.5),
            );
        }
        UiAction::TextColor(c) => {
            let hex = c.map_or(INK, |c| PALETTE.iter().find(|(p, _)| *p == c).map_or(INK, |(_, h)| *h));
            text_at(glyphs, pixmap, "A", cx, cy, 15.0 * s, hex, (0.5, 0.5));
            if c.is_none() {
                // Automático: la A sobre medio fondo oscuro.
                let mut i = Ic::new(cx - 7.0 * s, cy + 8.0 * s, s);
                i.m(0.0, 0.0).l(14.0, 0.0);
                stroke(pixmap, i, 1.5 * s, color(MUTED, 1.0));
            }
            if on {
                let mut i = Ic::new(0.0, 0.0, 1.0);
                i.rr(r[0] + 1.0 * s, r[1] + 2.0 * s, r[2] - 2.0 * s, r[3] - 4.0 * s, 6.0 * s);
                stroke(pixmap, i, 1.5 * s, color(ACCENT, 1.0));
            }
        }
        UiAction::Align(al) => {
            let mut i = Ic::new(0.0, 0.0, 1.0);
            i.rr(r[0] + 3.0 * s, r[1] + 3.0 * s, r[2] - 6.0 * s, r[3] - 6.0 * s, 3.0 * s);
            stroke(pixmap, i, s, color(if on { ACCENT } else { BORDER }, 1.0));
            let (col, row) = al.cell();
            let (dx, dy) = (col as f32 / 2.0, row as f32 / 2.0);
            let mut d = Ic::new(0.0, 0.0, 1.0);
            d.dot(
                r[0] + 7.0 * s + (r[2] - 14.0 * s) * dx,
                r[1] + 7.0 * s + (r[3] - 14.0 * s) * dy,
                2.0 * s,
            );
            fill(pixmap, d, color(if on { ACCENT } else { INK }, 1.0));
        }
        _ => icon(pixmap, a, (cx - 10.0 * s, cy - 10.0 * s), on, s),
    }
    // Número de la herramienta en la esquina, como en Excalidraw.
    if let UiAction::Tool(t) = a
        && let Some(k) = t.key()
    {
        let mut buf = [0u8; 4];
        let k = k.encode_utf8(&mut buf);
        text_at(
            glyphs,
            pixmap,
            k,
            r[0] + r[2] - 3.0 * s,
            r[1] + r[3] - 2.0 * s,
            9.0 * s,
            MUTED,
            (1.0, 1.0),
        );
    }
}

/// Una fila de atajos del menú ☰: qué hace a la izquierda, la tecla a la derecha.
fn note(pixmap: &mut Pixmap, ui: &UiState, glyphs: &mut Glyphs, r: R, k: usize) {
    let s = ui.scale;
    let (keys, what) = shortcut(ui.mac, k);
    let cy = r[1] + r[3] / 2.0;
    text_at(glyphs, pixmap, what, r[0] + 10.0 * s, cy, 12.0 * s, MUTED, (0.0, 0.5));
    text_at(
        glyphs,
        pixmap,
        &keys,
        r[0] + r[2] - 10.0 * s,
        cy,
        12.0 * s,
        INK,
        (1.0, 0.5),
    );
}

/// Burbuja de texto centrada en `cx`, con su borde de arriba en `y`.
fn pill(pm: &mut Pixmap, glyphs: &mut Glyphs, text: &str, cx: f32, y: f32, s: f32, tone: u32) {
    let r = pill_rect(glyphs, text, cx * 2.0, y, s);
    card(pm, r, s);
    text_at(glyphs, pm, text, cx, y + 20.0 * s, 13.0 * s, tone, (0.5, 0.5));
}

/// Si la opción es la que está activa: la herramienta actual o el valor del panel.
fn is_active(ui: &UiState, a: UiAction) -> bool {
    if let UiAction::Tool(t) = a {
        return t == ui.tool;
    }
    if a == UiAction::Menu {
        return ui.menu;
    }
    let Some(p) = &ui.panel else { return false };
    match a {
        UiAction::Color(v) => v == p.color,
        UiAction::Fill(v) => v == p.fill,
        UiAction::Dash(v) => v == p.dash,
        UiAction::Size(v) => v == p.size,
        UiAction::Style(v) => v == p.style,
        UiAction::Font(v) => v == p.font,
        UiAction::Head(v) => v == p.head,
        UiAction::TextColor(v) => p.label.is_some_and(|(c, _)| c == v),
        UiAction::Align(v) => p.label.is_some_and(|(_, a)| a == v),
        UiAction::Tool(_) | UiAction::Run(_) => false,
        UiAction::Menu => ui.menu,
    }
}

/// Qué opción hay en el punto (x, y) de la pantalla, si hay alguna.
pub fn hit(ui: &UiState, x: f32, y: f32) -> Option<UiAction> {
    let l = layout(ui);
    // La tarjeta de más arriba tapa lo que hay debajo.
    if let Some(c) = l.cards.iter().rev().find(|c| has(c.r, x, y)) {
        return l.items[c.items.clone()]
            .iter()
            .find(|(r, _)| has(*r, x, y))
            .map(|(_, a)| *a);
    }
    l.items.iter().find(|(r, _)| has(*r, x, y)).map(|(_, a)| *a)
}

/// Si (x, y) cae sobre la barra o el panel, aunque no sea sobre una opción: ahí no se dibuja.
pub fn covers(ui: &UiState, x: f32, y: f32) -> bool {
    let l = layout(ui);
    has(l.bar, x, y) || l.panel.is_some_and(|p| has(p, x, y)) || l.cards.iter().any(|c| has(c.r, x, y))
}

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

/// Dibuja la interfaz en `pm`, que es el pedazo de pantalla con su esquina en `origin`.
pub fn draw_part(pm: &mut Pixmap, ui: &UiState, glyphs: &mut Glyphs, origin: (f32, f32)) {
    ORIGIN.set(origin);
    draw(pm, ui, glyphs);
    ORIGIN.set((0.0, 0.0));
}

fn shift() -> Transform {
    let (x, y) = ORIGIN.get();
    Transform::from_translate(-x, -y)
}

#[allow(clippy::too_many_arguments)]
fn text_at(glyphs: &mut Glyphs, pm: &mut Pixmap, text: &str, x: f32, y: f32, size: f32, color: u32, at: (f32, f32)) {
    let (ox, oy) = ORIGIN.get();
    glyphs.draw_at(pm, text, x - ox, y - oy, size, color, at);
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

/// Tarjeta flotante: sombra suave, fondo blanco y borde fino.
fn card(pm: &mut Pixmap, r: R, s: f32) {
    let rr = |e: f32, dy: f32| {
        let mut ic = Ic::new(0.0, 0.0, 1.0);
        ic.rr(r[0] - e, r[1] - e + dy, r[2] + 2.0 * e, r[3] + 2.0 * e, 12.0 * s + e);
        ic
    };
    for i in (1..=4).rev() {
        let e = i as f32 * s;
        fill(pm, rr(e, 2.0 * s), color(0x000000, 0.03));
    }
    fill(pm, rr(0.0, 0.0), color(0xffffff, 1.0));
    stroke(pm, rr(0.0, 0.0), s, color(BORDER, 1.0));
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
    fn c(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) -> &mut Self {
        let (a, b) = self.p(a, b);
        let (c, d) = self.p(c, d);
        let (x, y) = self.p(x, y);
        self.pb.cubic_to(a, b, c, d, x, y);
        self
    }
    fn z(&mut self) -> &mut Self {
        self.pb.close();
        self
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32) -> &mut Self {
        self.m(x, y).l(x + w, y).l(x + w, y + h).l(x, y + h).z()
    }
    fn rr(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32) -> &mut Self {
        let r = r.min(w / 2.0).min(h / 2.0);
        let a = r * 0.4477;
        self.m(x + r, y)
            .l(x + w - r, y)
            .c(x + w - a, y, x + w, y + a, x + w, y + r);
        self.l(x + w, y + h - r)
            .c(x + w, y + h - a, x + w - a, y + h, x + w - r, y + h);
        self.l(x + r, y + h).c(x + a, y + h, x, y + h - a, x, y + h - r);
        self.l(x, y + r).c(x, y + a, x + a, y, x + r, y).z()
    }
    fn oval(&mut self, x: f32, y: f32, w: f32, h: f32) -> &mut Self {
        let (x, y) = self.p(x, y);
        if let Some(r) = tiny_skia::Rect::from_xywh(x, y, w * self.k, h * self.k) {
            self.pb.push_oval(r);
        }
        self
    }
    fn dot(&mut self, x: f32, y: f32, r: f32) -> &mut Self {
        let (x, y) = self.p(x, y);
        self.pb.push_circle(x, y, r * self.k);
        self
    }
    fn finish(self) -> Option<Path> {
        self.pb.finish()
    }
}

/// Dibuja el icono de una opción en una cuadrícula de 20 × 20 puntos con esquina `o`.
fn icon(pm: &mut Pixmap, a: UiAction, o: (f32, f32), on: bool, s: f32) {
    let ink = color(if on { ACCENT } else { INK }, 1.0);
    let w = 1.75 * s;
    let mk = || Ic::new(o.0, o.1, s);
    let mut i = mk();
    match a {
        UiAction::Tool(t) => {
            tool_path(&mut i, t);
            stroke(pm, i, w, ink);
        }
        UiAction::Color(c) => {
            let hex = PALETTE.iter().find(|(p, _)| *p == c).map_or(INK, |(_, h)| *h);
            fill(pm, i.dot(10.0, 10.0, 5.5).clone(), color(hex, 1.0));
            if on {
                stroke(pm, mk().dot(10.0, 10.0, 8.3).clone(), 1.5 * s, color(hex, 1.0));
            }
        }
        UiAction::Fill(f) => {
            match f {
                Fill::Semi => fill(
                    pm,
                    i.rr(4.0, 4.0, 12.0, 12.0, 2.5).clone(),
                    color(if on { ACCENT } else { INK }, 0.2),
                ),
                Fill::Solid => fill(pm, i.rr(4.0, 4.0, 12.0, 12.0, 2.5).clone(), ink),
                Fill::Hachure | Fill::Cross => {
                    i.m(4.0, 10.0)
                        .l(10.0, 4.0)
                        .m(4.0, 16.0)
                        .l(16.0, 4.0)
                        .m(10.0, 16.0)
                        .l(16.0, 10.0);
                    stroke(pm, i, 1.25 * s, ink);
                }
                Fill::None => {}
            }
            stroke(pm, mk().rr(4.0, 4.0, 12.0, 12.0, 2.5).clone(), w, ink);
        }
        UiAction::Dash(d) => {
            match d {
                Dash::Solid => i.m(3.0, 10.0).l(17.0, 10.0),
                Dash::Dashed => i
                    .m(3.0, 10.0)
                    .l(7.0, 10.0)
                    .m(9.0, 10.0)
                    .l(13.0, 10.0)
                    .m(15.0, 10.0)
                    .l(17.0, 10.0),
                Dash::Dotted => i
                    .dot(4.0, 10.0, 0.5)
                    .dot(8.0, 10.0, 0.5)
                    .dot(12.0, 10.0, 0.5)
                    .dot(16.0, 10.0, 0.5),
            };
            stroke(pm, i, w, ink);
        }
        UiAction::Size(z) => {
            let t = match z {
                Size::S => 1.25,
                Size::M => 2.25,
                Size::L => 3.5,
                Size::Xl => 5.0,
            };
            stroke(pm, i.m(4.5, 10.0).l(15.5, 10.0).clone(), t * s, ink);
        }
        UiAction::Style(st) => match st {
            Style::Sketch => {
                i.m(3.0, 11.0)
                    .c(6.0, 7.5, 8.0, 13.0, 11.0, 10.0)
                    .c(13.0, 8.0, 15.0, 9.5, 17.0, 8.5);
                i.m(3.0, 12.5)
                    .c(6.0, 9.5, 8.5, 14.5, 11.5, 11.5)
                    .c(13.5, 9.5, 15.5, 11.0, 17.0, 10.0);
                stroke(pm, i, 1.25 * s, ink);
            }
            Style::Draw => {
                i.m(3.0, 13.0)
                    .c(7.0, 4.0, 12.0, 15.0, 17.0, 7.0)
                    .c(12.0, 17.5, 7.0, 9.5, 3.0, 13.0)
                    .z();
                fill(pm, i, ink);
            }
            Style::Clean => stroke(pm, i.m(3.5, 14.5).l(16.5, 5.5).clone(), w, ink),
        },
        UiAction::Font(f) => {
            match f {
                Font::Hand => i
                    .m(3.0, 12.0)
                    .c(4.5, 5.0, 7.0, 5.0, 8.0, 10.0)
                    .c(9.0, 15.0, 11.0, 15.0, 12.0, 10.0)
                    .c(12.8, 6.5, 15.0, 6.5, 17.0, 9.0),
                Font::Sans => i.oval(4.0, 8.0, 8.0, 8.0).m(12.0, 6.0).l(12.0, 16.0),
                Font::Mono => i
                    .m(5.5, 4.5)
                    .l(14.5, 4.5)
                    .m(10.0, 4.5)
                    .l(10.0, 15.5)
                    .m(5.5, 15.5)
                    .l(14.5, 15.5),
            };
            stroke(pm, i, w, ink);
        }
        UiAction::Menu => {
            i.m(4.0, 6.0)
                .l(16.0, 6.0)
                .m(4.0, 10.0)
                .l(16.0, 10.0)
                .m(4.0, 14.0)
                .l(16.0, 14.0);
            stroke(pm, i, w, ink);
        }
        UiAction::TextColor(_) | UiAction::Align(_) | UiAction::Run(_) => {}
        UiAction::Head(h) => {
            i.m(3.5, 10.0).l(16.5, 10.0);
            if matches!(h, Head::End | Head::Both) {
                i.m(12.5, 6.0).l(16.5, 10.0).l(12.5, 14.0);
            }
            if matches!(h, Head::Start | Head::Both) {
                i.m(7.5, 6.0).l(3.5, 10.0).l(7.5, 14.0);
            }
            stroke(pm, i, w, ink);
        }
    }
}

/// Trazado del icono de cada herramienta, con diseños propios.
fn tool_path(i: &mut Ic, t: Tool) {
    match t {
        Tool::Hand => {
            i.m(7.0, 10.0)
                .l(7.0, 4.5)
                .m(10.0, 9.0)
                .l(10.0, 3.0)
                .m(13.0, 9.0)
                .l(13.0, 4.0)
                .m(16.0, 12.0)
                .l(16.0, 7.0);
            i.m(7.0, 10.0)
                .l(7.0, 12.0)
                .c(5.5, 10.0, 4.0, 9.5, 3.5, 10.5)
                .c(3.2, 11.2, 3.8, 12.2, 4.8, 14.0);
            i.c(6.0, 16.0, 7.0, 17.5, 10.0, 17.5)
                .c(14.0, 17.5, 16.0, 15.5, 16.0, 12.0);
        }
        Tool::Select => {
            i.m(5.0, 3.0)
                .l(5.0, 15.5)
                .l(8.3, 12.5)
                .l(10.8, 17.0)
                .l(13.0, 16.0)
                .l(10.6, 11.5)
                .l(15.0, 11.5)
                .z();
        }
        Tool::Box => {
            i.rr(3.5, 4.5, 13.0, 11.0, 2.5);
        }
        Tool::Ellipse => {
            i.oval(3.0, 4.5, 14.0, 11.0);
        }
        Tool::Diamond => {
            i.m(10.0, 3.0).l(17.0, 10.0).l(10.0, 17.0).l(3.0, 10.0).z();
        }
        Tool::Arrow => {
            i.m(4.0, 16.0).l(16.0, 4.0).m(8.5, 4.0).l(16.0, 4.0).l(16.0, 11.5);
        }
        Tool::Line => {
            i.m(4.0, 16.0).l(16.0, 4.0);
        }
        Tool::Pen => {
            i.m(4.0, 16.0)
                .l(5.0, 12.2)
                .l(13.5, 3.7)
                .c(14.3, 2.9, 15.5, 2.9, 16.3, 3.7);
            i.c(17.1, 4.5, 17.1, 5.7, 16.3, 6.5)
                .l(7.8, 15.0)
                .z()
                .m(12.0, 5.2)
                .l(14.8, 8.0);
        }
        Tool::Text => {
            i.m(4.0, 4.5)
                .l(16.0, 4.5)
                .m(10.0, 4.5)
                .l(10.0, 16.0)
                .m(7.5, 16.0)
                .l(12.5, 16.0);
        }
        Tool::Note => {
            i.m(4.0, 4.0).l(16.0, 4.0).l(16.0, 11.0).l(11.0, 16.0).l(4.0, 16.0).z();
            i.m(16.0, 11.0).l(11.0, 11.0).l(11.0, 16.0);
        }
        Tool::Frame => {
            i.m(7.0, 3.5)
                .l(7.0, 16.5)
                .m(13.0, 3.5)
                .l(13.0, 16.5)
                .m(3.5, 7.0)
                .l(16.5, 7.0)
                .m(3.5, 13.0)
                .l(16.5, 13.0);
        }
        Tool::Eraser => {
            i.m(3.5, 12.0)
                .l(10.5, 5.0)
                .c(11.2, 4.3, 12.2, 4.3, 12.9, 5.0)
                .l(15.5, 7.6);
            i.c(16.2, 8.3, 16.2, 9.3, 15.5, 10.0).l(10.5, 15.0).l(7.0, 15.0).z();
            i.m(8.0, 7.5).l(13.0, 12.5).m(10.5, 15.0).l(16.5, 15.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(panel: bool) -> UiState {
        let p = Panel {
            color: Palette::Blue,
            fill: Fill::Semi,
            dash: Dash::Dashed,
            size: Size::M,
            style: Style::Draw,
            font: Font::Sans,
            head: Head::End,
            arrows: false,
            text: true,
            label: Some((None, Align::CENTER)),
        };
        UiState {
            width: 1200.0,
            height: 800.0,
            scale: 2.0,
            tool: Tool::Box,
            panel: panel.then_some(p),
            hover: Some(UiAction::Tool(Tool::Pen)),
            menu: false,
            context: None,
            toast: None,
            prompt: None,
            zoom: 1.0,
            mac: true,
        }
    }

    #[test]
    fn cada_herramienta_tiene_su_boton() {
        let ui = state(false);
        let l = layout(&ui);
        for t in Tool::ALL {
            let (r, _) = l
                .items
                .iter()
                .find(|(_, a)| *a == UiAction::Tool(t))
                .expect("falta el botón");
            assert_eq!(hit(&ui, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0), Some(UiAction::Tool(t)));
        }
    }

    #[test]
    fn el_panel_tiene_todas_las_opciones_y_el_tablero_queda_libre() {
        let ui = state(true);
        let l = layout(&ui);
        for (r, a) in &l.items {
            assert_eq!(hit(&ui, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0), Some(*a));
            assert!(covers(&ui, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0));
        }
        let n = |f: fn(&UiAction) -> bool| l.items.iter().filter(|(_, a)| f(a)).count();
        assert_eq!(n(|a| matches!(a, UiAction::Color(_))), 8);
        assert_eq!(n(|a| matches!(a, UiAction::Fill(_))), 4);
        assert_eq!(n(|a| matches!(a, UiAction::Dash(_))), 3);
        assert_eq!(n(|a| matches!(a, UiAction::Size(_))), 4);
        assert_eq!(n(|a| matches!(a, UiAction::Style(_))), 3);
        assert_eq!(n(|a| matches!(a, UiAction::Font(_))), 3);
        assert_eq!(n(|a| matches!(a, UiAction::Head(_))), 0, "las puntas solo con flechas");
        assert_eq!(n(|a| matches!(a, UiAction::TextColor(_))), 9);
        assert_eq!(n(|a| matches!(a, UiAction::Align(_))), 9);
        assert_eq!((hit(&ui, 600.0, 400.0), covers(&ui, 600.0, 400.0)), (None, false));
        assert_eq!(hit(&ui, 40.0, 40.0), Some(UiAction::Menu));
        assert!(!covers(&state(false), 1100.0, 100.0));
    }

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
            let mut ui = state(true);
            (ui.width, ui.height) = (w as f32, h as f32);
            draw(&mut pm, &ui, &mut Glyphs::ui());
            draw_overlay(&mut pm, &overlay, 2.0);
        }
    }

    /// Con PLIEGO_UI_PNG=<ruta> deja la interfaz sobre el papel en un PNG para revisarla a ojo.
    #[test]
    fn exporta_png_si_se_pide() {
        let Ok(path) = std::env::var("PLIEGO_UI_PNG") else {
            return;
        };
        let mut pm = Pixmap::new(1200, 800).unwrap();
        pm.fill(color(0xfbfaf7, 1.0));
        let mut ui = state(true);
        ui.menu = true;
        ui.context = Some(Context {
            x: 600.0,
            y: 420.0,
            items: vec![
                Command::MoveLabel,
                Command::CopyPng,
                Command::CopySvg,
                Command::Duplicate,
                Command::Delete,
            ],
        });
        ui.toast = Some(Toast {
            text: "copiado como PNG".into(),
            error: false,
        });
        ui.prompt = Some("conecta esto con una cola".into());
        draw(&mut pm, &ui, &mut Glyphs::ui());
        let overlay = Overlay {
            selected: vec![(200.0, 200.0, 420.0, 330.0)],
            handles: vec![(196.0, 196.0), (424.0, 196.0), (196.0, 334.0), (424.0, 334.0)],
            marquee: Some((520.0, 220.0, 700.0, 360.0)),
            hover: Some((760.0, 220.0, 900.0, 320.0)),
        };
        draw_overlay(&mut pm, &overlay, 2.0);
        pm.save_png(path).unwrap();
    }

    #[test]
    fn a_long_notice_is_cut_to_fit_the_screen() {
        let glyphs = Glyphs::ui();
        let long = "surface 1C2A0E52-45C3-8EFE-889925C9887A holds text someone is typing, so nothing was sent. Retry";
        let size = 13.0;
        let cut = fit(&glyphs, long, 300.0, size, false);
        assert!(glyphs.width(&cut, size) <= 300.0, "{cut}");
        assert!(cut.starts_with("surface") && cut.ends_with('…'), "{cut}");
        let tail = fit(&glyphs, &format!("@ {long}|"), 300.0, size, true);
        assert!(
            glyphs.width(&tail, size) <= 300.0 && tail.starts_with('…') && tail.ends_with("Retry|"),
            "{tail}"
        );
        assert_eq!(fit(&glyphs, "copiado", 300.0, size, false), "copiado");
    }

    #[test]
    fn el_menu_y_el_clic_derecho_tienen_sus_opciones() {
        let mut ui = state(false);
        let menu_items = |ui: &UiState| {
            layout(ui)
                .items
                .iter()
                .filter(|(_, a)| matches!(a, UiAction::Run(c) if *c != Command::ZoomReset))
                .count()
        };
        assert_eq!(menu_items(&ui), 0, "cerrado no tapa nada");
        ui.menu = true;
        assert_eq!(menu_items(&ui), Command::MENU.len());
        let l = layout(&ui);
        let (r, _) = l.items.iter().find(|(_, a)| *a == UiAction::Run(Command::Fit)).unwrap();
        assert_eq!(hit(&ui, r[0] + 5.0, r[1] + 5.0), Some(UiAction::Run(Command::Fit)));
        ui.menu = false;
        ui.context = Some(Context {
            x: 1190.0,
            y: 790.0,
            items: vec![Command::CopyPng, Command::Delete],
        });
        let l = layout(&ui);
        let (r, _) = l
            .items
            .iter()
            .find(|(_, a)| *a == UiAction::Run(Command::Delete))
            .unwrap();
        assert!(
            r[0] + r[2] <= 1200.0 && r[1] + r[3] <= 800.0,
            "el menú no se sale de la pantalla"
        );
    }

    #[test]
    fn every_text_of_the_interface_exists_in_its_font() {
        let glyphs = Glyphs::ui();
        for mac in [true, false] {
            let mut texts: Vec<String> = vec![prompt_line("hola")];
            for cmd in Command::MENU.iter().chain(&[
                Command::ZoomReset,
                Command::MoveLabel,
                Command::CopyPng,
                Command::CopySvg,
                Command::Duplicate,
                Command::Delete,
            ]) {
                texts.push(cmd.label().into());
                texts.push(cmd.key(mac));
            }
            for (k, _) in shortcuts(mac).iter().enumerate() {
                let (keys, what) = shortcut(mac, k);
                texts.push(keys);
                texts.push(what.into());
            }
            for t in texts {
                for c in t.chars() {
                    assert!(glyphs.has(c), "falta «{c}» en Inter ({t})");
                }
            }
        }
    }

    #[test]
    fn the_keys_shown_depend_on_the_system() {
        assert_eq!(Command::Duplicate.key(true), "⌘D");
        assert_eq!(Command::Duplicate.key(false), "Ctrl+D");
        let all = |mac| {
            (0..shortcuts(mac).len())
                .map(|k| shortcut(mac, k).0)
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert!(all(true).contains("⌘Z") && all(true).contains("⌥"));
        assert!(!all(false).contains('⌘') && !all(false).contains('⌥') && all(false).contains("Ctrl+Z"));
        assert!(prompt_line("hola").ends_with("hola|"));
    }
}
