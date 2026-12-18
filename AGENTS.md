# MoritzEdit Neo repository instructions

## Preserve the existing fork

- This repository contains the existing MoritzEdit TUI/CLI, Rust source,
  history, images, packaging, third-party notices and MOL 1.0 license. Keep
  them intact; never replace the project with a GUI scaffold or rebase away
  upstream history.
- Do not rewrite or remove TUI documentation, `mzed`, current install/update
  behavior, license files or third-party notices as part of Neo planning.
- The new VS-Code-like GUI is not implemented. Keep it clearly labeled as
  planned; do not imply that any GUI feature exists.
- No product code, dependency, packaging change or new license is in scope for
  the planning-only documentation change.

## Architecture and safety

- Preserve the existing TUI as a separate user-facing application. Evaluate a
  shared editor core before duplicating buffers, encodings, undo, syntax,
  search or filesystem logic.
- Do not assume Orbit Kit is suitable or licensed for this project. It exists
  in the Orbit source tree as a `publish = false` workspace crate; verify
  API, dependency, platform and license implications before proposing use.
- No root GUI or arbitrary command execution. Treat workspaces, LSP servers,
  debugger configs, extensions, terminals and Git operations as untrusted
  inputs/processes; require visible user control and least privilege.
- Save operations must not follow symlinks unexpectedly, discard unsaved data
  or silently overwrite external changes. Keep TUI behavior and its tests
  independent of future GUI work.
- Never commit credentials, private paths, editor contents, crash dumps or
  unredacted logs.

## References and process

- [Orbit](https://github.com/MadeByMoritz/orbit),
  [Orbit Kit](https://github.com/MadeByMoritz/orbit/tree/main/crates/orbit-kit)
  and [Styleguide-for-all](https://github.com/MadeByMoritz/Styleguide-for-all)
  are read-only references. Styleguide-for-all is private: no edit, push or
  PR without explicit prior permission.
- Keep design choices, dependencies and extensions explicitly undecided until
  reviewed. Do not copy VS Code branding or proprietary marketplace content.
- Preserve existing code and docs. Run focused existing checks when code is
  touched; for documentation-only changes validate links/Markdown and
  `git diff --check`.
- GUI acceptance must include keyboard-only, screen-reader, high contrast,
  scaling, IME/CJK/RTL, small-window and non-color-only status behavior.
