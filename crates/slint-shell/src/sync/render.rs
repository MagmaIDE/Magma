//! Pane and gutter rasterization: kernel Surface → Slint images.
//!
//! Re-blits only when a signature changes, so status, tabs, and terminal
//! output updates do not touch the editor pixels.

use kernel::render::CursorPaint;
use kernel::render::damage::{SurfaceDamage, render_frame_damaged};
use kernel::render::surface::{Style, Surface};

use crate::{AppState, AppWindow, pane};

/// Map `SurfaceDamage` to an inclusive `(start_row, end_row)` range on the
/// surface, or `None` when the entire surface must be scanned.
fn damaged_row_range(state: &AppState, damage: &SurfaceDamage) -> Option<(u16, u16)> {
    let h = state.surface.height;
    if h == 0 {
        return None;
    }
    match damage {
        SurfaceDamage::Lines {
            pane,
            start_line,
            end_line,
        } => {
            let win = state.editor.view_tree.window(*pane)?;
            let area = kernel::render::frame::frame_panes(&state.editor)
                .into_iter()
                .find(|(p, _)| p.id == *pane)
                .map(|(_, a)| a)?;
            let rel_start = start_line.saturating_sub(win.scroll_offset);
            let rel_end = end_line.saturating_sub(win.scroll_offset);
            let y0 = area.y.saturating_add(rel_start as u16).min(h - 1);
            let y1 = area.y.saturating_add(rel_end as u16).min(h - 1);
            Some((y0, y1))
        }
        _ => None,
    }
}

/// Consume accumulated kernel invalidation and repaint the text `Surface` only
/// when editor content, gutter, overlays, or viewport size actually changed.
pub(crate) fn render_and_sync_surface(
    app: &AppWindow,
    state: &mut AppState,
    ppx: f32,
    force_full: bool,
) {
    let (mask, mut damage) = state.editor.invalidation.take();
    if force_full || state.surface_sig == 0 {
        damage = SurfaceDamage::Full;
    } else if !mask.needs_surface_repaint() {
        return;
    }
    if damage.is_empty() {
        damage = SurfaceDamage::Full;
    }
    let rows = damaged_row_range(state, &damage);
    render_frame_damaged(
        &state.editor,
        &mut state.surface,
        CursorPaint::Skip,
        &damage,
    );
    sync_pane_images(app, state, ppx, rows);
}

/// Intrinsic size of a blitted buffer in logical pixels.  The image elements
/// are drawn at exactly this size: stretching them to the view spreads the
/// leftover sub-cell strip over every row, and then the caret anchor
/// (row × cell) stops landing on the text it belongs to.
fn logical(px: u32, ppx: f32) -> f32 {
    px as f32 / ppx.max(1.0)
}

pub(crate) fn sync_pane_images(
    app: &AppWindow,
    state: &mut AppState,
    _ppx: f32,
    damaged_rows: Option<(u16, u16)>,
) {
    let ed = &mut state.editor;

    // Only re-blit and re-upload when the grid actually changed: status,
    // tabs, terminal output and other chrome updates do not touch it.
    // Image buffers render the decoded image instead of the text grid.
    let focused_key = ed.focused_buffer_key();
    let is_image = ed
        .buffers
        .get(focused_key)
        .map(|a| a.lock().unwrap_or_else(|e| e.into_inner()).image.is_some())
        .unwrap_or(false);

    if is_image {
        let sig = pane::surface_signature(&state.surface);
        let img = ed
            .buffers
            .get(focused_key)
            .unwrap()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .image
            .clone()
            .unwrap();
        let key = focused_key as u64 * 1_000_003 + img.width as u64 * 31 + img.height as u64;
        if key != state.image_pane_key {
            let bg = ed.theme_color("bg");
            let pw = state.surface.width as u32
                * pane::cell_size(state.cell_w, state.cell_h, state.atlas_ppx).0;
            let ph = state.surface.height as u32
                * pane::cell_size(state.cell_w, state.cell_h, state.atlas_ppx).1;
            let (rgba, w, h) = pane::blit_image(&img, pw.max(1), ph.max(1), bg);
            let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(w.max(1), h.max(1));
            let dst = buffer.make_mut_bytes();
            let n = dst.len().min(rgba.len());
            dst[..n].copy_from_slice(&rgba[..n]);
            app.set_pane(slint::Image::from_rgba8(buffer));
            app.set_pane_width(logical(w, state.atlas_ppx));
            app.set_pane_height(logical(h, state.atlas_ppx));
            state.image_pane_key = key;
        }
        // No gutter overlay for image buffers.
        app.set_gutter_visible(false);
        app.set_gutter(slint::Image::default());
        state.surface_sig = sig;
        state.gutter_sig = 0;
    } else {
        // ── Gutter: render the fixed left columns as a native overlay ──
        // The kernel still paints the gutter into the surface (so mouse
        // hit-testing and overlay math keep working), but we lift those
        // columns into a separate image and blank them in the pane so the
        // gutter is not drawn twice.
        let has_buf = ed.buffers.get(focused_key).is_some();
        let total_lines = ed
            .buffers
            .get(focused_key)
            .map(|a| a.lock().unwrap_or_else(|e| e.into_inner()).line_count())
            .unwrap_or(1);
        let multi_pane = kernel::render::frame::frame_panes(&*ed).len() > 1;
        let gutter_cols = if !has_buf || multi_pane {
            0
        } else {
            kernel::render::frame::gutter_cols(&*ed, focused_key, total_lines)
        };

        // Build a sub-surface holding only the gutter columns.
        let gutter_surf = if gutter_cols > 0 {
            let mut gs = Surface::new(gutter_cols as u16, state.surface.height);
            for y in 0..state.surface.height {
                for x in 0..gutter_cols as u16 {
                    if let Some(cell) = state.surface.cell(x, y) {
                        gs.set_cell(x, y, cell.ch, Some(cell.style));
                    }
                }
            }
            Some(gs)
        } else {
            None
        };

        // Signature first: lifting the markers blanks their cells, and a
        // `●` → `○` flip or play-icon hover change must still repaint.
        let mut gutter_sig = gutter_surf
            .as_ref()
            .map(pane::surface_signature)
            .unwrap_or(0);
        let hover_cell = state
            .hovering
            .then_some((ed.mouse_state.last_x, ed.mouse_state.last_y));
        let mut gutter_surf = gutter_surf;
        let mut markers = gutter_surf
            .as_mut()
            .map(pane::markers::take_markers)
            .unwrap_or_default();
        if let Some((hx, hy)) = pane::markers::apply_hover(&mut markers, hover_cell) {
            gutter_sig ^= ((hx as u64 + 1) << 32) ^ ((hy as u64 + 1) * 0x9e37_79b9_7f4a_7c15);
        }

        let chain = ed.font_config.font_chain();
        state.atlas.ensure_surface_glyphs(&state.surface, &chain);

        if gutter_cols > 0 && gutter_sig != state.gutter_sig {
            if let Some(gs) = &gutter_surf {
                let bg = ed.theme_color("bg");
                let gpu_img = state.gpu_renderer.borrow_mut().as_mut().and_then(|gpu| {
                    gpu.render_surface(
                        pane::wgpu_renderer::TargetSlot::Gutter,
                        gs,
                        &mut state.atlas,
                        state.cell_w,
                        state.cell_h,
                        state.atlas_ppx,
                        bg,
                        &markers,
                    )
                });
                if let Some((img, _, _)) = gpu_img {
                    app.set_gutter(img);
                } else {
                    let (mut rgba, pw, ph) = pane::blit_rgba(
                        gs,
                        &state.atlas,
                        state.cell_w,
                        state.cell_h,
                        state.atlas_ppx,
                    );
                    pane::markers::paint_markers(
                        &mut rgba,
                        pw,
                        ph,
                        &markers,
                        state.cell_w,
                        state.cell_h,
                        state.atlas_ppx,
                    );
                    let mut buffer =
                        slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(pw.max(1), ph.max(1));
                    let dst = buffer.make_mut_bytes();
                    let n = dst.len().min(rgba.len());
                    dst[..n].copy_from_slice(&rgba[..n]);
                    app.set_gutter(slint::Image::from_rgba8(buffer));
                }
            }
            state.gutter_sig = gutter_sig;
        } else if gutter_cols == 0 {
            app.set_gutter(slint::Image::default());
            state.gutter_sig = 0;
        }

        // Blank the gutter columns in the main surface so they are not
        // painted twice (the overlay above covers this region).
        if gutter_cols > 0 {
            let (bg_r, bg_g, bg_b) = ed.theme_color("bg");
            for y in 0..state.surface.height {
                for x in 0..gutter_cols as u16 {
                    state.surface.set_cell(
                        x,
                        y,
                        ' ',
                        Some(Style {
                            fg: (bg_r, bg_g, bg_b),
                            bg: (bg_r, bg_g, bg_b),
                            ..Default::default()
                        }),
                    );
                }
            }
        }

        app.set_gutter_visible(gutter_cols > 0);
        // The gutter image is laid out at device-true cell units; the width
        // and the caret's column anchor must use the same units or a
        // non-integral `cell_w × ppx` splits them apart.
        let (row_w, _) = pane::logical_cell(state.cell_w, state.cell_h, state.atlas_ppx);
        app.set_gutter_width((gutter_cols as f32) * row_w);

        // Hash only damaged rows when row cache matches current surface height.
        let surf_h = state.surface.height as usize;
        let full_rehash =
            state.pane_row_sigs.len() != surf_h || damaged_rows.is_none() || state.surface_sig == 0;
        let (check_start, check_end) = if full_rehash || surf_h == 0 {
            (0u16, state.surface.height.saturating_sub(1))
        } else {
            damaged_rows.unwrap()
        };
        if state.pane_row_sigs.len() != surf_h {
            state.pane_row_sigs.resize(surf_h, 0);
        }
        let mut dirty_range: Option<(u16, u16)> = None;
        if surf_h > 0 {
            for y in check_start..=check_end.min(state.surface.height - 1) {
                let row_sig = pane::surface_row_signature(&state.surface, y);
                if full_rehash || state.pane_row_sigs[y as usize] != row_sig {
                    state.pane_row_sigs[y as usize] = row_sig;
                    dirty_range = Some(match dirty_range {
                        Some((s, e)) => (s.min(y), e.max(y)),
                        None => (y, y),
                    });
                }
            }
        }
        let mut sig = 0xcbf2_9ce4_8422_2325u64;
        for &rs in &state.pane_row_sigs {
            sig ^= rs;
            sig = sig.wrapping_mul(0x0000_0100_0000_01b3);
        }
        let mut pane_markers = if multi_pane {
            pane::markers::take_markers(&mut state.surface)
        } else {
            Vec::new()
        };
        if let Some((hx, hy)) = pane::markers::apply_hover(&mut pane_markers, hover_cell) {
            sig ^= ((hx as u64 + 1) << 32) ^ ((hy as u64 + 1) * 0x9e37_79b9_7f4a_7c15);
            if state.surface.height > 0 {
                dirty_range = Some((0, state.surface.height - 1));
            }
        }
        if sig != state.surface_sig {
            let bg = ed.theme_color("bg");
            let gpu_img = state.gpu_renderer.borrow_mut().as_mut().and_then(|gpu| {
                gpu.render_surface(
                    pane::wgpu_renderer::TargetSlot::Pane,
                    &state.surface,
                    &mut state.atlas,
                    state.cell_w,
                    state.cell_h,
                    state.atlas_ppx,
                    bg,
                    &pane_markers,
                )
            });
            if let Some((img, pw, ph)) = gpu_img {
                app.set_pane(img);
                app.set_pane_width(logical(pw, state.atlas_ppx));
                app.set_pane_height(logical(ph, state.atlas_ppx));
            } else {
                let (cw, ch) = pane::cell_size(state.cell_w, state.cell_h, state.atlas_ppx);
                let pw = state.surface.width as u32 * cw;
                let ph = state.surface.height as u32 * ch;
                let needed_len = (pw * ph * 4) as usize;
                let needs_full_blit = state.pane_rgba.len() != needed_len
                    || state.pane_px_size != (pw, ph)
                    || full_rehash;
                if state.pane_rgba.len() != needed_len {
                    state.pane_rgba.resize(needed_len, 0);
                }
                state.pane_px_size = (pw, ph);
                let (blit_start, blit_end) = if needs_full_blit || state.surface.height == 0 {
                    (0u16, state.surface.height.saturating_sub(1))
                } else {
                    dirty_range.unwrap_or((0, state.surface.height.saturating_sub(1)))
                };
                if state.surface.height > 0 {
                    pane::blit_rgba_rows(
                        &state.surface,
                        &state.atlas,
                        state.cell_w,
                        state.cell_h,
                        state.atlas_ppx,
                        &mut state.pane_rgba,
                        blit_start,
                        blit_end,
                    );
                }
                if !pane_markers.is_empty() {
                    pane::markers::paint_markers(
                        &mut state.pane_rgba,
                        pw,
                        ph,
                        &pane_markers,
                        state.cell_w,
                        state.cell_h,
                        state.atlas_ppx,
                    );
                }
                let mut buffer =
                    slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(pw.max(1), ph.max(1));
                let dst = buffer.make_mut_bytes();
                let n = dst.len().min(state.pane_rgba.len());
                dst[..n].copy_from_slice(&state.pane_rgba[..n]);
                app.set_pane(slint::Image::from_rgba8(buffer));
                app.set_pane_width(logical(pw, state.atlas_ppx));
                app.set_pane_height(logical(ph, state.atlas_ppx));
            }
            state.surface_sig = sig;
        }
    }
}
