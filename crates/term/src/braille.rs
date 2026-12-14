//! Modo Braille: el tablero en caracteres de texto para terminales sin gráficos Kitty
//! (tmux, herdr, Terminal.app). Cada celda es un carácter Braille de 2 × 4 puntos con dos
//! colores: el de los puntos (lo oscuro de la celda) y el de fondo (lo claro).

use std::fmt::Write as _;

use tiny_skia::Pixmap;

/// Bit de cada punto (columna, fila) dentro del carácter Braille.
const DOTS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];

/// Diferencia de luz mínima para que una celda tenga puntos; menos es un color liso.
const EDGE: f32 = 24.0;

/// Escribe el pixmap (`cols`·2 × `rows`·4 píxeles) como texto con colores, fila por fila.
pub fn frame(pixmap: &Pixmap, cols: u16, rows: u16) -> String {
    let mut out = String::with_capacity(cols as usize * rows as usize * 24);
    let (w, h) = (pixmap.width() as usize, pixmap.height() as usize);
    let data = pixmap.data();
    let px = |x: usize, y: usize| -> [f32; 3] {
        if x >= w || y >= h {
            return [255.0; 3];
        }
        let at = (y * w + x) * 4;
        [data[at] as f32, data[at + 1] as f32, data[at + 2] as f32]
    };
    let light = |c: [f32; 3]| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    let mut last: Option<([u8; 3], [u8; 3])> = None;
    for row in 0..rows as usize {
        let _ = write!(out, "\x1b[{};1H", row + 1);
        for col in 0..cols as usize {
            // Los 8 puntos de la celda, en arreglos fijos: sin memoria nueva por celda.
            let mut cell = [(0usize, 0usize, [0.0f32; 3]); 8];
            for (k, slot) in cell.iter_mut().enumerate() {
                let (dx, dy) = (k / 4, k % 4);
                *slot = (dx, dy, px(col * 2 + dx, row * 4 + dy));
            }
            let lum = cell.map(|c| light(c.2));
            let (lo, hi) = lum
                .iter()
                .fold((f32::MAX, f32::MIN), |(a, b), l| (a.min(*l), b.max(*l)));
            let mid = (lo + hi) / 2.0;
            let (mut bits, mut ink, mut paper) = (0u32, [0.0f32; 4], [0.0f32; 4]);
            for ((dx, dy, c), l) in cell.iter().zip(&lum) {
                let target = if hi - lo >= EDGE && *l < mid {
                    bits |= DOTS[*dx][*dy];
                    &mut ink
                } else {
                    &mut paper
                };
                for k in 0..3 {
                    target[k] += c[k];
                }
                target[3] += 1.0;
            }
            let avg = |s: [f32; 4]| -> [u8; 3] {
                let n = s[3].max(1.0);
                [(s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8]
            };
            let colors = (avg(ink), avg(paper));
            if last != Some(colors) {
                let ([fr, fg, fb], [br, bg, bb]) = colors;
                let _ = write!(out, "\x1b[38;2;{fr};{fg};{fb};48;2;{br};{bg};{bb}m");
                last = Some(colors);
            }
            out.push(if bits == 0 {
                ' '
            } else {
                char::from_u32(0x2800 + bits).unwrap_or(' ')
            });
        }
    }
    out.push_str("\x1b[0m");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diagonal_becomes_dots_and_empty_paper_a_space() {
        let mut pm = Pixmap::new(4, 4).unwrap();
        pm.fill(tiny_skia::Color::from_rgba8(250, 250, 247, 255));
        for (x, y) in [(0, 0), (1, 1)] {
            let at = (y * 4 + x) * 4;
            pm.data_mut()[at..at + 3].copy_from_slice(&[20, 20, 20]);
        }
        let text = frame(&pm, 2, 1);
        let chars: Vec<char> = text
            .chars()
            .filter(|c| *c == ' ' || ('\u{2800}'..='\u{28ff}').contains(c))
            .collect();
        assert_eq!(chars, vec!['⠑', ' ']);
        assert!(text.contains("38;2;20;20;20"), "los puntos llevan el color de la tinta");
    }
}
