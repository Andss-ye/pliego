//! Comandos para el agente y la persona: `add`, `png`, `open`, `export`, `import` y el portapapeles.
//! El canal es el archivo: no hay servidor.

use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use pliego_core::excalidraw::{from_excalidraw, to_excalidraw};
use pliego_core::{Doc, End, Shape, add as add_lines, parse};
use pliego_render::{Renderer, View, board_bounds, ends, svg};
use tiny_skia::Pixmap;

/// Margen alrededor del dibujo en la imagen exportada.
const MARGIN: f32 = 20.0;
/// Lado máximo de la imagen exportada, en píxeles.
const MAX_SIDE: f32 = 4096.0;

/// Cambia el archivo con `change` sin pisar lo que otro escriba a la vez: si el archivo
/// cambió entre leerlo y escribirlo, se vuelve a aplicar sobre el texto nuevo.
pub fn commit<T>(path: &Path, mut change: impl FnMut(&str) -> Result<(String, T), String>) -> Result<T, String> {
    let path = &real_path(path);
    for _ in 0..20 {
        let before = read_or_new(path)?;
        let (text, result) = change(&before)?;
        let tmp = temporary(path);
        std::fs::write(&tmp, &text).map_err(|e| format!("no se pudo escribir {}: {e}", tmp.display()))?;
        // TODO: entre esta comprobación y el renombre queda una ventana mínima sin lock.
        if read_or_new(path)? == before {
            std::fs::rename(&tmp, path).map_err(|e| format!("no se pudo guardar {}: {e}", path.display()))?;
            return Ok(result);
        }
        let _ = std::fs::remove_file(&tmp);
    }
    Err("el archivo cambia sin parar; no se guardó nada".into())
}

/// El archivo de verdad detrás de un enlace simbólico: renombrar sobre el enlace lo rompería.
fn real_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Un archivo temporal propio junto a `path`: dos procesos que guardan a la vez no comparten uno.
fn temporary(path: &Path) -> PathBuf {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(".{name}.{}.{n}.tmp", std::process::id()))
}

fn read_or_new(path: &Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok("pliego 1\n".into()),
        Err(e) => Err(format!("no se pudo leer {}: {e}", path.display())),
    }
}

/// `pliego add <archivo>`: agrega las líneas que llegan por la entrada estándar.
pub fn add(path: &Path) -> Result<(), String> {
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).map_err(|e| e.to_string())?;
    let ids = commit(path, |text| {
        let added = add_lines(text, &input).map_err(|e| e.to_string())?;
        Ok((added.text, added.ids))
    })?;
    println!("{}", ids.join(" "));
    Ok(())
}

/// `pliego png <archivo> [salida]`: dibuja el tablero entero y devuelve la ruta de la imagen.
pub fn png(path: &Path, out: Option<PathBuf>) -> Result<PathBuf, String> {
    let doc = read_doc(path)?;
    let out = out.unwrap_or_else(|| {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        std::env::temp_dir().join(format!("pliego-{stem}.png"))
    });
    save_png(&doc, None, &out)?;
    Ok(out)
}

fn read_doc(path: &Path) -> Result<Doc, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("no se pudo leer {}: {e}", path.display()))?;
    parse(&text).map_err(|e| e.to_string())
}

/// Solo los elementos `only`, o todo el tablero. Una flecha elegida que apunta a algo
/// que no se eligió queda fija donde está, para no perderla.
fn subset(full: &Doc, only: Option<&[String]>) -> Doc {
    let mut doc = full.clone();
    let Some(ids) = only else { return doc };
    doc.items.retain(|i| ids.contains(&i.id));
    for item in &mut doc.items {
        let Some((a, b)) = ends(full, item) else { continue };
        if let Shape::Arrow { from, to } = &mut item.shape {
            for (end, at) in [(from, a), (to, b)] {
                if matches!(end, End::Item(id) if !ids.contains(id)) {
                    *end = End::Point(at.0, at.1);
                }
            }
        }
    }
    doc
}

/// Dibuja el tablero (o solo `only`) en una imagen del tamaño del dibujo más un margen.
fn render_png(doc: &Doc, only: Option<&[String]>) -> Result<Pixmap, String> {
    let doc = subset(doc, only);
    let (x0, y0, x1, y1) = board_bounds(&doc).unwrap_or((0.0, 0.0, 1.0, 1.0));
    let (w, h) = (x1 - x0 + 2.0 * MARGIN, y1 - y0 + 2.0 * MARGIN);
    let zoom = (MAX_SIDE / w).min(MAX_SIDE / h).min(1.0);
    let mut pixmap =
        Pixmap::new((w * zoom).ceil() as u32, (h * zoom).ceil() as u32).ok_or("el tablero no tiene tamaño")?;
    let view = View {
        x: x0 - MARGIN,
        y: y0 - MARGIN,
        zoom,
    };
    Renderer::default().render(&doc, &mut pixmap, view);
    Ok(pixmap)
}

fn save_png(doc: &Doc, only: Option<&[String]>, out: &Path) -> Result<(), String> {
    render_png(doc, only)?
        .save_png(out)
        .map_err(|e| format!("no se pudo guardar {}: {e}", out.display()))
}

/// Guarda el tablero como PNG, SVG o `.excalidraw` según la extensión de `out`.
pub fn export(doc: &Doc, out: &Path) -> Result<(), String> {
    let write =
        |text: String| std::fs::write(out, text).map_err(|e| format!("no se pudo guardar {}: {e}", out.display()));
    match out.extension().and_then(|e| e.to_str()) {
        Some("png") => save_png(doc, None, out),
        Some("svg") => write(svg(doc, None).ok_or("el tablero está vacío")?),
        Some("excalidraw") => write(to_excalidraw(doc)),
        Some("pliego") => write(pliego_core::write(doc).map_err(|e| e.to_string())?),
        _ => Err(format!(
            "formato desconocido: {} (usa .png, .svg, .excalidraw o .pliego)",
            out.display()
        )),
    }
}

/// `pliego export <archivo> <salida>`.
pub fn export_file(path: &Path, out: &Path) -> Result<(), String> {
    export(&read_doc(path)?, out)
}

/// `pliego import <a.excalidraw> [b.pliego]`: escribe el tablero y dice cuántos elementos se saltaron.
pub fn import(path: &Path, out: Option<PathBuf>) -> Result<(PathBuf, usize), String> {
    let json = std::fs::read_to_string(path).map_err(|e| format!("no se pudo leer {}: {e}", path.display()))?;
    let (doc, skipped) = from_excalidraw(&json)?;
    let out = out.unwrap_or_else(|| path.with_extension("pliego"));
    if out.exists() {
        return Err(format!("{} ya existe: elige otra salida", out.display()));
    }
    let text = pliego_core::write(&doc).map_err(|e| e.to_string())?;
    std::fs::write(&out, text).map_err(|e| format!("no se pudo guardar {}: {e}", out.display()))?;
    Ok((out, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pliego-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("t.pliego")
    }

    #[test]
    fn a_change_written_meanwhile_is_kept() {
        let path = scratch("commit");
        std::fs::write(&path, "pliego 1\nbox a 0 0 10 10\n").unwrap();
        let mut first = true;
        commit(&path, |text| {
            if first {
                first = false;
                // Otro escribe mientras se calcula el cambio.
                std::fs::write(&path, "pliego 1\nbox a 0 0 10 10\nbox user 50 0 10 10\n").unwrap();
            }
            let added = add_lines(text, "box b right-of=a").map_err(|e| e.to_string())?;
            Ok((added.text, ()))
        })
        .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("box user"), "{text}");
        assert!(text.contains("box b"), "{text}");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_broken_board_is_not_overwritten() {
        let path = scratch("broken");
        std::fs::write(&path, "pliego 1\nbox roto\n").unwrap();
        let err = commit(&path, |text| {
            let added = add_lines(text, "box b").map_err(|e| e.to_string())?;
            Ok((added.text, ()))
        })
        .unwrap_err();
        assert!(err.contains("error"), "{err}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "pliego 1\nbox roto\n");
        assert!(png(&path, None).is_err());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn png_draws_the_whole_board() {
        let path = scratch("png");
        std::fs::write(&path, "pliego 1\nbox a \"A\" 0 0 160 80\n").unwrap();
        let out = png(&path, Some(path.with_extension("png"))).unwrap();
        let image = Pixmap::load_png(&out).unwrap();
        assert_eq!((image.width(), image.height()), (240, 200));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
    #[test]
    fn saving_through_a_symlink_keeps_the_link() {
        let path = scratch("link");
        let real = path.with_file_name("real.pliego");
        std::fs::write(&real, "pliego 1\n").unwrap();
        std::os::unix::fs::symlink(&real, &path).unwrap();
        commit(&path, |text| {
            let added = add_lines(text, "box b").map_err(|e| e.to_string())?;
            Ok((added.text, ()))
        })
        .unwrap();
        assert!(std::fs::symlink_metadata(&path).unwrap().file_type().is_symlink());
        assert!(std::fs::read_to_string(&real).unwrap().contains("box b"));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn each_save_uses_its_own_temporary_file() {
        let path = Path::new("/tmp/x/t.pliego");
        assert_ne!(temporary(path), temporary(path));
        assert_eq!(temporary(path).parent(), path.parent());
    }

    #[test]
    fn a_selected_arrow_keeps_its_place_without_its_shapes() {
        let doc = parse("pliego 1\nbox a 0 0 100 50\nbox b 300 0 100 50\narrow x a -> b\n").unwrap();
        let only = subset(&doc, Some(&["x".to_string()]));
        assert_eq!(only.items.len(), 1);
        let Shape::Arrow { from, to } = &only.items[0].shape else {
            panic!()
        };
        assert!(matches!(from, End::Point(x, _) if *x >= 100.0));
        assert!(matches!(to, End::Point(x, _) if *x <= 300.0));
    }
}
