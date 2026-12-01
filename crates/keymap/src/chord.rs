//! Structured keyboard chords with distinct physical modifiers and
//! platform-aware keymap schemes.

use std::fmt;
use std::ops::{BitOr, BitOrAssign};

/// Physical modifier bitmask preserving Ctrl, Alt/Option, Shift, and Super/Cmd
/// as distinct bits so macOS and JetBrains keymaps do not collide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Modifiers(u8);

impl Modifiers {
    pub const NONE: Self = Self(0);
    pub const CTRL: Self = Self(1 << 0);
    pub const ALT: Self = Self(1 << 1);
    pub const SHIFT: Self = Self(1 << 2);
    pub const SUPER: Self = Self(1 << 3);

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn from_flags(ctrl: bool, shift: bool, alt: bool, super_key: bool) -> Self {
        let mut bits = 0u8;
        if ctrl {
            bits |= Self::CTRL.0;
        }
        if alt {
            bits |= Self::ALT.0;
        }
        if shift {
            bits |= Self::SHIFT.0;
        }
        if super_key {
            bits |= Self::SUPER.0;
        }
        Self(bits)
    }
}

impl BitOr for Modifiers {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for Modifiers {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyCode {
    Char(char),
    Escape,
    Backspace,
    Return,
    Tab,
    Delete,
    Insert,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    F(u8),
}

impl KeyCode {
    pub fn as_name(self) -> Option<&'static str> {
        match self {
            Self::Escape => Some("esc"),
            Self::Backspace => Some("backspace"),
            Self::Return => Some("return"),
            Self::Tab => Some("tab"),
            Self::Delete => Some("delete"),
            Self::Insert => Some("insert"),
            Self::Left => Some("left"),
            Self::Right => Some("right"),
            Self::Up => Some("up"),
            Self::Down => Some("down"),
            Self::Home => Some("home"),
            Self::End => Some("end"),
            Self::PageUp => Some("page-up"),
            Self::PageDown => Some("page-down"),
            Self::Char(' ') => Some("space"),
            Self::Char(',') => Some("comma"),
            _ => None,
        }
    }

    pub fn parse_name(s: &str) -> Option<Self> {
        match s {
            "esc" | "escape" => Some(Self::Escape),
            "backspace" => Some(Self::Backspace),
            "return" | "enter" => Some(Self::Return),
            "tab" => Some(Self::Tab),
            "delete" | "del" => Some(Self::Delete),
            "insert" | "ins" => Some(Self::Insert),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            "home" => Some(Self::Home),
            "end" => Some(Self::End),
            "page-up" | "pgup" => Some(Self::PageUp),
            "page-down" | "pgdn" => Some(Self::PageDown),
            "space" => Some(Self::Char(' ')),
            "comma" => Some(Self::Char(',')),
            _ => {
                if let Some(num) = s.strip_prefix('f').and_then(|n| n.parse::<u8>().ok())
                    && (1..=24).contains(&num)
                {
                    return Some(Self::F(num));
                }
                let mut chars = s.chars();
                let ch = chars.next()?;
                if chars.next().is_none() {
                    Some(Self::Char(ch))
                } else {
                    None
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyChord {
    pub key: KeyCode,
    pub mods: Modifiers,
}

impl KeyChord {
    pub const fn new(key: KeyCode, mods: Modifiers) -> Self {
        Self { key, mods }
    }

    /// Canonical string preserving all four physical modifiers distinctly:
    /// `ctrl-`, `alt-`, `super-`, `shift-`.
    pub fn to_canonical_string(self) -> String {
        let mut out = String::new();
        if self.mods.contains(Modifiers::CTRL) {
            out.push_str("ctrl-");
        }
        if self.mods.contains(Modifiers::ALT) {
            out.push_str("alt-");
        }
        if self.mods.contains(Modifiers::SUPER) {
            out.push_str("super-");
        }
        if self.mods.contains(Modifiers::SHIFT) {
            out.push_str("shift-");
        }
        match self.key {
            KeyCode::F(n) => {
                out.push('f');
                out.push_str(&n.to_string());
            }
            KeyCode::Char(c) if !self.mods.is_empty() => {
                if let Some(name) = self.key.as_name() {
                    out.push_str(name);
                } else {
                    out.push(c.to_ascii_lowercase());
                }
            }
            KeyCode::Char(c) => out.push(c),
            other => {
                if let Some(name) = other.as_name() {
                    out.push_str(name);
                }
            }
        }
        out
    }

    /// Parse a chord string (`"super-shift-k"`, `"ctrl-alt-f8"`, `"return"`, `"a"`).
    /// Also accepts `"cmd-"` as an alias for `"super-"` and `"meta-"` as `"alt-"`.
    pub fn parse(input: &str) -> Option<Self> {
        let mut mods = Modifiers::NONE;
        let mut rest = input;
        loop {
            if let Some(r) = rest.strip_prefix("ctrl-") {
                mods |= Modifiers::CTRL;
                rest = r;
            } else if let Some(r) = rest.strip_prefix("alt-") {
                mods |= Modifiers::ALT;
                rest = r;
            } else if let Some(r) = rest.strip_prefix("meta-") {
                mods |= Modifiers::ALT;
                rest = r;
            } else if let Some(r) = rest.strip_prefix("super-") {
                mods |= Modifiers::SUPER;
                rest = r;
            } else if let Some(r) = rest.strip_prefix("cmd-") {
                mods |= Modifiers::SUPER;
                rest = r;
            } else if let Some(r) = rest.strip_prefix("shift-") {
                mods |= Modifiers::SHIFT;
                rest = r;
            } else {
                break;
            }
        }
        let key = KeyCode::parse_name(rest)?;
        Some(Self { key, mods })
    }
}

impl fmt::Display for KeyChord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_canonical_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Linux,
    Windows,
}

impl Platform {
    pub const fn current() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            Self::Linux
        }
    }

    pub const fn primary_modifier(self) -> Modifiers {
        match self {
            Self::MacOs => Modifiers::SUPER,
            Self::Linux | Self::Windows => Modifiers::CTRL,
        }
    }
}

/// Resolves logical chords (`Primary`, `Secondary`) onto physical modifiers for
/// a platform, or preserves legacy Ctrl/Super collapsing when requested.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeymapScheme {
    Native(Platform),
    JetBrains(Platform),
    LegacyCompat,
}

impl KeymapScheme {
    pub fn primary_chord(self, key: KeyCode, extra: Modifiers) -> KeyChord {
        let primary = match self {
            Self::Native(p) | Self::JetBrains(p) => p.primary_modifier(),
            Self::LegacyCompat => Modifiers::CTRL,
        };
        KeyChord::new(key, primary | extra)
    }

    /// Normalize an incoming physical chord according to this scheme.
    pub fn normalize(self, chord: KeyChord) -> KeyChord {
        match self {
            Self::Native(_) | Self::JetBrains(_) => chord,
            Self::LegacyCompat => {
                let mut mods = chord.mods;
                if mods.contains(Modifiers::SUPER) {
                    mods = Modifiers::from_flags(
                        true,
                        mods.contains(Modifiers::SHIFT),
                        mods.contains(Modifiers::ALT),
                        false,
                    );
                }
                KeyChord::new(chord.key, mods)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_modifiers_stay_distinct_in_canonical_form() {
        let cmd_k = KeyChord::new(KeyCode::Char('k'), Modifiers::SUPER);
        let ctrl_k = KeyChord::new(KeyCode::Char('k'), Modifiers::CTRL);
        let alt_k = KeyChord::new(KeyCode::Char('k'), Modifiers::ALT);

        assert_ne!(cmd_k, ctrl_k);
        assert_ne!(cmd_k, alt_k);
        assert_eq!(cmd_k.to_canonical_string(), "super-k");
        assert_eq!(ctrl_k.to_canonical_string(), "ctrl-k");
        assert_eq!(alt_k.to_canonical_string(), "alt-k");
    }

    #[test]
    fn round_trips_complex_chords() {
        let chord = KeyChord::parse("ctrl-alt-super-shift-f8").unwrap();
        assert_eq!(chord.key, KeyCode::F(8));
        assert!(chord.mods.contains(Modifiers::CTRL));
        assert!(chord.mods.contains(Modifiers::ALT));
        assert!(chord.mods.contains(Modifiers::SUPER));
        assert!(chord.mods.contains(Modifiers::SHIFT));
        assert_eq!(chord.to_canonical_string(), "ctrl-alt-super-shift-f8");
    }

    #[test]
    fn jetbrains_scheme_preserves_macos_cmd_vs_ctrl() {
        let scheme = KeymapScheme::JetBrains(Platform::MacOs);
        let save = scheme.primary_chord(KeyCode::Char('s'), Modifiers::NONE);
        assert_eq!(save, KeyChord::new(KeyCode::Char('s'), Modifiers::SUPER));

        let ctrl_space = KeyChord::new(KeyCode::Char(' '), Modifiers::CTRL);
        assert_eq!(scheme.normalize(ctrl_space), ctrl_space);
    }

    #[test]
    fn legacy_scheme_collapses_super_to_ctrl() {
        let cmd_q = KeyChord::new(KeyCode::Char('q'), Modifiers::SUPER);
        assert_eq!(
            KeymapScheme::LegacyCompat.normalize(cmd_q),
            KeyChord::new(KeyCode::Char('q'), Modifiers::CTRL)
        );
    }
}
