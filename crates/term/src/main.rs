//! pliego: muestra un tablero `.pliego` en el pane y lo vuelve a dibujar cuando el archivo cambia.
//! Espera eventos bloqueado: sin teclas, mouse ni cambios en el archivo no usa CPU.

mod app;
mod braille;
mod cli;
mod editor;
mod kitty;
mod tiles;
mod ui;
mod update;

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind, KeyboardEnhancementFlags,
    PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{cursor, execute};
use notify::{RecursiveMode, Watcher as _};

use app::App;

enum Message {
    Input(Event),
    FileChanged,
}

const USAGE: &str = "usage:
  pliego <file>               open the board in this pane
  pliego open <file>          open it in a pane on the right (Rex, cmux or herdr)
  pliego add <file>           add the lines read from standard input
  pliego png <file> [png]     save an image of the board and print its path
  pliego export <file> <out.png|svg|excalidraw>
  pliego import <a.excalidraw> [b.pliego]
  pliego rex install          add “Pliego: open board” to the Rex palette
  pliego rex uninstall        remove it
  pliego --version            print the version";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let file = |at: usize| {
        args.get(at)
            .map(|a| std::path::absolute(a).unwrap_or_else(|_| PathBuf::from(a)))
            .unwrap_or_else(|| {
                eprintln!("{USAGE}");
                std::process::exit(2);
            })
    };
    let result = match args.first().map(String::as_str) {
        None | Some("-h" | "--help") => {
            println!("{USAGE}");
            return;
        }
        Some("-V" | "--version") => {
            println!("pliego {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some("add") => cli::add(&file(1)),
        Some("png") => cli::png(&file(1), args.get(2).map(PathBuf::from)).map(|out| println!("{}", out.display())),
        Some("export") => cli::export_file(&file(1), &file(2)).map(|()| println!("{}", file(2).display())),
        Some("import") => cli::import(&file(1), args.get(2).map(PathBuf::from)).map(|(out, skipped)| {
            println!("{}", out.display());
            if skipped > 0 {
                eprintln!("pliego: {skipped} elements with no equivalent (images or others) were not imported");
            }
        }),
        Some("rex") => match args.get(1).map(String::as_str) {
            Some("install") => cli::rex(true),
            Some("uninstall") => cli::rex(false),
            _ => Err(USAGE.into()),
        },
        Some("open") => match cli::open(&file(1)) {
            Ok(true) => Ok(()),
            Ok(false) => view(file(1), cli::Host::detect().agent()),
            Err(e) => Err(e),
        },
        Some(_) => {
            let agent = args
                .iter()
                .position(|a| a == "--agent")
                .and_then(|i| args.get(i + 1))
                .cloned();
            view(file(0), agent)
        }
    };
    if let Err(e) = result {
        eprintln!("pliego: {e}");
        std::process::exit(1);
    }
}

fn view(path: PathBuf, agent: Option<String>) -> Result<(), String> {
    // Un `.excalidraw` se abre como su `.pliego` hermano; si no existe, se importa primero.
    let path = if path.extension().is_some_and(|e| e == "excalidraw") {
        let twin = path.with_extension("pliego");
        if !twin.exists() {
            cli::import(&path, Some(twin.clone()))?;
        }
        twin
    } else {
        path
    };
    if !path.exists() {
        std::fs::write(&path, "pliego 1\n").map_err(|e| format!("could not create {}: {e}", path.display()))?;
    }
    let path = path.canonicalize().unwrap_or(path);
    run(path, agent).map_err(|e| e.to_string())
}

fn run(path: PathBuf, agent: Option<String>) -> io::Result<()> {
    let (tx, rx) = mpsc::channel();
    let input_tx = tx.clone();
    // Se vigila la carpeta: los editores y agentes suelen reemplazar el archivo en vez de editarlo.
    let file = path.clone();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        // Leer el archivo también genera eventos de acceso: sin filtrarlos, recargar no terminaría nunca.
        if res.is_ok_and(|e| !e.kind.is_access() && e.paths.iter().any(|p| p == &file)) {
            let _ = tx.send(Message::FileChanged);
        }
    })
    .map_err(io::Error::other)?;
    watcher
        .watch(path.parent().unwrap_or(Path::new(".")), RecursiveMode::NonRecursive)
        .map_err(io::Error::other)?;

    let mut out = io::stdout();
    terminal::enable_raw_mode()?;
    let _restore = Restore;
    execute!(out, EnterAlternateScreen, cursor::Hide, EnableMouseCapture)?;
    // Protocolo de teclado de kitty: así llega Cmd (SUPER) en macOS.
    if terminal::supports_keyboard_enhancement().unwrap_or(false) {
        execute!(
            out,
            PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
        )?;
    }
    // Sin caracteres de control: un nombre de archivo no puede mandar órdenes a la terminal.
    let name: String = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    write!(out, "\x1b]2;{name} · pliego\x07")?;
    // Sin gráficos Kitty (o con PLIEGO_BRAILLE=1) el tablero va en caracteres Braille.
    let herdr = kitty::in_herdr();
    let braille = !kitty::supported()
        || std::env::var_os("PLIEGO_BRAILLE").is_some_and(|v| v == "1")
        || (herdr && !kitty::answers_graphics(&mut out)?);
    // La lectura de teclas empieza después de la consulta del teclado: las dos leen la misma entrada.
    let input = input_tx;
    std::thread::spawn(move || {
        while let Ok(e) = event::read() {
            if input.send(Message::Input(e)).is_err() {
                break;
            }
        }
    });

    // Mouse en píxeles: el arrastre sigue a la mano sin saltar de celda en celda.
    let pixel_mouse = !braille;
    if pixel_mouse {
        out.write_all(b"\x1b[?1016h")?;
        out.flush()?;
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        previous(info);
    }));

    let mut app = App::new(path, pixel_mouse);
    app.braille = braille;
    app.whole_cells = herdr;
    app.agent = agent.map(|a| cli::Host::from_agent(&a));
    if let Some(version) = update::start() {
        app.notify(format!("pliego was updated to {version}"));
    }
    app.reload();
    app.resize();
    app.fit();
    if !braille {
        // Imágenes que dejó otra sesión cerrada a la fuerza.
        out.write_all(&kitty::clear())?;
    }
    app.draw(&mut out)?;

    loop {
        // Solo se despierta antes de tiempo si hay un aviso que quitar: en reposo no hay CPU.
        let first = match app.deadline() {
            Some(at) => match rx.recv_timeout(at.saturating_duration_since(std::time::Instant::now())) {
                Ok(m) => m,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if app.expire(std::time::Instant::now()) {
                        app.draw(&mut out)?;
                    }
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            },
            None => match rx.recv() {
                Ok(m) => m,
                Err(_) => break,
            },
        };
        let mut dirty = false;
        let mut quit = false;
        // Todo lo que llegó junto se aplica antes de dibujar una sola vez.
        for message in std::iter::once(first).chain(std::iter::from_fn(|| rx.recv_timeout(Duration::ZERO).ok())) {
            match message {
                Message::FileChanged => dirty |= app.reload(),
                Message::Input(Event::Resize(..)) => {
                    app.resize();
                    dirty = true;
                }
                Message::Input(Event::Key(key)) if key.kind != KeyEventKind::Release => match app.key(key) {
                    Some(true) => dirty = true,
                    Some(false) => {}
                    None => quit = true,
                },
                Message::Input(Event::Mouse(mouse)) => {
                    dirty |= app.mouse(mouse.kind, mouse.column, mouse.row, mouse.modifiers);
                    quit |= std::mem::take(&mut app.wants_quit);
                }
                _ => {}
            }
        }
        if quit {
            break;
        }
        if dirty {
            app.draw(&mut out)?;
        }
    }
    if !app.braille {
        out.write_all(&kitty::clear())?;
    }
    Ok(())
}

/// Devuelve la terminal a su estado normal al salir de `run`, también si sale por un error.
struct Restore;

impl Drop for Restore {
    fn drop(&mut self) {
        restore();
    }
}

fn restore() {
    let mut out = io::stdout();
    // También al salir por un error o un pánico: la terminal no se queda con los mosaicos.
    let _ = out.write_all(&kitty::clear());
    let _ = out.write_all(b"\x1b[?1016l\x1b]22;default\x1b\\");
    let _ = execute!(out, PopKeyboardEnhancementFlags);
    let _ = execute!(out, DisableMouseCapture, cursor::Show, LeaveAlternateScreen);
    let _ = terminal::disable_raw_mode();
}
