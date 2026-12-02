//! Slint key events → Magma key strings.
//!
//! The grammar is shared with the egui frontend: modifier prefixes
//! (`ctrl`, `ctrl-shift`, `meta`), plain characters, and named keys
//! (`return`, `page-up`, `shift-left`).  Slint encodes named keys as
//! private-use code points, so bare modifiers and unmapped named keys are
//! filtered instead of being inserted as text.

use kernel::keymap::{KeyChord, KeyCode, KeymapScheme, Modifiers};
use slint::platform::Key;

/// Translate a Slint key event into a canonical key string under the given
/// [`KeymapScheme`], preserving distinct physical modifiers for JetBrains/native
/// schemes.
#[allow(dead_code)]
pub fn translate_key_for_scheme(
    text: &str,
    ctrl: bool,
    shift: bool,
    alt: bool,
    meta: bool,
    scheme: KeymapScheme,
) -> Option<String> {
    let chord = translate_key_chord(text, ctrl, shift, alt, meta)?;
    Some(scheme.normalize(chord).to_canonical_string())
}

/// Translate a Slint key event into a structured [`KeyChord`] preserving all
/// four physical modifiers (`Ctrl`, `Shift`, `Alt`, `Super`) distinctly.
pub fn translate_key_chord(
    text: &str,
    ctrl: bool,
    shift: bool,
    alt: bool,
    meta: bool,
) -> Option<KeyChord> {
    let c = text.chars().next()?;
    if is_modifier(c) {
        return None;
    }

    let key = match c {
        c if c == char::from(Key::Escape) => KeyCode::Escape,
        c if c == char::from(Key::Backspace) => KeyCode::Backspace,
        c if c == char::from(Key::Return) => KeyCode::Return,
        c if c == char::from(Key::Tab) => KeyCode::Tab,
        c if c == char::from(Key::Delete) => KeyCode::Delete,
        c if c == char::from(Key::LeftArrow) => KeyCode::Left,
        c if c == char::from(Key::RightArrow) => KeyCode::Right,
        c if c == char::from(Key::UpArrow) => KeyCode::Up,
        c if c == char::from(Key::DownArrow) => KeyCode::Down,
        c if c == char::from(Key::Home) => KeyCode::Home,
        c if c == char::from(Key::End) => KeyCode::End,
        c if c == char::from(Key::PageUp) => KeyCode::PageUp,
        c if c == char::from(Key::PageDown) => KeyCode::PageDown,
        c if c == char::from(Key::F1) => KeyCode::F(1),
        c if c == char::from(Key::F2) => KeyCode::F(2),
        c if c == char::from(Key::F3) => KeyCode::F(3),
        c if c == char::from(Key::F4) => KeyCode::F(4),
        c if c == char::from(Key::F5) => KeyCode::F(5),
        c if c == char::from(Key::F6) => KeyCode::F(6),
        c if c == char::from(Key::F7) => KeyCode::F(7),
        c if c == char::from(Key::F8) => KeyCode::F(8),
        c if c == char::from(Key::F9) => KeyCode::F(9),
        c if c == char::from(Key::F10) => KeyCode::F(10),
        c if c == char::from(Key::F11) => KeyCode::F(11),
        c if c == char::from(Key::F12) => KeyCode::F(12),
        _ if c.is_control() || is_private_use(c) => return None,
        _ => KeyCode::Char(c),
    };

    let mods = Modifiers::from_flags(ctrl, shift, alt, meta);
    Some(KeyChord::new(key, mods))
}

pub fn translate_key(text: &str, ctrl: bool, shift: bool, alt: bool, meta: bool) -> Option<String> {
    let ctrl = ctrl || meta;
    let c = text.chars().next()?;

    let named: Option<&str> = match c {
        c if c == char::from(Key::Escape) => Some("esc"),
        c if c == char::from(Key::Backspace) => Some("backspace"),
        c if c == char::from(Key::Return) => Some("return"),
        c if c == char::from(Key::Tab) => Some("tab"),
        c if c == char::from(Key::Delete) => Some("delete"),
        c if c == char::from(Key::LeftArrow) => Some("left"),
        c if c == char::from(Key::RightArrow) => Some("right"),
        c if c == char::from(Key::UpArrow) => Some("up"),
        c if c == char::from(Key::DownArrow) => Some("down"),
        c if c == char::from(Key::Home) => Some("home"),
        c if c == char::from(Key::End) => Some("end"),
        c if c == char::from(Key::PageUp) => Some("page-up"),
        c if c == char::from(Key::PageDown) => Some("page-down"),
        c if c == char::from(Key::F1) => Some("f1"),
        c if c == char::from(Key::F2) => Some("f2"),
        c if c == char::from(Key::F3) => Some("f3"),
        c if c == char::from(Key::F4) => Some("f4"),
        c if c == char::from(Key::F5) => Some("f5"),
        c if c == char::from(Key::F6) => Some("f6"),
        c if c == char::from(Key::F7) => Some("f7"),
        c if c == char::from(Key::F8) => Some("f8"),
        c if c == char::from(Key::F9) => Some("f9"),
        c if c == char::from(Key::F10) => Some("f10"),
        c if c == char::from(Key::F11) => Some("f11"),
        c if c == char::from(Key::F12) => Some("f12"),
        _ => None,
    };

    if let Some(name) = named {
        // Chords on named keys follow the same grammar as letters:
        // ctrl-return, ctrl-shift-page-up, meta-f8.  Bare shift keeps the
        // shift- prefix so selection bindings resolve.
        if ctrl || alt {
            return Some(format!("{}-{name}", modifier_prefix(ctrl, shift)));
        }
        if shift {
            return Some(format!("shift-{name}"));
        }
        return Some(name.to_string());
    }

    if is_modifier(c) {
        return None;
    }

    if ctrl || (alt && c.is_ascii()) {
        if c == '\\' {
            return Some(format!("{}-\\", modifier_prefix(ctrl, shift)));
        }
        if c == ',' {
            return Some(format!("{}-comma", modifier_prefix(ctrl, shift)));
        }
        if c == ' ' {
            return Some(format!("{}-space", modifier_prefix(ctrl, shift)));
        }
        let ch = c.to_ascii_lowercase();
        return Some(format!("{}-{ch}", modifier_prefix(ctrl, shift)));
    }

    if c.is_control() || is_private_use(c) {
        return None;
    }
    Some(text.to_string())
}

const DOUBLE_SHIFT_WINDOW: std::time::Duration = std::time::Duration::from_millis(400);

pub fn is_shift_key(text: &str) -> bool {
    matches!(
        text.chars().next(),
        Some(c) if c == char::from(Key::Shift) || c == char::from(Key::ShiftR)
    )
}

/// Detects IntelliJ's Double Shift gesture (two clean Shift taps within
/// `DOUBLE_SHIFT_WINDOW`, ignoring key repeat and Shift chords).
#[derive(Debug, Default)]
pub struct DoubleShiftDetector {
    shift_held: bool,
    used_as_modifier: bool,
    last_clean_release: Option<std::time::Instant>,
}

impl DoubleShiftDetector {
    pub fn on_key_pressed(
        &mut self,
        text: &str,
        ctrl: bool,
        alt: bool,
        meta: bool,
        now: std::time::Instant,
    ) -> bool {
        if is_shift_key(text) && !ctrl && !alt && !meta {
            if self.shift_held {
                return false;
            }
            self.shift_held = true;
            self.used_as_modifier = false;
            if self
                .last_clean_release
                .is_some_and(|t| now.saturating_duration_since(t) <= DOUBLE_SHIFT_WINDOW)
            {
                self.last_clean_release = None;
                self.used_as_modifier = true;
                return true;
            }
            return false;
        }
        self.used_as_modifier = true;
        self.last_clean_release = None;
        false
    }

    pub fn on_key_released(&mut self, text: &str, now: std::time::Instant) {
        if is_shift_key(text) {
            if self.shift_held && !self.used_as_modifier {
                self.last_clean_release = Some(now);
            }
            self.shift_held = false;
            self.used_as_modifier = false;
        }
    }
}

fn is_modifier(c: char) -> bool {
    matches!(c,
        c if c == char::from(Key::Shift)
            || c == char::from(Key::Control)
            || c == char::from(Key::Alt)
            || c == char::from(Key::AltGr)
            || c == char::from(Key::Meta)
            || c == char::from(Key::ShiftR)
            || c == char::from(Key::ControlR)
            || c == char::from(Key::MetaR)
            || c == char::from(Key::CapsLock))
}

fn is_private_use(c: char) -> bool {
    matches!(c as u32, 0xE000..=0xF8FF | 0xF0000..=0xFFFFD)
}

fn modifier_prefix(ctrl: bool, shift: bool) -> &'static str {
    match (ctrl, shift) {
        (true, true) => "ctrl-shift",
        (true, false) => "ctrl",
        (false, _) => "meta",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(key: Key) -> String {
        char::from(key).to_string()
    }

    #[test]
    fn ctrl_chord_uses_ascii_form() {
        assert_eq!(
            translate_key("s", true, false, false, false).as_deref(),
            Some("ctrl-s")
        );
    }

    #[test]
    fn ctrl_shift_chord_keeps_shift_in_the_prefix() {
        assert_eq!(
            translate_key("f", true, true, false, false).as_deref(),
            Some("ctrl-shift-f")
        );
    }

    #[test]
    fn mac_command_and_physical_control_both_map_to_ctrl() {
        assert_eq!(
            translate_key("q", true, false, false, false).as_deref(),
            Some("ctrl-q")
        );
        assert_eq!(
            translate_key("q", false, false, false, true).as_deref(),
            Some("ctrl-q")
        );
    }

    #[test]
    fn named_keys_use_the_keymap_names() {
        assert_eq!(
            translate_key(&named(Key::Return), false, false, false, false).as_deref(),
            Some("return")
        );
        assert_eq!(
            translate_key(&named(Key::Escape), false, false, false, false).as_deref(),
            Some("esc")
        );
        assert_eq!(
            translate_key(&named(Key::PageUp), false, false, false, false).as_deref(),
            Some("page-up")
        );
    }

    #[test]
    fn shift_navigation_is_distinguishable() {
        assert_eq!(
            translate_key(&named(Key::LeftArrow), false, true, false, false).as_deref(),
            Some("shift-left")
        );
    }

    #[test]
    fn ctrl_and_alt_chords_on_named_keys_carry_the_prefix() {
        // alt+return is lsp-code-actions; ctrl+arrows and ctrl+page keys
        // must not collapse into the bare key.
        assert_eq!(
            translate_key(&named(Key::Return), false, false, true, false).as_deref(),
            Some("meta-return")
        );
        assert_eq!(
            translate_key(&named(Key::Return), true, false, false, false).as_deref(),
            Some("ctrl-return")
        );
        assert_eq!(
            translate_key(&named(Key::UpArrow), true, false, false, false).as_deref(),
            Some("ctrl-up")
        );
        assert_eq!(
            translate_key(&named(Key::PageUp), true, true, false, false).as_deref(),
            Some("ctrl-shift-page-up")
        );
        assert_eq!(
            translate_key(&named(Key::F8), false, false, true, false).as_deref(),
            Some("meta-f8")
        );
        assert_eq!(
            translate_key(&named(Key::Tab), false, true, false, false).as_deref(),
            Some("shift-tab")
        );
        assert_eq!(
            translate_key(&named(Key::Escape), false, false, false, false).as_deref(),
            Some("esc")
        );
    }

    #[test]
    fn plain_and_unicode_text_pass_through() {
        assert_eq!(
            translate_key("a", false, false, false, false).as_deref(),
            Some("a")
        );
        assert_eq!(
            translate_key("é", false, false, false, false).as_deref(),
            Some("é")
        );
        assert_eq!(
            translate_key("ض", false, false, false, false).as_deref(),
            Some("ض")
        );
        assert_eq!(
            translate_key("چ", false, false, true, false).as_deref(),
            Some("چ"),
            "Option-typed non-ASCII characters must insert text rather than becoming meta- chords"
        );
    }

    #[test]
    fn a_bare_modifier_is_not_text() {
        assert_eq!(
            translate_key(&named(Key::Shift), false, true, false, false),
            None
        );
        assert_eq!(
            translate_key(&named(Key::Control), true, false, false, false),
            None
        );
    }

    #[test]
    fn structured_key_chord_keeps_ctrl_super_and_alt_distinct() {
        let cmd_k = translate_key_chord("k", false, false, false, true).unwrap();
        let ctrl_k = translate_key_chord("k", true, false, false, false).unwrap();
        let alt_f8 = translate_key_chord(&named(Key::F8), false, false, true, false).unwrap();

        assert_eq!(cmd_k, KeyChord::new(KeyCode::Char('k'), Modifiers::SUPER));
        assert_eq!(ctrl_k, KeyChord::new(KeyCode::Char('k'), Modifiers::CTRL));
        assert_eq!(alt_f8, KeyChord::new(KeyCode::F(8), Modifiers::ALT));
        assert_ne!(cmd_k, ctrl_k);
    }

    #[test]
    fn double_shift_triggers_on_clean_double_tap_and_ignores_chords_and_repeats() {
        let mut det = DoubleShiftDetector::default();
        let shift = named(Key::Shift);
        let shift_r = named(Key::ShiftR);
        let t0 = std::time::Instant::now();
        let ms = std::time::Duration::from_millis;

        // First tap: press, key-repeat, release -> no trigger yet.
        assert!(!det.on_key_pressed(&shift, false, false, false, t0));
        assert!(!det.on_key_pressed(&shift, false, false, false, t0 + ms(30)));
        det.on_key_released(&shift, t0 + ms(60));

        // Second tap within 400ms (even with right Shift) -> triggers.
        assert!(det.on_key_pressed(&shift_r, false, false, false, t0 + ms(200)));
        det.on_key_released(&shift_r, t0 + ms(240));

        // Third tap immediately after must NOT trigger again (consumed).
        assert!(!det.on_key_pressed(&shift, false, false, false, t0 + ms(300)));
        det.on_key_released(&shift, t0 + ms(330));

        // Intervening character ("A") cancels pending double-shift.
        assert!(!det.on_key_pressed("A", false, false, false, t0 + ms(380)));
        assert!(!det.on_key_pressed(&shift, false, false, false, t0 + ms(420)));
        det.on_key_released(&shift, t0 + ms(450));

        // Outside the 400ms window -> does not trigger.
        assert!(!det.on_key_pressed(&shift, false, false, false, t0 + ms(950)));
    }
}
