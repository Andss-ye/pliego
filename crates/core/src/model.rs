//! Elementos del tablero y su apariencia.

/// Un tablero: el estilo de trazo por defecto y sus elementos, de atrás hacia adelante.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Doc {
    pub style: Style,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: String,
    pub shape: Shape,
    /// Texto dentro de la forma, sobre la flecha o, en `text`, el texto mismo.
    pub label: Option<String>,
    pub look: Look,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Rect {
        kind: RectKind,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    },
    Text {
        x: f32,
        y: f32,
    },
    Path {
        kind: PathKind,
        points: Vec<(f32, f32)>,
    },
    Arrow {
        from: End,
        to: End,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RectKind {
    Box,
    Ellipse,
    Diamond,
    Frame,
    Note,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathKind {
    Line,
    Ink,
}

/// Extremo de una flecha: un punto fijo o el borde de otro elemento.
#[derive(Debug, Clone, PartialEq)]
pub enum End {
    Point(f32, f32),
    Item(String),
}

/// Cómo se traza: boceto de Excalidraw, tinta de tldraw o línea limpia.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    #[default]
    Sketch,
    Draw,
    Clean,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub color: Color,
    pub fill: Fill,
    /// Color del relleno; sin él, un tono del color del trazo.
    pub bg: Option<Color>,
    pub dash: Dash,
    pub size: Size,
    /// Sin él, el estilo del tablero.
    pub style: Option<Style>,
    pub font: Font,
    /// Temblor del boceto: 0 arquitecto, 1 artista, 2 caricatura.
    pub rough: u8,
    pub angle: f32,
    pub head: Head,
    /// Color del texto; sin él, el que mejor se lee sobre el relleno.
    pub text: Option<Color>,
    /// Dónde va el texto dentro de la figura.
    pub align: Align,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            color: Color::Named(Palette::Black),
            fill: Fill::None,
            bg: None,
            dash: Dash::Solid,
            size: Size::M,
            style: None,
            font: Font::Hand,
            rough: 1,
            angle: 0.0,
            head: Head::End,
            text: None,
            align: Align::CENTER,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Named(Palette),
    Rgb(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Palette {
    Black,
    Grey,
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Violet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    None,
    Semi,
    Solid,
    Hachure,
    Cross,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dash {
    Solid,
    Dashed,
    Dotted,
}

/// Grosor del trazo y tamaño de letra a la vez, como en tldraw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    S,
    M,
    L,
    Xl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    Hand,
    Sans,
    Mono,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Head {
    None,
    Start,
    End,
    Both,
}

/// Dónde va el texto dentro de su figura, como fracción de su ancho y su alto:
/// (0, 0) arriba a la izquierda, (0,5, 0,5) el centro, (1, 1) abajo a la derecha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Align {
    pub x: f32,
    pub y: f32,
}

impl Default for Align {
    fn default() -> Self {
        Align::CENTER
    }
}

impl Align {
    pub const TOP_LEFT: Align = Align { x: 0.0, y: 0.0 };
    pub const TOP: Align = Align { x: 0.5, y: 0.0 };
    pub const TOP_RIGHT: Align = Align { x: 1.0, y: 0.0 };
    pub const LEFT: Align = Align { x: 0.0, y: 0.5 };
    pub const CENTER: Align = Align { x: 0.5, y: 0.5 };
    pub const RIGHT: Align = Align { x: 1.0, y: 0.5 };
    pub const BOTTOM_LEFT: Align = Align { x: 0.0, y: 1.0 };
    pub const BOTTOM: Align = Align { x: 0.5, y: 1.0 };
    pub const BOTTOM_RIGHT: Align = Align { x: 1.0, y: 1.0 };

    /// Las 9 posiciones con nombre, en orden de lectura: de arriba a la izquierda a abajo a la derecha.
    pub const ALL: [Align; 9] = [
        Align::TOP_LEFT,
        Align::TOP,
        Align::TOP_RIGHT,
        Align::LEFT,
        Align::CENTER,
        Align::RIGHT,
        Align::BOTTOM_LEFT,
        Align::BOTTOM,
        Align::BOTTOM_RIGHT,
    ];

    pub const NAMES: [&'static str; 9] = [
        "top-left",
        "top",
        "top-right",
        "left",
        "center",
        "right",
        "bottom-left",
        "bottom",
        "bottom-right",
    ];

    /// Casilla más cercana de la rejilla 3×3: columna y fila, 0, 1 o 2.
    pub fn cell(self) -> (u8, u8) {
        let near = |v: f32| (v * 2.0).round().clamp(0.0, 2.0) as u8;
        (near(self.x), near(self.y))
    }

    /// Nombre de la posición, si es exactamente una de las 9.
    pub fn name(&self) -> Option<&'static str> {
        Align::ALL.iter().position(|a| a == self).map(|i| Align::NAMES[i])
    }
}
