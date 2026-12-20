// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! Colour themes of the workbench and of code, in the PinkStarOS colours:
//! graphite surfaces, light text, pink as accent, the Komet palette for
//! code.

use orbit_kit::theme::Rgba;

const fn hex(v: u32) -> Rgba {
    Rgba::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

const fn hexa(v: u32, a: u8) -> Rgba {
    Rgba {
        r: (v >> 16) as u8,
        g: (v >> 8) as u8,
        b: v as u8,
        a,
    }
}

/// Theme kinds offered under "Farbdesign".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Dark,
    Light,
    HighContrast,
}

pub const THEMES: [(&str, Kind); 3] = [
    ("PinkStar Dark", Kind::Dark),
    ("PinkStar Light", Kind::Light),
    ("PinkStar High Contrast", Kind::HighContrast),
];

/// Colours of the workbench, named after the VS Code colour ids they
/// stand for.
#[derive(Debug, Clone)]
pub struct Colors {
    pub kind: Kind,
    pub accent: Rgba,
    pub accent_soft: Rgba,
    pub foreground: Rgba,
    pub foreground_dim: Rgba,
    pub foreground_faint: Rgba,
    pub border: Rgba,
    pub focus_border: Rgba,
    pub title_bg: Rgba,
    pub activity_bg: Rgba,
    pub activity_fg: Rgba,
    pub activity_inactive: Rgba,
    pub badge_bg: Rgba,
    pub badge_fg: Rgba,
    pub sidebar_bg: Rgba,
    pub sidebar_header: Rgba,
    pub section_header_bg: Rgba,
    pub list_hover: Rgba,
    pub list_active: Rgba,
    pub list_active_fg: Rgba,
    pub list_inactive: Rgba,
    pub list_focus_outline: Rgba,
    pub tree_guide: Rgba,
    pub editor_bg: Rgba,
    pub editor_fg: Rgba,
    pub line_number: Rgba,
    pub line_number_active: Rgba,
    pub current_line: Rgba,
    pub selection: Rgba,
    pub selection_inactive: Rgba,
    pub selection_highlight: Rgba,
    pub word_highlight: Rgba,
    pub find_match: Rgba,
    pub find_match_other: Rgba,
    pub cursor: Rgba,
    pub whitespace: Rgba,
    pub indent_guide: Rgba,
    pub indent_guide_active: Rgba,
    pub ruler: Rgba,
    pub bracket_match: Rgba,
    pub brackets: [Rgba; 3],
    pub tab_bar: Rgba,
    pub tab_active: Rgba,
    pub tab_inactive: Rgba,
    pub tab_fg: Rgba,
    pub tab_inactive_fg: Rgba,
    pub tab_border: Rgba,
    pub tab_active_top: Rgba,
    pub tab_modified: Rgba,
    pub panel_bg: Rgba,
    pub panel_border: Rgba,
    pub status_bg: Rgba,
    pub status_fg: Rgba,
    pub status_no_folder: Rgba,
    pub status_debug: Rgba,
    pub status_remote: Rgba,
    pub status_hover: Rgba,
    pub input_bg: Rgba,
    pub input_border: Rgba,
    pub input_option_active: Rgba,
    pub widget_bg: Rgba,
    pub widget_shadow: Rgba,
    pub button_bg: Rgba,
    pub button_fg: Rgba,
    pub button_hover: Rgba,
    pub button_secondary: Rgba,
    pub scrollbar: Rgba,
    pub scrollbar_hover: Rgba,
    pub scrollbar_shadow: Rgba,
    pub minimap_slider: Rgba,
    pub error: Rgba,
    pub warning: Rgba,
    pub info: Rgba,
    pub hint: Rgba,
    pub success: Rgba,
    pub git_added: Rgba,
    pub git_modified: Rgba,
    pub git_deleted: Rgba,
    pub git_untracked: Rgba,
    pub git_ignored: Rgba,
    pub git_conflict: Rgba,
    pub diff_inserted: Rgba,
    pub diff_removed: Rgba,
    pub diff_inserted_line: Rgba,
    pub diff_removed_line: Rgba,
    pub link: Rgba,
    pub folder: Rgba,
    pub breakpoint: Rgba,
    pub debug_line: Rgba,
    pub terminal_bg: Rgba,
    pub terminal_fg: Rgba,
    pub sticky_bg: Rgba,
    pub peek_bg: Rgba,
    pub menu_bg: Rgba,
    pub quick_input_bg: Rgba,
    pub welcome_bg: Rgba,
}

impl Colors {
    pub fn for_name(name: &str) -> Colors {
        match THEMES.iter().find(|(n, _)| *n == name).map(|(_, k)| *k) {
            Some(Kind::Light) => Self::light(),
            Some(Kind::HighContrast) => Self::high_contrast(),
            _ => Self::dark(),
        }
    }

    pub fn dark() -> Colors {
        let pink = hex(0xFF3D81);
        Colors {
            kind: Kind::Dark,
            accent: pink,
            accent_soft: hex(0xFF8FB3),
            foreground: hex(0xE6E3EB),
            foreground_dim: hex(0x9A9AA8),
            foreground_faint: hex(0x5E5E6C),
            border: hex(0x0B0B0F),
            focus_border: pink,
            title_bg: hex(0x131318),
            activity_bg: hex(0x131318),
            activity_fg: hex(0xF2F2F6),
            activity_inactive: hex(0x6E6E7E),
            badge_bg: pink,
            badge_fg: hex(0xFFFFFF),
            sidebar_bg: hex(0x18181E),
            sidebar_header: hex(0x9A9AA8),
            section_header_bg: hex(0x1C1C22),
            list_hover: hex(0x24242B),
            list_active: hex(0x3A1A2A),
            list_active_fg: hex(0xFFFFFF),
            list_inactive: hex(0x2A2A32),
            list_focus_outline: pink,
            tree_guide: hex(0x3A3A44),
            editor_bg: hex(0x101015),
            editor_fg: hex(0xE6E3EB),
            line_number: hex(0x5E5E6C),
            line_number_active: hex(0xE6E3EB),
            current_line: hex(0x18181F),
            selection: hex(0x5C2340),
            selection_inactive: hex(0x3A2232),
            selection_highlight: hexa(0x8C4A6A, 0x60),
            word_highlight: hexa(0x6E6E7E, 0x55),
            find_match: hex(0x8A5A12),
            find_match_other: hexa(0x8A5A12, 0x80),
            cursor: pink,
            whitespace: hex(0x3A3A44),
            indent_guide: hex(0x24242B),
            indent_guide_active: hex(0x4A4A56),
            ruler: hex(0x2A2A32),
            bracket_match: hexa(0xFF3D81, 0x40),
            brackets: [hex(0xF0C674), hex(0xDDB0FF), hex(0x6FA8F2)],
            tab_bar: hex(0x15151A),
            tab_active: hex(0x101015),
            tab_inactive: hex(0x18181E),
            tab_fg: hex(0xF2F2F6),
            tab_inactive_fg: hex(0x8A8A98),
            tab_border: hex(0x0B0B0F),
            tab_active_top: pink,
            tab_modified: hex(0xF2F2F6),
            panel_bg: hex(0x131318),
            panel_border: hex(0x2A2A32),
            status_bg: hex(0x1C1C22),
            status_fg: hex(0xC4C4D2),
            status_no_folder: hex(0x7A1535),
            status_debug: hex(0xC13A5C),
            status_remote: pink,
            status_hover: hex(0x2E2E37),
            input_bg: hex(0x0E0E12),
            input_border: hex(0x3A3A44),
            input_option_active: hexa(0xFF3D81, 0x50),
            widget_bg: hex(0x1C1C22),
            widget_shadow: hexa(0x000000, 0x90),
            button_bg: hex(0xC13A5C),
            button_fg: hex(0xFFFFFF),
            button_hover: pink,
            button_secondary: hex(0x3A3A44),
            scrollbar: hexa(0x6E6E7E, 0x55),
            scrollbar_hover: hexa(0x9A9AA8, 0x77),
            scrollbar_shadow: hexa(0x000000, 0x80),
            minimap_slider: hexa(0x9A9AA8, 0x30),
            error: hex(0xFF5C7A),
            warning: hex(0xE8A33D),
            info: hex(0x6FA8F2),
            hint: hex(0x9A9AA8),
            success: hex(0x4FB37A),
            git_added: hex(0x7DD3A0),
            git_modified: hex(0xF0C674),
            git_deleted: hex(0xE8596E),
            git_untracked: hex(0x7DD3A0),
            git_ignored: hex(0x5E5E6C),
            git_conflict: hex(0xC88CF0),
            diff_inserted: hexa(0x4FB37A, 0x40),
            diff_removed: hexa(0xE8596E, 0x40),
            diff_inserted_line: hexa(0x4FB37A, 0x20),
            diff_removed_line: hexa(0xE8596E, 0x20),
            link: hex(0xFF8FB3),
            folder: hex(0xFFC4D3),
            breakpoint: hex(0xE8596E),
            debug_line: hexa(0xF0C674, 0x40),
            terminal_bg: hex(0x101015),
            terminal_fg: hex(0xE6E3EB),
            sticky_bg: hex(0x15151B),
            peek_bg: hex(0x141419),
            menu_bg: hex(0x1C1C22),
            quick_input_bg: hex(0x1C1C22),
            welcome_bg: hex(0x101015),
        }
    }

    pub fn light() -> Colors {
        let pink = hex(0xD81B60);
        let mut c = Self::dark();
        c.kind = Kind::Light;
        c.accent = pink;
        c.accent_soft = hex(0xC13A5C);
        c.foreground = hex(0x1C1C22);
        c.foreground_dim = hex(0x5E5E6C);
        c.foreground_faint = hex(0x9A9AA8);
        c.border = hex(0xD4D4DE);
        c.focus_border = pink;
        c.title_bg = hex(0xECECF2);
        c.activity_bg = hex(0xE4E4EC);
        c.activity_fg = hex(0x1C1C22);
        c.activity_inactive = hex(0x8A8A98);
        c.sidebar_bg = hex(0xF4F4F8);
        c.sidebar_header = hex(0x4A4A56);
        c.section_header_bg = hex(0xECECF2);
        c.list_hover = hex(0xE8E8EE);
        c.list_active = hex(0xFFD6E4);
        c.list_active_fg = hex(0x0B0B0F);
        c.list_inactive = hex(0xE2E2EA);
        c.tree_guide = hex(0xC4C4D2);
        c.editor_bg = hex(0xFFFFFF);
        c.editor_fg = hex(0x1C1C22);
        c.line_number = hex(0x9A9AA8);
        c.line_number_active = hex(0x1C1C22);
        c.current_line = hex(0xF6F4F8);
        c.selection = hex(0xFFC4D3);
        c.selection_inactive = hex(0xF2DCE5);
        c.selection_highlight = hexa(0xFF8FB3, 0x50);
        c.word_highlight = hexa(0x9A9AA8, 0x40);
        c.find_match = hex(0xF7D48A);
        c.find_match_other = hexa(0xF7D48A, 0x90);
        c.cursor = pink;
        c.whitespace = hex(0xC4C4D2);
        c.indent_guide = hex(0xE4E4EC);
        c.indent_guide_active = hex(0xB0B0BE);
        c.ruler = hex(0xE4E4EC);
        c.brackets = [hex(0xB07A00), hex(0x8A3FC0), hex(0x2A6FD0)];
        c.tab_bar = hex(0xECECF2);
        c.tab_active = hex(0xFFFFFF);
        c.tab_inactive = hex(0xE4E4EC);
        c.tab_fg = hex(0x1C1C22);
        c.tab_inactive_fg = hex(0x6E6E7E);
        c.tab_border = hex(0xD4D4DE);
        c.tab_modified = hex(0x1C1C22);
        c.panel_bg = hex(0xF8F8FB);
        c.panel_border = hex(0xD4D4DE);
        c.status_bg = hex(0xE4E4EC);
        c.status_fg = hex(0x2A2A32);
        c.status_hover = hex(0xD4D4DE);
        c.input_bg = hex(0xFFFFFF);
        c.input_border = hex(0xC4C4D2);
        c.widget_bg = hex(0xF4F4F8);
        c.widget_shadow = hexa(0x000000, 0x40);
        c.button_secondary = hex(0xD4D4DE);
        c.scrollbar = hexa(0x6E6E7E, 0x40);
        c.scrollbar_hover = hexa(0x4A4A56, 0x60);
        c.scrollbar_shadow = hexa(0x000000, 0x30);
        c.minimap_slider = hexa(0x6E6E7E, 0x30);
        c.error = hex(0xD0244A);
        c.warning = hex(0xB06A00);
        c.info = hex(0x2A6FD0);
        c.git_added = hex(0x2E8A57);
        c.git_modified = hex(0x9A6A00);
        c.git_deleted = hex(0xC0304A);
        c.git_untracked = hex(0x2E8A57);
        c.git_ignored = hex(0x9A9AA8);
        c.link = hex(0xC13A5C);
        c.folder = hex(0xC13A5C);
        c.terminal_bg = hex(0xFFFFFF);
        c.terminal_fg = hex(0x1C1C22);
        c.sticky_bg = hex(0xF8F8FB);
        c.peek_bg = hex(0xF4F4F8);
        c.menu_bg = hex(0xF4F4F8);
        c.quick_input_bg = hex(0xF4F4F8);
        c.welcome_bg = hex(0xFFFFFF);
        c
    }

    pub fn high_contrast() -> Colors {
        let mut c = Self::dark();
        c.kind = Kind::HighContrast;
        c.border = hex(0xFF3D81);
        c.foreground = hex(0xFFFFFF);
        c.foreground_dim = hex(0xE6E3EB);
        c.editor_bg = hex(0x000000);
        c.sidebar_bg = hex(0x000000);
        c.activity_bg = hex(0x000000);
        c.title_bg = hex(0x000000);
        c.panel_bg = hex(0x000000);
        c.status_bg = hex(0x000000);
        c.tab_bar = hex(0x000000);
        c.tab_active = hex(0x000000);
        c.tab_inactive = hex(0x000000);
        c.current_line = hex(0x000000);
        c.line_number = hex(0xC4C4D2);
        c.selection = hex(0x7A1535);
        c.list_active = hex(0x000000);
        c.list_hover = hex(0x000000);
        c.terminal_bg = hex(0x000000);
        c.widget_bg = hex(0x000000);
        c.menu_bg = hex(0x000000);
        c.quick_input_bg = hex(0x000000);
        c.welcome_bg = hex(0x000000);
        c.input_border = hex(0xFF3D81);
        c
    }

    pub fn is_light(&self) -> bool {
        self.kind == Kind::Light
    }
}

/// Token colour rules: TextMate scope selectors and colours.
pub fn token_rules(kind: Kind) -> Vec<(&'static str, Rgba, bool, bool)> {
    // (selector, colour, bold, italic)
    if kind == Kind::Light {
        return vec![
            ("comment, punctuation.definition.comment", hex(0x7A7A8A), false, true),
            ("keyword, keyword.control, keyword.other.special-method", hex(0xC2185B), false, false),
            ("keyword.operator", hex(0x4A4A56), false, false),
            ("keyword.operator.new, keyword.operator.expression, keyword.operator.logical.python, keyword.operator.word", hex(0xC2185B), false, false),
            ("storage, storage.type, storage.modifier", hex(0x8A3FC0), false, false),
            ("string, string.quoted, punctuation.definition.string", hex(0xA35A00), false, false),
            ("constant.character.escape, string.regexp", hex(0xC0304A), false, false),
            ("constant.numeric, constant.language, constant.character, support.constant", hex(0x6A3FB0), false, false),
            ("entity.name.function, support.function, meta.function-call entity.name.function, variable.function", hex(0x1E5FB4), false, false),
            ("entity.name.type, entity.name.class, entity.name.struct, entity.name.enum, entity.name.trait, support.type, support.class, entity.other.inherited-class, storage.type.class.jsdoc", hex(0x00838F), false, false),
            ("entity.name.namespace, entity.name.module, entity.name.package", hex(0x2E8A57), false, false),
            ("variable.parameter", hex(0x2A2A32), false, true),
            ("variable.language, variable.language.self, variable.language.this", hex(0xC2185B), false, true),
            ("entity.name.tag", hex(0xC2185B), false, false),
            ("entity.other.attribute-name", hex(0x00838F), false, false),
            ("meta.decorator, entity.name.function.decorator, meta.annotation, storage.type.annotation, punctuation.decorator", hex(0x2E8A57), false, false),
            ("entity.name.function.macro, support.function.macro, entity.name.macro", hex(0x2E8A57), false, false),
            ("support.type.property-name, meta.object-literal.key, entity.name.tag.yaml, meta.mapping.key string", hex(0x1E5FB4), false, false),
            ("markup.heading, entity.name.section", hex(0xC2185B), true, false),
            ("markup.bold", hex(0x1C1C22), true, false),
            ("markup.italic", hex(0x1C1C22), false, true),
            ("markup.underline.link, string.other.link", hex(0xC13A5C), false, false),
            ("markup.inline.raw, markup.raw", hex(0xA35A00), false, false),
            ("markup.inserted", hex(0x2E8A57), false, false),
            ("markup.deleted", hex(0xC0304A), false, false),
            ("markup.changed", hex(0x9A6A00), false, false),
            ("invalid, invalid.illegal", hex(0xC0304A), false, false),
            ("punctuation.section.embedded, punctuation.definition.template-expression", hex(0xC2185B), false, false),
        ];
    }
    vec![
        ("comment, punctuation.definition.comment", hex(0x6E6E7E), false, true),
        ("keyword, keyword.control, keyword.other.special-method", hex(0xFF8FB3), false, false),
        ("keyword.operator", hex(0xC8C5D0), false, false),
        ("keyword.operator.new, keyword.operator.expression, keyword.operator.logical.python, keyword.operator.word", hex(0xFF8FB3), false, false),
        ("storage, storage.type, storage.modifier", hex(0xDDB0FF), false, false),
        ("string, string.quoted, punctuation.definition.string", hex(0xF0C674), false, false),
        ("constant.character.escape, string.regexp", hex(0xFF7D90), false, false),
        ("constant.numeric, constant.language, constant.character, support.constant", hex(0xC88CF0), false, false),
        ("entity.name.function, support.function, meta.function-call entity.name.function, variable.function", hex(0x98C2FF), false, false),
        ("entity.name.type, entity.name.class, entity.name.struct, entity.name.enum, entity.name.trait, support.type, support.class, entity.other.inherited-class, storage.type.class.jsdoc", hex(0x5ECFD6), false, false),
        ("entity.name.namespace, entity.name.module, entity.name.package", hex(0xA3E8BE), false, false),
        ("variable.parameter", hex(0xF5F3F8), false, true),
        ("variable.language, variable.language.self, variable.language.this", hex(0xFF8FB3), false, true),
        ("entity.name.tag", hex(0xFF8FB3), false, false),
        ("entity.other.attribute-name", hex(0x8DE6EB), false, false),
        ("meta.decorator, entity.name.function.decorator, meta.annotation, storage.type.annotation, punctuation.decorator", hex(0x7DD3A0), false, false),
        ("entity.name.function.macro, support.function.macro, entity.name.macro", hex(0x7DD3A0), false, false),
        ("support.type.property-name, meta.object-literal.key, entity.name.tag.yaml, meta.mapping.key string", hex(0x98C2FF), false, false),
        ("markup.heading, entity.name.section", hex(0xFF3D81), true, false),
        ("markup.bold", hex(0xF5F3F8), true, false),
        ("markup.italic", hex(0xF5F3F8), false, true),
        ("markup.underline.link, string.other.link", hex(0xFF8FB3), false, false),
        ("markup.inline.raw, markup.raw", hex(0xF0C674), false, false),
        ("markup.quote", hex(0x9A9AA8), false, true),
        ("markup.list punctuation.definition.list", hex(0xFF8FB3), false, false),
        ("markup.inserted", hex(0x7DD3A0), false, false),
        ("markup.deleted", hex(0xE8596E), false, false),
        ("markup.changed", hex(0xF0C674), false, false),
        ("invalid, invalid.illegal", hex(0xE8596E), false, false),
        ("punctuation.section.embedded, punctuation.definition.template-expression", hex(0xFF8FB3), false, false),
    ]
}

/// ANSI palette of the integrated terminal (Komet's colours).
pub const ANSI: [u32; 16] = [
    0x1E1E26, 0xE8596E, 0x7DD3A0, 0xF0C674, 0x6FA8F2, 0xC88CF0, 0x5ECFD6, 0xC8C5D0, 0x4C4B5A,
    0xFF7D90, 0xA3E8BE, 0xFFDB99, 0x98C2FF, 0xDDB0FF, 0x8DE6EB, 0xF5F3F8,
];
