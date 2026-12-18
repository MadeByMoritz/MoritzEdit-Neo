# MoritzEdit Neo GUI project plan

## Status and intent

This is a plan for a future, full-featured desktop GUI in the existing
MoritzEdit-Neo fork. **The GUI has not been implemented.** The current
repository contains the existing terminal TUI/editor and its Rust source,
packaging, documentation, release artifacts and MOL 1.0 license; this plan
does not replace those assets or select a new license.

The long-term goal is a VS-Code-like editor for the MoritzEdit ecosystem, with
PinkStarOS integration where useful but no hard runtime dependency on
PinkStarOS. The existing TUI command `mzed` remains independently usable and
is not renamed. A GUI, if built, is a separate application and package.

## Existing versus planned

**Already present in the repository (existing TUI only):** two-pane file
manager, terminal-driven text editor, file operations, search, syntax
coloring, undo/redo, line-ending/encoding handling, settings and existing
Linux/Windows packaging as described by the current README. These are existing
TUI claims and must not be attributed to the planned GUI.

**Planned:** shared editor core, standalone GUI, workspace/project model,
editor groups and tabs, file explorer, integrated search, Git, terminal, LSP,
debugging, extensibility, accessibility and GUI-specific packaging/tests.

**Optional/later:** plugin marketplace, remote filesystems, Windows GUI,
extension ecosystem, collaboration, AI features or cloud sync. None is
committed by this plan; no marketplace, telemetry or network account is
required.

## Design principles and scope

- Retain all upstream code, fork history, TUI documentation, license and
  notices. Keep the existing TUI behavior as a first-class product.
- Reuse a shared Rust editor core where technically appropriate; do not
  fork/duplicate buffer, encoding, undo, syntax, search or filesystem logic
  between TUI and GUI without a documented reason.
- Keep GUI rendering, editor state, workspace/filesystem services and
  subprocess integrations separate.
- No root GUI, app-specific root updater, mandatory cloud, forced telemetry,
  software store or proprietary marketplace dependency.
- Use visible user actions for Git commits/pushes, program execution,
  extension install, external tools and destructive file operations.
- Avoid copying VS Code branding, icons, source, marketplace content or other
  protected assets. “VS-Code-like” describes workflow inspiration, not a
  promise of binary/protocol compatibility.

## Shared editor core

**Planned component; API/versioning not yet decided.**

- Inspect the existing Rust TUI code and license before extracting anything.
- Evaluate a shared library for buffers, selections, encoding and line-ending
  preservation, undo/redo, search/replace, syntax representation,
  filesystem-safe save and recovery.
- Keep UI-independent state and commands in the core; UI-specific rendering,
  focus, widgets and window lifecycle remain in frontends.
- Version the core/API and document compatibility among MoritzEdit TUI, Neo
  GUI and `mzed` packages. Preserve upstream changelog and license notices.
- Add parity tests to prevent GUI behavior from silently diverging from the
  existing TUI.

## Architecture and proposed components

| Component | Responsibility | Boundary |
|---|---|---|
| Editor core | Buffers, selection, undo, encoding, search, save/recovery primitives | UI-independent, testable library; API and extraction strategy open |
| GUI shell | Window, Activity Bar, panels, commands, menus, notifications | No editor-core policy or privileged command execution |
| Workspace service | Root folders, session state, settings and recent files | User-scoped; documented, inspectable workspace format |
| File service/tree | Watch, list, rename, copy, delete, permissions and conflicts | Path/symlink validation; no implicit root access |
| Search/index service | In-file and project search, filters and replace preview | Bounded memory/CPU; excludes configured paths; local by default |
| Git adapter | Status, diff, stage, commit, branch, remote and history | Separate process; no automatic commit/push or credential capture |
| Terminal/task service | PTY, terminals, tasks and output | User privileges only; explicit launch/stop; process lifecycle tested |
| LSP adapter | Start/manage language servers and protocol messages | Per-workspace trust, timeouts, resource bounds, no root execution |
| Debug adapter | DAP/GDB/LLDB session, breakpoints and values | Explicit launch/attach; no root by default; redact output |
| Extension host (optional) | Isolated extension API and capability grants | No marketplace required; sandbox/trust model is a release blocker |
| Accessibility/localization | Labels, focus, shortcuts, translations and scale | Cross-cutting; must not depend on mouse or color |

Native Orbit Kit versus portable GTK/Qt/other GUI backend is an open
architecture decision. Orbit Kit is present in the public Orbit source tree as
a workspace crate marked `publish = false`; its API, build requirements,
license obligations and cross-platform suitability must be checked before
selection. PinkStarOS integration must not leak Orbit internals into the editor
core.

## Workspace, windows, tabs and panels

**Planned**

- Multiple windows and multiple root folders in one workspace session.
- Tabs, pinned/favorite files, editor groups, side-by-side and vertical splits,
  drag/drop reordering, keyboard navigation and restore of recent workspace.
- Primary/secondary/bottom panels with resizable layout and no lost state on
  small-window scaling.
- Welcome page for open/create workspace/file actions; visible workspace
  settings format and schema, not an unexplained proprietary blob.
- Status bar for folder, branch, language, encoding, line endings and
  cursor/selection position.
- Activity Bar or equivalent entry points for Explorer, Search, Source
  Control, Extensions (if approved), Debug, Terminal and Settings.
- Command Palette, shortcut editor with conflict warnings, settings search and
  human-readable notifications with dismiss/action controls.

## File tree and filesystem behavior

**Planned**

- Hierarchical explorer with sorting, filtering, hidden-file opt-in and
  exclusions for large/build/VCS directories.
- Create, rename, copy, move and delete, with a clear destructive-operation
  preview and trash where supported.
- MIME/type detection, read-only markers, file-change watcher and conflict
  workflow.
- Do not blindly follow symlinks or claim ownership/permissions have been
  preserved when they have not. Re-check permissions before write.
- Save atomically where possible; use temp file plus rename only after verifying
  same filesystem and safe target. Show failure and preserve unsaved buffer.
- Detect external changes with a modification basis/hash and offer reload,
  compare/merge or save-as; never silently overwrite.
- Network/VFS/removable filesystem support is optional and requires a separate
  backend/security boundary. No system files as a default workspace.
- File dialogs and MIME integration should use native desktop facilities
  where compatible with the selected toolkit.

## Editor behavior and safe persistence

**Planned**

- Multi-step undo/redo including selection/cursor, multiple cursors,
  rectangular selection, folding, line numbers, ruler, whitespace, wrapping,
  indentation, bracket matching, syntax highlighting and optional minimap.
- UTF-8/UTF-16/UTF-32 and any additional encoding only when decoder/encoder
  behavior is tested; preserve LF/CRLF and final newline unless user changes
  them explicitly.
- Large-file mode with bounded memory and reduced highlighting/indexing; say
  what features are unavailable.
- Search in file and workspace with regex, filters, exclusions, case options,
  replace preview, Go to Line, symbol search, outline, breadcrumbs and
  language-server navigation where available.
- Read-only files and encoding conversion must be visible. Save As previews
  destination, encoding and line endings.
- Recover unsaved edits after crash without silently writing recovery contents
  over the source file. Do not store content in telemetry.

## Search

**Planned**

- Search workspace or selected folders/files; include glob/exclusion controls,
  binary/large-file safeguards, case/word/regex options and per-result context.
- Search results are navigable and refresh when files change.
- Bulk replace shows exact file/line changes before apply, supports cancel and
  recovers cleanly from partial failure.
- Indexing is local and optional; no cloud search. Respect workspace trust and
  ignored paths. Symlink traversal and file-size policy are open decisions.

## Git and source control

**Planned**

- Status, branch, diff, stage/unstage, commit, fetch/pull/push, history/blame
  and merge conflict resolution.
- Explicit UI action before commit, push or pull; never auto-commit/push.
- Show credential/signing readiness without reading or displaying secrets.
- Run Git in a separate process with cancellation and exit code; bound output.
- Conflict view provides base/ours/theirs/combined and preserves the working
  tree if resolution fails.
- Git execution from workspace tasks is subject to workspace trust; hooks can
  execute code and must be treated as such.

## Integrated terminal and tasks

**Planned**

- PTY terminal tabs/splits, shell selection, scrollback, copy/paste, search,
  resize and correct exit status.
- Unicode, emoji, CJK, RTL, IME, colors, terminal resize and bracketed paste
  tests; document unsupported graphics/Sixel features.
- Multiple processes and cancellation/close prompts; no orphan/zombie/CPU-spin
  regressions. Respect process groups and user session lifecycle.
- Declarative tasks, filters and repeatable output/exit results, with explicit
  launch and stop.
- Terminal and task subprocesses run as the user; no GUI root privileges,
  implicit `sudo`, or hidden shell execution. Workspace trust may gate
  auto-running tasks.
- MoritzEdit's separately documented TUI SIGHUP/SIGTERM issue belongs to the
  upstream task and must be fixed/tested there before shared-core reliance.

## Language services (LSP) and formatting

**Planned**

- Versioned LSP client lifecycle per workspace/language: root selection,
  initialize/capabilities, diagnostics, completion, hover, definition,
  references, rename, code actions and formatting.
- Initial candidates: rust-analyzer, JSON, TOML, Markdown, Shell and plain
  text; actual support depends on installed server and tested version.
- Show unavailable/crashed server, restart/cancel and resource use. Never
  silently download or execute an unknown language server.
- Server paths and arguments require validation and workspace trust; run
  without root. File changes and diagnostics need bounded message sizes.
- Formatting tools are separately selected and permission/availability
  explained; no arbitrary root frontend.

## Debugging

**Planned**

- DAP-style adapter model with breakpoints, watches, call stack, locals,
  threads, console, start/attach configurations and restart/stop.
- GDB/LLDB and Rust debugging are candidates, not current integrations.
- Launch configuration can execute arbitrary programs; make that explicit and
  require trust/confirmation. No root by default.
- Keep secrets out of logs and persisted session files; bound protocol output
  and handle debugger crashes without editor loss.

## Extensibility

**Optional, unresolved**

- Define extension points only after a stable core/API and threat model.
- No mandatory marketplace, proprietary store, cloud sync, telemetry or account.
- If extensions are ever supported, define sandbox/process boundary,
  capability prompts, signing/provenance, revocation, permissions, updates,
  compatibility, dependency review and uninstall before accepting third-party
  code.
- A marketplace or registry requires a separate privacy, licensing, availability
  and security decision. Not in initial MVP.

## Accessibility and localization

**Binding acceptance requirements for GUI**

- Keyboard-only operation of every core workflow; discoverable shortcuts and
  focus ring/order.
- Screen-reader names/roles/value/state, accessible editor cursor/selection
  information and non-blocking notifications.
- High contrast, scalable UI/text, HiDPI, small-window responsive layout and
  no information expressed by color alone.
- IME/input methods, CJK, RTL, Unicode, emoji and fallback fonts; braille/OSK
  support where the platform exposes it.
- DE/EN coverage for menus, dialogs, commands, errors and settings.
- Reduced motion and configurable text/rendering density; preserve focus and
  scroll position when panels/tabs change.

## Security, privacy and error behavior

- User data and workspaces stay local by default. No telemetry or automatic
  project upload; crash reporting requires a separate opt-in and redaction.
- Never run as root. Do not silently follow symlinks, overwrite read-only or
  externally changed files, or delete without preview.
- Treat workspace files, Git hooks, tasks, extensions, LSP/debugger
  executables and project data as untrusted code/input.
- Bound file sizes, protocol frames, terminal scrollback, search/index
  resources and subprocess time. Add cancellation/backpressure.
- Validate all paths and process arguments. Keep credentials in OS facilities;
  never print secrets or file contents in diagnostics.
- Errors must identify operation, path where safe, whether any change occurred
  and the next safe action. Preserve buffer/recovery state after failed save or
  crash.

Plan and test: permission denial, read-only file, disk full, symlink swap,
external modification, encoding error, invalid byte sequence, huge/binary
file, search timeout, failed atomic rename, crash, full terminal output,
broken pipe, child process stuck, LSP/DAP malformed message, Git conflict,
missing credentials, failed package update and recovery restore. No
success-shaped fallback.

## Dependencies and prerequisites

- Review existing TUI/core, history, tests, Cargo manifest, MOL license and
  `THIRD-PARTY.md` before extracting code. Preserve their provenance.
- Agree core API/extraction and versioning strategy before creating GUI
  dependency trees.
- Decide GUI backend (native Orbit Kit vs portable GTK/Qt/other) after
  compatibility, packaging, accessibility and license analysis.
- Define workspace format, subprocess trust model and extension threat model.
- Package through Debian/APT/Eclipse/PinkPkg where integrated. No app-specific
  GitHub root updater.
- No new product license is selected. Existing MOL 1.0 applies to existing
  project files as documented by the repository; do not assume it applies to
  future dependencies/assets or alter it.

## Inspiration and sources

- [Visual Studio Code documentation](https://code.visualstudio.com/docs) — workflow ideas only; no compatibility or asset reuse is implied.
- [Language Server Protocol](https://microsoft.github.io/language-server-protocol/) and [Debug Adapter Protocol](https://microsoft.github.io/debug-adapter-protocol/) — protocol references.
- [MoritzEdit upstream](https://github.com/MadeByMoritz/MoritzEdit) — existing TUI/core source to inspect; preserve upstream notices and history.
- [Orbit](https://github.com/MadeByMoritz/orbit) and [Orbit Kit source](https://github.com/MadeByMoritz/orbit/tree/main/crates/orbit-kit) — read-only optional PinkStarOS UI reference.
- [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all) — read-only and private.

## Delivery phases

1. **Fork/core audit:** map current TUI architecture, tests, license boundary,
   known defects and reusable core; make no GUI claims.
2. **Core extraction:** only after API/version decision; preserve TUI parity
   and add shared core tests.
3. **GUI editor MVP:** window, open/save, tabs, editing, search, encoding,
   settings and file tree; no plugins/debugger yet.
4. **Workspace and Git:** splits, workspace restore, project search, explicit
   Git operations and conflict UI.
5. **Terminal/LSP/debug:** separate process adapters, trust and resource limits.
6. **Optional extensibility/platforms:** only after extension security and
   licensing decisions; optional Windows GUI is not a prerequisite.
7. **Release:** Debian packaging, accessibility matrix, update through package
   manager, recovery/crash testing and support documentation.

No phase beyond documentation has started. The GUI remains unimplemented.

## Open decisions

- How much existing code can be extracted into a shared editor core without
  destabilizing the TUI.
- GUI toolkit, Orbit Kit suitability, portability and packaging dependencies.
- Workspace/session/settings schema and compatibility policy.
- File watching, indexing and large-file thresholds/resource budgets.
- Git credential helper and signing-provider integration.
- Terminal backend, shell/task trust policy and process lifecycle.
- LSP/DAP server discovery, installation ownership and version support.
- Extension isolation, capability model, distribution and marketplace (if any).
- Windows GUI scope, update distribution and accessibility platform APIs.

## Acceptance criteria

- [ ] Existing TUI builds/tests and documentation remain intact; shared-core refactoring has TUI/GUI parity tests.
- [ ] GUI launch, open/save/save-as, tabs, splits, search/replace, settings and workspace restore pass keyboard and UI tests.
- [ ] Tests cover UTF-8/UTF-16/UTF-32 as declared, LF/CRLF, final newline, undo/redo, Unicode/RTL/CJK/emoji, large/binary files and crash recovery.
- [ ] Save tests cover atomic replacement, permissions, symlink swap, read-only target, external edits, disk full and interrupted write without silent data loss.
- [ ] File tree/search tests cover destructive preview, traversal, exclusions, external changes, inaccessible directories and bounded resources.
- [ ] Git tests cover status/diff/stage/commit/push consent, missing credentials, conflicts, failed hooks and secret-redacted output.
- [ ] Terminal/LSP/DAP tests use stubs for malformed messages, timeouts, cancellation, child crash, resource limits and clean process exit.
- [ ] No GUI starts as root; workspace tasks, language servers, debuggers and extensions cannot silently gain elevated privileges.
- [ ] Keyboard-only, screen reader, high contrast, HiDPI, text scaling, small window, IME/CJK/RTL and non-color-only status pass review.
- [ ] No telemetry or marketplace dependency is present by default; extension support remains disabled until its security decision is approved.
- [ ] Existing MOL/third-party notices remain unchanged; new dependency licenses and Debian install/upgrade/remove/purge are reviewed before release.
