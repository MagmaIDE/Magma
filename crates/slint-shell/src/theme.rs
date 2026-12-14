//! Palette and editor-theme projection for the Slint shell.
//!
//! The chrome reads the Slint `Theme` global; the editor pane reads
//! `Editor.theme` and `Editor.faces`.  Theme *values* live in the Janet
//! theme plugins (resolved through `Editor.themes`); this module only
//! projects a resolved palette into the two rendering surfaces and keeps
//! the built-in magma palettes as the fallback for names no plugin
//! provides (builds without the Janet runtime, or before plugins load).

use kernel::render::surface::Style;
use kernel::state::Editor;
use kernel::state::themes::ThemeMode;
use slint::ComponentHandle;

use crate::{AppWindow, SettingsWindow, Theme, WelcomeWindow};

pub use kernel::state::themes::{Palette, Rgb, Syntax, TerminalPalette};

/// The built-in fallback palettes.  Only the magma pair lives here: they
/// are the editor's identity, the first-launch defaults, and what renders
/// when a `gui-theme` value resolves to nothing.
pub fn builtin(name: &str) -> Option<Palette> {
    crate::palettes::builtin(name)
}

/// Resolve a theme id or alias to its palette: plugin registry first, the
/// built-in magma pair second, and magma-dark as the silent last resort —
/// an unknown name must still render something.
pub fn palette(ed: &Editor, name: &str) -> Palette {
    if let Some(def) = ed.themes.resolve(name) {
        return def.palette;
    }
    builtin(name).unwrap_or_else(|| builtin("magma-dark").expect("magma-dark builtin exists"))
}

/// The mode of the theme the option names, or None when it does not
/// resolve (nothing registered yet, or the plugin was unloaded).
fn current_mode(ed: &Editor, name: &str) -> Option<ThemeMode> {
    if let Some(def) = ed.themes.resolve(name) {
        return Some(def.mode);
    }
    // The builtins carry the same intent; an unknown name does not inherit
    // magma's mode — Toggle Theme resets it to magma-dark.
    match builtin(name) {
        Some(p) if p.surface.0 > 128 => Some(ThemeMode::Light),
        Some(_) => Some(ThemeMode::Dark),
        None => None,
    }
}

/// The next theme for the Toggle Theme action: stay in the family when it
/// has a variant of the other mode, otherwise cross to the first theme of
/// the opposite mode (magma's pair is the deterministic fallback).
pub fn next_theme(ed: &Editor, current: &str) -> String {
    let Some(mode) = current_mode(ed, current) else {
        return "magma-dark".to_string();
    };
    let other = mode.opposite();
    if let Some(cur_def) = ed.themes.resolve(current)
        && let Some(sibling) = ed
            .themes
            .list()
            .iter()
            .find(|d| d.owner == cur_def.owner && d.mode == other)
    {
        return sibling.name.clone();
    }
    if let Some(def) = ed.themes.list().iter().find(|d| d.mode == other) {
        return def.name.clone();
    }
    match other {
        ThemeMode::Light => "magma-light".to_string(),
        ThemeMode::Dark => "magma-dark".to_string(),
    }
}

/// Push a palette into one window's `Theme` global instance.  Each
/// top-level component carries its own instance of the global; the editor
/// window and the launcher must stay in lockstep.
fn apply_palette(g: Theme, p: &Palette, mono_family: &str) {
    g.set_chrome(color(p.chrome));
    g.set_surface_panel(color(p.surface_panel));
    g.set_surface(color(p.surface));
    g.set_fill_muted(color(p.fill_muted));
    g.set_fill(color(p.fill));
    g.set_fill_strong(color(p.fill_strong));
    g.set_text_faint(color(p.text_faint));
    g.set_text_muted(color(p.text_muted));
    g.set_text_secondary(color(p.text_secondary));
    g.set_text_primary(color(p.text_primary));
    g.set_accent(color(p.accent));
    g.set_accent_muted(color(p.accent_muted));
    g.set_success(color(p.success));
    g.set_warning(color(p.warning));
    g.set_danger(color(p.danger));
    g.set_border(color(p.border));
    g.set_tab_active(color(p.tab_active));
    g.set_tab_hover(color(p.tab_hover));
    g.set_selection(color(p.selection));
    g.set_font_mono(ui_mono_family(mono_family).into());
    g.invoke_sync_palette(is_light_palette(p));
}

pub(crate) fn is_light_palette(p: &Palette) -> bool {
    p.surface.0 > 128
}

/// The family the UI's monospace text uses.  The editor's registered
/// aliases resolve only inside the glyph atlas, so they map to the bundled
/// JetBrains Mono that the shell registers with the UI font stack.
fn ui_mono_family(editor_family: &str) -> &str {
    match editor_family {
        "" | kernel::state::font::BUNDLED_ALIAS | kernel::state::font::SYSTEM_MONO_ALIAS => {
            "JetBrains Mono"
        }
        other => other,
    }
}

pub fn apply_slint(app: &AppWindow, p: &Palette, mono_family: &str) {
    apply_palette(app.global::<Theme>(), p, mono_family);
}

pub fn apply_launcher(w: &WelcomeWindow, p: &Palette, mono_family: &str) {
    apply_palette(w.global::<Theme>(), p, mono_family);
}

pub fn apply_settings(w: &SettingsWindow, p: &Palette, mono_family: &str) {
    apply_palette(w.global::<Theme>(), p, mono_family);
}

/// Push the palette into the surface pipeline so the editor pane follows the
/// chrome.  Mirrors `GuiTheme::apply_editor` in the egui frontend.
pub fn apply_editor(ed: &mut Editor, p: &Palette) {
    let bg = p.surface;
    let light = p.surface.0 > 128;
    let mut set = |key: &str, rgb: Rgb| {
        ed.theme.insert(key.to_string(), rgb);
    };
    set("bg", p.surface);
    set("fg", p.text_primary);
    set("line-num", p.text_faint);
    set("line-num-bg", p.surface);
    set("line-num-current", p.text_primary);
    set("status-bg", p.surface_panel);
    set("status-fg", p.text_primary);
    set("diag-error", p.danger);
    set("diag-warn", p.warning);
    set("highlight-bg", p.fill_muted);
    set("highlight-fg", p.text_primary);
    set(
        "bracket-match",
        blend(p.accent, p.surface, if light { 0.16 } else { 0.24 }),
    );
    set("indent-guide", blend(p.text_faint, p.surface, 0.22));
    set(
        "indent-guide-active",
        blend(p.text_muted, p.surface, if light { 0.52 } else { 0.48 }),
    );
    // The execution line reads as an accent band — clearly not the text
    // selection, which stays accent-solid via selection-bg.
    set("exec-line-bg", blend(p.accent, p.surface, 0.22));
    // Caret follows the chrome accent so it reads as part of the UI, not
    // as a separate colour.
    set("cursor", p.accent);
    set("exec-line-fg", p.accent);
    set("selection-bg", p.accent);
    set(
        "selection-fg",
        if light { (255, 255, 255) } else { p.chrome },
    );
    set("gui-bg", p.surface);
    set("diff-add", p.success);
    set("diff-del", p.danger);
    set("diff-hunk", p.accent);

    // Semantic icon tokens — every tinted icon resolves through these, so a
    // theme switch retints all icons with no asset changes.
    set("icon-primary", p.text_secondary);
    set("icon-secondary", p.text_muted);
    set("icon-muted", p.text_faint);
    set("icon-disabled", p.text_faint);
    set("icon-active", p.accent);
    set("icon-accent", p.accent);
    set("icon-success", p.success);
    set("icon-warning", p.warning);
    set("icon-error", p.danger);
    set("icon-info", p.accent_muted);
    set("icon-inverse", p.surface);

    // Every face the Janet defaults define must be overridden here: they ship
    // with the dark Magma background, which shows up as dark patches
    // behind text on light themes.
    let s = &p.syntax;
    let (v, c) = (s.variable, s.comment);
    // (name, fg, bold, italic, strikethrough)
    let faces: [(&str, Rgb, bool, bool, bool); 22] = [
        ("keyword-face", s.keyword, false, false, false),
        ("string-face", s.string, false, false, false),
        ("comment-face", c, false, true, false),
        ("type-face", s.type_, false, false, false),
        ("function-face", s.function, false, false, false),
        ("variable-face", v, false, false, false),
        ("constant-face", s.constant, false, false, false),
        ("operator-face", s.operator, false, false, false),
        ("punctuation-face", s.punctuation, false, false, false),
        ("error-face", s.error, true, false, false),
        ("warning-face", s.warning, false, false, false),
        ("macro-face", s.function, false, false, false),
        ("lifetime-face", s.constant, false, false, false),
        ("type-parameter-face", s.type_, false, false, false),
        ("declaration-face", v, true, false, false),
        ("mutable-face", v, true, false, false),
        ("parameter-face", v, false, true, false),
        ("trait-face", s.type_, false, true, false),
        ("field-face", v, false, false, false),
        ("unsafe-face", s.error, false, false, false),
        ("unused-face", c, false, false, false),
        ("deprecated-face", c, false, false, true),
    ];
    for (name, fg, bold, italic, strikethrough) in faces {
        ed.faces.insert(
            name.into(),
            Style {
                fg,
                bg,
                bold,
                italic,
                underline: false,
                strikethrough,
                dim: false,
            },
        );
    }
}

pub fn color(rgb: Rgb) -> slint::Color {
    slint::Color::from_rgb_u8(rgb.0, rgb.1, rgb.2)
}

/// Blend `over` onto `base`: `amount` 1.0 is pure `over`, 0.0 pure `base`.
fn blend(over: Rgb, base: Rgb, amount: f32) -> Rgb {
    let mix = |o: u8, b: u8| (o as f32 * amount + b as f32 * (1.0 - amount)).round() as u8;
    (
        mix(over.0, base.0),
        mix(over.1, base.1),
        mix(over.2, base.2),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernel::state::themes::{ThemeDef, ThemeMode};

    fn editor_with(entries: &[(&str, Option<&str>, ThemeMode)]) -> Editor {
        let mut ed = Editor::new(Box::new(kernel::storage::disk::DiskFileSystem::new()));
        for (name, owner, mode) in entries {
            ed.themes
                .register(ThemeDef {
                    name: name.to_string(),
                    label: name.replace('-', " "),
                    mode: *mode,
                    aliases: Vec::new(),
                    palette: builtin("magma-dark").unwrap(),
                    owner: owner.map(String::from),
                })
                .unwrap();
        }
        ed
    }

    #[test]
    fn toggle_stays_within_the_family_when_it_has_both_modes() {
        let ed = editor_with(&[
            ("ayu-dark", Some("ayu"), ThemeMode::Dark),
            ("ayu-light", Some("ayu"), ThemeMode::Light),
            ("magma-dark", Some("magma"), ThemeMode::Dark),
        ]);
        assert_eq!(next_theme(&ed, "ayu-dark"), "ayu-light");
        assert_eq!(next_theme(&ed, "ayu-light"), "ayu-dark");
    }

    #[test]
    fn toggle_without_a_family_sibling_crosses_to_the_opposite_mode() {
        let ed = editor_with(&[
            ("magma-dark", Some("magma"), ThemeMode::Dark),
            ("magma-light", Some("magma"), ThemeMode::Light),
            ("monokai", Some("monokai"), ThemeMode::Dark),
        ]);
        assert_eq!(next_theme(&ed, "monokai"), "magma-light");
    }

    #[test]
    fn builtin_magma_pairs_toggle_even_with_an_empty_registry() {
        let ed = editor_with(&[]);
        assert_eq!(next_theme(&ed, "magma-dark"), "magma-light");
        assert_eq!(next_theme(&ed, "magma-light"), "magma-dark");
    }

    #[test]
    fn an_unresolvable_theme_falls_back_to_magma_dark() {
        let ed = editor_with(&[]);
        assert_eq!(next_theme(&ed, "no-such-theme"), "magma-dark");
    }

    #[test]
    fn light_and_dark_builtin_palettes_classify_for_slint_color_scheme() {
        assert!(!is_light_palette(&builtin("magma-dark").unwrap()));
        assert!(is_light_palette(&builtin("magma-light").unwrap()));
    }
}
