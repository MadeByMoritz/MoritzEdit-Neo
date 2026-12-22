// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The workbench: activity bar, side bar, editor groups with tabs, panel
//! and status bar, all in one widget that draws itself in the style of VS
//! Code with Orbit Kit's painter, fonts and icons.

pub mod actions;
pub mod draw;
pub mod dual;
pub mod editor;
pub mod editor_input;
pub mod explorer;
pub mod field;
pub mod files;
pub mod lsp_ui;
pub mod menus;
pub mod overlay;
pub mod pages;
pub mod paint_editor;
pub mod panel;
pub mod quick;
pub mod scm;
pub mod search;
pub mod sidebar;
pub mod status;
pub mod tabs;
pub mod terminal;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use orbit_i18n::tr;
use orbit_kit::event::{KeyEvent, MouseButton, ScrollDelta};
use orbit_kit::geom::{Point, Rect, Size};
use orbit_kit::painter::Painter;
use orbit_kit::wayland::{Poster, Runtime, Sender, Window};
use orbit_kit::widget::{CursorShape, PaintCx, Response, WidgetEvent};
use orbit_kit::{Cx, Widget, WidgetId};

use crate::colors::Colors;
use crate::commands::{Keymap, Resolved, Scope, Stroke};
use crate::services::git::GitState;
use crate::services::lsp::LspManager;
use crate::services::Msg;
use crate::settings::{Paths, Settings, State};
use crate::syntax::{build_theme, Highlight};
use crate::text::Document;

use self::draw::Metrics;
use self::dual::DualPane;
use self::editor::{EdOpts, TextView};
use self::explorer::Explorer;
use self::panel::PanelState;
use self::quick::Quick;

/// Everything the workbench needs to reach the event loop.
#[derive(Clone)]
pub struct Bridge {
    pub poster: Poster,
    pub tx: Sender<Msg>,
    pub win: Window,
    pub me: WidgetId,
}

impl Bridge {
    /// Run `f` on the loop with the workbench.
    pub fn later(&self, f: impl FnOnce(&mut Workbench, &mut Cx<'_>) + Send + 'static) {
        let (win, me) = (self.win, self.me);
        self.poster.post(move |rt| {
            crate::with_rt(rt, win, me, f);
        });
    }

    pub fn rt(&self, f: impl FnOnce(&mut Runtime) + Send + 'static) {
        self.poster.post(f);
    }
}

/// A diagnostic of a language server or task.
#[derive(Debug, Clone)]
pub struct Diag {
    pub start: (usize, usize),
    pub end: (usize, usize),
    /// 1 error, 2 warning, 3 information, 4 hint.
    pub severity: u8,
    pub message: String,
    pub source: String,
    pub code: String,
}

/// Change marks of Git in the gutter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitMark {
    Added,
    Modified,
    /// Lines were deleted after this line.
    Deleted,
}

/// An open document with what belongs to it.
pub struct DocEntry {
    pub doc: Document,
    pub hl: Highlight,
    pub diags: Vec<Diag>,
    /// Per changed line range: (first line, last line, mark).
    pub git: Vec<(usize, usize, GitMark)>,
    pub git_version: i64,
    /// Text in HEAD, for gutter marks and "Open Changes".
    pub git_base: Option<String>,
    pub saved_version: i64,
    pub autosave_at: Option<Instant>,
    /// The language follows the content (new files, files without a known
    /// type) until the user picks one; the version last looked at.
    pub guess: Option<i64>,
}

/// What an editor tab shows.
// Nearly every tab is text, so boxing that variant would only add a hop.
#[allow(clippy::large_enum_variant)]
pub enum Content {
    Text(TextView),
    Welcome(pages::WelcomeState),
    Settings(pages::SettingsState),
    Keybindings(pages::KeysState),
    Markdown(pages::MarkdownState),
    Diff(pages::DiffState),
    Image(pages::ImageState),
    Dual(Box<DualPane>),
}

pub struct Tab {
    pub id: u64,
    pub content: Content,
    pub preview: bool,
    pub pinned: bool,
}

#[derive(Default)]
pub struct Group {
    pub tabs: Vec<Tab>,
    pub active: usize,
    /// Tab ids, most recently used first.
    pub mru: Vec<u64>,
    pub rect: Rect,
    pub tab_scroll: f32,
}

impl Group {
    pub fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    pub fn touch(&mut self) {
        if let Some(t) = self.tabs.get(self.active) {
            let id = t.id;
            self.mru.retain(|x| *x != id);
            self.mru.insert(0, id);
        }
    }
}

/// Views of the side bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Explorer,
    Search,
    Scm,
    Debug,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Editor,
    Sidebar,
    Panel,
}

/// Regions of the last layout.
#[derive(Debug, Clone, Copy, Default)]
pub struct Regions {
    pub activity: Rect,
    pub sidebar: Rect,
    pub sidebar_sash: Rect,
    pub editor: Rect,
    pub panel: Rect,
    pub panel_sash: Rect,
    pub status: Rect,
}

/// What the pointer drags in the workbench chrome.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WbDrag {
    None,
    SidebarSash,
    PanelSash,
    GroupSash(usize),
    Tab {
        group: usize,
        index: usize,
        start: Point,
        moved: bool,
    },
    Editor,
    Sidebar,
    Panel,
    Quick,
}

/// A notification toast.
#[derive(Debug, Clone)]
pub struct Note {
    pub kind: u8,
    pub text: String,
    pub at: Instant,
    pub actions: Vec<(String, String)>,
    pub sticky: bool,
}

pub struct Workbench {
    pub paths: Paths,
    pub settings: Settings,
    pub state: State,
    pub keymap: Keymap,
    pub colors: Colors,
    pub m: Metrics,
    pub syn_theme: syntect::highlighting::Theme,
    pub bridge: Option<Bridge>,
    pub folders: Vec<PathBuf>,
    pub docs: HashMap<u64, DocEntry>,
    pub next_doc: u64,
    pub next_tab: u64,
    pub untitled: usize,
    pub groups: Vec<Group>,
    pub active_group: usize,
    /// Groups side by side (true) or stacked.
    pub groups_horizontal: bool,
    pub group_sizes: Vec<f32>,
    pub sidebar_visible: bool,
    pub sidebar_width: f32,
    pub sidebar_right: bool,
    pub view: View,
    pub explorer: Explorer,
    pub search: search::SearchView,
    pub scm: scm::ScmView,
    pub debug: lsp_ui::DebugView,
    pub panel: PanelState,
    pub status_visible: bool,
    pub activity_visible: bool,
    pub menu_visible: bool,
    pub zen: bool,
    pub centered: bool,
    pub fullscreen: bool,
    pub quick: Option<Quick>,
    pub notes: Vec<Note>,
    pub focus: Focus,
    pub pending: Option<(Stroke, Instant)>,
    pub drag: WbDrag,
    pub pointer: Point,
    pub closed: Vec<PathBuf>,
    pub nav_back: Vec<(PathBuf, usize)>,
    pub nav_fwd: Vec<(PathBuf, usize)>,
    pub last_edit: Option<(PathBuf, usize)>,
    pub rect: Rect,
    pub regions: Regions,
    pub title: String,
    pub lsp: LspManager,
    pub git: GitState,
    pub opts_cache: HashMap<String, EdOpts>,
    pub zoom: f32,
    pub editor_zoom: f32,
    pub window_active: bool,
    /// Rest of small scroll steps for lists that move by rows.
    pub scroll_rest: f32,
    /// File of the active editor at the last settle, for the explorer.
    pub last_active: Option<PathBuf>,
    /// Lines cut with mzed's Ctrl+K: document, its version after the cut
    /// and the text so far.
    pub cut_collect: Option<(u64, i64, String)>,
    pub scale: f32,
    pub context: Option<overlay::ContextMenu>,
    pub tooltip: Option<(String, Point)>,
    pub message: Option<overlay::Modal>,
    pub started: Instant,
    pub frame_ms: f32,
    pub breakpoints: HashMap<PathBuf, Vec<(usize, bool, String)>>,
    pub tasks: crate::services::tasks::Tasks,
    pub hover_tab: Option<(usize, usize)>,
    pub status_hits: Vec<(Rect, String)>,
    pub watch_started: bool,
    pub word_cache: Vec<String>,
    pub quick_files: Vec<PathBuf>,
    pub quick_gen: u64,
    pub menus_flag: bool,
    pub compare_with: Option<PathBuf>,
    pub status_cmds: Vec<(Rect, String)>,
    pub dialog_folder: bool,
    pub dialog_add: bool,
    pub save_as_doc: Option<u64>,
    pub dual_target: Option<PathBuf>,
    pub edit_key: Option<String>,
}

pub const MIN_SIDEBAR: f32 = 170.0;
pub const MIN_PANEL: f32 = 80.0;

impl Workbench {
    pub fn new(paths: Paths, state: State, folder: Option<PathBuf>) -> Self {
        let settings = Settings::load(&paths, folder.as_deref());
        let (keymap, _) = Keymap::load(&paths.keybindings(), &settings.str("moritzedit.keymap"));
        let colors = Colors::for_name(&settings.str("workbench.colorTheme"));
        let syn_theme = build_theme(colors.kind, colors.editor_fg, colors.editor_bg);
        let m = Metrics::new(
            settings.num("editor.fontSize") as f32,
            settings.num("editor.lineHeight") as f32,
            weight_of(&settings.str("editor.fontWeight")),
        );
        let sidebar_width = state.sidebar_width.unwrap_or(260.0).max(MIN_SIDEBAR);
        let panel_h = state.panel_height.unwrap_or(260.0).max(MIN_PANEL);
        let mut wb = Workbench {
            paths,
            settings,
            keymap,
            colors,
            m,
            syn_theme,
            bridge: None,
            folders: Vec::new(),
            docs: HashMap::new(),
            next_doc: 1,
            next_tab: 1,
            untitled: 0,
            groups: vec![Group::default()],
            active_group: 0,
            groups_horizontal: true,
            group_sizes: vec![1.0],
            sidebar_visible: true,
            sidebar_width,
            sidebar_right: false,
            view: View::Explorer,
            explorer: Explorer::default(),
            search: search::SearchView::default(),
            scm: scm::ScmView::default(),
            debug: lsp_ui::DebugView::default(),
            panel: PanelState::new(panel_h, state.panel_visible),
            status_visible: true,
            activity_visible: true,
            menu_visible: true,
            zen: false,
            centered: false,
            fullscreen: false,
            quick: None,
            notes: Vec::new(),
            focus: Focus::Editor,
            pending: None,
            drag: WbDrag::None,
            pointer: Point::new(0.0, 0.0),
            closed: Vec::new(),
            nav_back: Vec::new(),
            nav_fwd: Vec::new(),
            last_edit: None,
            rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            regions: Regions::default(),
            title: String::new(),
            lsp: LspManager::default(),
            git: GitState::default(),
            opts_cache: HashMap::new(),
            zoom: 0.0,
            editor_zoom: 0.0,
            window_active: true,
            scroll_rest: 0.0,
            last_active: None,
            cut_collect: None,
            scale: 1.0,
            context: None,
            tooltip: None,
            message: None,
            started: Instant::now(),
            frame_ms: 0.0,
            breakpoints: HashMap::new(),
            tasks: Default::default(),
            hover_tab: None,
            status_hits: Vec::new(),
            watch_started: false,
            word_cache: Vec::new(),
            quick_files: Vec::new(),
            quick_gen: 0,
            menus_flag: false,
            compare_with: None,
            status_cmds: Vec::new(),
            dialog_folder: false,
            dialog_add: false,
            save_as_doc: None,
            dual_target: None,
            edit_key: None,
            state,
        };
        wb.apply_settings();
        if let Some(f) = folder {
            wb.set_folder(Some(f));
        }
        wb
    }

    /// Re-read everything that depends on settings.
    pub fn apply_settings(&mut self) {
        let name = self.settings.str("workbench.colorTheme");
        let colors = Colors::for_name(&name);
        if colors.kind != self.colors.kind {
            self.syn_theme = build_theme(colors.kind, colors.editor_fg, colors.editor_bg);
            for d in self.docs.values_mut() {
                d.hl.set_theme(self.syn_theme.clone());
            }
        }
        self.colors = colors;
        let size =
            (self.settings.num("editor.fontSize") as f32 + self.editor_zoom).clamp(6.0, 72.0);
        self.m = Metrics::new(
            size,
            self.settings.num("editor.lineHeight") as f32,
            weight_of(&self.settings.str("editor.fontWeight")),
        );
        self.status_visible = self.settings.bool("workbench.statusBar.visible");
        self.sidebar_right = self.settings.str("workbench.sideBar.location") == "right";
        self.activity_visible = self.settings.str("workbench.activityBar.location") != "hidden";
        self.zoom = self.settings.num("window.zoomLevel") as f32;
        let menu = self.settings.str("window.menuBarVisibility");
        self.menu_visible = menu != "hidden" && menu != "toggle";
        self.opts_cache.clear();
        let lang = self.settings.str("moritzedit.language");
        let l = if lang == "en" {
            orbit_i18n::Language::English
        } else {
            orbit_i18n::Language::German
        };
        orbit_i18n::set_language(l);
    }

    /// Editor options for a language.
    pub fn opts(&mut self, lang: &str) -> EdOpts {
        if let Some(o) = self.opts_cache.get(lang) {
            return o.clone();
        }
        let s = &self.settings;
        let rulers = match s.get_for("editor.rulers", Some(lang)) {
            serde_json::Value::Array(a) => a
                .iter()
                .filter_map(|v| {
                    v.as_u64()
                        .or_else(|| v.get("column").and_then(|c| c.as_u64()))
                })
                .map(|v| v as usize)
                .collect(),
            _ => Vec::new(),
        };
        let o = EdOpts {
            font_size: s.num_for("editor.fontSize", lang) as f32,
            line_numbers: s.str_for("editor.lineNumbers", lang),
            minimap: s.bool_for("editor.minimap.enabled", lang),
            minimap_left: s.str_for("editor.minimap.side", lang) == "left",
            minimap_chars: s.bool_for("editor.minimap.renderCharacters", lang),
            minimap_cols: s.num_for("editor.minimap.maxColumn", lang).max(20.0) as usize,
            render_ws: s.str_for("editor.renderWhitespace", lang),
            rulers,
            cursor_style: s.str_for("editor.cursorStyle", lang),
            cursor_width: s.num_for("editor.cursorWidth", lang).max(1.0) as f32,
            word_wrap: s.str_for("editor.wordWrap", lang),
            wrap_col: s.num_for("editor.wordWrapColumn", lang).max(10.0) as usize,
            guides: s.bool_for("editor.guides.indentation", lang),
            bracket_colors: s.bool_for("editor.bracketPairColorization.enabled", lang),
            line_highlight: s.str_for("editor.renderLineHighlight", lang),
            folding: s.bool_for("editor.folding", lang),
            fold_controls: s.str_for("editor.showFoldingControls", lang),
            sticky: s.bool_for("editor.stickyScroll.enabled", lang),
            scroll_beyond: s.bool_for("editor.scrollBeyondLastLine", lang),
            auto_close: s.str_for("editor.autoClosingBrackets", lang) != "never",
            cursor_surround: s.num_for("editor.cursorSurroundingLines", lang) as usize,
            glyph_margin: s.bool_for("editor.glyphMargin", lang),
            occurrences: s.bool_for("editor.occurrencesHighlight", lang),
            selection_highlight: s.bool_for("editor.selectionHighlight", lang),
            multi_cursor_alt: s.str_for("editor.multiCursorModifier", lang) != "ctrlCmd",
            empty_sel_clipboard: s.bool_for("editor.emptySelectionClipboard", lang),
            match_brackets: s.str_for("editor.matchBrackets", lang) != "never",
            links: s.bool_for("editor.links", lang),
            quick_suggestions: s.bool_for("editor.quickSuggestions", lang),
            tab_focus: false,
            control_chars: s.bool_for("editor.renderControlCharacters", lang),
        };
        self.opts_cache.insert(lang.to_owned(), o.clone());
        o
    }

    pub fn c(&self) -> &Colors {
        &self.colors
    }

    // --- folder ------------------------------------------------------

    pub fn folder(&self) -> Option<&Path> {
        self.folders.first().map(PathBuf::as_path)
    }

    pub fn set_folder(&mut self, folder: Option<PathBuf>) {
        self.folders = folder.clone().into_iter().collect();
        self.settings = Settings::load(&self.paths, folder.as_deref());
        self.apply_settings();
        self.explorer = Explorer::default();
        if let Some(f) = &folder {
            self.state.add_recent_folder(f);
            self.state.last_folder = Some(f.clone());
            self.state.save(&self.paths);
            self.explorer.set_roots(&self.folders, &self.settings);
        }
        self.git = GitState::default();
        self.scm = scm::ScmView::default();
        self.refresh_git();
        self.start_watch();
        self.update_title();
    }

    pub fn add_folder(&mut self, folder: PathBuf) {
        if self.folders.contains(&folder) {
            return;
        }
        if self.folders.is_empty() {
            self.set_folder(Some(folder));
            return;
        }
        self.folders.push(folder);
        self.explorer.set_roots(&self.folders, &self.settings);
        self.start_watch();
    }

    // --- active things ---------------------------------------------------

    pub fn group(&self) -> &Group {
        &self.groups[self.active_group.min(self.groups.len() - 1)]
    }

    pub fn group_mut(&mut self) -> &mut Group {
        let i = self.active_group.min(self.groups.len() - 1);
        &mut self.groups[i]
    }

    /// The active text editor and its document.
    pub fn active_text(&mut self) -> Option<(&mut TextView, &mut DocEntry)> {
        let gi = self.active_group.min(self.groups.len().saturating_sub(1));
        let Workbench { groups, docs, .. } = self;
        let g = groups.get_mut(gi)?;
        let tab = g.tabs.get_mut(g.active)?;
        match &mut tab.content {
            Content::Text(v) => {
                let d = docs.get_mut(&v.doc)?;
                Some((v, d))
            }
            _ => None,
        }
    }

    pub fn active_doc_id(&self) -> Option<u64> {
        match &self.group().active_tab()?.content {
            Content::Text(v) => Some(v.doc),
            Content::Markdown(m) => Some(m.doc),
            _ => None,
        }
    }

    pub fn active_path(&self) -> Option<PathBuf> {
        let id = self.active_doc_id()?;
        self.docs.get(&id)?.doc.path.clone()
    }

    pub fn active_dual(&mut self) -> Option<&mut DualPane> {
        match &mut self.group_mut().active_tab_mut()?.content {
            Content::Dual(d) => Some(d),
            _ => None,
        }
    }

    // --- notifications ---------------------------------------------------

    pub fn notify(&mut self, kind: u8, text: impl Into<String>) {
        let text = text.into();
        tracing::info!("notification: {text}");
        self.notes.retain(|n| n.text != text);
        self.notes.push(Note {
            kind,
            text,
            at: Instant::now(),
            actions: Vec::new(),
            sticky: kind == 1,
        });
        if self.notes.len() > 5 {
            self.notes.remove(0);
        }
        self.panel.log(
            "MoritzEdit",
            &self
                .notes
                .last()
                .map(|n| n.text.clone())
                .unwrap_or_default(),
        );
    }

    pub fn info(&mut self, text: impl Into<String>) {
        self.notify(3, text);
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.notify(1, text);
    }

    // --- window --------------------------------------------------------

    pub fn update_title(&mut self) {
        let mut t = String::new();
        let active = self.active_doc_id().and_then(|id| self.docs.get(&id));
        if let Some(d) = active {
            if d.doc.is_dirty() {
                t.push('●');
                t.push(' ');
            }
            t.push_str(&d.doc.name());
            t.push_str(" - ");
        } else if let Some(tab) = self.group().active_tab() {
            t.push_str(&tabs::title_of(self, tab));
            t.push_str(" - ");
        }
        if let Some(f) = self.folder() {
            t.push_str(
                &f.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            );
            t.push_str(" - ");
        }
        t.push_str("MoritzEdit Neo");
        if t != self.title {
            self.title = t.clone();
            if let Some(b) = &self.bridge {
                let win = b.win;
                b.rt(move |rt| rt.set_title(win, &t));
            }
        }
    }

    // --- layout --------------------------------------------------------

    fn compute_regions(&mut self) {
        let r = self.rect;
        let m = self.m;
        let status_h = if self.status_visible && !self.zen {
            m.status_h
        } else {
            0.0
        };
        let body = Rect::new(r.x, r.y, r.w, r.h - status_h);
        let status = Rect::new(r.x, body.bottom(), r.w, status_h);
        let act_w = if self.activity_visible && !self.zen {
            m.activity_w
        } else {
            0.0
        };
        let side_w = if self.sidebar_visible && !self.zen {
            self.sidebar_width
                .min((r.w - act_w - 200.0).max(MIN_SIDEBAR))
        } else {
            0.0
        };
        let (activity, sidebar, main) = if self.sidebar_right {
            let activity = Rect::new(body.right() - act_w, body.y, act_w, body.h);
            let sidebar = Rect::new(activity.x - side_w, body.y, side_w, body.h);
            let main = Rect::new(body.x, body.y, (sidebar.x - body.x).max(0.0), body.h);
            (activity, sidebar, main)
        } else {
            let activity = Rect::new(body.x, body.y, act_w, body.h);
            let sidebar = Rect::new(activity.right(), body.y, side_w, body.h);
            let main = Rect::new(
                sidebar.right(),
                body.y,
                (body.right() - sidebar.right()).max(0.0),
                body.h,
            );
            (activity, sidebar, main)
        };
        let sidebar_sash = if side_w > 0.0 {
            let x = if self.sidebar_right {
                sidebar.x - 2.0
            } else {
                sidebar.right() - 2.0
            };
            Rect::new(x, body.y, 4.0, body.h)
        } else {
            Rect::new(0.0, 0.0, 0.0, 0.0)
        };
        let panel_h = if self.panel.visible && !self.zen {
            if self.panel.maximized {
                main.h - 40.0
            } else {
                self.panel
                    .height
                    .min(main.h - 60.0)
                    .max(MIN_PANEL.min(main.h))
            }
        } else {
            0.0
        };
        let editor = Rect::new(main.x, main.y, main.w, (main.h - panel_h).max(0.0));
        let panel = Rect::new(main.x, editor.bottom(), main.w, panel_h);
        let panel_sash = if panel_h > 0.0 {
            Rect::new(main.x, panel.y - 2.0, main.w, 4.0)
        } else {
            Rect::new(0.0, 0.0, 0.0, 0.0)
        };
        self.regions = Regions {
            activity,
            sidebar,
            sidebar_sash,
            editor,
            panel,
            panel_sash,
            status,
        };
        self.layout_groups();
    }

    /// Place the editor groups in the editor area.
    pub fn layout_groups(&mut self) {
        let mut area = self.regions.editor;
        if self.centered && self.groups.len() == 1 {
            let w = (area.w * 0.62).max(500.0).min(area.w);
            area = Rect::new(area.x + (area.w - w) / 2.0, area.y, w, area.h);
        }
        let n = self.groups.len().max(1);
        if self.group_sizes.len() != n {
            self.group_sizes = vec![1.0 / n as f32; n];
        }
        let total: f32 = self.group_sizes.iter().sum::<f32>().max(0.0001);
        let mut pos = 0.0;
        for (i, g) in self.groups.iter_mut().enumerate() {
            let frac = self.group_sizes[i] / total;
            g.rect = if self.groups_horizontal {
                let w = area.w * frac;
                let r = Rect::new(area.x + pos, area.y, w, area.h);
                pos += w;
                r
            } else {
                let h = area.h * frac;
                let r = Rect::new(area.x, area.y + pos, area.w, h);
                pos += h;
                r
            };
        }
    }

    // --- focus and scopes ------------------------------------------------

    fn scopes(&self) -> Vec<Scope> {
        let mut s = Vec::new();
        if self.debug.session_active() {
            s.push(Scope::Debug);
        }
        match self.focus {
            Focus::Panel if self.panel.tab == panel::PanelTab::Terminal => s.push(Scope::Terminal),
            Focus::Sidebar => s.push(Scope::List),
            Focus::Editor => match self.group().active_tab().map(|t| &t.content) {
                Some(Content::Dual(_)) => s.push(Scope::DualPane),
                Some(Content::Text(_)) => s.push(Scope::Editor),
                _ => {}
            },
            _ => {}
        }
        s.push(Scope::Global);
        s
    }

    // --- keys ----------------------------------------------------------

    fn on_key(&mut self, cx: &mut Cx<'_>, k: KeyEvent) -> bool {
        if !k.pressed {
            return true;
        }
        cx.request_paint();
        // Modal dialogs and the quick input own the keyboard.
        if self.message.is_some() {
            return overlay::modal_key(self, cx, &k);
        }
        if self.context.is_some() {
            return overlay::context_key(self, cx, &k);
        }
        if self.quick.is_some() && quick::key(self, cx, &k) {
            return true;
        }
        // Widgets inside the editor that take keys first: find widget,
        // completion list, rename box.
        if self.focus == Focus::Editor && editor_input::pre_key(self, cx, &k) {
            return true;
        }
        if self.focus == Focus::Sidebar && sidebar::pre_key(self, cx, &k) {
            return true;
        }
        // The terminal gets everything that is not a terminal binding.
        let Some(stroke) = Stroke::from_event(&k) else {
            return true;
        };
        let pending = self
            .pending
            .take()
            .filter(|(_, at)| at.elapsed() < Duration::from_secs(5))
            .map(|(s, _)| s);
        let scopes = self.scopes();
        match self.keymap.resolve(pending.as_ref(), &stroke, &scopes) {
            Resolved::Command(cmd, args) => {
                self.run(cx, &cmd, args);
                return true;
            }
            Resolved::Pending => {
                self.pending = Some((stroke.clone(), Instant::now()));
                self.status_message(tr!(
                    "({key}) wurde gedrückt. Warten auf zweite Taste der Kombination …",
                    key = stroke.display()
                ));
                return true;
            }
            Resolved::None => {
                if let Some(p) = pending {
                    self.status_message(tr!(
                        "Die Tastenkombination ({a}, {b}) ist kein Befehl.",
                        a = p.display(),
                        b = stroke.display()
                    ));
                    return true;
                }
            }
        }
        match self.focus {
            Focus::Editor => editor_input::key(self, cx, &k),
            Focus::Panel => panel::key(self, cx, &k),
            Focus::Sidebar => sidebar::key(self, cx, &k),
        }
    }

    /// After anything changed: the terminal view follows the panel's place
    /// and the focus.
    pub fn settle(&mut self, cx: &mut Cx<'_>) {
        self.window_active = cx.window_active();
        self.compute_regions();
        terminal::sync(self, cx, false);
        self.follow_active_editor();
    }

    /// The explorer marks the file of the active editor; once no editor
    /// shows it any more, the mark goes away.
    fn follow_active_editor(&mut self) {
        let active = self.active_path();
        if active == self.last_active {
            return;
        }
        let old = std::mem::replace(&mut self.last_active, active.clone());
        let reveal = self.settings.bool("explorer.autoReveal");
        match active {
            Some(p) if reveal => {
                if self.explorer.reveal(&p).is_some() {
                    sidebar::ensure_visible(self);
                } else {
                    self.explorer.selected.clear();
                }
            }
            _ => {
                if old.is_some() && self.explorer.selected == old.into_iter().collect::<Vec<_>>() {
                    self.explorer.selected.clear();
                }
            }
        }
    }

    pub fn status_message(&mut self, text: String) {
        self.panel.status_text = Some((text, Instant::now()));
    }

    /// Run a command by id.
    pub fn run(&mut self, cx: &mut Cx<'_>, cmd: &str, args: Option<serde_json::Value>) {
        self.pending = None;
        self.panel.status_text = None;
        actions::run(self, cx, cmd, args);
        self.update_title();
        cx.request_paint();
    }

    // --- pointer ---------------------------------------------------------

    fn on_press(
        &mut self,
        cx: &mut Cx<'_>,
        pos: Point,
        button: MouseButton,
        clicks: u32,
        mods: orbit_kit::event::Modifiers,
    ) -> Response {
        cx.request_focus();
        cx.request_paint();
        self.tooltip = None;
        if self.message.is_some() {
            overlay::modal_press(self, cx, pos);
            return Response::Handled;
        }
        if self.context.is_some() {
            overlay::context_press(self, cx, pos, button);
            return Response::Handled;
        }
        if self.quick.is_some() {
            if quick::press(self, cx, pos, clicks) {
                self.drag = WbDrag::Quick;
                return Response::Capture;
            }
            self.quick = None;
        }
        if overlay::notes_press(self, cx, pos) {
            return Response::Handled;
        }
        let r = self.regions;
        if r.sidebar_sash.contains(pos) {
            self.drag = WbDrag::SidebarSash;
            return Response::Capture;
        }
        if r.panel_sash.contains(pos) {
            self.drag = WbDrag::PanelSash;
            return Response::Capture;
        }
        for i in 1..self.groups.len() {
            let g = self.groups[i].rect;
            let sash = if self.groups_horizontal {
                Rect::new(g.x - 2.0, g.y, 4.0, g.h)
            } else {
                Rect::new(g.x, g.y - 2.0, g.w, 4.0)
            };
            if sash.contains(pos) {
                self.drag = WbDrag::GroupSash(i);
                return Response::Capture;
            }
        }
        if r.activity.contains(pos) {
            sidebar::activity_press(self, cx, pos, button);
            return Response::Handled;
        }
        if r.status.contains(pos) {
            status::press(self, cx, pos, button);
            return Response::Handled;
        }
        if r.sidebar.contains(pos) {
            self.focus = Focus::Sidebar;
            self.drag = WbDrag::Sidebar;
            sidebar::press(self, cx, pos, button, clicks, mods);
            return Response::Capture;
        }
        if r.panel.contains(pos) {
            self.focus = Focus::Panel;
            self.drag = WbDrag::Panel;
            panel::press(self, cx, pos, button, clicks, mods);
            return Response::Capture;
        }
        for gi in 0..self.groups.len() {
            if self.groups[gi].rect.contains(pos) {
                if self.active_group != gi {
                    self.active_group = gi;
                    self.update_title();
                }
                self.focus = Focus::Editor;
                if tabs::press(self, cx, gi, pos, button, clicks) {
                    return Response::Capture;
                }
                self.drag = WbDrag::Editor;
                editor_input::press(self, cx, gi, pos, button, clicks, mods);
                return Response::Capture;
            }
        }
        Response::Handled
    }

    fn on_move(&mut self, cx: &mut Cx<'_>, pos: Point) {
        let old = self.pointer;
        self.pointer = pos;
        match self.drag {
            WbDrag::SidebarSash => {
                let w = if self.sidebar_right {
                    self.regions.sidebar.right() - pos.x
                } else {
                    pos.x - self.regions.sidebar.x
                };
                if w < MIN_SIDEBAR * 0.5 {
                    self.sidebar_visible = false;
                } else {
                    self.sidebar_visible = true;
                    self.sidebar_width = w.max(MIN_SIDEBAR);
                }
                cx.request_paint();
            }
            WbDrag::PanelSash => {
                let h = self.regions.panel.bottom() - pos.y;
                self.panel.height = h.max(MIN_PANEL);
                self.panel.maximized = false;
                cx.request_paint();
            }
            WbDrag::GroupSash(i) => {
                let a = self.groups[i - 1].rect;
                let b = self.groups[i].rect;
                let (start, total, p) = if self.groups_horizontal {
                    (a.x, a.w + b.w, pos.x)
                } else {
                    (a.y, a.h + b.h, pos.y)
                };
                let first = (p - start).clamp(80.0, total - 80.0);
                let sum = self.group_sizes[i - 1] + self.group_sizes[i];
                if total > 0.0 {
                    self.group_sizes[i - 1] = sum * first / total;
                    self.group_sizes[i] = sum - self.group_sizes[i - 1];
                }
                cx.request_paint();
            }
            WbDrag::Tab { .. } => tabs::drag_move(self, cx, pos),
            WbDrag::Editor => editor_input::drag(self, cx, pos),
            WbDrag::Sidebar => sidebar::drag(self, cx, pos),
            WbDrag::Panel => panel::drag(self, cx, pos),
            WbDrag::Quick => quick::drag(self, cx, pos),
            WbDrag::None => {
                if old != pos {
                    self.hover_changed(cx, pos);
                }
            }
        }
    }

    fn hover_changed(&mut self, cx: &mut Cx<'_>, pos: Point) {
        // Most hover effects are cheap enough to repaint for.
        cx.request_paint();
        editor_input::hover(self, cx, pos);
        if self.quick.is_none() && self.context.is_none() {
            // Links under the pointer in the terminal.
            terminal::hover(self, cx, pos);
        }
        let mut tip = None;
        for (r, t) in self.status_hits.clone() {
            if r.contains(pos) && !t.is_empty() {
                tip = Some((t, Point::new(r.x, r.y - 28.0)));
            }
        }
        if let Some(t) = sidebar::tooltip(self, pos) {
            tip = Some(t);
        }
        if let Some(t) = tabs::tooltip(self, pos) {
            tip = Some(t);
        }
        self.tooltip = tip;
    }

    fn on_release(&mut self, cx: &mut Cx<'_>, pos: Point, button: MouseButton) {
        let drag = std::mem::replace(&mut self.drag, WbDrag::None);
        match drag {
            WbDrag::Tab { .. } => tabs::release(self, cx, drag, pos),
            WbDrag::Editor => editor_input::release(self, cx, pos, button),
            WbDrag::Sidebar => sidebar::release(self, cx, pos, button),
            WbDrag::Panel => panel::release(self, cx, pos, button),
            WbDrag::SidebarSash | WbDrag::PanelSash => {
                self.state.sidebar_width = Some(self.sidebar_width);
                self.state.panel_height = Some(self.panel.height);
            }
            _ => {}
        }
        cx.request_paint();
    }

    fn on_scroll(&mut self, cx: &mut Cx<'_>, pos: Point, delta: ScrollDelta) {
        cx.request_paint();
        // Speed and direction are the desktop's: Orbit applies the user's
        // wheel and touchpad settings before the event arrives. A wheel
        // step goes as far as in every Orbit program; the kit reports
        // "down" as positive, the views below count "up" as positive.
        let step = cx.theme().metrics.wheel_step;
        let (dx, dy, wheel) = match delta {
            ScrollDelta::Lines { x, y } => (-x * step, -y * step, true),
            ScrollDelta::Pixels { x, y } => (-x, -y, false),
        };
        if self.quick.is_some() {
            let dy = self.rest_steps(dy);
            quick::scroll(self, dy);
            return;
        }
        if self.regions.sidebar.contains(pos) {
            sidebar::scroll(self, pos, dy);
        } else if self.regions.panel.contains(pos) {
            panel::scroll(self, cx, pos, dy, delta);
        } else if self.regions.editor.contains(pos) {
            if self.active_dual().is_some() {
                let dy = self.rest_steps(dy);
                editor_input::scroll(self, cx, pos, dx, dy, wheel);
            } else {
                editor_input::scroll(self, cx, pos, dx, dy, wheel);
            }
        }
    }

    /// Lists that move by whole rows keep what is left of small touchpad
    /// steps for the next event.
    fn rest_steps(&mut self, dy: f32) -> f32 {
        let row = 22.0;
        let total = self.scroll_rest + dy;
        let whole = (total / row).trunc() * row;
        self.scroll_rest = total - whole;
        whole
    }

    /// Cursor shape for the pointer position.
    fn cursor_at(&self, pos: Point) -> CursorShape {
        if self.regions.sidebar_sash.contains(pos) {
            return CursorShape::ResizeHorizontal;
        }
        if self.regions.panel_sash.contains(pos) {
            return CursorShape::ResizeVertical;
        }
        for i in 1..self.groups.len() {
            let g = self.groups[i].rect;
            if self.groups_horizontal && Rect::new(g.x - 2.0, g.y, 4.0, g.h).contains(pos) {
                return CursorShape::ResizeHorizontal;
            }
            if !self.groups_horizontal && Rect::new(g.x, g.y - 2.0, g.w, 4.0).contains(pos) {
                return CursorShape::ResizeVertical;
            }
        }
        if self.quick.is_some() || self.message.is_some() || self.context.is_some() {
            return CursorShape::Default;
        }
        for g in &self.groups {
            if let Some(Tab {
                content: Content::Text(v),
                ..
            }) = g.active_tab()
            {
                if v.geo.text.contains(pos) {
                    return if v.ctrl_link.is_some() {
                        CursorShape::Pointer
                    } else {
                        CursorShape::Text
                    };
                }
            }
        }
        if self.quick.is_none() && self.context.is_none() {
            if let Some(c) = terminal::cursor(self, pos) {
                return c;
            }
        }
        CursorShape::Default
    }

    // --- services ------------------------------------------------------

    /// Messages from worker threads.
    pub fn on_msg(&mut self, cx: &mut Cx<'_>, msg: Msg) {
        crate::services::dispatch(self, cx, msg);
        cx.request_paint();
    }

    pub fn refresh_git(&mut self) {
        let Some(folder) = self.folder().map(Path::to_path_buf) else {
            return;
        };
        if !self.settings.bool("git.enabled") {
            return;
        }
        if let Some(b) = &self.bridge {
            crate::services::git::spawn_status(b.tx.clone(), folder, self.settings.str("git.path"));
        }
    }

    pub fn start_watch(&mut self) {
        if let Some(b) = &self.bridge {
            crate::services::watch::start(b.tx.clone(), self.folders.clone());
            self.watch_started = true;
        }
    }

    /// Called once the bridge is known.
    pub fn attach(&mut self, bridge: Bridge) {
        self.bridge = Some(bridge);
        self.start_watch();
        self.refresh_git();
        self.update_title();
        if let Some(b) = &self.bridge {
            let b2 = b.clone();
            // Periodic housekeeping: autosave, hot exit backups, git.
            b.rt(move |rt| {
                let b3 = b2.clone();
                let _ = rt.add_timer(Duration::from_millis(500), move |rt| {
                    crate::with_rt(rt, b3.win, b3.me, |wb, cx| wb.tick(cx));
                    orbit_kit::wayland::Repeat::After(Duration::from_millis(500))
                });
            });
        }
    }

    /// Twice a second: autosave, notifications fading, pending chords.
    pub fn tick(&mut self, cx: &mut Cx<'_>) {
        let now = Instant::now();
        let before = self.notes.len();
        self.notes
            .retain(|n| n.sticky || now.duration_since(n.at) < Duration::from_secs(8));
        if before != self.notes.len() {
            cx.request_paint();
        }
        if self
            .panel
            .status_text
            .as_ref()
            .is_some_and(|(_, at)| now.duration_since(*at) > Duration::from_secs(5))
        {
            self.panel.status_text = None;
            cx.request_paint();
        }
        files::autosave_tick(self, cx);
        files::guess_languages(self);
        editor_input::hover_tick(self, cx);
        lsp_ui::tick(self, cx);
        self.tasks.tick();
    }
}

pub fn weight_of(s: &str) -> u16 {
    match s {
        "bold" | "700" | "800" | "900" => 700,
        "medium" | "500" | "600" => 500,
        _ => 400,
    }
}

impl Widget for Workbench {
    fn measure(&mut self, _cx: &mut Cx<'_>, avail: Size) -> Size {
        Size::new(
            if avail.w.is_finite() { avail.w } else { 1200.0 },
            if avail.h.is_finite() { avail.h } else { 800.0 },
        )
    }

    fn layout(&mut self, cx: &mut Cx<'_>, rect: Rect) {
        self.rect = rect;
        self.scale = cx.scale();
        self.window_active = cx.window_active();
        self.compute_regions();
        terminal::sync(self, cx, true);
    }

    fn paint(&mut self, p: &mut Painter<'_>, pcx: &PaintCx) {
        let t0 = Instant::now();
        self.window_active = pcx.window_active;
        self.rect = pcx.rect;
        self.compute_regions();
        sidebar::paint_activity(self, p);
        sidebar::paint(self, p, pcx);
        for gi in 0..self.groups.len() {
            tabs::paint_group(self, p, pcx, gi);
        }
        if self.groups.len() > 1 {
            let c = self.colors.border;
            for i in 1..self.groups.len() {
                let g = self.groups[i].rect;
                if self.groups_horizontal {
                    draw::vline(p, g.x, g.y, g.h, c);
                } else {
                    draw::hline(p, g.x, g.y, g.w, c);
                }
            }
        }
        panel::paint(self, p, pcx);
        status::paint(self, p);
        overlay::paint(self, p, pcx);
        self.frame_ms = t0.elapsed().as_secs_f32() * 1000.0;
    }

    fn event(&mut self, cx: &mut Cx<'_>, event: WidgetEvent) -> Response {
        let r = self.event_inner(cx, event);
        self.settle(cx);
        r
    }

    fn animate(&mut self, cx: &mut Cx<'_>, now: Instant) -> bool {
        let term = terminal::animate(self, cx, now);
        let glide = editor_input::animate(self, cx, now);
        term || glide
    }

    fn focusable(&self) -> bool {
        true
    }

    fn accepts_drop(&self, payload: &orbit_kit::widget::DragPayload) -> bool {
        payload.mime == orbit_kit::widget::URI_LIST_MIME || payload.mime == "text/plain"
    }

    fn cursor(&self, pos: Point) -> CursorShape {
        self.cursor_at(pos)
    }

    fn ime_cursor(&self) -> Option<Rect> {
        if self.focus == Focus::Panel {
            return terminal::ime_cursor(self);
        }
        self.editor_ime_cursor()
    }
}

impl Workbench {
    fn event_inner(&mut self, cx: &mut Cx<'_>, event: WidgetEvent) -> Response {
        match event {
            WidgetEvent::Key(k) => {
                if self.on_key(cx, k) {
                    Response::Handled
                } else {
                    Response::Ignored
                }
            }
            WidgetEvent::Ime(orbit_kit::event::ImeEvent::Commit(text)) => {
                if self.focus == Focus::Panel && self.panel.tab == panel::PanelTab::Terminal {
                    terminal::ime_commit(self, cx, &text);
                } else {
                    editor_input::type_text(self, cx, &text);
                }
                Response::Handled
            }
            WidgetEvent::Ime(_) => Response::Handled,
            WidgetEvent::Press {
                pos,
                button,
                clicks,
                mods,
            } => self.on_press(cx, pos, button, clicks, mods),
            WidgetEvent::PointerMove(pos) => {
                self.on_move(cx, pos);
                Response::Handled
            }
            WidgetEvent::PointerLeave => {
                self.tooltip = None;
                cx.request_paint();
                Response::Handled
            }
            WidgetEvent::Release { pos, button, .. } => {
                self.on_release(cx, pos, button);
                Response::Handled
            }
            WidgetEvent::Scroll { pos, delta } => {
                self.on_scroll(cx, pos, delta);
                Response::Handled
            }
            WidgetEvent::FocusIn(_) | WidgetEvent::FocusOut => {
                cx.request_paint();
                if self.settings.str("files.autoSave") == "onFocusChange" {
                    files::save_all_quiet(self, cx);
                }
                Response::Handled
            }
            WidgetEvent::Message(m) => {
                if let Ok(msg) = m.downcast::<Msg>() {
                    self.on_msg(cx, *msg);
                }
                Response::Handled
            }
            WidgetEvent::Drop { payload, pos } => {
                files::drop_payload(self, cx, &payload.data, pos);
                Response::Handled
            }
            _ => Response::Ignored,
        }
    }

    fn editor_ime_cursor(&self) -> Option<Rect> {
        if self.focus != Focus::Editor || self.quick.is_some() {
            return None;
        }
        let g = self.groups.get(self.active_group)?;
        match &g.active_tab()?.content {
            Content::Text(v) => {
                let d = self.docs.get(&v.doc)?;
                let mut out: Option<Rect> = None;
                for s in &v.sels {
                    let (x, y) = v.pos_to_xy(&d.doc, s.head);
                    let r = Rect::new(x - 1.0, y, 4.0, v.geo.line_h);
                    if !v.geo.text.contains(Point::new(x, y + 1.0)) {
                        continue;
                    }
                    out = Some(match out {
                        None => r,
                        Some(o) => {
                            let x0 = o.x.min(r.x);
                            let y0 = o.y.min(r.y);
                            Rect::new(
                                x0,
                                y0,
                                o.right().max(r.right()) - x0,
                                o.bottom().max(r.bottom()) - y0,
                            )
                        }
                    });
                }
                out
            }
            _ => None,
        }
    }
}
