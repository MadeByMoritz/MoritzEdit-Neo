// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The icons of the workbench, drawn for MoritzEdit Neo as small SVGs on a
//! 16 unit grid. They are registered in the kit's icon cache once per
//! colour they are drawn in, so themes can tint them.

use orbit_kit::geom::Rect;
use orbit_kit::painter::Painter;
use orbit_kit::theme::Rgba;

/// Path data (and simple shapes) per icon, drawn with `currentColor`.
fn body(name: &str) -> Option<&'static str> {
    Some(match name {
        "files" => {
            r#"<path d="M4 1.5h5.5L13 5v9.5H4z M9.5 1.5V5H13" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><path d="M2 4v11.5h8" fill="none" stroke="currentColor" stroke-width="1.2"/>"#
        }
        "search" => {
            r#"<circle cx="9.5" cy="6.5" r="4.5" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M6.3 9.7L1.5 14.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>"#
        }
        "scm" => {
            r#"<circle cx="4" cy="3" r="1.8" fill="none" stroke="currentColor" stroke-width="1.2"/><circle cx="4" cy="13" r="1.8" fill="none" stroke="currentColor" stroke-width="1.2"/><circle cx="12" cy="5" r="1.8" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M4 4.8v6.4 M12 6.8c0 3-8 2-8 4.4" fill="none" stroke="currentColor" stroke-width="1.2"/>"#
        }
        "debug" => {
            r#"<path d="M3.5 2.5v11l9-5.5z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><circle cx="11.5" cy="11.5" r="2.6" fill="currentColor"/>"#
        }
        "dual" => {
            r#"<rect x="1.5" y="2.5" width="5.5" height="11" rx="1" fill="none" stroke="currentColor" stroke-width="1.2"/><rect x="9" y="2.5" width="5.5" height="11" rx="1" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M3 5.5h2.5 M3 8h2.5 M10.5 5.5H13 M10.5 8H13" stroke="currentColor" stroke-width="1"/>"#
        }
        "outline" => {
            r#"<path d="M2 3h3 M2 8h3 M2 13h3 M7 3h7 M8.5 8h5.5 M8.5 13h5.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#
        }
        "gear" => {
            r#"<circle cx="8" cy="8" r="2.2" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M8 1.5v2 M8 12.5v2 M1.5 8h2 M12.5 8h2 M3.4 3.4l1.4 1.4 M11.2 11.2l1.4 1.4 M3.4 12.6l1.4-1.4 M11.2 4.8l1.4-1.4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/><circle cx="8" cy="8" r="4.6" fill="none" stroke="currentColor" stroke-width="1.2"/>"#
        }
        "close" => {
            r#"<path d="M4 4l8 8 M12 4l-8 8" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#
        }
        "dot" => r#"<circle cx="8" cy="8" r="3.5" fill="currentColor"/>"#,
        "chevron-right" => {
            r#"<path d="M6 3.5L10.5 8 6 12.5" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "chevron-down" => {
            r#"<path d="M3.5 6L8 10.5 12.5 6" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "chevron-up" => {
            r#"<path d="M3.5 10L8 5.5 12.5 10" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "chevron-left" => {
            r#"<path d="M10 3.5L5.5 8 10 12.5" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "arrow-up" => {
            r#"<path d="M8 13.5v-11 M3.5 7L8 2.5 12.5 7" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "arrow-down" => {
            r#"<path d="M8 2.5v11 M3.5 9L8 13.5 12.5 9" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "arrow-left" => {
            r#"<path d="M13.5 8h-11 M7 3.5L2.5 8 7 12.5" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "arrow-right" => {
            r#"<path d="M2.5 8h11 M9 3.5L13.5 8 9 12.5" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "new-file" => {
            r#"<path d="M3 1.5h5.5L12 5v4 M8.5 1.5V5H12 M3 1.5v13h5" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><path d="M12 10.5v5 M9.5 13h5" stroke="currentColor" stroke-width="1.3"/>"#
        }
        "new-folder" => {
            r#"<path d="M1.5 3.5h4l1.5 1.5h7.5v3 M1.5 3.5v9.5h7" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><path d="M12 10v5 M9.5 12.5h5" stroke="currentColor" stroke-width="1.3"/>"#
        }
        "refresh" => {
            r#"<path d="M13 8a5 5 0 1 1-1.5-3.6" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/><path d="M12 1.5v3.2H8.8" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "collapse-all" => {
            r#"<rect x="4.5" y="4.5" width="9" height="9" fill="none" stroke="currentColor" stroke-width="1.1"/><path d="M2.5 11.5v-9h9 M6.5 9h5" stroke="currentColor" stroke-width="1.1" fill="none"/>"#
        }
        "split" => {
            r#"<rect x="1.5" y="2.5" width="13" height="11" rx="1" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M8 2.5v11" stroke="currentColor" stroke-width="1.2"/>"#
        }
        "split-down" => {
            r#"<rect x="1.5" y="2.5" width="13" height="11" rx="1" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M1.5 8h13" stroke="currentColor" stroke-width="1.2"/>"#
        }
        "more" => {
            r#"<circle cx="3" cy="8" r="1.2" fill="currentColor"/><circle cx="8" cy="8" r="1.2" fill="currentColor"/><circle cx="13" cy="8" r="1.2" fill="currentColor"/>"#
        }
        "plus" => {
            r#"<path d="M8 2.5v11 M2.5 8h11" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#
        }
        "minus" => {
            r#"<path d="M2.5 8h11" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#
        }
        "trash" => {
            r#"<path d="M2.5 4h11 M6 4V2.5h4V4 M4 4l.8 10h6.4L12 4 M6.7 6.5v5 M9.3 6.5v5" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>"#
        }
        "keyboard" => {
            r#"<rect x="1.5" y="4" width="13" height="8.5" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M4 6.8h1 M7.5 6.8h1 M11 6.8h1 M4 9.8h8" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#
        }
        "terminal" => {
            r#"<rect x="1.5" y="2.5" width="13" height="11" rx="1" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M4 6l2.5 2L4 10 M8 10.5h4" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#
        }
        "maximize" => {
            r#"<path d="M3.5 10L8 5.5 12.5 10" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "restore" => {
            r#"<path d="M3.5 6L8 10.5 12.5 6" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "case" => {
            r#"<path d="M1.5 12.5L4.5 3.5 7.5 12.5 M2.6 9.5h3.8" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><path d="M13.5 8.5v4 M13.5 10.5a2 2 0 1 1 0-.1" fill="none" stroke="currentColor" stroke-width="1.2"/>"#
        }
        "word" => {
            r#"<path d="M2 4v8 M2 9.5a2.3 2.3 0 1 0 0-.1 M14 9.5a2.3 2.3 0 1 0-4.6 0 2.3 2.3 0 0 0 4.6 0z" fill="none" stroke="currentColor" stroke-width="1.1"/><path d="M1 14.5h14" stroke="currentColor" stroke-width="1.1"/>"#
        }
        "regex" => {
            r#"<path d="M10.5 2v6 M8 3.5l5 3 M13 3.5l-5 3" stroke="currentColor" stroke-width="1.2"/><rect x="2" y="10" width="3.5" height="3.5" fill="currentColor"/>"#
        }
        "preserve-case" => {
            r#"<path d="M1 12.5L4 3.5 7 12.5 M2.1 9.5h3.8 M9 3.5v9h2.8a2.2 2.2 0 0 0 0-4.5H9 M9 3.5h2.4a2 2 0 0 1 0 4" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/>"#
        }
        "replace" => {
            r#"<path d="M3 4h6 M3 4l2-2 M3 4l2 2 M13 12H7 M13 12l-2-2 M13 12l-2 2" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#
        }
        "replace-all" => {
            r#"<path d="M2 3h6 M2 3l2-2 M2 3l2 2 M2 7h6 M14 12H8 M14 12l-2-2 M14 12l-2 2" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#
        }
        "selection" => {
            r#"<path d="M2 3h12 M2 7h12 M2 11h7" stroke="currentColor" stroke-width="1.2"/><rect x="10" y="9.5" width="4.5" height="5" fill="none" stroke="currentColor" stroke-width="1"/>"#
        }
        "filter" => {
            r#"<path d="M1.5 2.5h13L9.5 8.5v5l-3 1.5v-6.5z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>"#
        }
        "check" => {
            r#"<path d="M2.5 8.5L6 12l7.5-8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "error" => {
            r#"<circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M5.6 5.6l4.8 4.8 M10.4 5.6l-4.8 4.8" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#
        }
        "warning" => {
            r#"<path d="M8 1.8L15 14H1z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><path d="M8 6v4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/><circle cx="8" cy="12" r=".9" fill="currentColor"/>"#
        }
        "info" => {
            r#"<circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M8 7v4.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/><circle cx="8" cy="4.8" r=".9" fill="currentColor"/>"#
        }
        "bell" => {
            r#"<path d="M3.5 11.5h9l-1.2-1.8V6.5a3.3 3.3 0 0 0-6.6 0v3.2z M6.5 13a1.5 1.5 0 0 0 3 0" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>"#
        }
        "branch" => {
            r#"<circle cx="4.5" cy="3" r="1.6" fill="none" stroke="currentColor" stroke-width="1.2"/><circle cx="4.5" cy="13" r="1.6" fill="none" stroke="currentColor" stroke-width="1.2"/><circle cx="11.5" cy="5" r="1.6" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M4.5 4.6v6.8 M11.5 6.6c0 2.8-7 2.4-7 4.6" fill="none" stroke="currentColor" stroke-width="1.2"/>"#
        }
        "sync" => {
            r#"<path d="M2.5 7a5.5 5.5 0 0 1 9.8-2.5 M13.5 9a5.5 5.5 0 0 1-9.8 2.5" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/><path d="M12.8 1.8v2.9H9.9 M3.2 14.2v-2.9h2.9" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "play" => r#"<path d="M4.5 2.5v11l8.5-5.5z" fill="currentColor"/>"#,
        "stop" => r#"<rect x="3.5" y="3.5" width="9" height="9" rx="1" fill="currentColor"/>"#,
        "pause" => {
            r#"<rect x="4" y="3" width="2.6" height="10" fill="currentColor"/><rect x="9.4" y="3" width="2.6" height="10" fill="currentColor"/>"#
        }
        "continue" => {
            r#"<rect x="2.5" y="3" width="2" height="10" fill="currentColor"/><path d="M6.5 3v10l7-5z" fill="currentColor"/>"#
        }
        "step-over" => {
            r#"<path d="M2.5 9a5.5 5.5 0 0 1 10.5-2 M13.5 3.5v3.7H9.8" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/><circle cx="8" cy="13" r="1.6" fill="currentColor"/>"#
        }
        "step-into" => {
            r#"<path d="M8 1.5v7.5 M5 6l3 3 3-3" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/><circle cx="8" cy="13" r="1.6" fill="currentColor"/>"#
        }
        "step-out" => {
            r#"<path d="M8 9.5V2 M5 5l3-3 3 3" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/><circle cx="8" cy="13" r="1.6" fill="currentColor"/>"#
        }
        "restart" => {
            r#"<path d="M3 8a5 5 0 1 0 1.6-3.7" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/><path d="M4 1.5v3.2h3.2" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "breakpoint" => r#"<circle cx="8" cy="8" r="4.5" fill="currentColor"/>"#,
        "folder" => {
            r#"<path d="M1.5 3.5h4.5l1.5 1.5h7v8.5h-13z" fill="currentColor" fill-opacity=".9"/>"#
        }
        "folder-open" => {
            r#"<path d="M1.5 3.5h4.5l1.5 1.5h6v2" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M1.5 13.5V3.5 M1.5 13.5l2.5-6h11l-2.5 6z" fill="currentColor" fill-opacity=".9"/>"#
        }
        "file" => {
            r#"<path d="M3.5 1.5h6l3 3v10h-9z" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/><path d="M9.5 1.5v3h3" fill="none" stroke="currentColor" stroke-width="1.1"/>"#
        }
        "file-code" => {
            r#"<path d="M3.5 1.5h6l3 3v10h-9z" fill="currentColor" fill-opacity=".22" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/><path d="M6.6 7.5L5 9.5l1.6 2 M9.4 7.5l1.6 2-1.6 2" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linecap="round"/>"#
        }
        "file-text" => {
            r#"<path d="M3.5 1.5h6l3 3v10h-9z" fill="currentColor" fill-opacity=".18" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/><path d="M5.5 7.5h5 M5.5 9.5h5 M5.5 11.5h3" stroke="currentColor" stroke-width="1"/>"#
        }
        "file-media" => {
            r#"<path d="M3.5 1.5h6l3 3v10h-9z" fill="currentColor" fill-opacity=".18" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/><path d="M4.5 12.5l2.5-3 1.5 1.5 1.5-2 1.5 3.5z" fill="currentColor"/>"#
        }
        "file-config" => {
            r#"<path d="M3.5 1.5h6l3 3v10h-9z" fill="currentColor" fill-opacity=".18" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/><circle cx="8" cy="10" r="1.8" fill="none" stroke="currentColor" stroke-width="1.1"/>"#
        }
        "symbol-method" => {
            r#"<path d="M8 1.8l5.5 3.1v6.2L8 14.2 2.5 11.1V4.9z M2.5 4.9L8 8l5.5-3.1 M8 8v6.2" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/>"#
        }
        "symbol-class" => {
            r#"<path d="M4 6.5L7 3.5 9.5 6 6.5 9z M9.5 9.5l2-2 2.5 2.5-2 2z M6.5 9l3 .5 M9.5 6l.2 1.5" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/>"#
        }
        "symbol-variable" => {
            r#"<path d="M2 4.5l6-3 6 3v7l-6 3-6-3z" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/><path d="M5 6.5l3 1.5 3-1.5" fill="none" stroke="currentColor" stroke-width="1.1"/>"#
        }
        "symbol-field" => {
            r#"<path d="M2 5l6-3 6 3-6 3z M2 5v6l6 3 6-3V5" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/>"#
        }
        "symbol-enum" => {
            r#"<rect x="1.5" y="2.5" width="7" height="6" fill="none" stroke="currentColor" stroke-width="1.1"/><rect x="7.5" y="7.5" width="7" height="6" fill="none" stroke="currentColor" stroke-width="1.1"/>"#
        }
        "symbol-interface" => {
            r#"<circle cx="4.5" cy="8" r="2.5" fill="none" stroke="currentColor" stroke-width="1.1"/><path d="M7 8h7" stroke="currentColor" stroke-width="1.1"/>"#
        }
        "symbol-constant" => {
            r#"<rect x="2" y="3" width="12" height="10" rx="1" fill="none" stroke="currentColor" stroke-width="1.1"/><path d="M5 6.5h6 M5 9.5h6" stroke="currentColor" stroke-width="1.1"/>"#
        }
        "symbol-module" => {
            r#"<path d="M5.5 2.5c-2 0-2 1-2 2.5s-1 2-2 3c1 1 2 1.5 2 3s0 2.5 2 2.5 M10.5 2.5c2 0 2 1 2 2.5s1 2 2 3c-1 1-2 1.5-2 3s0 2.5-2 2.5" fill="none" stroke="currentColor" stroke-width="1.1"/>"#
        }
        "symbol-keyword" => {
            r#"<path d="M2 4.5h12 M2 8h4 M8 8h6 M2 11.5h7" stroke="currentColor" stroke-width="1.2"/>"#
        }
        "symbol-snippet" => {
            r#"<path d="M3 2.5h10v11H3z" fill="none" stroke="currentColor" stroke-width="1.1" stroke-dasharray="2 1.4"/><path d="M5.5 6h5 M5.5 9h5" stroke="currentColor" stroke-width="1.1"/>"#
        }
        "symbol-text" => r#"<path d="M3 4h10 M8 4v9" stroke="currentColor" stroke-width="1.3"/>"#,
        "symbol-property" => {
            r#"<path d="M12.5 2.5a3 3 0 0 0-4 4l-6 6 1 1 6-6a3 3 0 0 0 4-4l-2 2-1-1z" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/>"#
        }
        "clear-all" => {
            r#"<path d="M2 4h9 M2 7.5h9 M2 11h5 M10 10l4 4 M14 10l-4 4" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#
        }
        "kill" => {
            r#"<path d="M2.5 4h11 M6 4V2.5h4V4 M4 4l.8 10h6.4L12 4" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>"#
        }
        "lightbulb" => {
            r#"<path d="M5.5 11.5h5 M6 13.5h4 M5.5 11c0-1.5-2-2.5-2-5a4.5 4.5 0 0 1 9 0c0 2.5-2 3.5-2 5" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>"#
        }
        "pin" => {
            r#"<path d="M9.5 1.5l5 5-2 .5-3 3 .5 3-1.5 1.5-3-3-3.5 3.5 M5.5 9L2.5 6 4 4.5l3 .5 3-3z" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/>"#
        }
        "history" => {
            r#"<circle cx="8" cy="8" r="5.8" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M8 4.5V8l2.5 1.8" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#
        }
        "discard" => {
            r#"<path d="M3.5 6.5h6.5a3.5 3.5 0 0 1 0 7H6 M6 3.5L3 6.5l3 3" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "go-to-file" => {
            r#"<path d="M3.5 1.5h6l3 3v10h-9z" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/><path d="M5.5 9.5h5 M8.5 7.5l2 2-2 2" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linecap="round"/>"#
        }
        "list-tree" => {
            r#"<path d="M2 3h6 M5 3v8h4 M5 7h4 M10.5 7h3.5 M10.5 11h3.5" stroke="currentColor" stroke-width="1.2" fill="none"/>"#
        }
        "list-flat" => {
            r#"<path d="M2 4h12 M2 8h12 M2 12h12" stroke="currentColor" stroke-width="1.2"/>"#
        }
        "home" => {
            r#"<path d="M2 8l6-5.5L14 8 M3.5 6.5v7.5h3.5v-4h2v4h3.5V6.5" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>"#
        }
        "eye" => {
            r#"<path d="M1 8s2.5-5 7-5 7 5 7 5-2.5 5-7 5-7-5-7-5z" fill="none" stroke="currentColor" stroke-width="1.2"/><circle cx="8" cy="8" r="2.2" fill="currentColor"/>"#
        }
        "wrap" => {
            r#"<path d="M2 3.5h12 M2 7.5h10a2.5 2.5 0 0 1 0 5H8 M9.5 10.5l-2 2 2 2 M2 12.5h3" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#
        }
        "layout-panel" => {
            r#"<rect x="1.5" y="2.5" width="13" height="11" rx="1" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M1.5 9.5h13" stroke="currentColor" stroke-width="1.2"/>"#
        }
        "layout-sidebar" => {
            r#"<rect x="1.5" y="2.5" width="13" height="11" rx="1" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M5.5 2.5v11" stroke="currentColor" stroke-width="1.2"/>"#
        }
        "edit" => {
            r#"<path d="M11 2l3 3-8.5 8.5H2.5v-3z M9.5 3.5l3 3" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>"#
        }
        "open-preview" => {
            r#"<rect x="1.5" y="2.5" width="13" height="11" rx="1" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M8 2.5v11 M10 6h3 M10 8.5h3 M10 11h2" stroke="currentColor" stroke-width="1.1"/>"#
        }
        "commit" => {
            r#"<circle cx="8" cy="8" r="2.8" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M1 8h4.2 M10.8 8H15" stroke="currentColor" stroke-width="1.3"/>"#
        }
        "cloud-upload" => {
            r#"<path d="M4.5 12.5a3 3 0 0 1-.5-6 4.5 4.5 0 0 1 8.7.7 2.7 2.7 0 0 1-.2 5.3 M8 14V8 M6 10l2-2 2 2" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "star" => {
            r#"<path d="M8 1.5l1.9 4.1 4.6.5-3.4 3.1 1 4.5L8 11.4 3.9 13.7l1-4.5L1.5 6.1l4.6-.5z" fill="currentColor"/>"#
        }
        "account" => {
            r#"<circle cx="8" cy="5.5" r="3" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M2.5 14.5a5.5 5.5 0 0 1 11 0" fill="none" stroke="currentColor" stroke-width="1.2"/>"#
        }
        "zen" => {
            r#"<path d="M2 6V2h4 M10 2h4v4 M14 10v4h-4 M6 14H2v-4" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#
        }
        "lock" => {
            r#"<rect x="3" y="7" width="10" height="7" rx="1" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M5 7V5a3 3 0 0 1 6 0v2" fill="none" stroke="currentColor" stroke-width="1.2"/>"#
        }
        "upload" => {
            r#"<path d="M8 11V2.5 M4.5 6L8 2.5 11.5 6 M2.5 13.5h11" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        "download" => {
            r#"<path d="M8 2.5V11 M4.5 7.5L8 11l3.5-3.5 M2.5 13.5h11" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#
        }
        _ => return None,
    })
}

fn hex(c: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

/// The cache name of an icon in a colour, registering it on first use.
pub fn named(p: &mut Painter<'_>, name: &str, color: Rgba) -> Option<String> {
    let key = format!("neo-{name}-{}", hex(color));
    let icons = &mut p.resources().icons;
    if !icons.contains(&key) {
        let body = body(name)?;
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" color="{}">{}</svg>"#,
            hex(color),
            body
        );
        icons.register(&key, &svg);
    }
    Some(key)
}

/// Draw an icon centred in `r` in `color`.
pub fn draw(p: &mut Painter<'_>, r: Rect, name: &str, color: Rgba) {
    if let Some(key) = named(p, name, color) {
        let opacity = f32::from(color.a) / 255.0;
        p.icon(r, &key, opacity);
    }
}

/// Icon and colour for a file, after its language or kind.
pub fn file_icon(name: &str) -> (&'static str, Rgba) {
    let lower = name.to_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    let c = |v: u32| Rgba::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
    match ext {
        "py" | "pyw" | "pyi" => ("file-code", c(0x6FA8F2)),
        "rs" => ("file-code", c(0xF0A070)),
        "js" | "mjs" | "cjs" | "jsx" => ("file-code", c(0xF0C674)),
        "ts" | "tsx" | "mts" | "cts" => ("file-code", c(0x5E9CF0)),
        "c" | "h" => ("file-code", c(0x98C2FF)),
        "cpp" | "cc" | "cxx" | "hpp" | "hh" => ("file-code", c(0xC88CF0)),
        "cs" => ("file-code", c(0x7DD3A0)),
        "java" | "kt" | "kts" | "scala" => ("file-code", c(0xE8596E)),
        "go" => ("file-code", c(0x5ECFD6)),
        "rb" | "erb" => ("file-code", c(0xE8596E)),
        "php" => ("file-code", c(0xA9A2E8)),
        "html" | "htm" | "xhtml" => ("file-code", c(0xF08A5D)),
        "css" | "scss" | "sass" | "less" => ("file-code", c(0x6FA8F2)),
        "json" | "jsonc" => ("file-config", c(0xF0C674)),
        "toml" | "yaml" | "yml" | "ini" | "cfg" | "conf" | "env" | "lock" => {
            ("file-config", c(0x9A9AA8))
        }
        "md" | "markdown" | "rst" | "adoc" => ("file-text", c(0x6FA8F2)),
        "txt" | "log" => ("file-text", c(0xC4C4D2)),
        "sh" | "bash" | "zsh" | "fish" => ("file-code", c(0x7DD3A0)),
        "lua" => ("file-code", c(0x6FA8F2)),
        "svg" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" => {
            ("file-media", c(0xC88CF0))
        }
        "xml" => ("file-code", c(0xF08A5D)),
        "sql" => ("file-code", c(0xF0C674)),
        "zig" => ("file-code", c(0xF0A070)),
        "hs" | "ml" | "ex" | "exs" | "erl" | "clj" | "elm" => ("file-code", c(0xC88CF0)),
        "dart" | "swift" => ("file-code", c(0x5ECFD6)),
        "vue" | "svelte" => ("file-code", c(0x7DD3A0)),
        _ => match lower.as_str() {
            "makefile" | "dockerfile" | "cmakelists.txt" | "cargo.toml" | "package.json" => {
                ("file-config", c(0xFF8FB3))
            }
            ".gitignore" | ".gitattributes" | ".editorconfig" => ("file-config", c(0x6E6E7E)),
            "license" | "license.md" | "readme" | "readme.md" | "mol1.0.txt" => {
                ("file-text", c(0xFF8FB3))
            }
            _ => ("file", c(0xC4C4D2)),
        },
    }
}
