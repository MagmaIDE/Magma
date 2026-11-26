//! Terminal dock sync: session tabs, the styled scrollback image, and the
//! signature gate that skips re-blitting unchanged output.
//!
//! Split from `sync/mod.rs` to keep the per-tick projection under the
//! file-size gate.

use std::hash::{Hash, Hasher};

use crate::{AppState, AppWindow, pane, theme};

/// BottomDock chrome above `TerminalView`: 4px top padding + 26px header.
const DOCK_CHROME_H: f32 = 30.0;

/// `(visible, thumb_size, thumb_pos)` for the terminal scrollbar.
/// `pos = 0.0` is the oldest scrollback line; `pos = 1.0` is the live bottom.
pub(crate) fn terminal_scrollbar_thumb(
    total: usize,
    visible: usize,
    scroll_from_bottom: usize,
) -> (bool, f32, f32) {
    let max_scroll = total.saturating_sub(visible);
    if max_scroll == 0 {
        return (false, 1.0, 1.0);
    }
    let size = (visible.max(1) as f32 / total.max(1) as f32).clamp(0.05, 1.0);
    let clamped = scroll_from_bottom.min(max_scroll);
    let pos = ((max_scroll - clamped) as f32 / max_scroll as f32).clamp(0.0, 1.0);
    (true, size, pos)
}

/// Scrollback offset from the bottom for a dragged track fraction in `0.0..=1.0`.
pub(crate) fn scroll_for_fraction(total: usize, visible: usize, fraction: f32) -> usize {
    let max_scroll = total.saturating_sub(visible);
    ((1.0 - fraction.clamp(0.0, 1.0)) * max_scroll as f32).round() as usize
}

pub(super) fn sync(app: &AppWindow, state: &mut AppState, logical_w: f32, ppx: f32, dock_h: f32) {
    let ed = &mut state.editor;
    // terminal sessions
    {
        let sessions: Vec<slint::SharedString> = ed
            .io
            .terminals
            .sessions
            .iter()
            .map(|s| s.title.as_str().into())
            .collect();
        state
            .m_sessions
            .set(sessions, |m| app.set_terminal_sessions(m));
        let active = ed
            .io
            .terminals
            .focused
            .and_then(|fid| ed.io.terminals.sessions.iter().position(|s| s.id == fid))
            .unwrap_or(0) as i32;
        app.set_terminal_active(active);
    }
    // terminal image (styled, device resolution)
    {
        let session_count = ed.io.terminals.sessions.len();
        let term_view_h = (dock_h - DOCK_CHROME_H).max(1.0);
        let (_, logical_cell_h) = pane::logical_cell(state.cell_w, state.cell_h, ppx);
        let (term_cols, term_rows) = pane::terminal_grid_size(
            logical_w,
            session_count,
            state.cell_w,
            state.cell_h,
            term_view_h,
        );
        app.set_terminal_body_height(term_rows as f32 * logical_cell_h);
        let term_id = ed
            .io
            .terminals
            .focused
            .or_else(|| ed.io.terminals.sessions.first().map(|s| s.id));
        if state.bottom == 0
            && let Some(id) = term_id
        {
            if state.terminal_grid != (id, term_cols, term_rows) {
                if let Err(e) = ed
                    .io
                    .terminals
                    .resize(id, term_cols as u16, term_rows as u16)
                {
                    state.message = e;
                }
                state.terminal_grid = (id, term_cols, term_rows);
                state.terminal_sig = 0;
            }
            if let Some(sess) = ed.io.terminals.get(id) {
                let total = sess.screen.line_count();
                let visible = term_rows as usize;
                let max_scroll = total.saturating_sub(visible);
                if state.terminal_scroll > max_scroll {
                    state.terminal_scroll = max_scroll;
                }
                let (sb_vis, sb_size, sb_pos) =
                    terminal_scrollbar_thumb(total, visible, state.terminal_scroll);
                app.set_terminal_scrollbar_visible(sb_vis);
                app.set_terminal_scrollbar_size(sb_size);
                app.set_terminal_scrollbar_pos(sb_pos);
                let start = total
                    .saturating_sub(visible)
                    .saturating_sub(state.terminal_scroll);
                let count = visible.min(total - start);
                let lines: Vec<_> = (start..start + count)
                    .map(|i| sess.screen.styled_line(i))
                    .collect();
                let cursor = if ed.io.terminals.focused == Some(id) && sess.screen.cursor_visible()
                {
                    let line =
                        sess.screen.scrollback_len() + sess.screen.cursor_screen_row() as usize;
                    line.checked_sub(start)
                        .filter(|row| *row < count)
                        .map(|row| (row, sess.screen.cursor_col() as usize))
                } else {
                    None
                };
                let terminal_palette = theme::palette(ed, &state.theme_name).terminal;
                // A full device-resolution blit plus texture upload only pays
                // for itself when the rendered rows actually changed.
                let content_key = format!("{:?}{cursor:?}{}", lines, state.theme_name);
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                content_key.hash(&mut hasher);
                let sig = hasher.finish();
                if sig != state.terminal_sig {
                    let chain = ed.font_config.font_chain();
                    state.atlas.ensure_glyphs(
                        lines.iter().flat_map(|l| l.text.chars()),
                        &chain,
                    );
                    let (cell_w, cell_h) = pane::cell_size(state.cell_w, state.cell_h, ppx);
                    let (rgba, tw, th) = pane::blit_terminal_rgba(
                        &lines,
                        &state.atlas,
                        term_cols,
                        term_rows,
                        cell_w,
                        cell_h,
                        &terminal_palette,
                        cursor,
                    );
                    let mut buffer =
                        slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(tw.max(1), th.max(1));
                    let dst = buffer.make_mut_bytes();
                    let n = dst.len().min(rgba.len());
                    dst[..n].copy_from_slice(&rgba[..n]);
                    app.set_terminal_image(slint::Image::from_rgba8(buffer));
                    state.terminal_sig = sig;
                }
            }
        } else if state.bottom == 0 {
            app.set_terminal_image(slint::Image::default());
            app.set_terminal_scrollbar_visible(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrollbar_hidden_when_no_scrollback() {
        assert_eq!(terminal_scrollbar_thumb(20, 20, 0), (false, 1.0, 1.0));
        assert_eq!(terminal_scrollbar_thumb(10, 20, 0), (false, 1.0, 1.0));
    }

    #[test]
    fn scrollbar_tracks_bottom_to_top() {
        let (vis, size, pos_bottom) = terminal_scrollbar_thumb(100, 20, 0);
        assert!(vis);
        assert!((size - 0.2).abs() < 1e-6);
        assert!((pos_bottom - 1.0).abs() < 1e-6);

        let (_, _, pos_top) = terminal_scrollbar_thumb(100, 20, 80);
        assert!(pos_top.abs() < 1e-6);

        let (_, _, pos_mid) = terminal_scrollbar_thumb(100, 20, 40);
        assert!((pos_mid - 0.5).abs() < 1e-6);
    }

    #[test]
    fn drag_fraction_inverts_to_scroll_from_bottom() {
        assert_eq!(scroll_for_fraction(100, 20, 1.0), 0);
        assert_eq!(scroll_for_fraction(100, 20, 0.0), 80);
        assert_eq!(scroll_for_fraction(100, 20, 0.5), 40);
    }
}
