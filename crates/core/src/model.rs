//! Elementos del tablero y su apariencia.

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
