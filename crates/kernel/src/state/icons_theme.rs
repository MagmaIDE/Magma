//! Fallback colors for the semantic icon tokens and per-technology identity
//! hues used by `IconKind::Asset`.
//!
//! The Slint shell projects the active palette into the `icon-*` keys on
//! every theme change (slint-shell `theme::apply_editor`); these constants
//! are what renders when no theme is loaded yet. Hue values are chosen to
//! hold contrast on both dark and light surfaces. A theme can override any
//! of these keys by name; unknown technologies fall back to `icon-muted`.

/// Mid-luminance identity hues per technology.  Keys mirror the
/// `icon-<technology>` color keys the default icon pack assigns.
const HUES: &[(&str, (u8, u8, u8))] = &[
    ("icon-rust", (222, 137, 106)),
    ("icon-c", (98, 143, 213)),
    ("icon-cpp", (98, 143, 213)),
    ("icon-go", (108, 178, 205)),
    ("icon-python", (107, 155, 96)),
    ("icon-javascript", (215, 178, 92)),
    ("icon-typescript", (98, 141, 205)),
    ("icon-html", (214, 119, 92)),
    ("icon-css", (98, 141, 205)),
    ("icon-scss", (213, 118, 137)),
    ("icon-markdown", (150, 155, 175)),
    ("icon-json", (199, 173, 100)),
    ("icon-toml", (158, 128, 190)),
    ("icon-yaml", (108, 178, 205)),
    ("icon-shell", (140, 190, 120)),
    ("icon-ruby", (206, 106, 118)),
    ("icon-php", (122, 148, 200)),
    ("icon-lua", (98, 141, 205)),
    ("icon-haskell", (140, 118, 190)),
    ("icon-elixir", (158, 118, 190)),
    ("icon-erlang", (190, 106, 118)),
    ("icon-swift", (222, 118, 92)),
    ("icon-kotlin", (158, 118, 190)),
    ("icon-java", (190, 128, 92)),
    ("icon-csharp", (108, 158, 190)),
    ("icon-scala", (190, 106, 118)),
    ("icon-clojure", (108, 178, 205)),
    ("icon-dart", (98, 158, 190)),
    ("icon-zig", (214, 150, 84)),
    ("icon-nim", (222, 170, 90)),
    ("icon-julia", (122, 148, 200)),
    ("icon-perl", (108, 158, 190)),
    ("icon-react", (98, 158, 200)),
    ("icon-vue", (108, 178, 150)),
    ("icon-angular", (206, 106, 118)),
    ("icon-svelte", (222, 118, 92)),
    ("icon-node", (128, 178, 96)),
    ("icon-docker", (98, 158, 210)),
    ("icon-kubernetes", (98, 143, 213)),
    ("icon-git", (222, 118, 84)),
    ("icon-database", (108, 178, 205)),
    ("icon-cargo", (222, 137, 106)),
    ("icon-terminal", (150, 155, 175)),
    ("icon-janet", (196, 96, 96)),
    ("icon-powershell", (98, 143, 213)),
];

/// Icon token fallbacks: semantic `icon-*` keys first (matching the shell's
/// palette projection), then per-technology hues, then the muted default.
pub fn fallback_color(key: &str) -> (u8, u8, u8) {
    match key {
        "icon-primary" => (166, 173, 200),
        "icon-secondary" => (137, 140, 160),
        "icon-muted" => (108, 112, 134),
        "icon-disabled" => (88, 91, 112),
        "icon-active" | "icon-accent" => (137, 180, 250),
        "icon-success" => (166, 227, 161),
        "icon-warning" => (250, 179, 135),
        "icon-error" => (243, 139, 168),
        "icon-info" => (137, 180, 250),
        "icon-inverse" => (30, 30, 46),
        other => HUES
            .iter()
            .find(|(k, _)| *k == other)
            .map(|(_, rgb)| *rgb)
            .unwrap_or((108, 112, 134)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_tokens_resolve() {
        assert_eq!(fallback_color("icon-accent"), (137, 180, 250));
        assert_eq!(fallback_color("icon-error"), (243, 139, 168));
    }

    #[test]
    fn technology_hues_resolve_and_unknowns_fall_back_to_muted() {
        assert_eq!(fallback_color("icon-rust"), (222, 137, 106));
        assert_eq!(fallback_color("icon-python"), (107, 155, 96));
        assert_eq!(fallback_color("icon-mystery-lang"), (108, 112, 134));
        assert_eq!(
            fallback_color("bg"),
            (108, 112, 134),
            "non-icon keys are not icon colors"
        );
    }
}
