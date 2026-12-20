// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Language Server Protocol client: starts the servers installed on the
//! system for the languages of open files and talks JSON-RPC over their
//! standard input and output.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;

use orbit_kit::wayland::Sender;
use serde_json::{json, Value};

use super::Msg;

/// A message from a server.
#[derive(Debug)]
pub struct Incoming {
    pub server: String,
    pub msg: Value,
}

/// What an outstanding request was for.
#[derive(Debug, Clone)]
pub enum Pending {
    Initialize,
    Completion {
        doc: u64,
        word_start: usize,
    },
    Resolve {
        doc: u64,
        index: usize,
    },
    Hover {
        doc: u64,
        pos: usize,
    },
    Signature {
        doc: u64,
    },
    Locations {
        kind: String,
        aside: bool,
        peek: bool,
    },
    Rename,
    Format {
        doc: u64,
        version: i64,
        then_save: bool,
    },
    CodeAction {
        doc: u64,
    },
    Symbols {
        doc: u64,
        purpose: String,
    },
    WorkspaceSymbols,
    Highlights {
        doc: u64,
        version: i64,
    },
    Other,
}

pub struct Server {
    pub name: String,
    pub cmd: Vec<String>,
    pub langs: Vec<String>,
    pub root: PathBuf,
    pub caps: Value,
    pub ready: bool,
    pub queue: Vec<Value>,
    out: mpsc::Sender<Vec<u8>>,
    child: Child,
    pub open_docs: Vec<u64>,
    pub progress: HashMap<String, String>,
}

#[derive(Default)]
pub struct LspManager {
    pub servers: HashMap<String, Server>,
    pub pending: HashMap<(String, i64), Pending>,
    next_id: i64,
    /// Programs that failed to start, not tried again.
    pub missing: Vec<String>,
}

pub fn uri(p: &Path) -> String {
    let mut s = String::from("file://");
    for b in p.to_string_lossy().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                s.push(b as char)
            }
            _ => s.push_str(&format!("%{b:02X}")),
        }
    }
    s
}

pub fn path_of(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&rest[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    Some(PathBuf::from(String::from_utf8_lossy(&out).into_owned()))
}

fn which(prog: &str) -> bool {
    if prog.contains('/') {
        return Path::new(prog).is_file();
    }
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|d| d.join(prog).is_file()))
}

pub fn read_message(r: &mut impl BufRead) -> Option<Value> {
    let mut len = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("Content-Length:") {
            len = v.trim().parse::<usize>().ok();
        }
    }
    let mut buf = vec![0u8; len?];
    std::io::Read::read_exact(r, &mut buf).ok()?;
    serde_json::from_slice(&buf).ok()
}

impl LspManager {
    /// The server for a language, started on first use. `custom` comes from
    /// the setting `moritzedit.languageServers`.
    pub fn ensure(
        &mut self,
        tx: &Sender<Msg>,
        lang: &str,
        root: &Path,
        custom: Option<Vec<String>>,
    ) -> Option<String> {
        if let Some((k, _)) = self
            .servers
            .iter()
            .find(|(_, s)| s.langs.iter().any(|l| l == lang) && root.starts_with(&s.root))
        {
            return Some(k.clone());
        }
        let candidates: Vec<Vec<String>> = match custom {
            Some(c) if !c.is_empty() => vec![c],
            _ => crate::lang::by_id(lang)?
                .servers
                .iter()
                .map(|s| s.iter().map(|x| (*x).to_owned()).collect())
                .collect(),
        };
        let cmd = candidates.into_iter().find(|c| {
            c.first()
                .is_some_and(|p| which(p) && !self.missing.contains(p))
        })?;
        let key = format!("{}@{}", cmd.join(" "), root.display());
        // Another language may already use this server (C and C++).
        if let Some(s) = self.servers.get_mut(&key) {
            s.langs.push(lang.to_owned());
            return Some(key);
        }
        let mut child = match Command::new(&cmd[0])
            .args(&cmd[1..])
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("cannot start {}: {e}", cmd[0]);
                self.missing.push(cmd[0].clone());
                return None;
            }
        };
        let (Some(mut stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return None;
        };
        let (otx, orx) = mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            for data in orx {
                if stdin.write_all(&data).is_err() || stdin.flush().is_err() {
                    break;
                }
            }
        });
        let name = cmd[0].rsplit('/').next().unwrap_or(&cmd[0]).to_owned();
        {
            let tx = tx.clone();
            let key = key.clone();
            std::thread::spawn(move || {
                let mut r = BufReader::new(stdout);
                while let Some(msg) = read_message(&mut r) {
                    if !tx.send(Msg::Lsp(Incoming {
                        server: key.clone(),
                        msg,
                    })) {
                        break;
                    }
                }
                tx.send(Msg::Lsp(Incoming {
                    server: key,
                    msg: json!({"method": "$/exited"}),
                }));
            });
        }
        {
            let tx = tx.clone();
            let channel = format!("LSP {name}");
            std::thread::spawn(move || {
                let r = BufReader::new(stderr);
                for line in r.lines().map_while(Result::ok) {
                    if !tx.send(Msg::Output {
                        channel: channel.clone(),
                        text: line,
                    }) {
                        break;
                    }
                }
            });
        }
        let server = Server {
            name,
            cmd: cmd.clone(),
            langs: vec![lang.to_owned()],
            root: root.to_path_buf(),
            caps: Value::Null,
            ready: false,
            queue: Vec::new(),
            out: otx,
            child,
            open_docs: Vec::new(),
            progress: HashMap::new(),
        };
        self.servers.insert(key.clone(), server);
        let params = json!({
            "processId": std::process::id(),
            "clientInfo": {"name": "MoritzEdit Neo", "version": crate::VERSION},
            "rootUri": uri(root),
            "rootPath": root.to_string_lossy(),
            "workspaceFolders": [{"uri": uri(root), "name": root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()}],
            "capabilities": client_capabilities(),
            "initializationOptions": {},
        });
        self.request_now(&key, "initialize", params, Pending::Initialize);
        Some(key)
    }

    fn write(&self, key: &str, v: &Value) {
        if let Some(s) = self.servers.get(key) {
            let body = v.to_string();
            let mut data = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
            data.extend_from_slice(body.as_bytes());
            let _ = s.out.send(data);
        }
    }

    fn request_now(&mut self, key: &str, method: &str, params: Value, what: Pending) -> i64 {
        self.next_id += 1;
        let id = self.next_id;
        self.pending.insert((key.to_owned(), id), what);
        self.write(
            key,
            &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
        );
        id
    }

    /// Send a request (queued until the server is initialized).
    pub fn request(
        &mut self,
        key: &str,
        method: &str,
        params: Value,
        what: Pending,
    ) -> Option<i64> {
        let ready = self.servers.get(key)?.ready;
        self.next_id += 1;
        let id = self.next_id;
        self.pending.insert((key.to_owned(), id), what);
        let msg = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        if ready {
            self.write(key, &msg);
        } else if let Some(s) = self.servers.get_mut(key) {
            s.queue.push(msg);
        }
        Some(id)
    }

    pub fn notify(&mut self, key: &str, method: &str, params: Value) {
        let msg = json!({"jsonrpc": "2.0", "method": method, "params": params});
        let Some(s) = self.servers.get_mut(key) else {
            return;
        };
        if s.ready {
            self.write(key, &msg);
        } else {
            s.queue.push(msg);
        }
    }

    pub fn reply(&mut self, key: &str, id: Value, result: Value) {
        self.write(key, &json!({"jsonrpc": "2.0", "id": id, "result": result}));
    }

    /// The server answered `initialize`.
    pub fn initialized(&mut self, key: &str, caps: Value) {
        self.write(
            key,
            &json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
        );
        let queue = if let Some(s) = self.servers.get_mut(key) {
            s.caps = caps;
            s.ready = true;
            std::mem::take(&mut s.queue)
        } else {
            Vec::new()
        };
        for m in queue {
            self.write(key, &m);
        }
    }

    pub fn has_cap(&self, key: &str, cap: &str) -> bool {
        self.servers
            .get(key)
            .and_then(|s| s.caps.get(cap))
            .is_some_and(|v| !v.is_null() && v != &Value::Bool(false))
    }

    /// Server keys that serve a language.
    pub fn for_lang(&self, lang: &str) -> Vec<String> {
        self.servers
            .iter()
            .filter(|(_, s)| s.langs.iter().any(|l| l == lang))
            .map(|(k, _)| k.clone())
            .collect()
    }

    pub fn shutdown_all(&mut self) {
        let keys: Vec<String> = self.servers.keys().cloned().collect();
        for k in keys {
            self.stop(&k);
        }
    }

    pub fn stop(&mut self, key: &str) {
        self.request_now(key, "shutdown", Value::Null, Pending::Other);
        self.write(key, &json!({"jsonrpc": "2.0", "method": "exit"}));
        if let Some(mut s) = self.servers.remove(key) {
            let _ = s.child.kill();
            let _ = s.child.wait();
        }
        self.pending.retain(|(k, _), _| k != key);
    }

    /// Trigger characters for completion of a server.
    pub fn triggers(&self, key: &str) -> Vec<String> {
        self.servers
            .get(key)
            .and_then(|s| s.caps.pointer("/completionProvider/triggerCharacters"))
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn sig_triggers(&self, key: &str) -> Vec<String> {
        self.servers
            .get(key)
            .and_then(|s| s.caps.pointer("/signatureHelpProvider/triggerCharacters"))
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Whether the server wants incremental changes (2) or full text (1).
    pub fn sync_kind(&self, key: &str) -> u64 {
        let Some(s) = self.servers.get(key) else {
            return 0;
        };
        match s.caps.get("textDocumentSync") {
            Some(Value::Number(n)) => n.as_u64().unwrap_or(1),
            Some(v) => v.get("change").and_then(Value::as_u64).unwrap_or(1),
            None => 0,
        }
    }
}

fn client_capabilities() -> Value {
    json!({
        "workspace": {
            "applyEdit": true,
            "workspaceEdit": {"documentChanges": true},
            "configuration": true,
            "workspaceFolders": true,
            "symbol": {"dynamicRegistration": false},
            "didChangeConfiguration": {"dynamicRegistration": false}
        },
        "textDocument": {
            "synchronization": {"didSave": true, "willSave": false, "dynamicRegistration": false},
            "completion": {
                "completionItem": {
                    "snippetSupport": true,
                    "documentationFormat": ["markdown", "plaintext"],
                    "resolveSupport": {"properties": ["documentation", "detail"]},
                    "insertReplaceSupport": false,
                    "labelDetailsSupport": true
                },
                "contextSupport": true
            },
            "hover": {"contentFormat": ["markdown", "plaintext"]},
            "signatureHelp": {"signatureInformation": {"documentationFormat": ["markdown", "plaintext"], "parameterInformation": {"labelOffsetSupport": true}}},
            "definition": {"linkSupport": false},
            "declaration": {"linkSupport": false},
            "typeDefinition": {"linkSupport": false},
            "implementation": {"linkSupport": false},
            "references": {},
            "documentHighlight": {},
            "documentSymbol": {"hierarchicalDocumentSymbolSupport": true},
            "formatting": {},
            "rangeFormatting": {},
            "rename": {"prepareSupport": false},
            "codeAction": {"codeActionLiteralSupport": {"codeActionKind": {"valueSet": ["", "quickfix", "refactor", "refactor.extract", "refactor.inline", "refactor.rewrite", "source", "source.organizeImports"]}}},
            "publishDiagnostics": {"relatedInformation": false},
            "inlayHint": {}
        },
        "window": {"workDoneProgress": true, "showMessage": {}}
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uris_round_trip() {
        let p = PathBuf::from("/home/a b/ä.py");
        let u = uri(&p);
        assert!(u.starts_with("file:///home/a%20b/"));
        assert_eq!(path_of(&u), Some(p));
    }

    #[test]
    fn framing() {
        let body = r#"{"jsonrpc":"2.0","id":1,"result":null}"#;
        let data = format!("Content-Length: {}\r\n\r\n{}", body.len(), body);
        let mut r = BufReader::new(data.as_bytes());
        let v = read_message(&mut r);
        assert_eq!(v.and_then(|v| v.get("id").cloned()), Some(json!(1)));
    }
}
