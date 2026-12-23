// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! MoritzEdit Neo: a code editor for Linux in the style of VS Code, built
//! on Orbit Kit. Starts in the workbench; the two-folder view of
//! MoritzEdit is one command away.

mod colors;
mod commands;
mod guess;
mod icons;
mod lang;
mod services;
mod settings;
mod syntax;
mod text;
mod wb;

use std::path::PathBuf;

use orbit_i18n::{tr, Language};
use orbit_kit::geom::Size;
use orbit_kit::layout::Flex;
use orbit_kit::theme::Theme;
use orbit_kit::wayland::{self, Runtime, Window, WindowDesc};
use orbit_kit::widgets::{Button, Label};
use orbit_kit::{ActionKind, App, Cx, WidgetId};

use crate::services::Msg;
use crate::settings::{Paths, State};
use crate::wb::{Bridge, Workbench};

/// English texts; German is the source language.
pub const CATALOG_EN: &str = include_str!("../i18n/en.toml");

pub const APP_ID: &str = "de.madebymoritz.MoritzEditNeo";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Run `f` with the workbench of a window. Work that needs the runtime
/// itself goes through the workbench's bridge.
pub fn with_rt<R>(
    rt: &mut Runtime,
    win: Window,
    me: WidgetId,
    f: impl FnOnce(&mut Workbench, &mut Cx<'_>) -> R,
) -> Option<R> {
    rt.ui(win)?.with_widget::<Workbench, R>(me, |wb, cx| {
        let r = f(wb, cx);
        wb.settle(cx);
        r
    })
}

struct Args {
    screenshot: Option<PathBuf>,
    shot_size: (f32, f32),
    shot_commands: Vec<String>,
    paths: Vec<PathBuf>,
    new_window: bool,
    dual: bool,
    wait: bool,
    goto: bool,
    diff: Option<(PathBuf, PathBuf)>,
    language: Option<Language>,
}

fn usage() -> String {
    tr!(
        "Aufruf: mzneo [Optionen] [Pfade …]\n\n  -n, --new-window     neues Fenster\n  -g, --goto DATEI:ZEILE:SPALTE\n  -d, --diff A B       zwei Dateien vergleichen\n  -m, --dual           mit der Zwei-Ordner-Ansicht starten\n  -w, --wait           warten, bis die Dateien geschlossen sind\n      --locale de|en   Sprache der Oberfläche\n  -v, --version        Version zeigen\n  -h, --help           diese Hilfe\n\nVersion {v}",
        v = VERSION
    )
}

fn parse_args() -> Result<Args, String> {
    parse(std::env::args_os().skip(1))
}

/// Reads the command line. File names need not be UTF-8 (old archives,
/// sticks written elsewhere): what is no text is a path and taken as it
/// is, where `std::env::args` would end the program with a panic.
fn parse(args: impl Iterator<Item = std::ffi::OsString>) -> Result<Args, String> {
    let mut a = Args {
        screenshot: None,
        shot_size: (1400.0, 860.0),
        shot_commands: Vec::new(),
        paths: Vec::new(),
        new_window: false,
        dual: false,
        wait: false,
        goto: false,
        diff: None,
        language: None,
    };
    let mut it = args.map(|arg| arg.into_string());
    while let Some(arg) = it.next() {
        let arg = match arg {
            Ok(text) => text,
            Err(name) => {
                a.paths.push(PathBuf::from(name));
                continue;
            }
        };
        match arg.as_str() {
            "-h" | "--help" => return Err(usage()),
            "-v" | "--version" => return Err(format!("MoritzEdit Neo {VERSION}")),
            "-n" | "--new-window" => a.new_window = true,
            "-r" | "--reuse-window" => {}
            "-m" | "--dual" => a.dual = true,
            "--screenshot" => a.screenshot = it.next().map(path),
            "--size" => {
                let size = it.next().and_then(Result::ok);
                if let Some((w, h)) = size.as_deref().and_then(|s| s.split_once('x')) {
                    a.shot_size = (w.parse().unwrap_or(1400.0), h.parse().unwrap_or(860.0));
                }
            }
            "--run" => {
                if let Some(Ok(c)) = it.next() {
                    a.shot_commands.push(c);
                }
            }
            "-w" | "--wait" => a.wait = true,
            "-g" | "--goto" => a.goto = true,
            "-d" | "--diff" => {
                let (Some(x), Some(y)) = (it.next(), it.next()) else {
                    return Err(usage());
                };
                a.diff = Some((path(x), path(y)));
            }
            "--locale" => {
                a.language = match it.next().and_then(Result::ok).as_deref() {
                    Some("en") => Some(Language::English),
                    Some("de") => Some(Language::German),
                    _ => return Err(usage()),
                }
            }
            s if s.starts_with('-') && s != "-" => return Err(usage()),
            s => a.paths.push(PathBuf::from(s)),
        }
    }
    Ok(a)
}

/// An argument that names a file, text or not.
fn path(arg: Result<String, std::ffi::OsString>) -> PathBuf {
    match arg {
        Ok(text) => PathBuf::from(text),
        Err(name) => PathBuf::from(name),
    }
}

fn main() {
    let filter = tracing_subscriber::EnvFilter::try_from_env("MZNEO_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
    orbit_i18n::add_catalog(orbit_kit::CATALOG_EN);
    orbit_i18n::add_catalog(komet::CATALOG_EN);
    orbit_i18n::add_catalog(CATALOG_EN);

    let paths = Paths::new();
    let mut state = State::load(&paths);
    let settings = settings::Settings::load(&paths, None);
    let lang_setting = settings
        .user
        .get("moritzedit.language")
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    let lang = match lang_setting.as_deref() {
        Some("en") => Language::English,
        Some("de") => Language::German,
        _ => orbit_i18n::resolve_from_env("system"),
    };
    orbit_i18n::set_language(lang);

    let args = match parse_args() {
        Ok(a) => a,
        Err(text) => {
            println!("{text}");
            return;
        }
    };
    if let Some(l) = args.language {
        orbit_i18n::set_language(l);
    }
    if let Some(out) = args.screenshot.clone() {
        screenshot(paths, state, args, &out);
        return;
    }
    let first_run = !state.language_chosen && lang_setting.is_none() && args.language.is_none();

    let result = wayland::run(move |rt| {
        if first_run {
            choose_language(rt, paths, state, args);
        } else {
            state.language_chosen = true;
            open_main(rt, paths, state, args)?;
        }
        Ok(())
    });
    if let Err(e) = result {
        eprintln!(
            "{}",
            tr!("MoritzEdit Neo braucht eine Wayland-Sitzung: {e}", e = e)
        );
        std::process::exit(1);
    }
}

/// The first start: pick Deutsch or English, written to settings.json.
fn choose_language(rt: &mut Runtime, paths: Paths, state: State, args: Args) {
    let mut de = None;
    let mut en = None;
    let built = rt.open_window(
        WindowDesc::toplevel("MoritzEdit Neo", APP_ID, Size::new(520.0, 300.0)),
        |app| {
            let root = app.add(Flex::column().spacing(16.0).padding(orbit_kit::geom::Insets::all(28.0)));
            app.add_child(root, Label::new("MoritzEdit Neo").style(orbit_kit::widgets::LabelStyle::Heading));
            app.add_child(
                root,
                Label::paragraph("Willkommen! Bitte wähle die Sprache der Oberfläche.\nWelcome! Please choose the language of the interface."),
            );
            let row = app.add_child(root, Flex::row().spacing(12.0));
            de = Some(app.add_child(row, Button::new("&Deutsch").kind(orbit_kit::widgets::ButtonKind::Default)));
            en = Some(app.add_child(row, Button::new("&English")));
            app.add_child(
                root,
                Label::paragraph("Später änderbar mit Alt+L oder in den Einstellungen.\nCan be changed later with Alt+L or in the settings.").style(orbit_kit::widgets::LabelStyle::Small),
            );
            app.set_root(root);
        },
    );
    let Ok(w) = built else {
        return;
    };
    let mut pending = Some((paths, state, args));
    rt.on_action(w, move |rt, a| {
        if a.kind != ActionKind::Clicked {
            return;
        }
        let lang = if Some(a.source) == de {
            Language::German
        } else if Some(a.source) == en {
            Language::English
        } else {
            return;
        };
        let Some((paths, mut state, args)) = pending.take() else {
            return;
        };
        orbit_i18n::set_language(lang);
        let mut s = settings::Settings::load(&paths, None);
        let _ = s.set_user(
            &paths,
            "moritzedit.language",
            Some(serde_json::Value::from(lang.code())),
        );
        state.language_chosen = true;
        state.save(&paths);
        rt.close_window(w);
        if let Err(e) = open_main(rt, paths, state, args) {
            eprintln!("{e}");
            rt.quit();
        }
    });
}

/// The main window: menu bar and workbench.
fn open_main(
    rt: &mut Runtime,
    paths: Paths,
    state: State,
    args: Args,
) -> Result<(), wayland::Error> {
    // A folder argument opens the folder; files open in editors.
    let mut folder: Option<PathBuf> = None;
    let mut files: Vec<(PathBuf, Option<(usize, usize)>)> = Vec::new();
    for p in &args.paths {
        let (path, pos) = if args.goto {
            split_goto(p)
        } else {
            (p.clone(), None)
        };
        let abs = std::fs::canonicalize(&path).unwrap_or_else(|_| {
            std::env::current_dir()
                .map(|d| d.join(&path))
                .unwrap_or(path.clone())
        });
        if abs.is_dir() {
            if folder.is_none() {
                folder = Some(abs);
            }
        } else {
            files.push((abs, pos));
        }
    }
    let restore = args.paths.is_empty() && args.diff.is_none();
    if folder.is_none() && restore {
        let mode = settings::Settings::load(&paths, None).str("window.restoreWindows");
        if mode != "none" {
            folder = state.last_folder.clone().filter(|f| f.is_dir());
        }
    }
    let size = state
        .window_size
        .map_or(Size::new(1280.0, 820.0), |(w, h)| Size::new(w, h));
    let mut wb_id = None;
    let mut menubar_id = None;
    let wb = Workbench::new(paths, state, folder);
    let mut desc = WindowDesc::toplevel("MoritzEdit Neo", APP_ID, size);
    desc.min_size = Some(Size::new(400.0, 270.0));
    let win = rt.open_window(desc, |app| {
        let root = app.add(Flex::column());
        let holder = app.add_child(root, Flex::column());
        let bar = app.add_child(holder, wb::menus::menubar(&wb));
        menubar_id = Some((holder, bar));
        let id = app.add_child(root, wb);
        app.update_props(id, |p| p.flex = 1.0);
        app.set_root(root);
        app.set_focus(Some(id));
        wb_id = Some(id);
    })?;
    let Some(me) = wb_id else {
        return Ok(());
    };
    apply_kit_theme(rt);
    let poster = rt.poster()?;
    let tx = rt.channel(move |rt, msg: Msg| {
        let _ = with_rt(rt, win, me, |wb, cx| wb.on_msg(cx, msg));
    })?;
    let bridge = Bridge {
        poster,
        tx,
        win,
        me,
    };
    let mut menubar = menubar_id;
    let _ = with_rt(rt, win, me, |wb, cx| {
        wb.attach(bridge);
        for (f, pos) in files {
            wb::files::open_path(wb, cx, &f, false, pos);
        }
        if let Some((a, b)) = args.diff {
            wb::pages::open_diff_files(wb, cx, &a, &b);
        }
        if args.dual || wb.settings.bool("moritzedit.dualPane.openOnStartup") {
            wb.run(cx, "moritzedit.dualPane.toggle", None);
        }
        wb::files::startup(wb, cx, restore);
    });
    rt.on_action(win, move |rt, a| {
        let cmd = match &a.kind {
            ActionKind::Menu(c) => c.clone(),
            ActionKind::PopupClosed => return,
            _ => return,
        };
        // Komet's terminal views report output, titles and exits, and
        // zoom with Ctrl and the wheel.
        if cmd == komet::view::EVENT_ACTION {
            let _ = with_rt(rt, win, me, wb::terminal::drain_all);
            return;
        }
        if let Some(points) = cmd.strip_prefix(komet::view::ZOOM_ACTION) {
            let step = points.parse::<f32>().ok();
            let _ = with_rt(rt, win, me, |wb, cx| {
                if let Some(s) = step {
                    wb::terminal::zoom(wb, cx, Some(s));
                }
            });
            return;
        }
        let rebuild = with_rt(rt, win, me, |wb, cx| {
            let (id, arg) = match cmd.split_once('|') {
                Some((i, a)) => (i.to_owned(), Some(serde_json::Value::from(a))),
                None => (cmd.clone(), None),
            };
            wb.run(cx, &id, arg);
            cx.request_focus();
            wb.menus_dirty()
        });
        if rebuild == Some(true) {
            if let (Some((holder, bar)), Some(app)) = (menubar.as_mut(), rt.ui(win)) {
                if let Some(new) = app.widget::<Workbench>(me).map(wb::menus::menubar) {
                    app.remove(*bar);
                    *bar = app.add_child(*holder, new);
                    let visible = app.widget::<Workbench>(me).is_some_and(|w| w.menu_visible);
                    app.update_props(*holder, |p| p.hidden = !visible);
                }
            }
        }
    });
    rt.on_state(win, move |rt, s| {
        let _ = with_rt(rt, win, me, |wb, cx| {
            wb.window_active = s.active;
            wb.fullscreen = s.fullscreen;
            wb.state.window_size = Some((s.size.w, s.size.h));
            if !s.active && wb.settings.str("files.autoSave") == "onWindowChange" {
                wb::files::save_all_quiet(wb, cx);
            }
            cx.request_paint();
        });
    });
    rt.on_close(win, move |rt| {
        let quit = with_rt(rt, win, me, wb::files::request_quit).unwrap_or(true);
        if quit {
            rt.quit();
        }
    });
    Ok(())
}

/// Kit widgets (menus, dialogs) follow the light or dark theme.
fn apply_kit_theme(rt: &mut Runtime) {
    let theme = Theme::default();
    rt.set_theme(theme);
}

/// `file:line:col` of `--goto`.
fn split_goto(p: &std::path::Path) -> (PathBuf, Option<(usize, usize)>) {
    let s = p.to_string_lossy();
    let parts: Vec<&str> = s.rsplitn(3, ':').collect();
    match parts.as_slice() {
        [c, l, f] if c.parse::<usize>().is_ok() && l.parse::<usize>().is_ok() => (
            PathBuf::from(f),
            Some((
                l.parse::<usize>().unwrap_or(1).saturating_sub(1),
                c.parse::<usize>().unwrap_or(1).saturating_sub(1),
            )),
        ),
        [l, f, ..] if l.parse::<usize>().is_ok() => {
            let rest = s.rsplit_once(':').map(|(a, _)| a).unwrap_or(&s);
            let _ = f;
            (
                PathBuf::from(rest),
                Some((l.parse::<usize>().unwrap_or(1).saturating_sub(1), 0)),
            )
        }
        _ => (p.to_path_buf(), None),
    }
}

/// Render the window without a display into a PNG (for checks and docs).
fn screenshot(paths: Paths, state: State, args: Args, out: &std::path::Path) {
    let size = Size::new(args.shot_size.0, args.shot_size.1);
    let Some(mut app) = App::new(Theme::default(), size, 1.0) else {
        eprintln!("cannot create the app");
        return;
    };
    let mut folder = None;
    let mut files = Vec::new();
    for p in &args.paths {
        let abs = std::fs::canonicalize(p).unwrap_or_else(|_| p.clone());
        if abs.is_dir() {
            folder = Some(abs);
        } else {
            files.push(abs);
        }
    }
    let wb = Workbench::new(paths, state, folder);
    let root = app.add(Flex::column());
    let holder = app.add_child(root, Flex::column());
    app.add_child(holder, wb::menus::menubar(&wb));
    let id = app.add_child(root, wb);
    app.update_props(id, |p| p.flex = 1.0);
    app.set_root(root);
    app.set_focus(Some(id));
    app.render();
    app.with_widget::<Workbench, _>(id, |wb, cx| {
        for f in &files {
            wb::files::open_path(wb, cx, f, false, None);
        }
        if files.is_empty() {
            wb::files::startup(wb, cx, false);
        }
        wb.settle(cx);
        for c in &args.shot_commands {
            let (cmd, arg) = match c.split_once('|') {
                Some((a, b)) => (a.to_owned(), Some(serde_json::Value::from(b))),
                None => (c.clone(), None),
            };
            wb.run(cx, &cmd, arg);
            wb.settle(cx);
        }
        // One round of the timers: language detection and the like.
        wb.tick(cx);
        wb.settle(cx);
    });
    app.render();
    // Terminals get a moment to start and print their prompt.
    let has_term = app
        .widget::<Workbench>(id)
        .is_some_and(|w| !w.panel.terminals.is_empty());
    if has_term {
        for _ in 0..15 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            app.with_widget::<Workbench, _>(id, |wb, cx| {
                for t in &mut wb.panel.terminals {
                    t.view.on_readable(cx);
                }
                wb::terminal::drain_all(wb, cx);
                wb.settle(cx);
                cx.request_paint();
            });
            app.render();
        }
    }
    // A second frame: lazy colouring and layout settle.
    app.with_widget::<Workbench, _>(id, |_, cx| cx.request_paint());
    app.render();
    match app.frame().save_png(out) {
        Ok(()) => println!("{}", out.display()),
        Err(e) => eprintln!("{e}"),
    }
}

#[cfg(test)]
mod catalog_tests {
    #[test]
    fn english_catalog_is_complete() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        orbit_i18n::check::assert_complete(&src, super::CATALOG_EN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    fn words(args: &[&str]) -> Result<Args, String> {
        parse(args.iter().map(OsString::from))
    }

    #[test]
    fn options_and_paths() {
        let a =
            words(&["-m", "--locale", "en", "a.txt", "b/c.rs"]).unwrap_or_else(|e| panic!("{e}"));
        assert!(a.dual && a.language == Some(Language::English));
        assert_eq!(a.paths, [PathBuf::from("a.txt"), PathBuf::from("b/c.rs")]);
        let d = words(&["-d", "x", "y"]).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(d.diff, Some((PathBuf::from("x"), PathBuf::from("y"))));
        assert!(words(&["--nope"]).is_err());
        assert!(words(&["-d", "x"]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_file_name_that_is_not_utf8_is_a_path() {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        // "Grüße.txt" as Latin-1.
        let name = OsString::from_vec(b"Gr\xfc\xdfe.txt".to_vec());
        let a = parse([OsString::from("-n"), name.clone()].into_iter())
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(a.new_window);
        assert_eq!(a.paths.len(), 1);
        assert_eq!(a.paths[0].as_os_str().as_bytes(), name.as_bytes());
    }
}
