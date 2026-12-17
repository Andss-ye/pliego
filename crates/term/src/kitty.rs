//! Imágenes con el protocolo gráfico de Kitty: píxeles comprimidos con zlib (`o=z`) y una
//! colocación directa en la esquina del pane, sin tocar las celdas de texto.

use std::io::Write as _;

use flate2::Compression;
use flate2::write::ZlibEncoder;

const CHUNK: usize = 4096;
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Si la terminal muestra imágenes Kitty: Rex, Ghostty, kitty y WezTerm, fuera de tmux.
pub fn supported() -> bool {
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    if !var("TMUX").is_empty() {
        return false;
    }
    let term = var("TERM");
    matches!(var("TERM_PROGRAM").as_str(), "rex" | "ghostty" | "WezTerm" | "kitty")
        || in_herdr()
        || term.contains("kitty")
        || term.contains("ghostty")
}

/// Si este panel es de herdr. Estira cada imagen hasta llenar las celdas que toca: ahí solo
/// van celdas enteras.
pub fn in_herdr() -> bool {
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    is_herdr(
        &var("TERM_PROGRAM"),
        &var("TERM"),
        std::env::var_os("KITTY_WINDOW_ID").is_some(),
    )
}

/// kitty y Alacritty no ponen `TERM_PROGRAM`: abiertas desde herdr heredan el suyo.
fn is_herdr(program: &str, term: &str, kitty_window: bool) -> bool {
    program == "herdr" && !kitty_window && !term.contains("kitty") && !term.contains("alacritty")
}

/// Pregunta a la terminal si muestra imágenes. Solo para terminales que responden a DA1, que
/// cierra la respuesta; con la entrada en modo crudo y antes de leer teclas.
pub fn answers_graphics(out: &mut impl std::io::Write) -> std::io::Result<bool> {
    use std::io::Read as _;
    out.write_all(b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[c")?;
    out.flush()?;
    let mut tty = std::fs::File::open("/dev/tty")?;
    let (mut reply, mut byte) = (Vec::new(), [0]);
    while !(reply.ends_with(b"c") && reply.windows(3).any(|w| w == b"\x1b[?")) {
        tty.read_exact(&mut byte)?;
        reply.push(byte[0]);
    }
    Ok(says_ok(&reply))
}

fn says_ok(reply: &[u8]) -> bool {
    reply.windows(9).any(|w| w == b"_Gi=31;OK")
}

/// Bytes que suben `rgba` como la imagen `id` sin mostrarla; `place` la pone en pantalla.
pub fn upload(out: &mut Vec<u8>, id: u32, rgba: &[u8], width: u32, height: u32) {
    let mut z = ZlibEncoder::new(Vec::with_capacity(rgba.len() / 16), Compression::fast());
    z.write_all(rgba).expect("escribir en memoria no falla");
    let data = z.finish().expect("escribir en memoria no falla");
    let pieces: Vec<&[u8]> = if data.is_empty() {
        vec![&[]]
    } else {
        data.chunks(CHUNK / 4 * 3).collect()
    };
    for (i, piece) in pieces.iter().enumerate() {
        let more = u8::from(i + 1 < pieces.len());
        if i == 0 {
            let _ = write!(out, "\x1b_Ga=t,f=32,o=z,s={width},v={height},i={id},q=2,m={more};");
        } else {
            let _ = write!(out, "\x1b_Gm={more};");
        }
        base64(piece, out);
        out.extend_from_slice(b"\x1b\\");
    }
}

/// Dónde y qué parte de una imagen se muestra, en píxeles de pantalla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// Celda (columna, fila) desde 0 y desplazamiento en píxeles dentro de ella.
    pub cell: (u32, u32),
    pub offset: (u32, u32),
    /// Recorte de la imagen: x, y, ancho, alto.
    pub crop: (u32, u32, u32, u32),
    /// Capa: mayor queda encima.
    pub z: i32,
}

/// Bytes que muestran la imagen `id` (su única colocación) según `at`; reemplazan la anterior.
pub fn place(out: &mut Vec<u8>, id: u32, at: Place) {
    let (x, y, w, h) = at.crop;
    let _ = write!(
        out,
        "\x1b[{};{}H\x1b_Ga=p,i={id},p=1,x={x},y={y},w={w},h={h},X={},Y={},z={},C=1,q=2\x1b\\",
        at.cell.1 + 1,
        at.cell.0 + 1,
        at.offset.0,
        at.offset.1,
        at.z
    );
}

/// Bytes que quitan la imagen `id` de la pantalla pero la guardan en la terminal.
pub fn hide(out: &mut Vec<u8>, id: u32) {
    let _ = write!(out, "\x1b_Ga=d,d=i,i={id},q=2\x1b\\");
}

/// Bytes que borran la imagen `id` de la terminal.
pub fn free(out: &mut Vec<u8>, id: u32) {
    let _ = write!(out, "\x1b_Ga=d,d=I,i={id},q=2\x1b\\");
}

/// Ids de imagen de los mosaicos del tablero y, después, de las piezas de la interfaz.
pub const TILE_IDS: u32 = 0x706c_0001;
pub const UI_IDS: u32 = 0x706c_ff01;

/// Bytes que borran de la terminal todas las imágenes de pliego, también las escondidas.
pub fn clear() -> Vec<u8> {
    format!(
        "\x1b_Ga=d,d=A,q=2\x1b\\\x1b_Ga=d,d=R,x={TILE_IDS},y={},q=2\x1b\\\x1b_Ga=d,d=R,x={UI_IDS},y={},q=2\x1b\\",
        UI_IDS - 1,
        UI_IDS + 255
    )
    .into_bytes()
}

fn base64(bytes: &[u8], out: &mut Vec<u8>) {
    for group in bytes.chunks(3) {
        let n =
            (group[0] as u32) << 16 | (*group.get(1).unwrap_or(&0) as u32) << 8 | *group.get(2).unwrap_or(&0) as u32;
        out.push(B64[(n >> 18) as usize & 63]);
        out.push(B64[(n >> 12) as usize & 63]);
        out.push(if group.len() > 1 {
            B64[(n >> 6) as usize & 63]
        } else {
            b'='
        });
        out.push(if group.len() > 2 { B64[n as usize & 63] } else { b'=' });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terminal_opened_from_herdr_is_not_herdr() {
        assert!(is_herdr("herdr", "xterm-256color", false));
        assert!(!is_herdr("ghostty", "xterm-ghostty", false));
        assert!(!is_herdr("herdr", "alacritty", false));
        assert!(!is_herdr("herdr", "xterm-256color", true), "kitty con otro TERM");
    }

    #[test]
    fn only_an_ok_to_the_query_counts_as_graphics() {
        assert!(says_ok(b"\x1b_Gi=31;OK\x1b\\\x1b[?62;22c"));
        assert!(!says_ok(b"\x1b_Gi=31;ENOTSUPPORTED\x1b\\\x1b[?62;22c"));
        assert!(!says_ok(b"\x1b[?62;22c"));
    }

    #[test]
    fn base64_matches_the_standard() {
        let mut out = Vec::new();
        base64(b"pliego!", &mut out);
        assert_eq!(out, b"cGxpZWdvIQ==");
    }

    #[test]
    fn a_tile_is_uploaded_compressed_and_placed_with_its_crop() {
        let mut out = Vec::new();
        upload(&mut out, 7, &vec![250u8; 64 * 64 * 4], 64, 64);
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("\x1b_Ga=t,f=32,o=z,s=64,v=64,i=7,q=2,m=0;"));
        // Un fondo liso de 16 KB queda en muy pocos bytes.
        assert!(text.len() < 300, "{}", text.len());
        let mut out = Vec::new();
        let at = Place {
            cell: (3, 1),
            offset: (2, 5),
            crop: (10, 0, 100, 50),
            z: 1,
        };
        place(&mut out, 7, at);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "\x1b[2;4H\x1b_Ga=p,i=7,p=1,x=10,y=0,w=100,h=50,X=2,Y=5,z=1,C=1,q=2\x1b\\"
        );
    }
}
