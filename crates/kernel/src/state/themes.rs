//! Color themes — the registry of plugin-contributed themes and the data
//! shape every frontend consumes.
//!
//! Rust owns only the shape: the `Palette` projection (shell chrome,
//! syntax colors, terminal palette) and the registry state.  The color
//! values live in Janet theme plugins under `plugins/<family>/`,
//! registered through the `theme/register` Janet API (see
//! `crates/scripting/src/theme_api.rs`).  Frontends resolve the
//! `gui-theme` option against this registry and keep a built-in fallback
//! for names no plugin provides (builds without the Janet runtime, or
//! before plugins load).

use std::collections::HashMap;

pub type Rgb = (u8, u8, u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Syntax {
    pub keyword: Rgb,
    pub string: Rgb,
    pub comment: Rgb,
    pub type_: Rgb,
    pub function: Rgb,
    pub variable: Rgb,
    pub constant: Rgb,
    pub operator: Rgb,
    pub punctuation: Rgb,
    pub error: Rgb,
    pub warning: Rgb,
}

/// Console colors for the terminal dock: default foreground/background, the
/// block cursor, and the 16 ANSI slots.  Each theme carries its own set so
/// the PTY output never falls back to another frontend's palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalPalette {
    pub fg: Rgb,
    pub bg: Rgb,
    pub cursor: Rgb,
    pub ansi: [Rgb; 16],
}

/// The complete theme: shell chrome colors, syntax colors, terminal colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub chrome: Rgb,
    pub surface_panel: Rgb,
    pub surface: Rgb,
    pub fill_muted: Rgb,
    pub fill: Rgb,
    pub fill_strong: Rgb,
    pub text_faint: Rgb,
    pub text_muted: Rgb,
    pub text_secondary: Rgb,
    pub text_primary: Rgb,
    pub accent: Rgb,
    pub danger: Rgb,
    pub success: Rgb,
    pub accent_muted: Rgb,
    pub warning: Rgb,
    pub border: Rgb,
    pub tab_active: Rgb,
    pub tab_hover: Rgb,
    pub selection: Rgb,
    pub syntax: Syntax,
    pub terminal: TerminalPalette,
}

/// Whether a theme targets dark or light surroundings.  The picker groups
/// by it and the theme toggle uses it to cross to the other side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

impl ThemeMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "dark" => Some(ThemeMode::Dark),
            "light" => Some(ThemeMode::Light),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ThemeDef {
    pub name: String,
    /// Human title for the Settings picker ("Ayu Mirage"); ids are for
    /// persistence and scripts, labels are for reading.
    pub label: String,
    pub mode: ThemeMode,
    /// Legacy/preference names that resolve here ("mocha" →
    /// "catppuccin-mocha"), so settings written before ids settled stay
    /// valid.
    pub aliases: Vec<String>,
    pub palette: Palette,
    /// The plugin that registered this theme; unloading the plugin removes
    /// it.  None when registered outside any plugin context.
    pub owner: Option<String>,
}

#[derive(Debug, Default)]
pub struct ThemeRegistry {
    entries: Vec<ThemeDef>,
    by_name: HashMap<String, usize>,
    by_alias: HashMap<String, usize>,
    /// Bumped on every mutation; frontends cache the applied theme on it
    /// so a plugin reload or unload forces a re-apply.
    pub epoch: u64,
}

impl ThemeRegistry {
    /// Register a theme, replacing an existing theme of the same name only
    /// when the owner matches (plugin reload).  `list` order is insertion
    /// order; replacement keeps the original slot.
    pub fn register(&mut self, theme: ThemeDef) -> Result<(), String> {
        validate_name(&theme.name)?;
        if theme.label.is_empty() {
            return Err(format!("theme {}: :label is required", theme.name));
        }
        if theme.label.contains('_') {
            return Err(format!(
                "theme {}: label {:?} must not contain '_'",
                theme.name, theme.label
            ));
        }
        for alias in &theme.aliases {
            if alias.is_empty() {
                return Err(format!("theme {}: empty alias", theme.name));
            }
        }
        if let Some(&idx) = self.by_name.get(&theme.name) {
            if self.entries[idx].owner != theme.owner {
                return Err(format!(
                    "theme {} is already registered by {}",
                    theme.name,
                    self.entries[idx].owner.as_deref().unwrap_or("core")
                ));
            }
            self.entries[idx] = theme;
            self.epoch += 1;
            return Ok(());
        }
        for alias in &theme.aliases {
            if alias == &theme.name {
                continue;
            }
            if self.by_name.contains_key(alias) || self.by_alias.contains_key(alias) {
                return Err(format!(
                    "theme {}: alias {alias:?} is already taken",
                    theme.name
                ));
            }
        }
        let idx = self.entries.len();
        self.by_name.insert(theme.name.clone(), idx);
        for alias in theme.aliases.iter().filter(|a| *a != &theme.name) {
            self.by_alias.insert(alias.clone(), idx);
        }
        self.entries.push(theme);
        self.epoch += 1;
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&ThemeDef> {
        self.by_name.get(name).map(|&idx| &self.entries[idx])
    }

    /// Exact id first, then a registered alias.
    pub fn resolve(&self, name: &str) -> Option<&ThemeDef> {
        self.get(name).or_else(|| {
            self.by_alias
                .get(name)
                .map(|&idx| &self.entries[idx])
        })
    }

    /// All themes in registration order — the picker's family order.
    pub fn list(&self) -> &[ThemeDef] {
        &self.entries
    }

    pub fn count(&self) -> usize {
        self.entries.len()
    }

    /// Remove every theme registered by `owner`; returns how many.
    pub fn remove_owner(&mut self, owner: &str) -> usize {
        let before = self.entries.len();
        self.entries.retain(|t| t.owner.as_deref() != Some(owner));
        if self.entries.len() != before {
            self.reindex();
            self.epoch += 1;
        }
        before - self.entries.len()
    }

    fn reindex(&mut self) {
        self.by_name.clear();
        self.by_alias.clear();
        for (idx, t) in self.entries.iter().enumerate() {
            self.by_name.insert(t.name.clone(), idx);
            for alias in t.aliases.iter().filter(|a| *a != &t.name) {
                self.by_alias.insert(alias.clone(), idx);
            }
        }
    }
}

fn validate_name(name: &str) -> Result<(), String> {
    let valid = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if valid {
        Ok(())
    } else {
        Err(format!(
            "theme name {name:?} is invalid: lowercase letters, digits and '-' only"
        ))
    }
}
