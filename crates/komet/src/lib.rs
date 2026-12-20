// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Komet, the terminal of the PinkStarOS desktop.
//!
//! The emulation lives in `orbit-term`; this crate draws its cells with
//! the widget kit. MoritzEdit Neo carries the parts of Komet that its
//! panel needs: the terminal view, the fonts, the settings of
//! `~/.config/pinkstaros/komet.toml` and the shell prompt. Tabs, window
//! and settings dialog stay with the Komet program of Orbit.

pub mod boxdraw;
pub mod config;
pub mod font;
pub mod keymap;
pub mod quote;
pub mod render;
pub mod shellint;
pub mod strings;
pub mod uri;
pub mod view;
pub mod zoom;

/// English texts; German is the source language.
pub const CATALOG_EN: &str = include_str!("../i18n/en.toml");

#[cfg(test)]
mod catalog_tests {
    #[test]
    fn english_catalog_is_complete() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        orbit_i18n::check::assert_complete(&src, super::CATALOG_EN);
    }
}
