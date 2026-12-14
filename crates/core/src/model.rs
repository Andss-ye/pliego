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
