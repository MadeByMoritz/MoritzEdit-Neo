// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Work that runs beside the window: Git, file watching, workspace search,
//! language servers, tasks and file operations. Workers send [`Msg`]s
//! that the workbench handles on the event loop.

pub mod fsops;
pub mod git;
pub mod lsp;
pub mod search;
pub mod tasks;
pub mod watch;

use std::path::PathBuf;

use orbit_kit::Cx;

use crate::wb::Workbench;

/// Messages from worker threads.
#[derive(Debug)]
pub enum Msg {
    GitStatus(git::Status),
    GitDone {
        op: String,
        ok: bool,
        output: String,
    },
    GitBase {
        path: PathBuf,
        text: Option<String>,
    },
    GitLog {
        path: Option<PathBuf>,
        entries: Vec<git::LogEntry>,
    },
    GitBranches(Vec<String>),
    FsChanged(Vec<PathBuf>),
    Search(search::Event),
    Lsp(lsp::Incoming),
    Task(tasks::Event),
    FileOp {
        ok: usize,
        errors: Vec<String>,
        refresh: Vec<PathBuf>,
    },
    DirSize {
        path: PathBuf,
        bytes: u64,
        files: u64,
    },
    QuickFiles {
        generation: u64,
        files: Vec<PathBuf>,
    },
    Output {
        channel: String,
        text: String,
    },
}

pub fn dispatch(wb: &mut Workbench, cx: &mut Cx<'_>, msg: Msg) {
    match msg {
        Msg::GitStatus(s) => crate::wb::scm::on_status(wb, cx, s),
        Msg::GitDone { op, ok, output } => crate::wb::scm::on_done(wb, cx, &op, ok, &output),
        Msg::GitBase { path, text } => crate::wb::scm::on_base(wb, &path, text),
        Msg::GitLog { path, entries } => crate::wb::scm::on_log(wb, cx, path, entries),
        Msg::GitBranches(list) => crate::wb::scm::on_branches(wb, cx, list),
        Msg::FsChanged(paths) => crate::wb::files::on_fs_changed(wb, cx, paths),
        Msg::Search(ev) => crate::wb::search::on_event(wb, ev),
        Msg::Lsp(inc) => crate::wb::lsp_ui::on_lsp(wb, cx, inc),
        Msg::Task(ev) => crate::wb::lsp_ui::on_task(wb, cx, ev),
        Msg::FileOp {
            ok,
            errors,
            refresh,
        } => crate::wb::files::on_file_op(wb, cx, ok, errors, refresh),
        Msg::DirSize { path, bytes, files } => crate::wb::dual::on_size(wb, &path, bytes, files),
        Msg::QuickFiles { generation, files } => crate::wb::quick::on_files(wb, generation, files),
        Msg::Output { channel, text } => wb.panel.log(&channel, &text),
    }
}

/// Run a program and capture its output, with a time limit.
pub fn run_capture(
    program: &str,
    args: &[&str],
    cwd: Option<&std::path::Path>,
    stdin: Option<&str>,
) -> std::io::Result<(bool, String, String)> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C");
    if let Some(d) = cwd {
        cmd.current_dir(d);
    }
    let mut child = cmd.spawn()?;
    if let (Some(input), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let _ = pipe.write_all(input.as_bytes());
    }
    let out = child.wait_with_output()?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}
