//! Built-in fallback palettes — the magma pair.
//!
//! Every other theme lives in the Janet theme plugins (plugins/<family>/);
//! these two stay compiled in because the editor must render before any
//! plugin loads and in builds without the Janet runtime at all.  The full
//! definitions moved to plugins/magma/main.janet — keep the two in sync.

use crate::theme::{Palette, Syntax, TerminalPalette};

pub fn builtin(name: &str) -> Option<Palette> {
    match name {
        "magma-dark" => Some(magma_dark()),
        "magma-light" => Some(magma_light()),
        _ => None,
    }
}

fn magma_dark() -> Palette {
    Palette {
        chrome: (24, 25, 28),
        surface_panel: (37, 39, 43),
        surface: (30, 31, 34),
        fill_muted: (57, 59, 64),
        fill: (67, 69, 74),
        fill_strong: (78, 81, 87),
        text_faint: (111, 115, 122),
        text_muted: (157, 160, 168),
        text_secondary: (206, 208, 214),
        text_primary: (223, 225, 229),
        accent: (234, 88, 50),
        danger: (247, 84, 100),
        success: (84, 145, 89),
        accent_muted: (200, 120, 90),
        warning: (214, 174, 88),
        border: (57, 59, 64),
        tab_active: (44, 44, 47),
        tab_hover: (37, 38, 42),
        selection: (46, 67, 110),
        syntax: Syntax {
            keyword: (207, 142, 109),
            string: (106, 171, 115),
            comment: (122, 126, 133),
            type_: (185, 188, 209),
            function: (86, 168, 245),
            variable: (188, 190, 196),
            constant: (42, 172, 184),
            operator: (169, 183, 198),
            punctuation: (169, 183, 198),
            error: (247, 84, 100),
            warning: (214, 174, 88),
        },
        terminal: TerminalPalette {
            fg: (223, 225, 229),
            bg: (30, 31, 34),
            cursor: (234, 88, 50),
            ansi: [
                (0, 0, 0),
                (250, 83, 85),
                (18, 110, 0),
                (194, 195, 0),
                (69, 129, 235),
                (250, 84, 255),
                (51, 194, 193),
                (173, 173, 173),
                (85, 85, 85),
                (251, 113, 114),
                (103, 255, 79),
                (255, 255, 0),
                (109, 157, 252),
                (251, 130, 255),
                (96, 212, 213),
                (238, 238, 238),
            ],
        },
    }
}

fn magma_light() -> Palette {
    Palette {
        chrome: (247, 248, 250),
        surface_panel: (240, 241, 244),
        surface: (255, 255, 255),
        fill_muted: (235, 236, 240),
        fill: (223, 225, 229),
        fill_strong: (207, 209, 214),
        text_faint: (140, 140, 140),
        text_muted: (108, 112, 126),
        text_secondary: (56, 58, 66),
        text_primary: (30, 31, 34),
        accent: (214, 46, 1),
        danger: (219, 59, 75),
        success: (32, 138, 60),
        accent_muted: (230, 120, 90),
        warning: (194, 125, 0),
        border: (209, 209, 209),
        tab_active: (252, 252, 253),
        tab_hover: (249, 250, 252),
        selection: (207, 224, 255),
        syntax: Syntax {
            keyword: (0, 51, 179),
            string: (6, 125, 23),
            comment: (140, 140, 140),
            type_: (0, 98, 122),
            function: (0, 98, 122),
            variable: (30, 31, 34),
            constant: (23, 80, 235),
            operator: (30, 31, 34),
            punctuation: (30, 31, 34),
            error: (219, 59, 75),
            warning: (194, 125, 0),
        },
        terminal: TerminalPalette {
            fg: (30, 31, 34),
            bg: (255, 255, 255),
            cursor: (214, 46, 1),
            ansi: [
                (0, 0, 0),
                (219, 59, 75),
                (32, 138, 60),
                (194, 125, 0),
                (53, 116, 240),
                (166, 38, 190),
                (0, 135, 175),
                (108, 112, 126),
                (140, 140, 140),
                (229, 80, 95),
                (60, 168, 88),
                (214, 152, 32),
                (90, 140, 240),
                (190, 90, 210),
                (36, 160, 200),
                (30, 31, 34),
            ],
        },
    }
}
