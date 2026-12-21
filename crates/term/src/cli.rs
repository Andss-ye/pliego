//! Comandos para el agente y la persona: `add`, `png`, `open`, `export`, `import` y el portapapeles.
//! El canal es el archivo: no hay servidor.

use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::process::Command;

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
        // Lock de la carpeta: otro pliego no guarda entre la lectura y el renombre.
        let _lock = lock_dir(path);
        let before = read_or_new(path)?;
        let (text, result) = change(&before)?;
        let tmp = temporary(path);
        std::fs::write(&tmp, &text).map_err(|e| format!("could not write {}: {e}", tmp.display()))?;
        if read_or_new(path)? == before {
            std::fs::rename(&tmp, path).map_err(|e| format!("could not save {}: {e}", path.display()))?;
            return Ok(result);
        }
        let _ = std::fs::remove_file(&tmp);
    }
    Err("the file keeps changing; nothing was saved".into())
}

/// Lock exclusivo sobre la carpeta de `path`, si el sistema de archivos lo permite;
/// se suelta al soltar el valor devuelto.
fn lock_dir(path: &Path) -> Option<std::fs::File> {
    let dir = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    let file = std::fs::File::open(dir).ok()?;
    file.lock().ok()?;
    Some(file)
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
        Err(e) => Err(format!("could not read {}: {e}", path.display())),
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
    let text = std::fs::read_to_string(path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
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
    let mut pixmap = Pixmap::new((w * zoom).ceil() as u32, (h * zoom).ceil() as u32).ok_or("the board has no size")?;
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
        .map_err(|e| format!("could not save {}: {e}", out.display()))
}

/// Guarda el tablero como PNG, SVG o `.excalidraw` según la extensión de `out`.
pub fn export(doc: &Doc, out: &Path) -> Result<(), String> {
    let write = |text: String| std::fs::write(out, text).map_err(|e| format!("could not save {}: {e}", out.display()));
    match out.extension().and_then(|e| e.to_str()) {
        Some("png") => save_png(doc, None, out),
        Some("svg") => write(svg(doc, None).ok_or("the board is empty")?),
        Some("excalidraw") => write(to_excalidraw(doc)),
        Some("pliego") => write(pliego_core::write(doc).map_err(|e| e.to_string())?),
        _ => Err(format!(
            "unknown format: {} (use .png, .svg, .excalidraw or .pliego)",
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
    let json = std::fs::read_to_string(path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let (doc, skipped) = from_excalidraw(&json)?;
    let out = out.unwrap_or_else(|| path.with_extension("pliego"));
    if out.exists() {
        return Err(format!("{} already exists: choose another output", out.display()));
    }
    let text = pliego_core::write(&doc).map_err(|e| e.to_string())?;
    std::fs::write(&out, text).map_err(|e| format!("could not save {}: {e}", out.display()))?;
    Ok((out, skipped))
}

/// Qué se copia al portapapeles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Clip {
    Png,
    Svg,
}

/// Copia lo seleccionado (o todo) al portapapeles del sistema.
pub fn copy(doc: &Doc, only: Option<&[String]>, clip: Clip) -> Result<(), String> {
    match clip {
        Clip::Svg => {
            let text = svg(doc, only).ok_or("nothing to copy")?;
            let tools: &[(&str, &[&str])] = &[
                ("pbcopy", &[]),
                ("wl-copy", &["--type", "image/svg+xml"]),
                ("xclip", &["-selection", "clipboard", "-t", "image/svg+xml"]),
            ];
            for (tool, args) in tools {
                if pipe(tool, args, text.as_bytes()).is_ok() {
                    return Ok(());
                }
            }
            Err("no clipboard tool (pbcopy, wl-copy or xclip)".into())
        }
        Clip::Png => {
            let file = temporary(&std::env::temp_dir().join("pliego-copia.png"));
            save_png(doc, only, &file)?;
            let script = format!(
                "set the clipboard to (read (POSIX file {}) as «class PNGf»)",
                lua_string(&file.to_string_lossy())
            );
            let bytes = std::fs::read(&file).map_err(|e| e.to_string());
            let done = if cfg!(target_os = "macos") {
                run(&["osascript".into(), "-e".into(), script]).map(|_| ())
            } else {
                let bytes = bytes?;
                pipe("wl-copy", &["--type", "image/png"], &bytes)
                    .or_else(|_| pipe("xclip", &["-selection", "clipboard", "-t", "image/png"], &bytes))
            };
            let _ = std::fs::remove_file(&file);
            done.map_err(|_| "could not copy the image to the clipboard".into())
        }
    }
}

/// Ejecuta `tool` con `input` por la entrada estándar.
fn pipe(tool: &str, args: &[&str], input: &[u8]) -> Result<(), String> {
    use std::io::Write as _;
    let mut child = Command::new(tool)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    child
        .stdin
        .take()
        .ok_or("no input")?
        .write_all(input)
        .map_err(|e| e.to_string())?;
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{tool} failed"))
    }
}

/// Dónde vive pliego: el multiplexor y el panel desde el que se llamó.
#[derive(Debug, Clone, PartialEq)]
pub enum Host {
    Rex(String),
    Cmux(String),
    Herdr(String),
    None,
}

impl Host {
    pub fn detect() -> Host {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        Host::from_vars(
            var("REX_BLOCK"),
            var("CMUX_SURFACE_ID"),
            var("HERDR_PANE_ID").filter(|_| crate::kitty::in_herdr()),
            var("TERM_PROGRAM"),
        )
    }

    /// Con varias variables (heredadas al abrir una app desde otra), manda la terminal que
    /// corre de verdad: Rex pone `TERM_PROGRAM=rex` y herdr, `TERM_PROGRAM=herdr`.
    fn from_vars(rex: Option<String>, cmux: Option<String>, herdr: Option<String>, term: Option<String>) -> Host {
        if let Some(pane) = herdr.filter(|_| term.as_deref() == Some("herdr")) {
            return Host::Herdr(pane);
        }
        match (rex, cmux) {
            (Some(_), Some(surface)) if term.as_deref() != Some("rex") => Host::Cmux(surface),
            (Some(block), _) => Host::Rex(block),
            (None, Some(surface)) => Host::Cmux(surface),
            (None, None) => Host::None,
        }
    }

    /// Texto de `--agent`: el panel al que la tecla @ manda los pedidos.
    pub fn agent(&self) -> Option<String> {
        match self {
            Host::Rex(block) => Some(format!("rex:{block}")),
            Host::Cmux(surface) => Some(format!("cmux:{surface}")),
            Host::Herdr(pane) => Some(format!("herdr:{pane}")),
            Host::None => None,
        }
    }

    pub fn from_agent(agent: &str) -> Host {
        match agent.split_once(':') {
            Some(("rex", block)) => Host::Rex(block.into()),
            Some(("cmux", surface)) => Host::Cmux(surface.into()),
            Some(("herdr", pane)) => Host::Herdr(pane.into()),
            _ => Host::None,
        }
    }

    /// Comando que abre `viewer` en un panel a la derecha de este, sin quitarle el foco.
    /// En herdr solo crea el panel; lo que corre en él lo pone `after_split`.
    pub fn split_command(&self, viewer: &[String], cwd: &Path) -> Option<Vec<String>> {
        let cwd = cwd.to_string_lossy().into_owned();
        match self {
            Host::Rex(block) => {
                let mut cmd: Vec<String> = [
                    "rex",
                    "run",
                    "-b",
                    block,
                    "--split=right",
                    "--focus=false",
                    "--shell=none",
                ]
                .map(String::from)
                .into();
                cmd.extend(["-c".into(), cwd, "--".into()]);
                cmd.extend(viewer.iter().cloned());
                Some(cmd)
            }
            Host::Cmux(surface) => Some(
                [
                    "cmux",
                    "new-split",
                    "right",
                    "--surface",
                    surface,
                    "--focus",
                    "false",
                    "--command",
                    &shell_line(viewer),
                ]
                .map(String::from)
                .into(),
            ),
            Host::Herdr(pane) => Some(
                [
                    "herdr",
                    "pane",
                    "split",
                    pane,
                    "--direction",
                    "right",
                    "--no-focus",
                    "--right-click",
                    "pane",
                    "--cwd",
                    &cwd,
                ]
                .map(String::from)
                .into(),
            ),
            Host::None => None,
        }
    }

    /// Comando que falta después de dividir, según la respuesta de `split_command`.
    /// Con `exec`, el panel se cierra al salir del tablero.
    pub fn after_split(&self, answer: &str, viewer: &[String]) -> Result<Option<Vec<String>>, String> {
        let Host::Herdr(_) = self else { return Ok(None) };
        let answer: serde_json::Value =
            serde_json::from_str(answer).map_err(|e| format!("could not read the answer from herdr: {e}"))?;
        let pane = answer["result"]["pane"]["pane_id"]
            .as_str()
            .ok_or("herdr did not say which pane it created")?;
        let line = format!("exec {}", shell_line(viewer));
        Ok(Some(["herdr", "pane", "run", pane, &line].map(String::from).into()))
    }

    /// Comandos que escriben `text` en el panel del agente y lo envían con Enter.
    pub fn send_commands(&self, text: &str) -> Vec<Vec<String>> {
        let to_vec = |parts: &[&str]| parts.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        match self {
            Host::Rex(block) => vec![
                to_vec(&["rex", "send", "-b", block, text]),
                to_vec(&["rex", "send", "-b", block, "\r"]),
            ],
            Host::Cmux(surface) => vec![
                // Sin --force, cmux no envía si cree que hay un borrador (confunde el texto de ejemplo de Claude).
                to_vec(&["cmux", "send", "--force", "--surface", surface, text]),
                to_vec(&["cmux", "send-key", "--force", "--surface", surface, "enter"]),
            ],
            Host::Herdr(pane) => vec![to_vec(&["herdr", "pane", "run", pane, text])],
            Host::None => Vec::new(),
        }
    }
}

/// Une los argumentos en una línea de shell, cada uno entre comillas simples.
fn shell_line(args: &[String]) -> String {
    args.iter()
        .map(|a| format!("'{}'", a.replace('\'', r"'\''")))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn run(cmd: &[String]) -> Result<String, String> {
    // herdr dice en cada panel qué binario lo maneja: puede no estar en el PATH.
    let program = match std::env::var_os("HERDR_BIN_PATH") {
        Some(path) if cmd[0] == "herdr" => path,
        _ => cmd[0].clone().into(),
    };
    let output = Command::new(program)
        .args(&cmd[1..])
        .output()
        .map_err(|e| format!("could not run {}: {e}", cmd[0]))?;
    if !output.status.success() {
        return Err(format!(
            "{} failed: {}",
            cmd[0],
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Si ya hay un pliego mostrando este archivo, para no abrir otro panel igual.
fn already_open(exe: &str, path: &Path) -> bool {
    let wanted = format!("{exe} {}", path.display());
    run(&["ps".into(), "-axo".into(), "command=".into()]).is_ok_and(|list| {
        list.lines()
            .any(|l| l == wanted || l.starts_with(&format!("{wanted} ")))
    })
}

/// `pliego open <archivo>`: abre el tablero a la derecha del panel actual.
/// Devuelve `false` si no hay multiplexor y el visor debe correr aquí mismo.
pub fn open(path: &Path) -> Result<bool, String> {
    let host = Host::detect();
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy().into_owned();
    if already_open(&exe, path) {
        println!("already open: {}", path.display());
        return Ok(true);
    }
    let mut viewer = vec![exe, path.to_string_lossy().into_owned()];
    if let Some(agent) = host.agent() {
        viewer.extend(["--agent".into(), agent]);
    }
    let cwd = path.parent().unwrap_or(Path::new("."));
    let Some(cmd) = host.split_command(&viewer, cwd) else {
        return Ok(false);
    };
    let answer = run(&cmd)?;
    if let Some(cmd) = host.after_split(&answer, &viewer)? {
        // Si el tablero no arranca, el panel recién creado no queda vacío en pantalla.
        run(&cmd).inspect_err(|_| {
            let _ = run(&["herdr", "pane", "close", &cmd[3]].map(String::from));
        })?;
    }
    println!("opened on the right: {}", path.display());
    Ok(true)
}

const REX_PLUGIN: &str = include_str!("../../../hosts/rex/pliego.lua");
const BEGIN: &str = "-- >>> pliego >>>";
const END: &str = "-- <<< pliego <<<";

/// Carpeta de configuración de Rex: la de `REX_CONFIG`, o `rex` dentro de la de XDG o de `~/.config`.
fn rex_config() -> Result<PathBuf, String> {
    if let Ok(file) = std::env::var("REX_CONFIG") {
        return Ok(PathBuf::from(file));
    }
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map_err(|_| "could not find the config folder")?;
    Ok(base.join("rex").join("init.lua"))
}

/// `init` con el bloque de pliego: reemplaza el que haya o lo agrega al final.
fn with_block(init: &str, block: &str) -> String {
    let rest = without_block(init);
    let sep = if rest.is_empty() || rest.ends_with("\n\n") {
        ""
    } else if rest.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    format!("{rest}{sep}{block}")
}

/// `init` sin el bloque de pliego.
fn without_block(init: &str) -> String {
    let (Some(start), Some(end)) = (init.find(BEGIN), init.find(END)) else {
        return init.to_string();
    };
    if end < start {
        return init.to_string();
    }
    let after = init[end + END.len()..]
        .strip_prefix('\n')
        .unwrap_or(&init[end + END.len()..]);
    let before = init[..start]
        .strip_suffix("\n\n")
        .map_or(&init[..start], |b| &init[..b.len() + 1]);
    format!("{before}{after}")
}

fn lua_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// La ruta de `exe` que sigue sirviendo tras `brew upgrade`: el enlace `<prefijo>/bin/pliego`
/// en lugar de la carpeta de la versión (`<prefijo>/Cellar/pliego/<versión>/bin/pliego`).
fn stable_exe(exe: PathBuf) -> PathBuf {
    let keg = exe.ancestors().nth(3);
    match keg
        .filter(|k| k.ends_with("Cellar/pliego"))
        .and_then(|k| k.ancestors().nth(2))
    {
        Some(prefix) => prefix.join("bin/pliego"),
        None => exe,
    }
}

/// `pliego rex install|uninstall`: la acción «Pliego: open board» en la paleta de Rex.
pub fn rex(install: bool) -> Result<(), String> {
    let config = rex_config()?;
    let plugin = config.with_file_name("plugins").join("pliego").join("init.lua");
    let init_path = real_path(&config);
    let init = match std::fs::read_to_string(&init_path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("could not read {}: {e}", init_path.display())),
    };
    let next = if install {
        let exe = stable_exe(std::env::current_exe().map_err(|e| e.to_string())?);
        std::fs::create_dir_all(plugin.parent().expect("tiene carpeta")).map_err(|e| e.to_string())?;
        std::fs::write(&plugin, REX_PLUGIN).map_err(|e| format!("could not write {}: {e}", plugin.display()))?;
        let block = format!(
            "{BEGIN}\n-- Managed by `pliego rex install`; `pliego rex uninstall` removes it.\ndofile({}).setup({{ bin = {} }})\n{END}\n",
            lua_string(&plugin.to_string_lossy()),
            lua_string(&exe.to_string_lossy()),
        );
        with_block(&init, &block)
    } else {
        let _ = std::fs::remove_dir_all(plugin.parent().expect("tiene carpeta"));
        without_block(&init)
    };
    if next != init {
        let tmp = temporary(&init_path);
        std::fs::write(&tmp, &next).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &init_path).map_err(|e| format!("could not save {}: {e}", init_path.display()))?;
    }
    let reload = run(&["rex".into(), "config".into(), "reload".into()]);
    match (install, reload) {
        (true, Ok(_)) => println!("done: “Pliego: open board” is in the Rex palette"),
        (false, Ok(_)) => println!("removed from Rex"),
        (_, Err(e)) => println!("saved to {}; Rex did not reload ({e})", init_path.display()),
    }
    Ok(())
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
    fn saves_at_the_same_time_lose_nothing() {
        let path = scratch("lock");
        std::fs::write(&path, "pliego 1\n").unwrap();
        let writers: Vec<_> = (0..4)
            .map(|t| {
                let path = path.clone();
                std::thread::spawn(move || {
                    for i in 0..50 {
                        commit(&path, |text| Ok((format!("{text}box t{t}_{i} 0 0 10 10\n"), ()))).unwrap();
                    }
                })
            })
            .collect();
        for writer in writers {
            writer.join().unwrap();
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().filter(|l| l.starts_with("box ")).count(), 200);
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
    fn the_terminal_in_use_wins_when_the_hosts_leak_their_variables() {
        let all = |term: Option<&str>| {
            Host::from_vars(
                Some("b1".into()),
                Some("s1".into()),
                Some("w1:p1".into()),
                term.map(String::from),
            )
        };
        let pick = |term: &str| all(Some(term));
        // herdr corre dentro de otra terminal y hereda sus variables.
        assert_eq!(pick("herdr"), Host::Herdr("w1:p1".into()));
        // Una terminal abierta desde herdr hereda HERDR_PANE_ID.
        assert_eq!(
            Host::from_vars(None, None, Some("w1:p1".into()), Some("ghostty".into())),
            Host::None
        );
        // cmux abierto desde Rex hereda REX_BLOCK; Rex abierto desde cmux hereda CMUX_SURFACE_ID.
        assert_eq!(pick("ghostty"), Host::Cmux("s1".into()));
        assert_eq!(pick("rex"), Host::Rex("b1".into()));
        assert_eq!(
            Host::from_vars(Some("b1".into()), None, None, None),
            Host::Rex("b1".into())
        );
        assert_eq!(
            Host::from_vars(None, Some("s1".into()), None, Some("rex".into())),
            Host::Cmux("s1".into())
        );
        assert_eq!(Host::from_vars(None, None, None, Some("rex".into())), Host::None);
    }

    #[test]
    fn hosts_split_to_the_right_and_send_with_enter() {
        let viewer = vec!["/bin/pliego".to_string(), "/a b/t.pliego".to_string()];
        let rex = Host::Rex("block:1".into());
        let cmd = rex.split_command(&viewer, Path::new("/a b")).unwrap();
        assert_eq!(&cmd[..4], ["rex", "run", "-b", "block:1"]);
        assert_eq!(&cmd[cmd.len() - 2..], viewer.as_slice());
        let cmux = Host::Cmux("s1".into());
        let cmd = cmux.split_command(&viewer, Path::new("/")).unwrap();
        assert_eq!(cmd.last().unwrap(), "'/bin/pliego' '/a b/t.pliego'");
        assert_eq!(rex.send_commands("hola")[1].last().unwrap(), "\r");
        assert_eq!(Host::from_agent("rex:block:1"), rex);
        assert_eq!(Host::from_agent(&cmux.agent().unwrap()), cmux);
        let sends = cmux.send_commands("hola");
        assert!(sends.iter().all(|c| c.contains(&"--force".to_string())), "{sends:?}");
        assert!(Host::None.split_command(&viewer, Path::new("/")).is_none());
    }

    #[test]
    fn herdr_splits_first_and_then_runs_the_board_in_the_new_pane() {
        let viewer = vec!["/bin/pliego".to_string(), "/a b/t.pliego".to_string()];
        let herdr = Host::Herdr("w1:p1".into());
        let split = herdr.split_command(&viewer, Path::new("/a b")).unwrap();
        assert_eq!(&split[..4], ["herdr", "pane", "split", "w1:p1"]);
        assert!(split.ends_with(&["--cwd".into(), "/a b".into()]), "{split:?}");
        // Sin esto, herdr se queda con el clic derecho y el menú de la figura no sale.
        assert!(split.windows(2).any(|w| w == ["--right-click", "pane"]), "{split:?}");
        let answer = r#"{"id":"x","result":{"pane":{"cwd":"/a b","pane_id":"w1:p2"},"type":"pane_info"}}"#;
        assert_eq!(
            herdr.after_split(answer, &viewer).unwrap().unwrap(),
            ["herdr", "pane", "run", "w1:p2", "exec '/bin/pliego' '/a b/t.pliego'"]
        );
        assert!(herdr.after_split("nada", &viewer).is_err());
        assert!(Host::Rex("b".into()).after_split("", &viewer).unwrap().is_none());
        assert_eq!(
            herdr.send_commands("hola"),
            vec![vec!["herdr", "pane", "run", "w1:p1", "hola"]]
        );
        assert_eq!(Host::from_agent(&herdr.agent().unwrap()), herdr);
    }

    #[test]
    fn the_rex_block_is_added_once_replaced_and_removed_cleanly() {
        let init = "-- mi config\nrex.bind(\"x\")\n";
        let block = format!("{BEGIN}\ndofile(\"a\")\n{END}\n");
        let once = with_block(init, &block);
        assert_eq!(once, format!("{init}\n{block}"));
        let other = format!("{BEGIN}\ndofile(\"b\")\n{END}\n");
        let twice = with_block(&once, &other);
        assert_eq!(twice.matches(BEGIN).count(), 1);
        assert!(twice.contains("dofile(\"b\")"));
        assert_eq!(without_block(&twice), init);
        assert_eq!(without_block(init), init);
        assert_eq!(with_block("", &block), block);
    }

    #[test]
    fn the_rex_block_keeps_what_comes_after_it() {
        let init = format!("antes\n\n{BEGIN}\nx\n{END}\ndespués\n");
        assert_eq!(without_block(&init), "antes\ndespués\n");
    }

    #[test]
    fn a_homebrew_path_does_not_carry_the_version() {
        let stable = |exe: &str| stable_exe(PathBuf::from(exe)).to_string_lossy().into_owned();
        let prefix = "/home/linuxbrew/.linuxbrew";
        assert_eq!(
            stable(&format!("{prefix}/Cellar/pliego/0.1.4/bin/pliego")),
            format!("{prefix}/bin/pliego")
        );
        for exe in [
            "/opt/homebrew/bin/pliego",
            "/home/ana/.local/bin/pliego",
            "/src/Cellar/target/release/pliego",
        ] {
            assert_eq!(stable(exe), exe);
        }
    }

    #[test]
    fn lua_strings_are_escaped() {
        assert_eq!(lua_string(r#"/a "b"\c"#), r#""/a \"b\"\\c""#);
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
