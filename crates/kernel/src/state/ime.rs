//! IME (Input Method Editor) composition / preedit state.

use crate::render::surface::{Style, Surface};
use crate::state::Editor;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImeState {
    /// Active preedit text being composed (empty when inactive).
    pub preedit: String,
    /// Optional selection / caret range inside `preedit` (byte offsets).
    pub cursor_range: Option<(usize, usize)>,
}

impl ImeState {
    pub fn is_active(&self) -> bool {
        !self.preedit.is_empty()
    }

    pub fn set_preedit(&mut self, text: String, cursor_range: Option<(usize, usize)>) {
        self.preedit = text;
        self.cursor_range = cursor_range;
    }

    pub fn clear(&mut self) {
        self.preedit.clear();
        self.cursor_range = None;
    }
}

/// Paint the active IME preedit composition string underlined at `(x, y)`.
pub fn paint_ime_preedit(
    editor: &Editor,
    surface: &mut Surface,
    x: u16,
    y: u16,
    max_x: u16,
) {
    if !editor.ime.is_active() {
        return;
    }
    let style = Style {
        fg: editor.theme_color("default-fg"),
        bg: editor.theme_color("selection"),
        underline: true,
        ..Default::default()
    };
    let mut cx = x;
    for ch in editor.ime.preedit.chars() {
        if cx >= max_x {
            break;
        }
        surface.set_cell(cx, y, ch, Some(style));
        cx += 1;
    }
}
