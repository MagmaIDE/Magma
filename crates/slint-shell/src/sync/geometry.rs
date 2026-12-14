//! Refresh plumbing shared with `main.rs`: the model re-projection gate,
//! the editor grid sizing, and the pane revision signature.

use slint::{ComponentHandle, ModelRc, VecModel};

use kernel::state::Editor;

use crate::{AppWindow, logical_size};

/// Re-projects a model-valued property only when the row data actually
/// changed: replacing the model every refresh dirties Slint's scene graph
/// and forces a full re-layout even when nothing moved.
pub(crate) struct ModelGate<T> {
    last: Vec<T>,
}

impl<T: PartialEq + Clone + 'static> ModelGate<T> {
    pub(crate) fn new() -> Self {
        ModelGate { last: Vec::new() }
    }

    pub(crate) fn set(&mut self, next: Vec<T>, set: impl FnOnce(ModelRc<T>)) {
        if self.last == next {
            return;
        }
        self.last = next.clone();
        set(ModelRc::new(VecModel::from(next)));
    }
}

/// Editor grid from the actual laid-out pane, so the image, the surface, and
/// click hit-testing all agree with what is on screen.  Before the first
/// layout pass the element has no size yet; fall back to the window size
/// minus the fixed chrome (menu, tabs, breadcrumb, bottom bar, status).
pub(crate) fn editor_grid(app: &AppWindow, cell_w: u32, cell_h: u32) -> (u32, u32) {
    let mut w = app.get_editor_view_width();
    let mut h = app.get_editor_view_height();
    // Before the first real layout pass the view reports its minimum size.
    // Deriving the viewport scroll from that postage stamp sticks once the
    // pane reaches its real size — the cursor-follow rules only guarantee
    // the cursor stays inside, never that the view re-centers — so treat
    // unbelievable sizes the same as "no size yet".
    if w < 200.0 || h < 100.0 {
        let (mut lw, mut lh) = logical_size(app);
        // A not-yet-mapped window reports a stub size; sizing the surface
        // from it would freeze the viewport scroll at a postage stamp.
        // The window's preferred size is the honest guess until the real
        // layout lands.
        if lw < 300.0 || lh < 200.0 {
            lw = 1280.0;
            lh = 800.0;
        }
        w = (lw - 304.0).max(80.0);
        h = (lh - 132.0).max(40.0);
    }
    (
        (w / cell_w.max(1) as f32).floor().max(1.0) as u32,
        // Rounded, not floored: the pane image is clipped by the view, so a
        // remainder past half a row becomes a partly visible last row
        // instead of dead space above the bottom dock.
        (h / cell_h.max(1) as f32).round().max(1.0) as u32,
    )
}

// ── Hover card geometry ─────────────────────────────────────────────────────
// The Slint component takes its height from the `hover-height` property, so
// these estimates are the single source of truth for the pin hit-test, the
// edge-flip math, and the rendered size.

const CARD_W: f32 = 440.0;
/// Top padding + list bottom padding + footer rule and row; must match the
/// `HoverCard` layout in `overlays.slint`.
const CARD_CHROME: f32 = 12.0 + 8.0 + 1.0 + 30.0;
const CARD_MAX_H: f32 = 460.0;
/// Text column width inside the card (card width minus side padding).
const CARD_TEXT_W: f32 = CARD_W - 28.0;
/// View-edge margin and pointer→card gaps.
const EDGE: f32 = 8.0;
const GAP_X: f32 = 14.0;
const GAP_Y: f32 = 20.0;

/// The editor view's logical pixel size — hover coordinates are
/// editor-view-relative, so clamping against the view (not the window)
/// keeps the card inside the window whatever the pane chrome offset is.
/// Before the first layout pass the element reports a stub size; fall back
/// to the window like [`editor_grid`] does.
pub(super) fn view_size(app: &AppWindow) -> (f32, f32) {
    let w = app.get_editor_view_width();
    let h = app.get_editor_view_height();
    if w >= 200.0 && h >= 100.0 {
        return (w, h);
    }
    let size = app.window().size();
    let scale = app.window().scale_factor().max(1.0);
    (size.width as f32 / scale, size.height as f32 / scale)
}

/// Rendered height of one hover line.  Prose wraps, so its height comes
/// from an average-glyph-width estimate that errs tall: a little slack at the
/// end of a paragraph is invisible, a clipped last line is not.
fn hover_line_height(kind: &str, text: &str) -> f32 {
    let wrapped = |char_w: f32, width: f32, line_h: f32| {
        let chars = text.chars().count().max(1) as f32;
        (chars * char_w / width).ceil().max(1.0) * line_h
    };
    match kind {
        "gap" => 8.0,
        "rule" => 9.0,
        "code" => 18.0,
        "heading" => wrapped(7.6, CARD_TEXT_W, 19.0) + 2.0,
        "bullet" => wrapped(6.7, CARD_TEXT_W - 16.0, 17.0) + 2.0,
        "muted" => wrapped(6.2, CARD_TEXT_W - 20.0, 16.0) + 4.0,
        "error" | "warning" | "info" => wrapped(6.2, CARD_TEXT_W - 40.0, 16.0) + 14.0,
        _ => wrapped(6.7, CARD_TEXT_W, 17.0) + 2.0,
    }
}

/// Per-line heights plus, for code lines, whether each opens/closes its
/// block (the block's rounded band gets inner padding at both ends).
pub(super) fn hover_line_layout(lines: &[kernel::state::HoverLine]) -> Vec<(f32, bool, bool)> {
    let is_code = |j: Option<usize>| {
        j.and_then(|j| lines.get(j))
            .is_some_and(|l| l.kind == "code")
    };
    lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let first = l.kind == "code" && !is_code(i.checked_sub(1));
            let last = l.kind == "code" && !is_code(Some(i + 1));
            let mut h = hover_line_height(&l.kind, &l.text);
            if first {
                h += 6.0;
            }
            if last {
                h += 6.0;
            }
            (h, first, last)
        })
        .collect()
}

/// Monospace columns that fit the card's code band.
const CODE_COLS: usize = 52;

/// Hard-wrap long code lines (spans cannot wrap): break after the last
/// `, ` or space that fits, continuing with a hanging indent.
pub(super) fn wrap_code(lines: &[kernel::state::HoverLine]) -> Vec<kernel::state::HoverLine> {
    let mut out = Vec::with_capacity(lines.len());
    for l in lines {
        if l.kind != "code" || l.text.chars().count() <= CODE_COLS {
            out.push(l.clone());
            continue;
        }
        let mut rest: String = l.text.clone();
        let mut first = true;
        while rest.chars().count() > CODE_COLS {
            let limit = rest
                .char_indices()
                .nth(CODE_COLS)
                .map(|(i, _)| i)
                .unwrap_or(rest.len());
            let cut = rest[..limit]
                .rfind(", ")
                .map(|i| i + 2)
                .or_else(|| rest[..limit].rfind(' ').map(|i| i + 1))
                .filter(|&i| i > 8)
                .unwrap_or(limit);
            let (head, tail) = rest.split_at(cut);
            out.push(kernel::state::HoverLine {
                kind: "code".into(),
                text: if first {
                    head.trim_end().to_string()
                } else {
                    format!("    {}", head.trim_end())
                },
            });
            first = false;
            rest = tail.to_string();
        }
        out.push(kernel::state::HoverLine {
            kind: "code".into(),
            text: if first { rest } else { format!("    {rest}") },
        });
    }
    out
}

/// Card size for already-wrapped lines (see [`wrap_code`]).
pub(super) fn hover_card_geometry(lines: &[kernel::state::HoverLine]) -> (f32, f32) {
    let body: f32 = hover_line_layout(lines).iter().map(|(h, _, _)| h).sum();
    (CARD_W, (body + CARD_CHROME).min(CARD_MAX_H))
}

/// Place the card below-right of the pointer, flipping over the opposite
/// edge (above at the bottom, left at the right) when that spot would run
/// past the view; clamp as the last resort for cards bigger than the view.
pub(super) fn hover_card_position(
    px: f32,
    py: f32,
    w: f32,
    h: f32,
    view_w: f32,
    view_h: f32,
) -> (f32, f32) {
    let right = px + GAP_X;
    let below = py + GAP_Y;
    let x = if right + w <= view_w - EDGE {
        right
    } else if px - GAP_X - w >= EDGE {
        px - GAP_X - w
    } else {
        right.clamp(EDGE, (view_w - w - EDGE).max(EDGE))
    };
    let y = if below + h <= view_h - EDGE {
        below
    } else if py - GAP_Y - h >= EDGE {
        py - GAP_Y - h
    } else {
        below.clamp(EDGE, (view_h - h - EDGE).max(EDGE))
    };
    (x, y)
}

/// Boundary-aware count of exact whole-word occurrences.
pub(super) fn count_word_occurrences(text: &str, word: &str) -> usize {
    if word.is_empty() {
        return 0;
    }
    let edge = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut n = 0;
    let mut from = 0;
    while let Some(rel) = text[from..].find(word) {
        let start = from + rel;
        let end = start + word.len();
        if edge(text[..start].chars().next_back()) && edge(text[end..].chars().next()) {
            n += 1;
        }
        from = end;
    }
    n
}

pub(crate) fn advance_window_ready(
    launcher_visible: bool,
    window_ready: &mut bool,
    last_logical_width: &mut f32,
    logical_width: f32,
) -> bool {
    if launcher_visible {
        return false;
    }
    if *window_ready {
        return true;
    }
    if logical_width < 200.0 || (logical_width - *last_logical_width).abs() >= 1.0 {
        *last_logical_width = logical_width;
        false
    } else {
        *window_ready = true;
        true
    }
}

pub(crate) fn revision_of(editor: &Editor) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mix = |h: &mut u64, v: u64| {
        *h ^= v;
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    let rev_sum: u64 = editor
        .buffers
        .iter()
        .map(|(_, arc)| arc.lock().unwrap_or_else(|e| e.into_inner()).revision())
        .sum();
    mix(&mut h, rev_sum);
    mix(
        &mut h,
        editor.view_tree.focused_window().map(|w| w.0).unwrap_or(0),
    );
    mix(
        &mut h,
        editor
            .view_tree
            .focused_buffer()
            .map(|b| b as u64 + 1)
            .unwrap_or(0),
    );
    mix(&mut h, editor.view_tree.len() as u64);
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_opens_below_right_when_it_fits() {
        let (x, y) = hover_card_position(100.0, 100.0, 420.0, 200.0, 1200.0, 800.0);
        assert_eq!((x, y), (114.0, 120.0));
    }

    #[test]
    fn card_flips_above_at_the_bottom_edge() {
        let (x, y) = hover_card_position(100.0, 700.0, 420.0, 200.0, 1200.0, 800.0);
        // below would end at 920 > 792; above ends at 480 — fully visible
        assert_eq!(y, 480.0);
        assert_eq!(x, 114.0);
    }

    #[test]
    fn card_stays_below_while_it_fits() {
        let (_, y) = hover_card_position(100.0, 320.0, 420.0, 400.0, 1200.0, 800.0);
        // below ends at 740 ≤ 792 — no flip
        assert_eq!(y, 340.0);
        let (x, y) = hover_card_position(100.0, 500.0, 420.0, 400.0, 1200.0, 800.0);
        // below ends at 940 > 792; above starts at 80 ≥ 8 — flips
        assert_eq!(y, 80.0);
        assert_eq!(x, 114.0);
    }

    #[test]
    fn card_clamps_when_neither_side_fits() {
        let (x, y) = hover_card_position(50.0, 250.0, 420.0, 300.0, 500.0, 500.0);
        // below ends at 570, above would start at -70 → clamp into the view
        assert_eq!(x, 64.0);
        assert_eq!(y, 192.0);
    }

    #[test]
    fn card_flips_left_at_the_right_edge() {
        let (x, y) = hover_card_position(1000.0, 100.0, 420.0, 200.0, 1200.0, 800.0);
        assert_eq!(x, 566.0);
        assert_eq!(y, 120.0);
    }

    fn hl(kind: &str, text: &str) -> kernel::state::HoverLine {
        kernel::state::HoverLine {
            kind: kind.into(),
            text: text.into(),
        }
    }

    #[test]
    fn geometry_grows_with_lines_and_caps() {
        assert_eq!(
            hover_card_geometry(&[hl("text", "short")]),
            (440.0, CARD_CHROME + 19.0)
        );
        let many: Vec<_> = (0..100).map(|_| hl("text", "line")).collect();
        assert_eq!(hover_card_geometry(&many).1, 460.0);
    }

    #[test]
    fn code_blocks_get_caps_only_at_their_ends() {
        let lines = [
            hl("code", "a"),
            hl("code", "b"),
            hl("text", "x"),
            hl("code", "c"),
        ];
        let layout = hover_line_layout(&lines);
        assert_eq!(layout[0], (24.0, true, false));
        assert_eq!(layout[1], (24.0, false, true));
        assert_eq!(layout[3], (30.0, true, true));
    }

    #[test]
    fn long_code_lines_wrap_at_a_separator() {
        let sig = "pub fn render_frame(ed: &Editor, surface: &mut Surface) -> FrameStats";
        let out = wrap_code(&[hl("code", sig)]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].text, "pub fn render_frame(ed: &Editor,");
        assert_eq!(out[1].text, "    surface: &mut Surface) -> FrameStats");
        assert!(out.iter().all(|l| l.kind == "code"));
    }

    #[test]
    fn occurrences_count_whole_words_only() {
        assert_eq!(count_word_occurrences("cat scatter cat. cat-", "cat"), 3);
        assert_eq!(count_word_occurrences("cats cat", "cat"), 1);
        assert_eq!(count_word_occurrences("", "cat"), 0);
        assert_eq!(count_word_occurrences("cat", ""), 0);
        assert_eq!(count_word_occurrences("cabìn cabìn", "cabìn"), 2);
    }

    #[test]
    fn window_ready_stays_false_while_launcher_is_visible() {
        let mut ready = false;
        let mut last_w = 0.0;
        assert!(!advance_window_ready(true, &mut ready, &mut last_w, 1280.0));
        assert!(!advance_window_ready(true, &mut ready, &mut last_w, 1280.0));
        assert!(!ready);
        assert!(!advance_window_ready(false, &mut ready, &mut last_w, 1280.0));
        assert!(advance_window_ready(false, &mut ready, &mut last_w, 1280.0));
        assert!(ready);
    }
}
