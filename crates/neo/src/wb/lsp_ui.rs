// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Language features (LSP) in the editor, the outline, snippets, tasks,
//! and debugging with the Debug Adapter Protocol.

use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Instant;

use orbit_i18n::tr;
use orbit_kit::event::{KeyEvent, MouseButton};
use orbit_kit::geom::{Point, Rect};
use orbit_kit::painter::Painter;
use orbit_kit::theme::Rgba;
use orbit_kit::Cx;
use serde_json::{json, Value};

use crate::colors::Colors;
use crate::services::lsp::{path_of, uri, Incoming, Pending};
use crate::services::tasks::{self, Task};
use crate::services::Msg;
use crate::text::buffer::Sel;
use crate::text::{Change, EditKind};
use crate::wb::draw::{self, label, line_text};
use crate::wb::editor::{CompletionItem, HoverInfo, SignatureInfo};
use crate::wb::field::{LineInput, Outcome};
use crate::wb::quick::{self, Item};
use crate::wb::{editor_input, overlay, Diag, Focus, Workbench};

// --- symbols --------------------------------------------------------------

/// A symbol of a document: kind (LSP numbering), name, line, depth.
#[derive(Debug, Clone)]
pub struct Symbol {
    pub kind: u32,
    pub name: String,
    pub line: usize,
    pub end: usize,
    pub depth: usize,
}

/// Symbols from a regular-expression scan, for languages without a server.
fn scan_symbols(doc: &crate::text::Document) -> Vec<Symbol> {
    let pats: &[(&str, u32)] = match doc.lang.as_str() {
        "python" => &[
            (r"^(\s*)class\s+(\w+)", 5),
            (r"^(\s*)(?:async\s+)?def\s+(\w+)", 12),
        ],
        "rust" => &[
            (
                r"^(\s*)(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+(\w+)",
                12,
            ),
            (r"^(\s*)(?:pub(?:\([^)]*\))?\s+)?struct\s+(\w+)", 23),
            (r"^(\s*)(?:pub(?:\([^)]*\))?\s+)?enum\s+(\w+)", 10),
            (r"^(\s*)(?:pub(?:\([^)]*\))?\s+)?trait\s+(\w+)", 11),
            (
                r"^(\s*)impl(?:<[^>]*>)?\s+([\w:<>, ]+?)\s*(?:\{|where|$)",
                5,
            ),
            (r"^(\s*)(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)", 2),
            (r"^(\s*)macro_rules!\s+(\w+)", 12),
        ],
        "javascript" | "typescript" | "javascriptreact" | "typescriptreact" => &[
            (
                r"^(\s*)(?:export\s+)?(?:default\s+)?(?:async\s+)?function\s*\*?\s*(\w+)",
                12,
            ),
            (r"^(\s*)(?:export\s+)?(?:default\s+)?class\s+(\w+)", 5),
            (
                r"^(\s*)(?:export\s+)?(?:const|let)\s+(\w+)\s*=\s*(?:async\s*)?\(",
                12,
            ),
            (r"^(\s*)(?:export\s+)?interface\s+(\w+)", 11),
        ],
        "go" => &[
            (r"^()func\s+(?:\([^)]*\)\s*)?(\w+)", 12),
            (r"^()type\s+(\w+)", 23),
        ],
        "c" | "cpp" | "cuda-cpp" | "objective-c" => &[
            (r"^()(?:[\w:*&<>]+\s+)+\**(\w+)\s*\([^;]*$", 12),
            (r"^()(?:struct|class|union|enum)\s+(\w+)\s*\{?\s*$", 23),
        ],
        "java" | "kotlin" | "csharp" | "scala" | "dart" | "swift" => &[
            (
                r"^(\s*)(?:[\w<>\[\]]+\s+)*(?:class|interface|enum|record|struct|object)\s+(\w+)",
                5,
            ),
            (
                r"^(\s*)(?:public|private|protected|internal|static|override|fun|func|def|\s)+[\w<>\[\],? ]*\s(\w+)\s*\(",
                6,
            ),
        ],
        "shellscript" => &[(r"^(\s*)(?:function\s+)?(\w+)\s*\(\)\s*\{?", 12)],
        "markdown" => &[(r"^()(#{1,6}\s+.+)$", 15)],
        "lua" => &[(r"^(\s*)(?:local\s+)?function\s+([\w.:]+)", 12)],
        "ruby" => &[
            (r"^(\s*)(?:class|module)\s+([\w:]+)", 5),
            (r"^(\s*)def\s+([\w.?!]+)", 6),
        ],
        "php" => &[
            (r"^(\s*)(?:abstract\s+|final\s+)?class\s+(\w+)", 5),
            (
                r"^(\s*)(?:public|private|protected|static|\s)*function\s+(\w+)",
                6,
            ),
        ],
        "css" | "scss" | "less" => &[(r"^()([^{}@/][^{}]*?)\s*\{", 7)],
        "yaml" => &[(r"^()(\w[\w-]*):", 7)],
        "toml" | "ini" => &[(r"^()\[+([^\]]+)\]+", 2)],
        _ => &[],
    };
    let res: Vec<(regex::Regex, u32)> = pats
        .iter()
        .filter_map(|(p, k)| regex::Regex::new(p).ok().map(|r| (r, *k)))
        .collect();
    if res.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for l in 0..doc.len_lines().min(50_000) {
        let text = doc.line(l);
        for (re, kind) in &res {
            if let Some(cap) = re.captures(&text) {
                let indent = cap.get(1).map_or(0, |m| m.as_str().len());
                let name = cap.get(2).map_or("", |m| m.as_str()).trim().to_owned();
                if name.is_empty()
                    || ["if", "for", "while", "switch", "return", "else"].contains(&name.as_str())
                {
                    continue;
                }
                let depth = if doc.lang == "markdown" {
                    name.chars().take_while(|c| *c == '#').count() - 1
                } else {
                    indent / doc.tab_size.max(1)
                };
                let name = if doc.lang == "markdown" {
                    name.trim_start_matches('#').trim().to_owned()
                } else {
                    name
                };
                out.push(Symbol {
                    kind: *kind,
                    name,
                    line: l,
                    end: l,
                    depth,
                });
                break;
            }
        }
    }
    // Ends: up to the next symbol of the same or a lower depth.
    for i in 0..out.len() {
        let d = out[i].depth;
        let end = out[i + 1..]
            .iter()
            .find(|s| s.depth <= d)
            .map_or(doc.len_lines().saturating_sub(1), |s| {
                s.line.saturating_sub(1)
            });
        out[i].end = end.max(out[i].line);
    }
    out
}

/// Symbols of a document: from the server when it gave them, else scanned.
pub fn symbols(wb: &mut Workbench, doc_id: u64) -> Vec<Symbol> {
    let Some(d) = wb.docs.get(&doc_id) else {
        return Vec::new();
    };
    let version = d.doc.version;
    if let Some((v, s)) = wb.debug.symbols.get(&doc_id) {
        if *v == version || (s.iter().any(|x| x.kind != 0) && version - *v < 50) {
            return s.clone();
        }
    }
    let scanned = scan_symbols(&d.doc);
    wb.debug.symbols.insert(doc_id, (version, scanned.clone()));
    request_symbols(wb, doc_id);
    scanned
}

fn request_symbols(wb: &mut Workbench, doc_id: u64) {
    let Some(d) = wb.docs.get(&doc_id) else {
        return;
    };
    let Some(p) = d.doc.path.clone() else {
        return;
    };
    let lang = d.doc.lang.clone();
    for key in wb.lsp.for_lang(&lang) {
        if wb.lsp.has_cap(&key, "documentSymbolProvider") {
            wb.lsp.request(
                &key,
                "textDocument/documentSymbol",
                json!({"textDocument": {"uri": uri(&p)}}),
                Pending::Symbols {
                    doc: doc_id,
                    purpose: String::new(),
                },
            );
            return;
        }
    }
}

pub fn symbol_icon(kind: u32) -> &'static str {
    match kind {
        5 | 23 => "symbol-class",
        6 | 9 | 12 => "symbol-method",
        7 | 8 => "symbol-field",
        10 | 22 => "symbol-enum",
        11 => "symbol-interface",
        14 => "symbol-constant",
        2 | 3 | 4 => "symbol-module",
        13 => "symbol-variable",
        15 => "symbol-text",
        _ => "symbol-property",
    }
}

pub fn symbol_color(c: &Colors, kind: u32) -> Rgba {
    match kind {
        5 | 23 | 10 | 11 => c.git_modified,
        6 | 9 | 12 => c.accent_soft,
        13 | 14 => c.info,
        _ => c.foreground_dim,
    }
}

pub fn completion_icon(c: &Colors, kind: u32) -> (&'static str, Rgba) {
    // LSP CompletionItemKind.
    match kind {
        2 | 3 | 4 => ("symbol-method", c.accent_soft),
        5 | 10 => ("symbol-field", c.info),
        6 => ("symbol-variable", c.info),
        7 | 22 => ("symbol-class", c.git_modified),
        8 => ("symbol-interface", c.info),
        9 => ("symbol-module", c.foreground_dim),
        13 | 20 => ("symbol-enum", c.git_modified),
        14 => ("symbol-keyword", c.foreground),
        15 => ("symbol-snippet", c.foreground),
        21 => ("symbol-constant", c.info),
        _ => ("symbol-text", c.foreground_dim),
    }
}

/// Path of symbols containing a line, for breadcrumbs.
pub fn symbol_path(wb: &mut Workbench, doc_id: u64, line: usize) -> Vec<(u32, String)> {
    if wb.settings.str("breadcrumbs.symbolPath") == "off" {
        return Vec::new();
    }
    let syms = symbols(wb, doc_id);
    let mut out: Vec<(usize, u32, String)> = Vec::new();
    for s in syms {
        if s.line <= line && line <= s.end {
            out.retain(|(d, _, _)| *d < s.depth);
            out.push((s.depth, s.kind, s.name));
        }
    }
    let mut v: Vec<(u32, String)> = out.into_iter().map(|(_, k, n)| (k, n)).collect();
    if wb.settings.str("breadcrumbs.symbolPath") == "last" && v.len() > 1 {
        v = v.split_off(v.len() - 1);
    }
    v
}

pub fn symbol_items(wb: &mut Workbench, doc_id: u64) -> Vec<Item> {
    let c = wb.colors.clone();
    symbols(wb, doc_id)
        .into_iter()
        .map(|s| Item {
            label: format!("{}{}", "  ".repeat(s.depth), s.name),
            description: tr!("Zeile {n}", n = s.line + 1),
            icon: Some((symbol_icon(s.kind), symbol_color(&c, s.kind))),
            cmd: format!("editor.gotoLine|{}", s.line),
            ..Item::default()
        })
        .collect()
}

pub fn workspace_symbols(wb: &mut Workbench, query: &str) {
    let keys: Vec<String> = wb.lsp.servers.keys().cloned().collect();
    for k in keys {
        if wb.lsp.has_cap(&k, "workspaceSymbolProvider") {
            wb.lsp.request(
                &k,
                "workspace/symbol",
                json!({"query": query}),
                Pending::WorkspaceSymbols,
            );
        }
    }
}

pub fn paint_outline(wb: &mut Workbench, p: &mut Painter<'_>, body: Rect) {
    let c = wb.colors.clone();
    let m = wb.m;
    let Some(id) = wb.active_doc_id() else {
        label(
            p,
            Rect::new(body.x + 20.0, body.y + 4.0, body.w, 22.0),
            tr("Kein Editor geöffnet."),
            m.ui_small,
            c.foreground_dim,
        );
        return;
    };
    let syms = symbols(wb, id);
    if syms.is_empty() {
        label(
            p,
            Rect::new(body.x + 20.0, body.y + 4.0, body.w - 30.0, 22.0),
            tr("Keine Symbole gefunden."),
            m.ui_small,
            c.foreground_dim,
        );
        return;
    }
    let cur = wb
        .active_text()
        .map(|(v, d)| d.doc.char_to_line(v.primary_sel().head))
        .unwrap_or(0);
    let rh = m.row_h;
    for (k, s) in syms.iter().enumerate() {
        let y = body.y + k as f32 * rh - wb.explorer.outline_scroll;
        let r = Rect::new(body.x, y, body.w, rh);
        if s.line <= cur
            && cur <= s.end
            && !syms
                .iter()
                .any(|o| o.depth > s.depth && o.line <= cur && cur <= o.end)
        {
            draw::rect(p, r, c.list_inactive);
        } else if r.contains(wb.pointer) {
            draw::rect(p, r, c.list_hover);
        }
        let x = body.x + 18.0 + s.depth as f32 * 12.0;
        draw::icon16(
            p,
            Rect::new(x, y, 16.0, rh),
            symbol_icon(s.kind),
            symbol_color(&c, s.kind),
        );
        line_text(p, x + 20.0, y, rh, r, &s.name, m.ui, c.foreground);
    }
}

pub fn press_outline(wb: &mut Workbench, _cx: &mut Cx<'_>, pos: Point, body: Rect) {
    let Some(id) = wb.active_doc_id() else {
        return;
    };
    let syms = symbols(wb, id);
    let k = ((pos.y - body.y + wb.explorer.outline_scroll) / wb.m.row_h) as usize;
    if let Some(s) = syms.get(k) {
        if let Some((v, d)) = wb.active_text() {
            let p = d.doc.line_start(s.line);
            v.set_sels(vec![Sel::caret(p)], &d.doc);
            v.reveal_center = true;
            v.reveal(&d.doc, 0);
        }
    }
}

// --- document sync ------------------------------------------------------

fn server_for(wb: &mut Workbench, doc_id: u64) -> Vec<String> {
    let Some(d) = wb.docs.get(&doc_id) else {
        return Vec::new();
    };
    let lang = d.doc.lang.clone();
    let Some(path) = d.doc.path.clone() else {
        return Vec::new();
    };
    if !wb.settings.bool("moritzedit.languageServers.enabled") {
        return Vec::new();
    }
    let root = wb
        .folders
        .iter()
        .find(|f| path.starts_with(f))
        .cloned()
        .or_else(|| path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("/"));
    let custom = match wb.settings.get("moritzedit.languageServers").get(&lang) {
        Some(Value::Array(a)) => Some(
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect(),
        ),
        Some(Value::String(s)) => Some(s.split_whitespace().map(str::to_owned).collect()),
        _ => None,
    };
    let Some(b) = wb.bridge.clone() else {
        return Vec::new();
    };
    wb.lsp
        .ensure(&b.tx, &lang, &root, custom)
        .into_iter()
        .collect()
}

pub fn did_open(wb: &mut Workbench, doc_id: u64) {
    for key in server_for(wb, doc_id) {
        let Some(d) = wb.docs.get_mut(&doc_id) else {
            return;
        };
        let Some(p) = d.doc.path.clone() else {
            return;
        };
        d.doc.lsp_pending.clear();
        d.doc.lsp_open = true;
        let params = json!({"textDocument": {"uri": uri(&p), "languageId": d.doc.lang, "version": d.doc.version, "text": d.doc.text()}});
        wb.lsp.notify(&key, "textDocument/didOpen", params);
        if let Some(s) = wb.lsp.servers.get_mut(&key) {
            s.open_docs.push(doc_id);
        }
    }
}

pub fn did_change(wb: &mut Workbench, doc_id: u64) {
    let keys: Vec<String> = wb
        .lsp
        .servers
        .iter()
        .filter(|(_, s)| s.open_docs.contains(&doc_id))
        .map(|(k, _)| k.clone())
        .collect();
    let Some(d) = wb.docs.get_mut(&doc_id) else {
        return;
    };
    let changes = d.doc.take_lsp_changes();
    if keys.is_empty() {
        return;
    }
    let Some(p) = d.doc.path.clone() else {
        return;
    };
    let full = d.doc.text();
    let version = d.doc.version;
    for key in keys {
        let content: Vec<Value> = if wb.lsp.sync_kind(&key) == 2 {
            changes
                .iter()
                .map(|c| json!({"range": {"start": {"line": c.start.0, "character": c.start.1}, "end": {"line": c.end.0, "character": c.end.1}}, "text": c.text}))
                .collect()
        } else {
            vec![json!({"text": full})]
        };
        wb.lsp.notify(&key, "textDocument/didChange", json!({"textDocument": {"uri": uri(&p), "version": version}, "contentChanges": content}));
    }
}

pub fn did_save(wb: &mut Workbench, doc_id: u64) {
    let Some(p) = wb.docs.get(&doc_id).and_then(|d| d.doc.path.clone()) else {
        return;
    };
    let text = wb
        .docs
        .get(&doc_id)
        .map(|d| d.doc.text())
        .unwrap_or_default();
    let keys: Vec<String> = wb
        .lsp
        .servers
        .iter()
        .filter(|(_, s)| s.open_docs.contains(&doc_id))
        .map(|(k, _)| k.clone())
        .collect();
    for k in keys {
        wb.lsp.notify(
            &k,
            "textDocument/didSave",
            json!({"textDocument": {"uri": uri(&p)}, "text": text}),
        );
    }
}

pub fn did_close(wb: &mut Workbench, doc_id: u64) {
    let Some(p) = wb.docs.get(&doc_id).and_then(|d| d.doc.path.clone()) else {
        return;
    };
    let keys: Vec<String> = wb
        .lsp
        .servers
        .iter()
        .filter(|(_, s)| s.open_docs.contains(&doc_id))
        .map(|(k, _)| k.clone())
        .collect();
    for k in keys {
        wb.lsp.notify(
            &k,
            "textDocument/didClose",
            json!({"textDocument": {"uri": uri(&p)}}),
        );
        if let Some(s) = wb.lsp.servers.get_mut(&k) {
            s.open_docs.retain(|x| *x != doc_id);
        }
    }
    wb.debug.symbols.remove(&doc_id);
}

pub fn folder_changed(wb: &mut Workbench) {
    wb.lsp.shutdown_all();
    let ids: Vec<u64> = wb.docs.keys().copied().collect();
    for id in ids {
        did_open(wb, id);
    }
}

pub fn restart(wb: &mut Workbench) {
    wb.lsp.missing.clear();
    folder_changed(wb);
    wb.status_message(tr("Sprachserver werden neu gestartet …").to_owned());
}

pub fn status(wb: &mut Workbench) {
    let mut items = Vec::new();
    for (k, s) in &wb.lsp.servers {
        items.push(Item {
            label: s.name.clone(),
            description: s.langs.join(", "),
            detail: k.clone(),
            icon: Some((
                "check",
                if s.ready {
                    wb.colors.success
                } else {
                    wb.colors.warning
                },
            )),
            cmd: "editor.action.restartLanguageServer".into(),
            ..Item::default()
        });
    }
    quick::pick(
        wb,
        tr("Sprachserver"),
        tr("Auswählen zum Neustarten"),
        items,
    );
}

fn lsp_pos(d: &crate::text::Document, pos: usize) -> Value {
    let (l, c) = d.pos_to_lc(pos);
    json!({"line": l, "character": d.utf16_col(l, c)})
}

fn from_lsp(d: &crate::text::Document, v: &Value) -> usize {
    let l = v.get("line").and_then(Value::as_u64).unwrap_or(0) as usize;
    let c = v.get("character").and_then(Value::as_u64).unwrap_or(0) as usize;
    d.lc_to_pos(l, d.col_from_utf16(l, c))
}

fn doc_params(wb: &Workbench, doc_id: u64) -> Option<(Value, usize, String)> {
    let d = wb.docs.get(&doc_id)?;
    let p = d.doc.path.clone()?;
    let head = wb
        .groups
        .iter()
        .flat_map(|g| g.active_tab())
        .find_map(|t| match &t.content {
            crate::wb::Content::Text(v) if v.doc == doc_id => Some(v.primary_sel().head),
            _ => None,
        })?;
    Some((
        json!({"textDocument": {"uri": uri(&p)}, "position": lsp_pos(&d.doc, head)}),
        head,
        d.doc.lang.clone(),
    ))
}

pub fn trigger_chars(wb: &Workbench, lang: &str) -> Vec<String> {
    wb.lsp
        .for_lang(lang)
        .iter()
        .flat_map(|k| wb.lsp.triggers(k))
        .collect()
}

pub fn sig_trigger_chars(wb: &Workbench, lang: &str) -> Vec<String> {
    wb.lsp
        .for_lang(lang)
        .iter()
        .flat_map(|k| wb.lsp.sig_triggers(k))
        .collect()
}

pub fn request_completion(
    wb: &mut Workbench,
    _cx: &mut Cx<'_>,
    doc_id: u64,
    trigger: Option<char>,
) {
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    let (start, word) = v.word_before(&d.doc);
    let lang = d.doc.lang.clone();
    let keys: Vec<String> = wb
        .lsp
        .for_lang(&lang)
        .into_iter()
        .filter(|k| wb.lsp.has_cap(k, "completionProvider"))
        .collect();
    let words = editor_input::word_items(wb, doc_id, &word);
    let snippets = snippet_items(wb, &lang);
    if keys.is_empty() || doc_params(wb, doc_id).is_none() {
        let mut items = snippets;
        items.extend(words);
        if !items.is_empty() && (!word.is_empty() || trigger.is_some()) {
            editor_input::show_completion(wb, items);
        }
        return;
    }
    let Some((mut params, _, _)) = doc_params(wb, doc_id) else {
        return;
    };
    params["context"] = match trigger {
        Some(c) => json!({"triggerKind": 2, "triggerCharacter": c.to_string()}),
        None => json!({"triggerKind": 1}),
    };
    // Show words right away; the server's list replaces them.
    if !word.is_empty() {
        let mut items = snippets;
        items.extend(words);
        editor_input::show_completion(wb, items);
    }
    for k in keys {
        wb.lsp.request(
            &k,
            "textDocument/completion",
            params.clone(),
            Pending::Completion {
                doc: doc_id,
                word_start: start,
            },
        );
    }
}

pub fn request_signature(wb: &mut Workbench, doc_id: u64) {
    if !wb.settings.bool("editor.parameterHints.enabled") {
        return;
    }
    let Some((params, _, lang)) = doc_params(wb, doc_id) else {
        return;
    };
    for k in wb.lsp.for_lang(&lang) {
        if wb.lsp.has_cap(&k, "signatureHelpProvider") {
            wb.lsp.request(
                &k,
                "textDocument/signatureHelp",
                params.clone(),
                Pending::Signature { doc: doc_id },
            );
        }
    }
}

pub fn request_hover(wb: &mut Workbench, doc_id: u64, pos: usize, at: Point) {
    let Some(d) = wb.docs.get(&doc_id) else {
        return;
    };
    let Some(p) = d.doc.path.clone() else {
        return;
    };
    let lang = d.doc.lang.clone();
    let params = json!({"textDocument": {"uri": uri(&p)}, "position": lsp_pos(&d.doc, pos)});
    wb.debug.hover_at = Some(at);
    for k in wb.lsp.for_lang(&lang) {
        if wb.lsp.has_cap(&k, "hoverProvider") {
            wb.lsp.request(
                &k,
                "textDocument/hover",
                params.clone(),
                Pending::Hover { doc: doc_id, pos },
            );
        }
    }
}

pub fn goto(
    wb: &mut Workbench,
    _cx: &mut Cx<'_>,
    doc_id: u64,
    method: &str,
    aside: bool,
    peek: bool,
) {
    let Some((mut params, _, lang)) = doc_params(wb, doc_id) else {
        return;
    };
    if method == "textDocument/references" {
        params["context"] = json!({"includeDeclaration": true});
    }
    let cap = match method {
        "textDocument/references" => "referencesProvider",
        "textDocument/declaration" => "declarationProvider",
        "textDocument/typeDefinition" => "typeDefinitionProvider",
        "textDocument/implementation" => "implementationProvider",
        _ => "definitionProvider",
    };
    let keys: Vec<String> = wb
        .lsp
        .for_lang(&lang)
        .into_iter()
        .filter(|k| wb.lsp.has_cap(k, cap))
        .collect();
    if keys.is_empty() {
        // Without a server: jump to a matching symbol of the document.
        if let Some((v, d)) = wb.active_text() {
            if let Some((a, b)) = crate::text::edit::word_at(&d.doc, v.primary_sel().head) {
                let w = d.doc.slice(a, b);
                let syms = scan_symbols(&d.doc);
                if let Some(s) = syms.iter().find(|s| s.name == w) {
                    let p = d.doc.line_start(s.line);
                    v.set_sels(vec![Sel::caret(p)], &d.doc);
                    v.reveal_center = true;
                    return;
                }
            }
        }
        wb.status_message(
            tr("Keine Definition gefunden (kein Sprachserver für diese Sprache).").to_owned(),
        );
        return;
    }
    for k in keys {
        wb.lsp.request(
            &k,
            method,
            params.clone(),
            Pending::Locations {
                kind: method.to_owned(),
                aside,
                peek,
            },
        );
    }
}

pub fn can_format(wb: &Workbench, doc_id: u64) -> bool {
    let Some(d) = wb.docs.get(&doc_id) else {
        return false;
    };
    wb.lsp
        .for_lang(&d.doc.lang)
        .iter()
        .any(|k| wb.lsp.has_cap(k, "documentFormattingProvider"))
}

pub fn format(wb: &mut Workbench, doc_id: u64, selection: bool, then_save: bool) {
    let Some(d) = wb.docs.get(&doc_id) else {
        return;
    };
    let Some(p) = d.doc.path.clone() else {
        return;
    };
    let lang = d.doc.lang.clone();
    let version = d.doc.version;
    let tab = d.doc.tab_size;
    let spaces = d.doc.insert_spaces;
    let sel = wb.active_text().map(|(v, d)| {
        (
            lsp_pos(&d.doc, v.primary_sel().start()),
            lsp_pos(&d.doc, v.primary_sel().end()),
        )
    });
    let opts = json!({"tabSize": tab, "insertSpaces": spaces});
    for k in wb.lsp.for_lang(&lang) {
        let (method, cap) = if selection {
            (
                "textDocument/rangeFormatting",
                "documentRangeFormattingProvider",
            )
        } else {
            ("textDocument/formatting", "documentFormattingProvider")
        };
        if !wb.lsp.has_cap(&k, cap) {
            continue;
        }
        let mut params = json!({"textDocument": {"uri": uri(&p)}, "options": opts});
        if selection {
            if let Some((a, b)) = &sel {
                params["range"] = json!({"start": a, "end": b});
            }
        }
        wb.lsp.request(
            &k,
            method,
            params,
            Pending::Format {
                doc: doc_id,
                version,
                then_save,
            },
        );
        return;
    }
    if !then_save {
        wb.status_message(tr("Für diese Sprache ist kein Formatierer installiert.").to_owned());
    }
}

pub fn code_actions(wb: &mut Workbench, doc_id: u64, only: Option<&str>) {
    let Some(d) = wb.docs.get(&doc_id) else {
        return;
    };
    let Some(p) = d.doc.path.clone() else {
        return;
    };
    let lang = d.doc.lang.clone();
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    let s = v.primary_sel();
    let (line, _) = d.doc.pos_to_lc(s.head);
    let range = json!({"start": lsp_pos(&d.doc, s.start()), "end": lsp_pos(&d.doc, s.end())});
    let diags: Vec<Value> = d
        .diags
        .iter()
        .filter(|x| x.start.0 <= line && line <= x.end.0)
        .map(|x| json!({"range": {"start": {"line": x.start.0, "character": x.start.1}, "end": {"line": x.end.0, "character": x.end.1}}, "message": x.message, "severity": x.severity, "source": x.source}))
        .collect();
    let mut ctx = json!({"diagnostics": diags});
    if let Some(o) = only {
        ctx["only"] = json!([o]);
    }
    for k in wb.lsp.for_lang(&lang) {
        if wb.lsp.has_cap(&k, "codeActionProvider") {
            wb.lsp.request(
                &k,
                "textDocument/codeAction",
                json!({"textDocument": {"uri": uri(&p)}, "range": range, "context": ctx}),
                Pending::CodeAction { doc: doc_id },
            );
        }
    }
}

pub fn apply_code_action(wb: &mut Workbench, cx: &mut Cx<'_>, index: usize) {
    let Some((key, action)) = wb.debug.code_actions.get(index).cloned() else {
        return;
    };
    if let Some(edit) = action.get("edit") {
        apply_workspace_edit(wb, cx, edit);
    }
    if let Some(cmd) = action.get("command") {
        let (command, args) = if cmd.is_string() {
            (
                cmd.clone(),
                action.get("arguments").cloned().unwrap_or(Value::Null),
            )
        } else {
            (
                cmd.get("command").cloned().unwrap_or(Value::Null),
                cmd.get("arguments").cloned().unwrap_or(Value::Null),
            )
        };
        wb.lsp.request(
            &key,
            "workspace/executeCommand",
            json!({"command": command, "arguments": args}),
            Pending::Other,
        );
    }
}

/// Apply a WorkspaceEdit of the protocol.
pub fn apply_workspace_edit(wb: &mut Workbench, cx: &mut Cx<'_>, edit: &Value) {
    let mut per_file: Vec<(PathBuf, Vec<Value>)> = Vec::new();
    if let Some(m) = edit.get("changes").and_then(Value::as_object) {
        for (u, edits) in m {
            if let (Some(p), Some(a)) = (path_of(u), edits.as_array()) {
                per_file.push((p, a.clone()));
            }
        }
    }
    if let Some(list) = edit.get("documentChanges").and_then(Value::as_array) {
        for dc in list {
            if let (Some(u), Some(a)) = (
                dc.pointer("/textDocument/uri").and_then(Value::as_str),
                dc.get("edits").and_then(Value::as_array),
            ) {
                if let Some(p) = path_of(u) {
                    per_file.push((p, a.clone()));
                }
            } else if dc.get("kind").and_then(Value::as_str) == Some("rename") {
                if let (Some(a), Some(b)) = (
                    dc.get("oldUri").and_then(Value::as_str).and_then(path_of),
                    dc.get("newUri").and_then(Value::as_str).and_then(path_of),
                ) {
                    if std::fs::rename(&a, &b).is_ok() {
                        crate::wb::files::path_renamed(wb, &a, &b);
                    }
                }
            } else if dc.get("kind").and_then(Value::as_str) == Some("create") {
                if let Some(p) = dc.get("uri").and_then(Value::as_str).and_then(path_of) {
                    let _ = std::fs::write(p, "");
                }
            }
        }
    }
    for (path, edits) in per_file {
        let id = match wb
            .docs
            .iter()
            .find(|(_, d)| d.doc.path.as_ref() == Some(&path))
            .map(|(id, _)| *id)
        {
            Some(id) => id,
            None => {
                crate::wb::files::open_path(wb, cx, &path, false, None);
                match wb.active_doc_id() {
                    Some(id) => id,
                    None => continue,
                }
            }
        };
        apply_text_edits(wb, cx, id, &edits);
    }
}

fn apply_text_edits(wb: &mut Workbench, cx: &mut Cx<'_>, id: u64, edits: &[Value]) {
    let Some(d) = wb.docs.get_mut(&id) else {
        return;
    };
    let mut changes: Vec<Change> = edits
        .iter()
        .filter_map(|e| {
            let r = e.get("range")?;
            let a = from_lsp(&d.doc, r.get("start")?);
            let b = from_lsp(&d.doc, r.get("end")?);
            let t = e.get("newText")?.as_str()?.replace("\r\n", "\n");
            Some(Change::new(a, b, t))
        })
        .collect();
    changes.sort_by_key(|c| (c.start, c.end));
    if changes.is_empty() {
        return;
    }
    let sels: Vec<Sel> = wb
        .groups
        .iter()
        .flat_map(|g| g.tabs.iter())
        .find_map(|t| match &t.content {
            crate::wb::Content::Text(v) if v.doc == id => Some(v.sels.clone()),
            _ => None,
        })
        .unwrap_or_else(|| vec![Sel::caret(0)]);
    let after = crate::text::buffer::map_sels(&changes, &sels);
    if let Some(d) = wb.docs.get_mut(&id) {
        d.doc.apply(changes.clone(), &sels, &after, EditKind::Other);
    }
    for g in &mut wb.groups {
        for t in &mut g.tabs {
            if let crate::wb::Content::Text(v) = &mut t.content {
                if v.doc == id {
                    v.sels = crate::text::buffer::map_sels(&changes, &v.sels);
                    if let Some(d) = wb.docs.get(&id) {
                        v.clamp(&d.doc);
                    }
                }
            }
        }
    }
    editor_input::after_change(wb, cx, id);
}

pub fn next_problem(wb: &mut Workbench, cx: &mut Cx<'_>, forward: bool) {
    let all = crate::wb::panel::all_problems(wb);
    let flat: Vec<(PathBuf, (usize, usize), String)> = all
        .into_iter()
        .flat_map(|(p, ds)| ds.into_iter().map(move |d| (p.clone(), d.start, d.message)))
        .collect();
    if flat.is_empty() {
        wb.status_message(tr("Keine Probleme.").to_owned());
        return;
    }
    let cur = wb.active_path().zip(
        wb.active_text()
            .map(|(v, d)| d.doc.pos_to_lc(v.primary_sel().head)),
    );
    let idx = match cur {
        Some((p, lc)) => {
            if forward {
                flat.iter()
                    .position(|(fp, s, _)| (fp.clone(), *s) > (p.clone(), lc))
                    .unwrap_or(0)
            } else {
                flat.iter()
                    .rposition(|(fp, s, _)| (fp.clone(), *s) < (p.clone(), lc))
                    .unwrap_or(flat.len() - 1)
            }
        }
        None => 0,
    };
    let (p, (l, c), msg) = flat[idx].clone();
    crate::wb::files::open_path(wb, cx, &p, false, Some((l, c)));
    if let Some((v, d)) = wb.active_text() {
        let pos = d.doc.lc_to_pos(l, c);
        let (x, y) = v.pos_to_xy(&d.doc, pos);
        v.hover = Some(HoverInfo {
            text: msg,
            pos,
            anchor: Point::new(x, y),
            at: Instant::now(),
        });
    }
    wb.focus = Focus::Editor;
}

// --- rename -------------------------------------------------------------

pub fn rename_active(wb: &Workbench) -> bool {
    wb.debug.rename.is_some()
}

pub fn start_rename(wb: &mut Workbench) {
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    let Some((a, b)) = crate::text::edit::word_at(&d.doc, v.primary_sel().head) else {
        return;
    };
    let word = d.doc.slice(a, b);
    let (x, y) = v.pos_to_xy(&d.doc, a);
    let mut input = LineInput::new(&word);
    input.select_all();
    wb.debug.rename = Some((input, Point::new(x, y + v.geo.line_h + 2.0), a));
}

pub fn rename_key(wb: &mut Workbench, cx: &mut Cx<'_>, k: &KeyEvent) -> bool {
    let Some((input, _, _)) = wb.debug.rename.as_mut() else {
        return false;
    };
    match input.key(cx, k) {
        Outcome::Submit => {
            let name = input.text.clone();
            apply_rename(wb, name);
        }
        Outcome::Cancel => wb.debug.rename = None,
        _ => {}
    }
    true
}

pub fn apply_rename(wb: &mut Workbench, name: String) {
    let Some((_, _, pos)) = wb.debug.rename.take() else {
        return;
    };
    let Some(id) = wb.active_doc_id() else {
        return;
    };
    let Some(d) = wb.docs.get(&id) else {
        return;
    };
    let lang = d.doc.lang.clone();
    let p = d.doc.path.clone();
    let lp = lsp_pos(&d.doc, pos);
    let keys: Vec<String> = wb
        .lsp
        .for_lang(&lang)
        .into_iter()
        .filter(|k| wb.lsp.has_cap(k, "renameProvider"))
        .collect();
    if let (Some(k), Some(p)) = (keys.first(), p) {
        wb.lsp.request(
            k,
            "textDocument/rename",
            json!({"textDocument": {"uri": uri(&p)}, "position": lp, "newName": name}),
            Pending::Rename,
        );
        return;
    }
    // Without a server: rename every whole-word occurrence in the file.
    if let Some((v, d)) = wb.active_text() {
        if let Some((a, b)) = crate::text::edit::word_at(&d.doc, pos) {
            let old = d.doc.slice(a, b);
            v.set_sels(vec![Sel::new(a, b)], &d.doc);
            v.select_all_occurrences(&d.doc);
            let sels = v.sels.clone();
            let changes: Vec<Change> = sels
                .iter()
                .map(|s| Change::new(s.start(), s.end(), name.clone()))
                .collect();
            let after = crate::text::buffer::map_sels(&changes, &sels);
            let _ = old;
            d.doc.apply(changes, &sels, &after, EditKind::Other);
            v.sels = after;
        }
    }
}

// --- incoming -------------------------------------------------------------

fn markup_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(markup_text).collect::<Vec<_>>().join("\n\n"),
        Value::Object(o) => {
            if let Some(lang) = o.get("language").and_then(Value::as_str) {
                format!(
                    "```{lang}\n{}\n```",
                    o.get("value").and_then(Value::as_str).unwrap_or("")
                )
            } else {
                o.get("value")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned()
            }
        }
        _ => String::new(),
    }
}

fn locations(v: &Value) -> Vec<(PathBuf, (usize, usize))> {
    let list: Vec<Value> = match v {
        Value::Array(a) => a.clone(),
        Value::Object(_) => vec![v.clone()],
        _ => Vec::new(),
    };
    list.iter()
        .filter_map(|l| {
            let u = l.get("uri").or_else(|| l.get("targetUri"))?.as_str()?;
            let r = l.get("range").or_else(|| l.get("targetSelectionRange"))?;
            let line = r.pointer("/start/line")?.as_u64()? as usize;
            let ch = r.pointer("/start/character")?.as_u64()? as usize;
            Some((path_of(u)?, (line, ch)))
        })
        .collect()
}

pub fn on_lsp(wb: &mut Workbench, cx: &mut Cx<'_>, inc: Incoming) {
    if inc.server == "$dap" {
        on_dap(wb, cx, inc.msg);
        return;
    }
    let key = inc.server;
    let msg = inc.msg;
    let method = msg.get("method").and_then(Value::as_str).map(str::to_owned);
    let id = msg.get("id").cloned();
    match (method.as_deref(), id) {
        (Some(m), Some(id)) => on_server_request(
            wb,
            cx,
            &key,
            m,
            id,
            msg.get("params").cloned().unwrap_or(Value::Null),
        ),
        (Some(m), None) => on_notification(
            wb,
            cx,
            &key,
            m,
            msg.get("params").cloned().unwrap_or(Value::Null),
        ),
        (None, Some(id)) => {
            let Some(n) = id.as_i64() else {
                return;
            };
            let Some(what) = wb.lsp.pending.remove(&(key.clone(), n)) else {
                return;
            };
            if let Some(err) = msg.get("error") {
                tracing::debug!("lsp error: {err}");
                if !matches!(
                    what,
                    Pending::Completion { .. }
                        | Pending::Hover { .. }
                        | Pending::Highlights { .. }
                        | Pending::Signature { .. }
                ) {
                    let m = err
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    if !m.is_empty() {
                        wb.status_message(m);
                    }
                }
                return;
            }
            on_response(
                wb,
                cx,
                &key,
                what,
                msg.get("result").cloned().unwrap_or(Value::Null),
            );
        }
        _ => {}
    }
}

fn on_server_request(
    wb: &mut Workbench,
    cx: &mut Cx<'_>,
    key: &str,
    method: &str,
    id: Value,
    params: Value,
) {
    let result = match method {
        "workspace/configuration" => {
            let n = params.get("items").and_then(Value::as_array).map_or(1, Vec::len);
            let items: Vec<Value> = params
                .get("items")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|it| {
                            let section = it.get("section").and_then(Value::as_str).unwrap_or("");
                            let mut out = serde_json::Map::new();
                            for (k, v) in wb.settings.user.iter().chain(wb.settings.workspace.iter()) {
                                if section.is_empty() || k.starts_with(section) {
                                    out.insert(k.trim_start_matches(section).trim_start_matches('.').to_owned(), v.clone());
                                }
                            }
                            Value::Object(out)
                        })
                        .collect()
                })
                .unwrap_or_else(|| vec![Value::Null; n]);
            Value::Array(items)
        }
        "workspace/applyEdit" => {
            if let Some(e) = params.get("edit") {
                apply_workspace_edit(wb, cx, e);
            }
            json!({"applied": true})
        }
        "window/workDoneProgress/create" | "client/registerCapability" | "client/unregisterCapability" => Value::Null,
        "workspace/workspaceFolders" => Value::Array(wb.folders.iter().map(|f| json!({"uri": uri(f), "name": f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()})).collect()),
        "window/showMessageRequest" => {
            let text = params.get("message").and_then(Value::as_str).unwrap_or("").to_owned();
            wb.info(text);
            Value::Null
        }
        "window/showDocument" => {
            if let Some(p) = params.get("uri").and_then(Value::as_str).and_then(path_of) {
                crate::wb::files::open_path(wb, cx, &p, false, None);
            }
            json!({"success": true})
        }
        _ => Value::Null,
    };
    wb.lsp.reply(key, id, result);
}

fn on_notification(wb: &mut Workbench, _cx: &mut Cx<'_>, key: &str, method: &str, params: Value) {
    match method {
        "textDocument/publishDiagnostics" => {
            let Some(path) = params.get("uri").and_then(Value::as_str).and_then(path_of) else {
                return;
            };
            let list: Vec<Diag> = params
                .get("diagnostics")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|d| Diag {
                            start: (
                                d.pointer("/range/start/line")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0) as usize,
                                d.pointer("/range/start/character")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0) as usize,
                            ),
                            end: (
                                d.pointer("/range/end/line")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0) as usize,
                                d.pointer("/range/end/character")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0) as usize,
                            ),
                            severity: d.get("severity").and_then(Value::as_u64).unwrap_or(1) as u8,
                            message: d
                                .get("message")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_owned(),
                            source: d
                                .get("source")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_owned(),
                            code: match d.get("code") {
                                Some(Value::String(s)) => s.clone(),
                                Some(Value::Number(n)) => n.to_string(),
                                _ => String::new(),
                            },
                        })
                        .collect()
                })
                .unwrap_or_default();
            let open = wb
                .docs
                .iter_mut()
                .find(|(_, d)| d.doc.path.as_ref() == Some(&path));
            match open {
                Some((_, d)) => {
                    // UTF-16 columns to char columns.
                    d.diags = list
                        .into_iter()
                        .map(|mut x| {
                            x.start.1 = d.doc.col_from_utf16(x.start.0, x.start.1);
                            x.end.1 = d.doc.col_from_utf16(x.end.0, x.end.1);
                            x
                        })
                        .collect();
                }
                None => {
                    if list.is_empty() {
                        wb.panel.problems.remove(&path);
                    } else {
                        wb.panel.problems.insert(path, list);
                    }
                }
            }
        }
        "window/showMessage" => {
            let kind = params.get("type").and_then(Value::as_u64).unwrap_or(3) as u8;
            let text = params
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if kind <= 2 {
                wb.notify(kind, text);
            } else {
                wb.status_message(text);
            }
        }
        "window/logMessage" => {
            let text = params
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let name = wb
                .lsp
                .servers
                .get(key)
                .map(|s| format!("LSP {}", s.name))
                .unwrap_or_else(|| "LSP".into());
            wb.panel.log(&name, &text);
        }
        "$/progress" => {
            let token = params
                .get("token")
                .map(|t| t.to_string())
                .unwrap_or_default();
            let v = params.get("value").cloned().unwrap_or(Value::Null);
            let kind = v.get("kind").and_then(Value::as_str).unwrap_or("");
            if let Some(s) = wb.lsp.servers.get_mut(key) {
                if kind == "end" {
                    s.progress.remove(&token);
                } else {
                    let title = v
                        .get("title")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .or_else(|| s.progress.get(&token).cloned())
                        .unwrap_or_default();
                    let m = v.get("message").and_then(Value::as_str).unwrap_or("");
                    let pct = v
                        .get("percentage")
                        .and_then(Value::as_u64)
                        .map(|p| format!(" {p}%"))
                        .unwrap_or_default();
                    s.progress.insert(
                        token,
                        format!(
                            "{} {}{}",
                            s.name,
                            if m.is_empty() { &title } else { m },
                            pct
                        ),
                    );
                }
            }
        }
        "$/exited" => {
            let name = wb
                .lsp
                .servers
                .get(key)
                .map(|s| s.name.clone())
                .unwrap_or_default();
            wb.lsp.servers.remove(key);
            wb.panel
                .log("MoritzEdit", &format!("language server {name} exited"));
        }
        _ => {}
    }
}

fn parse_completion(wb: &Workbench, v: &Value, doc_id: u64) -> Vec<CompletionItem> {
    let list = match v {
        Value::Array(a) => a.clone(),
        Value::Object(o) => o
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let d = wb.docs.get(&doc_id);
    list.iter()
        .map(|it| {
            let label = it
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let edit = it.get("textEdit");
            let insert = edit
                .and_then(|e| e.get("newText"))
                .or_else(|| it.get("insertText"))
                .and_then(Value::as_str)
                .unwrap_or(&label)
                .to_owned();
            let replace_from = edit
                .and_then(|e| e.get("range").or_else(|| e.get("insert")))
                .and_then(|r| r.get("start"))
                .and_then(|s| d.map(|d| from_lsp(&d.doc, s)));
            let detail = it
                .get("detail")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let detail = if detail.is_empty() {
                it.pointer("/labelDetails/description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned()
            } else {
                detail
            };
            CompletionItem {
                label: label.clone(),
                detail,
                insert,
                snippet: it.get("insertTextFormat").and_then(Value::as_u64) == Some(2),
                kind: it.get("kind").and_then(Value::as_u64).unwrap_or(1) as u32,
                sort: it
                    .get("sortText")
                    .and_then(Value::as_str)
                    .unwrap_or(&label)
                    .to_owned(),
                filter: it
                    .get("filterText")
                    .and_then(Value::as_str)
                    .unwrap_or(&label)
                    .to_owned(),
                replace_from,
                doc: it.get("documentation").map(markup_text).unwrap_or_default(),
                data: Some(it.clone()),
            }
        })
        .collect()
}

fn on_response(wb: &mut Workbench, cx: &mut Cx<'_>, key: &str, what: Pending, result: Value) {
    match what {
        Pending::Initialize => {
            let caps = result.get("capabilities").cloned().unwrap_or(Value::Null);
            wb.lsp.initialized(key, caps);
        }
        Pending::Completion { doc, word_start } => {
            let mut items = parse_completion(wb, &result, doc);
            let Some((v, d)) = wb.active_text() else {
                return;
            };
            if v.doc != doc {
                return;
            }
            let (start, word) = v.word_before(&d.doc);
            if start != word_start && !word.is_empty() {
                // The word moved on; still useful.
            }
            let lang = d.doc.lang.clone();
            items.extend(snippet_items(wb, &lang));
            if items.is_empty() {
                return;
            }
            editor_input::show_completion(wb, items);
        }
        Pending::Hover { doc, pos } => {
            let text = result.get("contents").map(markup_text).unwrap_or_default();
            if text.trim().is_empty() {
                return;
            }
            let at = wb.debug.hover_at.unwrap_or(Point::new(0.0, 0.0));
            let Some((v, _)) = wb.active_text() else {
                return;
            };
            if v.doc != doc {
                return;
            }
            let prev = v.hover.take().filter(|h| h.pos == pos).map(|h| h.text);
            let text = match prev {
                Some(p) if !p.is_empty() => format!("{p}\n\n---\n\n{text}"),
                _ => text,
            };
            v.hover = Some(HoverInfo {
                text,
                pos,
                anchor: at,
                at: Instant::now(),
            });
        }
        Pending::Signature { doc } => {
            let Some(sigs) = result.get("signatures").and_then(Value::as_array) else {
                if let Some((v, _)) = wb.active_text() {
                    v.signature = None;
                }
                return;
            };
            let active = result
                .get("activeSignature")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;
            let Some(sig) = sigs.get(active).or(sigs.first()) else {
                return;
            };
            let label = sig
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let ap = sig
                .get("activeParameter")
                .or_else(|| result.get("activeParameter"))
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;
            let range = sig
                .get("parameters")
                .and_then(Value::as_array)
                .and_then(|ps| ps.get(ap))
                .and_then(|p| match p.get("label") {
                    Some(Value::Array(a)) => {
                        Some((a.first()?.as_u64()? as usize, a.get(1)?.as_u64()? as usize))
                    }
                    Some(Value::String(s)) => label.find(s.as_str()).map(|i| {
                        let a = label[..i].chars().count();
                        (a, a + s.chars().count())
                    }),
                    _ => None,
                });
            let doc_text = sig
                .get("documentation")
                .map(markup_text)
                .unwrap_or_default();
            if let Some((v, _)) = wb.active_text() {
                if v.doc == doc {
                    v.signature = Some(SignatureInfo {
                        label,
                        active_param: range,
                        doc: doc_text,
                    });
                }
            }
        }
        Pending::Locations { kind, aside, peek } => {
            let locs = locations(&result);
            if locs.is_empty() {
                wb.status_message(tr("Keine Ergebnisse.").to_owned());
                return;
            }
            if locs.len() == 1 && kind != "textDocument/references" {
                let (p, (l, ch)) = locs[0].clone();
                if aside {
                    crate::wb::files::split(wb, cx, true);
                }
                let _ = peek;
                crate::wb::files::open_path(wb, cx, &p, false, None);
                if let Some((v, d)) = wb.active_text() {
                    let c = d.doc.col_from_utf16(l, ch);
                    let pos = d.doc.lc_to_pos(l, c);
                    v.set_sels(vec![Sel::caret(pos)], &d.doc);
                    v.reveal_center = true;
                }
                wb.focus = Focus::Editor;
                return;
            }
            let items = locs
                .into_iter()
                .map(|(p, (l, ch))| {
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let line_text = std::fs::read_to_string(&p)
                        .ok()
                        .and_then(|t| t.lines().nth(l).map(|s| s.trim().to_owned()))
                        .unwrap_or_default();
                    Item {
                        icon: Some(crate::icons::file_icon(&name)),
                        label: line_text,
                        description: format!("{name}:{}", l + 1),
                        cmd: format!("location.open|{}:{}:{}", p.display(), l + 1, ch + 1),
                        ..Item::default()
                    }
                })
                .collect();
            let title = if kind == "textDocument/references" {
                tr("Verweise")
            } else {
                tr("Definitionen")
            };
            quick::pick(wb, title, "", items);
        }
        Pending::Rename => {
            if !result.is_null() {
                apply_workspace_edit(wb, cx, &result);
            }
        }
        Pending::Format {
            doc,
            version,
            then_save,
        } => {
            let cur = wb.docs.get(&doc).map(|d| d.doc.version);
            if cur == Some(version) {
                if let Some(edits) = result.as_array() {
                    apply_text_edits(wb, cx, doc, edits);
                }
            }
            if then_save {
                if let Some(p) = wb.docs.get(&doc).and_then(|d| d.doc.path.clone()) {
                    crate::wb::files::write_doc(wb, cx, doc, &p);
                }
            }
        }
        Pending::CodeAction { .. } => {
            let list = result.as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                wb.status_message(tr("Keine Codeaktionen verfügbar.").to_owned());
                return;
            }
            wb.debug.code_actions = list.iter().map(|a| (key.to_owned(), a.clone())).collect();
            let items = list
                .iter()
                .enumerate()
                .map(|(i, a)| Item {
                    label: a
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    description: a
                        .get("kind")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    icon: Some(("lightbulb", wb.colors.warning)),
                    cmd: format!("codeAction.apply|{i}"),
                    checked: a
                        .get("isPreferred")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    ..Item::default()
                })
                .collect();
            quick::pick(wb, tr("Codeaktionen"), "", items);
        }
        Pending::Symbols { doc, .. } => {
            let mut out = Vec::new();
            fn walk(v: &Value, depth: usize, out: &mut Vec<Symbol>) {
                let Some(a) = v.as_array() else {
                    return;
                };
                for s in a {
                    let range = s
                        .get("selectionRange")
                        .or_else(|| s.get("range"))
                        .or_else(|| s.pointer("/location/range"));
                    let full = s.get("range").or_else(|| s.pointer("/location/range"));
                    let line = range
                        .and_then(|r| r.pointer("/start/line"))
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as usize;
                    let end = full
                        .and_then(|r| r.pointer("/end/line"))
                        .and_then(Value::as_u64)
                        .unwrap_or(line as u64) as usize;
                    out.push(Symbol {
                        kind: s.get("kind").and_then(Value::as_u64).unwrap_or(13) as u32,
                        name: s
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned(),
                        line,
                        end,
                        depth,
                    });
                    if let Some(ch) = s.get("children") {
                        walk(ch, depth + 1, out);
                    }
                }
            }
            walk(&result, 0, &mut out);
            if !wb.settings.bool("outline.showVariables") {
                out.retain(|s| s.kind != 13 && s.kind != 14);
            }
            if let Some(v) = wb.docs.get(&doc).map(|d| d.doc.version) {
                wb.debug.symbols.insert(doc, (v, out));
            }
        }
        Pending::WorkspaceSymbols => {
            let list = result.as_array().cloned().unwrap_or_default();
            let c = wb.colors.clone();
            let items: Vec<Item> = list
                .iter()
                .filter_map(|s| {
                    let name = s.get("name")?.as_str()?.to_owned();
                    let u = s.pointer("/location/uri")?.as_str()?;
                    let p = path_of(u)?;
                    let l = s
                        .pointer("/location/range/start/line")
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as usize;
                    let kind = s.get("kind").and_then(Value::as_u64).unwrap_or(13) as u32;
                    Some(Item {
                        icon: Some((symbol_icon(kind), symbol_color(&c, kind))),
                        label: name,
                        description: p
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        cmd: format!("location.open|{}:{}:1", p.display(), l + 1),
                        ..Item::default()
                    })
                })
                .collect();
            if let Some(q) = wb.quick.as_mut() {
                if q.input.text.starts_with('#') {
                    q.all = items;
                    quick::refresh(wb);
                }
            }
        }
        Pending::Highlights { .. } | Pending::Resolve { .. } | Pending::Other => {}
    }
}

// --- snippets -------------------------------------------------------------

/// User snippets for a language plus a few built in ones.
fn snippets(wb: &Workbench, lang: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let dir = wb.paths.snippets();
    for name in [format!("{lang}.json"), "global.code-snippets".to_owned()] {
        if let Ok(text) = std::fs::read_to_string(dir.join(&name)) {
            if let Ok(Value::Object(m)) = crate::settings::parse_jsonc(&text) {
                for (title, s) in m {
                    let scope_ok = s
                        .get("scope")
                        .and_then(Value::as_str)
                        .is_none_or(|sc| sc.split(',').any(|x| x.trim() == lang));
                    if !scope_ok {
                        continue;
                    }
                    let prefixes: Vec<String> = match s.get("prefix") {
                        Some(Value::String(p)) => vec![p.clone()],
                        Some(Value::Array(a)) => a
                            .iter()
                            .filter_map(|x| x.as_str().map(str::to_owned))
                            .collect(),
                        _ => vec![title.clone()],
                    };
                    let body = match s.get("body") {
                        Some(Value::String(b)) => b.clone(),
                        Some(Value::Array(a)) => a
                            .iter()
                            .filter_map(|x| x.as_str())
                            .collect::<Vec<_>>()
                            .join("\n"),
                        _ => continue,
                    };
                    for p in prefixes {
                        out.push((p, body.clone(), title.clone()));
                    }
                }
            }
        }
    }
    let builtin: &[(&str, &str)] = match lang {
        "python" => &[
            ("def", "def ${1:name}(${2:args}):\n\t${0:pass}"),
            ("class", "class ${1:Name}:\n\tdef __init__(self${2:, args}):\n\t\t${0:pass}"),
            ("if", "if ${1:condition}:\n\t${0:pass}"),
            ("for", "for ${1:item} in ${2:items}:\n\t${0:pass}"),
            ("while", "while ${1:condition}:\n\t${0:pass}"),
            ("try", "try:\n\t${1:pass}\nexcept ${2:Exception} as ${3:e}:\n\t${0:raise}"),
            ("with", "with ${1:open(path)} as ${2:f}:\n\t${0:pass}"),
            ("ifmain", "if __name__ == \"__main__\":\n\t${0:main()}"),
            ("lambda", "lambda ${1:x}: ${0:x}"),
        ],
        "rust" => &[
            ("fn", "fn ${1:name}(${2}) ${3:-> ${4:()} }{\n\t$0\n}"),
            ("struct", "struct ${1:Name} {\n\t$0\n}"),
            ("enum", "enum ${1:Name} {\n\t$0\n}"),
            ("impl", "impl ${1:Type} {\n\t$0\n}"),
            ("match", "match ${1:value} {\n\t${2:_} => $0,\n}"),
            ("for", "for ${1:item} in ${2:iter} {\n\t$0\n}"),
            ("test", "#[test]\nfn ${1:name}() {\n\t$0\n}"),
            ("main", "fn main() {\n\t$0\n}"),
        ],
        "javascript" | "typescript" | "javascriptreact" | "typescriptreact" => &[
            ("fn", "function ${1:name}(${2}) {\n\t$0\n}"),
            ("af", "(${1}) => {\n\t$0\n}"),
            ("log", "console.log($0);"),
            ("for", "for (let ${1:i} = 0; $1 < ${2:n}; $1++) {\n\t$0\n}"),
            ("forof", "for (const ${1:item} of ${2:items}) {\n\t$0\n}"),
            ("if", "if (${1:condition}) {\n\t$0\n}"),
            ("class", "class ${1:Name} {\n\tconstructor(${2}) {\n\t\t$0\n\t}\n}"),
            ("imp", "import ${1:x} from '${2:module}';"),
        ],
        "c" | "cpp" => &[
            ("main", "int main(int argc, char *argv[]) {\n\t$0\n\treturn 0;\n}"),
            ("for", "for (int ${1:i} = 0; $1 < ${2:n}; $1++) {\n\t$0\n}"),
            ("if", "if (${1:condition}) {\n\t$0\n}"),
            ("inc", "#include <${1:stdio.h}>"),
            ("struct", "struct ${1:name} {\n\t$0\n};"),
        ],
        "go" => &[("func", "func ${1:name}(${2}) ${3}{\n\t$0\n}"), ("iferr", "if err != nil {\n\treturn ${1:err}\n}"), ("for", "for ${1:i} := 0; $1 < ${2:n}; $1++ {\n\t$0\n}")],
        "shellscript" => &[("if", "if [ ${1:condition} ]; then\n\t$0\nfi"), ("for", "for ${1:x} in ${2:list}; do\n\t$0\ndone"), ("shebang", "#!/usr/bin/env bash\nset -euo pipefail\n$0")],
        "html" => &[("html5", "<!DOCTYPE html>\n<html lang=\"${1:de}\">\n<head>\n\t<meta charset=\"UTF-8\">\n\t<meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n\t<title>${2:Dokument}</title>\n</head>\n<body>\n\t$0\n</body>\n</html>")],
        "markdown" => &[("link", "[${1:Text}](${2:url})"), ("code", "```${1:sprache}\n$0\n```"), ("table", "| ${1:A} | ${2:B} |\n| --- | --- |\n| $0 |  |")],
        _ => &[],
    };
    for (p, b) in builtin {
        out.push(((*p).to_owned(), (*b).to_owned(), (*p).to_owned()));
    }
    out
}

fn snippet_items(wb: &Workbench, lang: &str) -> Vec<CompletionItem> {
    if wb.settings.str("editor.snippetSuggestions") == "none" {
        return Vec::new();
    }
    snippets(wb, lang)
        .into_iter()
        .map(|(prefix, body, title)| CompletionItem {
            label: prefix.clone(),
            detail: title,
            insert: body.clone(),
            snippet: true,
            kind: 15,
            sort: format!("~{prefix}"),
            filter: prefix,
            replace_from: None,
            doc: body,
            data: None,
        })
        .collect()
}

pub fn snippet_picker(wb: &mut Workbench) {
    let lang = wb
        .active_text()
        .map(|(_, d)| d.doc.lang.clone())
        .unwrap_or_default();
    let items = snippets(wb, &lang)
        .into_iter()
        .map(|(p, body, title)| Item {
            label: p,
            description: title,
            icon: Some(("symbol-snippet", wb.colors.foreground_dim)),
            cmd: format!("snippet.insert|{body}"),
            ..Item::default()
        })
        .collect();
    quick::pick(wb, tr("Snippet einfügen"), "", items);
}

/// A small Emmet: `ul>li*3`, `div.klasse#id`, `a`.
pub fn emmet(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    let head = v.primary_sel().head;
    let line = d.doc.char_to_line(head);
    let ls = d.doc.line_start(line);
    let before = d.doc.slice(ls, head);
    let abbr: String = before
        .chars()
        .rev()
        .take_while(|c| !c.is_whitespace())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if abbr.is_empty() {
        return;
    }
    fn expand(abbr: &str, n: &mut u32) -> String {
        let (head, rest) = match abbr.split_once('>') {
            Some((h, r)) => (h, Some(r)),
            None => (abbr, None),
        };
        let (elem, times) = match head.split_once('*') {
            Some((e, t)) => (e, t.parse::<usize>().unwrap_or(1)),
            None => (head, 1),
        };
        let mut tag = String::new();
        let mut classes = Vec::new();
        let mut id = String::new();
        let mut cur = String::new();
        let mut mode = 't';
        for ch in elem.chars().chain(std::iter::once('\0')) {
            if ch == '.' || ch == '#' || ch == '\0' {
                match mode {
                    't' => tag = cur.clone(),
                    '.' => classes.push(cur.clone()),
                    _ => id = cur.clone(),
                }
                cur.clear();
                mode = ch;
            } else {
                cur.push(ch);
            }
        }
        if tag.is_empty() {
            tag = "div".into();
        }
        let mut attrs = String::new();
        if !id.is_empty() {
            attrs.push_str(&format!(" id=\"{id}\""));
        }
        if !classes.is_empty() {
            attrs.push_str(&format!(" class=\"{}\"", classes.join(" ")));
        }
        let void = ["br", "img", "input", "hr", "meta", "link"].contains(&tag.as_str());
        let mut out = String::new();
        for i in 0..times {
            if i > 0 {
                out.push('\n');
            }
            if void {
                out.push_str(&format!("<{tag}{attrs}>"));
                continue;
            }
            let inner = match rest {
                Some(r) => format!("\n\t{}\n", expand(r, n).replace('\n', "\n\t")),
                None => {
                    *n += 1;
                    format!("${n}")
                }
            };
            out.push_str(&format!("<{tag}{attrs}>{inner}</{tag}>"));
        }
        out
    }
    let mut n = 0;
    let body = expand(&abbr, &mut n);
    let delta = abbr.chars().count();
    editor_input::insert_snippet(wb, cx, &format!("{body}$0"), delta);
}

// --- tasks -----------------------------------------------------------------

fn all_tasks(wb: &Workbench) -> Vec<Task> {
    let Some(folder) = wb.folder() else {
        return wb
            .active_path()
            .and_then(|p| {
                tasks::run_command_for(&p, &wb.settings.str("python.defaultInterpreterPath")).map(
                    |c| Task {
                        label: tr("Aktive Datei ausführen").to_owned(),
                        command: c,
                        cwd: p.parent().map(Path::to_path_buf),
                        group: String::new(),
                        is_default: false,
                        source: "MoritzEdit".into(),
                        env: Vec::new(),
                    },
                )
            })
            .into_iter()
            .collect();
    };
    let file = wb.active_path();
    let mut v = tasks::from_json(folder, file.as_deref());
    if wb.settings.str("task.autoDetect") != "off" {
        v.extend(tasks::detect(
            folder,
            file.as_deref(),
            &wb.settings.str("python.defaultInterpreterPath"),
        ));
    }
    v
}

pub fn task_picker(wb: &mut Workbench, group: Option<&str>) {
    let list = all_tasks(wb);
    if let Some(g) = group {
        if let Some(t) = list.iter().find(|t| t.group == g && t.is_default).cloned() {
            wb.debug.pending_task = Some(t.label);
            return;
        }
    }
    let shown: Vec<&Task> = list
        .iter()
        .filter(|t| group.is_none_or(|g| t.group == g))
        .collect();
    let shown = if shown.is_empty() {
        list.iter().collect()
    } else {
        shown
    };
    if shown.is_empty() {
        wb.info(tr(
            "Keine Aufgaben gefunden. „Aufgaben konfigurieren …“ legt eine tasks.json an.",
        ));
        return;
    }
    let items = shown
        .into_iter()
        .map(|t| Item {
            label: t.label.clone(),
            description: t.source.clone(),
            detail: t.command.clone(),
            icon: Some(("play", wb.colors.success)),
            cmd: format!("task.run|{}", t.label),
            ..Item::default()
        })
        .collect();
    quick::pick(wb, tr("Auszuführende Aufgabe auswählen"), "", items);
}

pub fn run_task_by_label(wb: &mut Workbench, cx: &mut Cx<'_>, label: String) {
    if let Some(t) = all_tasks(wb).into_iter().find(|t| t.label == label) {
        run_task(wb, cx, t);
    }
}

pub fn run_task(wb: &mut Workbench, _cx: &mut Cx<'_>, t: Task) {
    wb.tasks.last = Some(t.clone());
    wb.panel.log("Tasks", &format!("> {}", t.command));
    crate::wb::panel::new_terminal(
        wb,
        t.cwd.clone(),
        Some(&t.command),
        Some(t.label.clone()),
        &t.env,
    );
}

pub fn task_finished(wb: &mut Workbench, id: u64, code: i32) {
    let label = wb
        .panel
        .terminals
        .iter()
        .find(|t| t.id == id)
        .and_then(|t| t.task.clone())
        .unwrap_or_default();
    // Problems from compiler output (file:line:col: message).
    let text = wb
        .panel
        .terminals
        .iter()
        .find(|t| t.id == id)
        .and_then(|t| t.session.as_ref())
        .map(|s| s.terminal().all_text())
        .unwrap_or_default();
    collect_problems(wb, &text);
    if code == 0 {
        wb.status_message(tr!("Aufgabe „{t}“ beendet.", t = label));
    } else {
        wb.notify(
            2,
            tr!("Aufgabe „{t}“ endete mit Code {c}.", t = label, c = code),
        );
    }
}

/// `path:line:col: error: message` and rustc's `--> path:line:col`.
fn collect_problems(wb: &mut Workbench, text: &str) {
    let Ok(re) = regex::Regex::new(
        r"(?m)^\s*(?:-->\s*)?([^\s:]+\.[A-Za-z0-9]+):(\d+):(\d+):?\s*(?:(error|warning|note|Error|Warning)[^:]*:\s*)?(.*)$",
    ) else {
        return;
    };
    let mut found: HashMap<PathBuf, Vec<Diag>> = HashMap::new();
    for cap in re.captures_iter(text) {
        let p = PathBuf::from(&cap[1]);
        let p = if p.is_absolute() {
            p
        } else {
            wb.folder().map(|f| f.join(&p)).unwrap_or(p)
        };
        if !p.is_file() {
            continue;
        }
        let line = cap[2].parse::<usize>().unwrap_or(1).saturating_sub(1);
        let col = cap[3].parse::<usize>().unwrap_or(1).saturating_sub(1);
        let sev = match cap.get(4).map(|m| m.as_str().to_lowercase()) {
            Some(s) if s == "warning" => 2,
            Some(s) if s == "note" => 3,
            _ => 1,
        };
        let msg = cap.get(5).map_or("", |m| m.as_str()).trim().to_owned();
        found.entry(p).or_default().push(Diag {
            start: (line, col),
            end: (line, col + 1),
            severity: sev,
            message: msg,
            source: "task".into(),
            code: String::new(),
        });
    }
    for (p, ds) in found {
        wb.panel.problems.insert(p, ds);
    }
}

pub fn run_active_file(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let Some(id) = wb.active_doc_id() else {
        return;
    };
    if wb.docs.get(&id).is_some_and(|d| d.doc.is_dirty()) {
        crate::wb::files::save_doc(wb, cx, id, false);
    }
    let Some(p) = wb.active_path() else {
        wb.info(tr("Die Datei muss zuerst gespeichert werden."));
        return;
    };
    let py = wb.settings.str("python.defaultInterpreterPath");
    match tasks::run_command_for(&p, &py) {
        Some(cmd) => {
            let cwd = p.parent().map(Path::to_path_buf);
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let t = Task { label: name, command: cmd, cwd, group: String::new(), is_default: false, source: "MoritzEdit".into(), env: Vec::new() };
            run_task(wb, cx, t);
        }
        None => wb.info(tr("Für diesen Dateityp ist kein Ausführen bekannt. Eine Aufgabe in tasks.json kann es festlegen.")),
    }
}

pub fn open_tasks_json(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let Some(f) = wb.folder().map(Path::to_path_buf) else {
        wb.info(tr("Aufgaben brauchen einen geöffneten Ordner."));
        return;
    };
    let p = f.join(".vscode/tasks.json");
    if !p.exists() {
        let _ = std::fs::create_dir_all(f.join(".vscode"));
        let _ = std::fs::write(
            &p,
            "{\n  \"version\": \"2.0.0\",\n  \"tasks\": [\n    {\n      \"label\": \"build\",\n      \"type\": \"shell\",\n      \"command\": \"make\",\n      \"group\": { \"kind\": \"build\", \"isDefault\": true }\n    }\n  ]\n}\n",
        );
    }
    crate::wb::files::open_path(wb, cx, &p, false, None);
}

// --- debugging (DAP) ------------------------------------------------------

pub struct Dap {
    out: mpsc::Sender<Vec<u8>>,
    child: Child,
    seq: i64,
    pub pending: HashMap<i64, String>,
    pub config: Value,
}

impl Dap {
    fn send(&mut self, command: &str, args: Value) -> i64 {
        self.seq += 1;
        let msg =
            json!({"seq": self.seq, "type": "request", "command": command, "arguments": args});
        let body = msg.to_string();
        let mut data = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
        data.extend_from_slice(body.as_bytes());
        let _ = self.out.send(data);
        self.pending.insert(self.seq, command.to_owned());
        self.seq
    }
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub id: i64,
    pub name: String,
    pub path: Option<PathBuf>,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct Var {
    pub depth: usize,
    pub name: String,
    pub value: String,
    pub reference: i64,
    pub expanded: bool,
}

#[derive(Default)]
pub struct DebugView {
    pub session: Option<Dap>,
    pub stopped: Option<(PathBuf, usize)>,
    pub thread: i64,
    pub frames: Vec<Frame>,
    pub vars: Vec<Var>,
    pub watch: Vec<(String, String)>,
    pub scroll: f32,
    pub status: String,
    pub symbols: HashMap<u64, (i64, Vec<Symbol>)>,
    pub code_actions: Vec<(String, Value)>,
    pub rename: Option<(LineInput, Point, usize)>,
    pub hover_at: Option<Point>,
    pub pending_task: Option<String>,
    pub selected_frame: usize,
    pub var_parent: HashMap<i64, usize>,
}

impl DebugView {
    pub fn session_active(&self) -> bool {
        self.session.is_some()
    }

    pub fn status_text(&self) -> String {
        if self.status.is_empty() {
            tr("Läuft").to_owned()
        } else {
            self.status.clone()
        }
    }

    pub fn stopped_line_for(&self, p: Option<&Path>) -> Option<usize> {
        let (sp, l) = self.stopped.as_ref()?;
        (Some(sp.as_path()) == p).then_some(*l)
    }
}

fn which(p: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|ps| std::env::split_paths(&ps).any(|d| d.join(p).is_file()))
}

/// Find a launch configuration: launch.json, else one for the file.
fn launch_config(wb: &Workbench) -> Option<Value> {
    if let Some(f) = wb.folder() {
        if let Ok(text) = std::fs::read_to_string(f.join(".vscode/launch.json")) {
            if let Ok(v) = crate::settings::parse_jsonc(&text) {
                if let Some(c) = v
                    .get("configurations")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                {
                    return Some(c.clone());
                }
            }
        }
    }
    let p = wb.active_path()?;
    let ext = p.extension()?.to_string_lossy().to_lowercase();
    let typ = match ext.as_str() {
        "py" => "debugpy",
        "c" | "cpp" | "cc" | "rs" | "zig" => "lldb",
        _ => return None,
    };
    Some(
        json!({"type": typ, "request": "launch", "name": "auto", "program": "${file}", "cwd": "${fileDirname}"}),
    )
}

fn adapter_for(typ: &str, python: &str) -> Option<(String, Vec<String>)> {
    match typ {
        "python" | "debugpy" => Some((
            python.to_owned(),
            vec!["-m".into(), "debugpy.adapter".into()],
        )),
        "lldb" | "lldb-dap" | "cppdbg" | "codelldb" | "rust" => {
            for p in ["lldb-dap", "lldb-vscode", "lldb-dap-19", "lldb-dap-18"] {
                if which(p) {
                    return Some((p.to_owned(), Vec::new()));
                }
            }
            which("gdb").then(|| ("gdb".to_owned(), vec!["-i".into(), "dap".into()]))
        }
        "gdb" => Some(("gdb".to_owned(), vec!["-i".into(), "dap".into()])),
        "node" | "pwa-node" => None,
        _ => None,
    }
}

pub fn open_launch_json(wb: &mut Workbench, cx: &mut Cx<'_>) {
    let Some(f) = wb.folder().map(Path::to_path_buf) else {
        wb.info(tr("Startkonfigurationen brauchen einen geöffneten Ordner."));
        return;
    };
    let p = f.join(".vscode/launch.json");
    if !p.exists() {
        let _ = std::fs::create_dir_all(f.join(".vscode"));
        let _ = std::fs::write(
            &p,
            "{\n  \"version\": \"0.2.0\",\n  \"configurations\": [\n    {\n      \"name\": \"Python: aktuelle Datei\",\n      \"type\": \"debugpy\",\n      \"request\": \"launch\",\n      \"program\": \"${file}\",\n      \"console\": \"integratedTerminal\"\n    },\n    {\n      \"name\": \"Programm (lldb)\",\n      \"type\": \"lldb\",\n      \"request\": \"launch\",\n      \"program\": \"${workspaceFolder}/target/debug/${workspaceFolderBasename}\",\n      \"args\": [],\n      \"cwd\": \"${workspaceFolder}\"\n    }\n  ]\n}\n",
        );
    }
    crate::wb::files::open_path(wb, cx, &p, false, None);
}

pub fn start_debug(wb: &mut Workbench, cx: &mut Cx<'_>, no_debug: bool, _a: Option<String>) {
    if wb.debug.session.is_some() {
        debug_step(wb, "workbench.action.debug.continue");
        return;
    }
    let cfg = launch_config(wb);
    if no_debug || cfg.is_none() {
        // Without a debugger: run the file like VS Code's Run Without
        // Debugging does for simple programs.
        run_active_file(wb, cx);
        return;
    }
    let Some(mut cfg) = cfg else {
        return;
    };
    let folder = wb.folder().map(Path::to_path_buf);
    let file = wb.active_path();
    // Substitute variables in every string.
    fn subst(v: &mut Value, f: Option<&Path>, file: Option<&Path>) {
        match v {
            Value::String(s) => *s = tasks::substitute(s, f, file),
            Value::Array(a) => a.iter_mut().for_each(|x| subst(x, f, file)),
            Value::Object(o) => o.values_mut().for_each(|x| subst(x, f, file)),
            _ => {}
        }
    }
    subst(&mut cfg, folder.as_deref(), file.as_deref());
    if let Some(id) = wb.active_doc_id() {
        if wb.docs.get(&id).is_some_and(|d| d.doc.is_dirty()) {
            crate::wb::files::save_doc(wb, cx, id, false);
        }
    }
    let typ = cfg
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let python = wb.settings.str("python.defaultInterpreterPath");
    let Some((prog, args)) = adapter_for(&typ, &python) else {
        wb.error(tr!(
            "Für „{t}“ ist kein Debug-Adapter installiert (debugpy, lldb-dap oder gdb 14+).",
            t = typ
        ));
        return;
    };
    let mut child = match Command::new(&prog)
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            wb.error(tr!(
                "Der Debug-Adapter „{p}“ konnte nicht gestartet werden: {e}",
                p = prog,
                e = e
            ));
            return;
        }
    };
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return;
    };
    let Some(b) = wb.bridge.clone() else {
        return;
    };
    let (otx, orx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        for d in orx {
            if stdin.write_all(&d).is_err() || stdin.flush().is_err() {
                break;
            }
        }
    });
    let tx = b.tx.clone();
    std::thread::spawn(move || {
        let mut r = BufReader::new(stdout);
        while let Some(msg) = crate::services::lsp::read_message(&mut r) {
            if !tx.send(Msg::Lsp(Incoming {
                server: "$dap".into(),
                msg,
            })) {
                break;
            }
        }
        tx.send(Msg::Lsp(Incoming {
            server: "$dap".into(),
            msg: json!({"type": "event", "event": "$exited"}),
        }));
    });
    let tx2 = b.tx.clone();
    std::thread::spawn(move || {
        use std::io::BufRead;
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            tx2.send(Msg::Output {
                channel: "Debug".into(),
                text: line,
            });
        }
    });
    let mut dap = Dap {
        out: otx,
        child,
        seq: 0,
        pending: HashMap::new(),
        config: cfg,
    };
    dap.send(
        "initialize",
        json!({"clientID": "moritzedit-neo", "clientName": "MoritzEdit Neo", "adapterID": typ, "pathFormat": "path", "linesStartAt1": true, "columnsStartAt1": true, "supportsVariableType": true, "supportsRunInTerminalRequest": false, "locale": orbit_i18n::language().code()}),
    );
    wb.debug.session = Some(dap);
    wb.debug.status = tr("Startet …").to_owned();
    wb.panel.console.clear();
    wb.view = crate::wb::View::Debug;
    wb.sidebar_visible = true;
    wb.panel.visible = true;
    wb.panel.tab = crate::wb::panel::PanelTab::DebugConsole;
}

pub fn stop_debug(wb: &mut Workbench) {
    if let Some(mut d) = wb.debug.session.take() {
        d.send("disconnect", json!({"terminateDebuggee": true}));
        let _ = d.child.kill();
        let _ = d.child.wait();
    }
    wb.debug.stopped = None;
    wb.debug.frames.clear();
    wb.debug.vars.clear();
    wb.debug.status.clear();
    for g in &mut wb.groups {
        for t in &mut g.tabs {
            if let crate::wb::Content::Text(v) = &mut t.content {
                v.inline_values.clear();
            }
        }
    }
}

pub fn debug_step(wb: &mut Workbench, cmd: &str) {
    let thread = wb.debug.thread;
    let Some(d) = wb.debug.session.as_mut() else {
        return;
    };
    let c = match cmd {
        "workbench.action.debug.continue" => "continue",
        "workbench.action.debug.pause" => "pause",
        "workbench.action.debug.stepOver" => "next",
        "workbench.action.debug.stepInto" => "stepIn",
        "workbench.action.debug.stepOut" => "stepOut",
        _ => return,
    };
    d.send(c, json!({"threadId": thread}));
    if c != "pause" {
        wb.debug.stopped = None;
        wb.debug.status = tr("Läuft").to_owned();
    }
}

pub fn run_to_cursor(wb: &mut Workbench) {
    let Some((v, d)) = wb.active_text() else {
        return;
    };
    let line = d.doc.char_to_line(v.primary_sel().head);
    let Some(p) = d.doc.path.clone() else {
        return;
    };
    let was = wb
        .breakpoints
        .get(&p)
        .is_some_and(|b| b.iter().any(|x| x.0 == line));
    if !was {
        set_breakpoint(wb, &p, line, String::new());
        wb.debug
            .watch
            .push(("$tmpbp".into(), format!("{}:{line}", p.display())));
    }
    debug_step(wb, "workbench.action.debug.continue");
}

pub fn toggle_breakpoint(wb: &mut Workbench, p: &Path, line: usize) {
    let list = wb.breakpoints.entry(p.to_path_buf()).or_default();
    if let Some(i) = list.iter().position(|b| b.0 == line) {
        list.remove(i);
    } else {
        list.push((line, true, String::new()));
    }
    sync_breakpoints(wb);
}

pub fn set_breakpoint(wb: &mut Workbench, p: &Path, line: usize, cond: String) {
    let list = wb.breakpoints.entry(p.to_path_buf()).or_default();
    list.retain(|b| b.0 != line);
    list.push((line, true, cond));
    sync_breakpoints(wb);
}

pub fn sync_breakpoints(wb: &mut Workbench) {
    let bps = wb.breakpoints.clone();
    let Some(d) = wb.debug.session.as_mut() else {
        return;
    };
    for (p, list) in bps {
        let lines: Vec<Value> = list
            .iter()
            .filter(|b| b.1)
            .map(|b| {
                if b.2.is_empty() {
                    json!({"line": b.0 + 1})
                } else {
                    json!({"line": b.0 + 1, "condition": b.2})
                }
            })
            .collect();
        d.send(
            "setBreakpoints",
            json!({"source": {"path": p.display().to_string()}, "breakpoints": lines}),
        );
    }
}

pub fn evaluate(wb: &mut Workbench, expr: &str) {
    let frame = wb.debug.frames.get(wb.debug.selected_frame).map(|f| f.id);
    if let Some(d) = wb.debug.session.as_mut() {
        let mut args = json!({"expression": expr, "context": "repl"});
        if let Some(f) = frame {
            args["frameId"] = json!(f);
        }
        d.send("evaluate", args);
    } else {
        wb.panel
            .console
            .push((1, tr("Keine aktive Debugsitzung.").to_owned()));
    }
}

fn on_dap(wb: &mut Workbench, cx: &mut Cx<'_>, msg: Value) {
    let typ = msg.get("type").and_then(Value::as_str).unwrap_or("");
    match typ {
        "event" => {
            let ev = msg.get("event").and_then(Value::as_str).unwrap_or("");
            let body = msg.get("body").cloned().unwrap_or(Value::Null);
            match ev {
                "initialized" => {
                    sync_breakpoints(wb);
                    if let Some(d) = wb.debug.session.as_mut() {
                        d.send("setExceptionBreakpoints", json!({"filters": []}));
                        d.send("configurationDone", json!({}));
                    }
                    wb.debug.status = tr("Läuft").to_owned();
                }
                "stopped" => {
                    wb.debug.thread = body
                        .get("threadId")
                        .and_then(Value::as_i64)
                        .unwrap_or(wb.debug.thread);
                    let reason = body
                        .get("reason")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    wb.debug.status = tr!("Angehalten ({r})", r = reason);
                    let t = wb.debug.thread;
                    if let Some(d) = wb.debug.session.as_mut() {
                        d.send(
                            "stackTrace",
                            json!({"threadId": t, "startFrame": 0, "levels": 50}),
                        );
                    }
                    if wb.settings.str("debug.openDebug") != "neverOpen" {
                        wb.view = crate::wb::View::Debug;
                        wb.sidebar_visible = true;
                    }
                }
                "continued" => {
                    wb.debug.stopped = None;
                    wb.debug.status = tr("Läuft").to_owned();
                }
                "output" => {
                    let cat = body
                        .get("category")
                        .and_then(Value::as_str)
                        .unwrap_or("console");
                    let text = body.get("output").and_then(Value::as_str).unwrap_or("");
                    let kind = if cat == "stderr" {
                        1
                    } else if cat == "console" {
                        3
                    } else {
                        0
                    };
                    for l in text.lines() {
                        wb.panel.console.push((kind, l.to_owned()));
                    }
                }
                "terminated" | "exited" | "$exited" => {
                    if wb.debug.session.is_some() {
                        stop_debug(wb);
                        wb.status_message(tr("Debugsitzung beendet.").to_owned());
                    }
                }
                _ => {}
            }
        }
        "response" => {
            let req = msg.get("request_seq").and_then(Value::as_i64).unwrap_or(0);
            let command = wb
                .debug
                .session
                .as_mut()
                .and_then(|d| d.pending.remove(&req))
                .unwrap_or_default();
            let ok = msg.get("success").and_then(Value::as_bool).unwrap_or(false);
            let body = msg.get("body").cloned().unwrap_or(Value::Null);
            if !ok {
                let m = msg
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                if command == "evaluate" {
                    wb.panel.console.push((1, m));
                } else if !m.is_empty() {
                    wb.error(tr!("Debugger: {m}", m = m));
                }
                return;
            }
            match command.as_str() {
                "initialize" => {
                    if let Some(d) = wb.debug.session.as_mut() {
                        let cfg = d.config.clone();
                        let req = cfg
                            .get("request")
                            .and_then(Value::as_str)
                            .unwrap_or("launch")
                            .to_owned();
                        d.send(&req, cfg);
                    }
                }
                "stackTrace" => {
                    let frames: Vec<Frame> = body
                        .get("stackFrames")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .map(|f| Frame {
                                    id: f.get("id").and_then(Value::as_i64).unwrap_or(0),
                                    name: f
                                        .get("name")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_owned(),
                                    path: f
                                        .pointer("/source/path")
                                        .and_then(Value::as_str)
                                        .map(PathBuf::from),
                                    line: f
                                        .get("line")
                                        .and_then(Value::as_u64)
                                        .unwrap_or(1)
                                        .saturating_sub(1)
                                        as usize,
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    wb.debug.frames = frames;
                    wb.debug.selected_frame = 0;
                    select_frame(wb, cx, 0);
                }
                "scopes" => {
                    wb.debug.vars.clear();
                    wb.debug.var_parent.clear();
                    if let Some(a) = body.get("scopes").and_then(Value::as_array) {
                        for s in a {
                            let r = s
                                .get("variablesReference")
                                .and_then(Value::as_i64)
                                .unwrap_or(0);
                            let expensive =
                                s.get("expensive").and_then(Value::as_bool).unwrap_or(false);
                            wb.debug.vars.push(Var {
                                depth: 0,
                                name: s
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned(),
                                value: String::new(),
                                reference: r,
                                expanded: !expensive,
                            });
                            if !expensive {
                                let idx = wb.debug.vars.len() - 1;
                                wb.debug.var_parent.insert(r, idx);
                                if let Some(d) = wb.debug.session.as_mut() {
                                    d.send("variables", json!({"variablesReference": r}));
                                }
                            }
                        }
                    }
                }
                "variables" => {
                    let parent_ref = msg.pointer("/body").and(Some(0));
                    let _ = parent_ref;
                    // Insert after the scope or variable that asked.
                    let list: Vec<(String, String, i64)> = body
                        .get("variables")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .map(|v| {
                                    (
                                        v.get("name")
                                            .and_then(Value::as_str)
                                            .unwrap_or("")
                                            .to_owned(),
                                        v.get("value")
                                            .and_then(Value::as_str)
                                            .unwrap_or("")
                                            .to_owned(),
                                        v.get("variablesReference")
                                            .and_then(Value::as_i64)
                                            .unwrap_or(0),
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    // The request's reference is not echoed: take the first
                    // expanded parent without children.
                    let at = (0..wb.debug.vars.len()).find(|i| {
                        let v = &wb.debug.vars[*i];
                        v.expanded
                            && v.reference != 0
                            && wb.debug.vars.get(i + 1).is_none_or(|n| n.depth <= v.depth)
                    });
                    if let Some(i) = at {
                        let depth = wb.debug.vars[i].depth + 1;
                        let new: Vec<Var> = list
                            .into_iter()
                            .map(|(n, v, r)| Var {
                                depth,
                                name: n,
                                value: v,
                                reference: r,
                                expanded: false,
                            })
                            .collect();
                        let tail = wb.debug.vars.split_off(i + 1);
                        wb.debug.vars.extend(new);
                        wb.debug.vars.extend(tail);
                    }
                    update_inline_values(wb);
                }
                "evaluate" => {
                    let r = body
                        .get("result")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    wb.panel.console.push((0, r));
                }
                _ => {}
            }
        }
        _ => {}
    }
}

fn select_frame(wb: &mut Workbench, cx: &mut Cx<'_>, i: usize) {
    let Some(f) = wb.debug.frames.get(i).cloned() else {
        return;
    };
    wb.debug.selected_frame = i;
    if let Some(p) = &f.path {
        wb.debug.stopped = Some((p.clone(), f.line));
        crate::wb::files::open_path(wb, cx, p, false, Some((f.line, 0)));
    }
    if let Some(d) = wb.debug.session.as_mut() {
        d.send("scopes", json!({"frameId": f.id}));
    }
}

fn update_inline_values(wb: &mut Workbench) {
    if wb.settings.str("debug.inlineValues") == "off" {
        return;
    }
    let Some((path, line)) = wb.debug.stopped.clone() else {
        return;
    };
    let vars: Vec<(String, String)> = wb
        .debug
        .vars
        .iter()
        .filter(|v| v.depth == 1)
        .map(|v| (v.name.clone(), v.value.clone()))
        .collect();
    let Workbench { groups, docs, .. } = wb;
    for g in groups.iter_mut() {
        for t in &mut g.tabs {
            if let crate::wb::Content::Text(v) = &mut t.content {
                let Some(d) = docs.get(&v.doc) else { continue };
                if d.doc.path.as_ref() != Some(&path) {
                    continue;
                }
                v.inline_values.clear();
                for l in line.saturating_sub(30)..=line {
                    let text = d.doc.line(l);
                    let shown: Vec<String> = vars
                        .iter()
                        .filter(|(n, _)| {
                            text.split(|c: char| !c.is_alphanumeric() && c != '_')
                                .any(|w| w == n)
                        })
                        .map(|(n, val)| {
                            format!("{n} = {}", val.chars().take(40).collect::<String>())
                        })
                        .collect();
                    if !shown.is_empty() {
                        v.inline_values.push((l, shown.join(", ")));
                    }
                }
            }
        }
    }
}

fn debug_layout(wb: &Workbench) -> (Rect, [(Rect, &'static str, &'static str); 6]) {
    let s = wb.regions.sidebar;
    let bar = Rect::new(s.x + 8.0, s.y + wb.m.header_h, s.w - 16.0, 28.0);
    let b = |i: f32| Rect::new(bar.x + i * 26.0, bar.y + 2.0, 24.0, 24.0);
    (
        bar,
        [
            (b(0.0), "continue", "workbench.action.debug.continue"),
            (b(1.0), "step-over", "workbench.action.debug.stepOver"),
            (b(2.0), "step-into", "workbench.action.debug.stepInto"),
            (b(3.0), "step-out", "workbench.action.debug.stepOut"),
            (b(4.0), "restart", "workbench.action.debug.restart"),
            (b(5.0), "stop", "workbench.action.debug.stop"),
        ],
    )
}

pub fn paint_debug_view(wb: &mut Workbench, p: &mut Painter<'_>) {
    let c = wb.colors.clone();
    let m = wb.m;
    let s = wb.regions.sidebar;
    let hp = wb.pointer;
    if wb.debug.session.is_none() {
        let top = s.y + m.header_h + 10.0;
        let b1 = Rect::new(s.x + 20.0, top, s.w - 40.0, 28.0);
        draw::plastic_button(
            p,
            b1,
            tr("Ausführen und Debuggen"),
            true,
            b1.contains(hp),
            &c,
            m.ui,
        );
        let b2 = Rect::new(s.x + 20.0, top + 38.0, s.w - 40.0, 28.0);
        draw::plastic_button(
            p,
            b2,
            tr("Ohne Debuggen ausführen"),
            false,
            b2.contains(hp),
            &c,
            m.ui,
        );
        let b3 = Rect::new(s.x + 20.0, top + 76.0, s.w - 40.0, 28.0);
        draw::plastic_button(
            p,
            b3,
            tr("launch.json erstellen"),
            false,
            b3.contains(hp),
            &c,
            m.ui,
        );
        let lines = overlay::wrap(tr("Debuggen nutzt installierte Adapter: debugpy für Python, lldb-dap oder gdb für C, C++ und Rust."), 38);
        let mut y = top + 118.0;
        for l in lines {
            label(
                p,
                Rect::new(s.x + 20.0, y, s.w - 40.0, 18.0),
                &l,
                m.ui_small,
                c.foreground_dim,
            );
            y += 18.0;
        }
        paint_breakpoints(wb, p, y + 16.0);
        return;
    }
    let (bar, buttons) = debug_layout(wb);
    draw::round(p, bar, 4.0, c.widget_bg);
    for (r, icon, _) in buttons {
        let col = match icon {
            "stop" => c.error,
            "continue" => c.success,
            _ => c.info,
        };
        if r.contains(hp) {
            draw::round(p, r, 3.0, c.list_hover);
        }
        draw::icon16(p, r, icon, col);
    }
    let rh = m.row_h;
    let mut y = bar.bottom() + 8.0 - wb.debug.scroll;
    let head = |p: &mut Painter<'_>, y: f32, t: &str| {
        draw::rect(p, Rect::new(s.x, y, s.w, rh), c.section_header_bg);
        label(
            p,
            Rect::new(s.x + 12.0, y, s.w - 20.0, rh),
            t,
            m.ui_small,
            c.foreground,
        );
    };
    head(p, y, &tr("Variablen").to_uppercase());
    y += rh;
    for v in &wb.debug.vars {
        let x = s.x + 14.0 + v.depth as f32 * 12.0;
        if v.reference != 0 {
            draw::icon16(
                p,
                Rect::new(x - 2.0, y, 16.0, rh),
                if v.expanded {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                c.foreground_dim,
            );
        }
        let nw = p.measure(&v.name, m.code_small);
        line_text(p, x + 16.0, y, rh, s, &v.name, m.code_small, c.accent_soft);
        if !v.value.is_empty() {
            line_text(
                p,
                x + 20.0 + nw,
                y,
                rh,
                s,
                &format!("= {}", v.value),
                m.code_small,
                c.foreground,
            );
        }
        y += rh;
    }
    head(p, y, &tr("Aufrufliste").to_uppercase());
    y += rh;
    for (i, f) in wb.debug.frames.iter().enumerate() {
        let r = Rect::new(s.x, y, s.w, rh);
        if i == wb.debug.selected_frame {
            draw::rect(p, r, c.list_inactive);
        }
        let w = p.measure(&f.name, m.ui);
        line_text(p, s.x + 20.0, y, rh, r, &f.name, m.ui, c.foreground);
        let loc = format!(
            "{}:{}",
            f.path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            f.line + 1
        );
        line_text(
            p,
            s.x + 28.0 + w,
            y,
            rh,
            r,
            &loc,
            m.ui_small,
            c.foreground_dim,
        );
        y += rh;
    }
    paint_breakpoints(wb, p, y);
}

fn paint_breakpoints(wb: &mut Workbench, p: &mut Painter<'_>, mut y: f32) {
    let c = wb.colors.clone();
    let m = wb.m;
    let s = wb.regions.sidebar;
    let rh = m.row_h;
    draw::rect(p, Rect::new(s.x, y, s.w, rh), c.section_header_bg);
    label(
        p,
        Rect::new(s.x + 12.0, y, s.w - 20.0, rh),
        &tr("Haltepunkte").to_uppercase(),
        m.ui_small,
        c.foreground,
    );
    y += rh;
    let mut list: Vec<(PathBuf, usize, bool)> = wb
        .breakpoints
        .iter()
        .flat_map(|(p, l)| l.iter().map(move |b| (p.clone(), b.0, b.1)))
        .collect();
    list.sort();
    for (path, line, on) in list {
        draw::round(
            p,
            Rect::new(s.x + 18.0, y + 5.0, 12.0, 12.0),
            6.0,
            if on { c.breakpoint } else { c.foreground_faint },
        );
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        line_text(
            p,
            s.x + 38.0,
            y,
            rh,
            s,
            &format!("{name}:{}", line + 1),
            m.ui,
            c.foreground,
        );
        y += rh;
    }
}

pub fn press_debug_view(
    wb: &mut Workbench,
    cx: &mut Cx<'_>,
    pos: Point,
    _button: MouseButton,
    _clicks: u32,
) {
    let s = wb.regions.sidebar;
    if wb.debug.session.is_none() {
        let top = s.y + wb.m.header_h + 10.0;
        if Rect::new(s.x + 20.0, top, s.w - 40.0, 28.0).contains(pos) {
            wb.run(cx, "workbench.action.debug.start", None);
        } else if Rect::new(s.x + 20.0, top + 38.0, s.w - 40.0, 28.0).contains(pos) {
            wb.run(cx, "workbench.action.debug.run", None);
        } else if Rect::new(s.x + 20.0, top + 76.0, s.w - 40.0, 28.0).contains(pos) {
            wb.run(cx, "debug.addConfiguration", None);
        }
        return;
    }
    let (bar, buttons) = debug_layout(wb);
    for (r, _, cmd) in buttons {
        if r.contains(pos) {
            wb.run(cx, cmd, None);
            return;
        }
    }
    let rh = wb.m.row_h;
    let mut y = bar.bottom() + 8.0 - wb.debug.scroll + rh;
    for i in 0..wb.debug.vars.len() {
        if pos.y >= y && pos.y < y + rh {
            let v = wb.debug.vars[i].clone();
            if v.reference != 0 {
                if v.expanded {
                    // Collapse: drop deeper rows below.
                    let end = (i + 1..wb.debug.vars.len())
                        .find(|k| wb.debug.vars[*k].depth <= v.depth)
                        .unwrap_or(wb.debug.vars.len());
                    wb.debug.vars.drain(i + 1..end);
                    wb.debug.vars[i].expanded = false;
                } else {
                    wb.debug.vars[i].expanded = true;
                    if let Some(d) = wb.debug.session.as_mut() {
                        d.send("variables", json!({"variablesReference": v.reference}));
                    }
                }
            }
            return;
        }
        y += rh;
    }
    y += rh;
    for i in 0..wb.debug.frames.len() {
        if pos.y >= y && pos.y < y + rh {
            select_frame(wb, cx, i);
            return;
        }
        y += rh;
    }
}

pub fn debug_key(_wb: &mut Workbench, _cx: &mut Cx<'_>, _k: &KeyEvent) -> bool {
    false
}

pub fn on_task(_wb: &mut Workbench, _cx: &mut Cx<'_>, _ev: tasks::Event) {}

/// Runs twice a second.
pub fn tick(wb: &mut Workbench, cx: &mut Cx<'_>) {
    if let Some(label) = wb.debug.pending_task.take() {
        run_task_by_label(wb, cx, label);
    }
}
