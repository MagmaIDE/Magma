//! End-to-end keystroke-to-pixels latency harness.
//!
//! Boots the real editor (Janet VM + all builtins + open project buffer +
//! glyph atlas + RGBA surface) and measures the full keystroke path:
//!   dispatch_key → Janet event dispatch → render_frame_damaged →
//!   row signature check → dirty-row RGBA blit.
//!
//! Run: `cargo bench --bench e2e_keystroke_pixels --features janet`

use std::time::Instant;

use kernel::command::builtin;
use kernel::input;
use kernel::render::CursorPaint;
use kernel::render::damage::{SurfaceDamage, render_frame_damaged};
use kernel::render::frame::frame_panes;
use kernel::render::gpu_atlas::GpuGlyphAtlas;
use kernel::render::surface::Surface;
use kernel::state::Editor;
use kernel::storage::disk::DiskFileSystem;
use ui::pane::{CHAR_W, LINE_H, blit_rgba, blit_rgba_rows, surface_row_signature};

fn synthetic_rust_doc(lines: usize) -> String {
    let mut s = String::with_capacity(lines * 48);
    for i in 0..lines {
        s.push_str(&format!(
            "pub fn compute_{i}(x: i64) -> i64 {{ x + {i} * 2 }}\n"
        ));
    }
    s
}

fn boot_real_editor(doc: &str) -> (Editor, Surface, GpuGlyphAtlas, Vec<u8>, Vec<u64>, f64) {
    let t0 = Instant::now();
    let mut ed = Editor::new(Box::new(DiskFileSystem::new()));
    builtin::register_builtin_commands(&mut ed);

    #[cfg(feature = "janet")]
    {
        ed.runtime = Some(Box::new(scripting::JanetRuntime));
        scripting::init(&mut ed);
    }

    let key = ed.create_buffer_from_str("bench.rs", doc);
    if let Some(win) = ed.view_tree.focused_window_mut() {
        win.buffer_id = Some(key);
    }
    ed.editor_mode.accepts_text = true;

    let mut surface = Surface::new(120, 40);
    ed.view_tree.resize(120, 40);
    let mut atlas = GpuGlyphAtlas::new();
    let chain = ed.font_config.font_chain();
    render_frame_damaged(&ed, &mut surface, CursorPaint::Skip, &SurfaceDamage::Full);
    atlas.ensure_surface_glyphs(&surface, &chain);
    let (rgba, _, _) = blit_rgba(&surface, &atlas, CHAR_W, LINE_H, 1.0);
    let row_sigs: Vec<u64> = (0..surface.height)
        .map(|y| surface_row_signature(&surface, y))
        .collect();
    let startup_ms = t0.elapsed().as_secs_f64() * 1000.0;
    (ed, surface, atlas, rgba, row_sigs, startup_ms)
}

fn percentile_us(samples: &[u64], p: usize) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    sorted[(p * (sorted.len() - 1)) / 100] as f64 / 1000.0
}

fn main() {
    println!("Magma E2E keystroke-to-pixels latency harness\n");

    let doc = synthetic_rust_doc(2_500); // ~125 KB
    let (mut ed, mut surface, mut atlas, mut rgba, mut row_sigs, startup_ms) =
        boot_real_editor(&doc);
    println!("cold startup (Editor + Janet + builtins + first RGBA frame): {startup_ms:.2} ms");

    let key = ed
        .view_tree
        .focused_window()
        .and_then(|w| ed.view_tree.buffer(w))
        .unwrap();
    if let Some(view) = ed.view_of_buffer_mut(key) {
        view.set_cursor(doc.len() / 2);
    }
    let _ = ed.invalidation.take();

    let mut samples_ns = Vec::with_capacity(200);
    let mut line_damaged_frames = 0usize;
    for i in 0..200 {
        let ch = if i % 10 == 9 { " " } else { "x" };
        let t0 = Instant::now();
        input::dispatch_key(&mut ed, ch);
        let (_, damage) = ed.invalidation.take();
        if matches!(damage, SurfaceDamage::Lines { .. }) {
            line_damaged_frames += 1;
        }
        let (r0, r1) = match &damage {
            SurfaceDamage::Lines {
                pane,
                start_line,
                end_line,
            } => {
                if let Some(win) = ed.view_tree.window(*pane)
                    && let Some((_, area)) = frame_panes(&ed).into_iter().find(|(p, _)| p.id == *pane)
                {
                    let y0 = area
                        .y
                        .saturating_add(start_line.saturating_sub(win.scroll_offset) as u16)
                        .min(surface.height - 1);
                    let y1 = area
                        .y
                        .saturating_add(end_line.saturating_sub(win.scroll_offset) as u16)
                        .min(surface.height - 1);
                    (y0, y1)
                } else {
                    (0, surface.height - 1)
                }
            }
            _ => (0, surface.height - 1),
        };
        render_frame_damaged(&ed, &mut surface, CursorPaint::Skip, &damage);
        let chain = ed.font_config.font_chain();
        atlas.ensure_surface_glyphs(&surface, &chain);
        let mut dirty: Option<(u16, u16)> = None;
        for y in r0..=r1 {
            let sig = surface_row_signature(&surface, y);
            if row_sigs[y as usize] != sig {
                row_sigs[y as usize] = sig;
                dirty = Some(match dirty {
                    Some((s, e)) => (s.min(y), e.max(y)),
                    None => (y, y),
                });
            }
        }
        if let Some((s, e)) = dirty {
            blit_rgba_rows(&surface, &atlas, CHAR_W, LINE_H, 1.0, &mut rgba, s, e);
        }
        samples_ns.push(t0.elapsed().as_nanos() as u64);
    }

    let p50 = percentile_us(&samples_ns, 50);
    let p95 = percentile_us(&samples_ns, 95);
    let p99 = percentile_us(&samples_ns, 99);
    println!(
        "e2e typing (Janet + damaged render + dirty-row blit) p50 {p50:>7.1}µs  p95 {p95:>7.1}µs  p99 {p99:>7.1}µs  (n={})",
        samples_ns.len()
    );

    #[cfg(debug_assertions)]
    const STARTUP_BUDGET_MS: f64 = 4_000.0;
    #[cfg(not(debug_assertions))]
    const STARTUP_BUDGET_MS: f64 = 1_000.0;

    let typing_pass = p99 <= 16_000.0;
    let startup_pass = startup_ms <= STARTUP_BUDGET_MS;
    let damage_pass = line_damaged_frames >= 180;
    println!(
        "gate e2e typing p99 <= 16000µs: {:.1}µs  {}",
        p99,
        if typing_pass { "PASS" } else { "FAIL" }
    );
    println!(
        "gate cold startup <= {:.0}ms: {:.2}ms  {}",
        STARTUP_BUDGET_MS,
        startup_ms,
        if startup_pass { "PASS" } else { "FAIL" }
    );
    println!(
        "gate line-scoped damage >= 180/200 frames: {}/200  {}",
        line_damaged_frames,
        if damage_pass { "PASS" } else { "FAIL" }
    );
    std::process::exit(if typing_pass && startup_pass && damage_pass {
        0
    } else {
        1
    });
}
