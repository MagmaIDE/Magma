//! Procedural shape coverage — gutter markers drawn by geometry instead of
//! font glyphs, so they look identical at every editor font and DPI.

/// Continuous 1-logical-pixel vertical indent guide hairline.
pub const INDENT_GUIDE_LINE: char = '\u{23B8}';
/// Dashed 1-logical-pixel vertical indent guide hairline.
pub const INDENT_GUIDE_DASHED: char = '┊';

/// The glyphs the kernel paints as gutter markers and indent guides.  Several
/// of these codepoints are missing from common mono faces (which renders the
/// box fallback in their place) and font glyphs vary in weight or leave
/// inter-row gaps; baking geometry into the atlas cells removes the font from
/// the equation.
pub const MARKER_GLYPHS: &[char] = &[
    '●',
    '○',
    '▎',
    '▸',
    '▾',
    '▶',
    INDENT_GUIDE_LINE,
    INDENT_GUIDE_DASHED,
];

pub fn is_marker(ch: char) -> bool {
    MARKER_GLYPHS.contains(&ch)
}

/// Paint `ch` as geometry into the RGBA atlas buffer at the given cell.
/// Returns false for non-marker characters so the caller falls back to the
/// font outline.
pub fn paint_marker(
    pixels: &mut [u8],
    ch: char,
    cell_x: u32,
    cell_y: u32,
    cell_w: u32,
    cell_h: u32,
    atlas_w: u32,
) -> bool {
    if !is_marker(ch) {
        return false;
    }
    for py in 0..cell_h {
        for px in 0..cell_w {
            let a = marker_alpha(ch, px, py, cell_w, cell_h);
            if a == 0 {
                continue;
            }
            let idx = (((cell_y + py) * atlas_w + cell_x + px) * 4) as usize;
            if idx + 3 < pixels.len() {
                pixels[idx] = 255;
                pixels[idx + 1] = 255;
                pixels[idx + 2] = 255;
                pixels[idx + 3] = a;
            }
        }
    }
    true
}

fn marker_alpha(ch: char, px: u32, py: u32, cell_w: u32, cell_h: u32) -> u8 {
    match ch {
        '●' => disc_alpha(px, py, cell_w, cell_h, true),
        '○' => disc_alpha(px, py, cell_w, cell_h, false),
        '▎' => bar_alpha(px, py, cell_w, cell_h),
        '▸' => chevron_alpha(px, py, cell_w, cell_h, false),
        '▾' => chevron_alpha(px, py, cell_w, cell_h, true),
        '▶' => play_alpha(px, py, cell_w, cell_h),
        INDENT_GUIDE_LINE => indent_line_alpha(px, cell_w),
        INDENT_GUIDE_DASHED => indent_dashed_alpha(px, py, cell_w, cell_h),
        _ => 0,
    }
}

pub fn play_alpha(px: u32, py: u32, cell_w: u32, cell_h: u32) -> u8 {
    let cw = cell_w.max(1) as f32;
    let ch = cell_h.max(1) as f32;
    let cx = cw / 2.0;
    let cy = ch / 2.0;
    let r = cw.min(ch) * 0.44;
    let x_left = cx - r * 0.82;
    let x_right = cx + r * 0.96;
    let x = px as f32 + 0.5;
    let y = py as f32 + 0.5;
    let dx = (x_left - x).max(x - x_right);
    let t = ((x - x_left) / (x_right - x_left).max(0.01)).clamp(0.0, 1.0);
    let dy = (y - cy).abs() - r * (1.0 - t);
    antialias(dx.max(dy))
}

/// Continuous 1-logical-pixel vertical hairline aligned to the left stem of
/// monospace glyphs, spanning the full cell height so consecutive lines join
/// with zero vertical gaps (Zed style).
fn indent_line_alpha(px: u32, cell_w: u32) -> u8 {
    let x0 = (cell_w / 9).max(1).min(cell_w.saturating_sub(1));
    let stroke = if cell_w >= 16 { 2 } else { 1 };
    if px >= x0 && px < (x0 + stroke).min(cell_w) {
        255
    } else {
        0
    }
}

/// Dashed 1-logical-pixel vertical hairline with the same column alignment.
fn indent_dashed_alpha(px: u32, py: u32, cell_w: u32, cell_h: u32) -> u8 {
    if indent_line_alpha(px, cell_w) == 0 {
        return 0;
    }
    let dash = (cell_h / 4).max(2);
    if (py % (dash * 2)) < dash { 255 } else { 0 }
}

/// Anti-aliased coverage of a signed distance (inside ≤ 0): one pixel of
/// feather across the boundary.
fn antialias(d: f32) -> u8 {
    ((0.5 - d).clamp(0.0, 1.0) * 255.0) as u8
}

/// The largest disc radius that keeps a clear pixel between the disc and the
/// cell boundary — the dot reads as fat as the marker column allows without
/// touching its neighbours.
fn disc_radius(cell_w: u32, cell_h: u32) -> f32 {
    cell_w.min(cell_h).max(2) as f32 / 2.0 - 1.0
}

/// Anti-aliased coverage (0–255) of a breakpoint disc at one pixel of a
/// `cell_w × cell_h` cell.  `filled` renders a solid disc (●), otherwise a
/// ring (○).  The disc is centred in the cell.
pub fn disc_alpha(px: u32, py: u32, cell_w: u32, cell_h: u32, filled: bool) -> u8 {
    let cw = cell_w.max(1) as f32;
    let ch = cell_h.max(1) as f32;
    let cx = cw / 2.0;
    let cy = ch / 2.0;
    let radius = disc_radius(cell_w, cell_h);
    let dx = px as f32 + 0.5 - cx;
    let dy = py as f32 + 0.5 - cy;
    let dist = (dx * dx + dy * dy).sqrt();
    if filled {
        antialias(dist - radius)
    } else {
        let half_thickness = (radius * 0.30).max(1.0) / 2.0;
        antialias((dist - radius).abs() - half_thickness)
    }
}

/// The git-sign bar (`▎`): a full-height slab hanging off the cell's left
/// edge.
pub fn bar_alpha(px: u32, py: u32, cell_w: u32, cell_h: u32) -> u8 {
    let cw = cell_w.max(1) as f32;
    let ch = cell_h.max(1) as f32;
    let x = px as f32 + 0.5;
    let y = py as f32 + 0.5;
    let dx = (cw * 0.08 - x).max(x - cw * 0.52);
    let dy = (ch * 0.03 - y).max(y - ch * 0.97);
    antialias(dx.max(dy))
}

/// Fold chevrons (`▾` open, `▸` folded): the broad, shallow stroke the
/// VS Code and IntelliJ fold controls use — about twice as wide as it is
/// deep, with round caps and a round join.  The font's own small codepoint
/// variants read as pinpricks at body size, and a solid triangle shouts.
pub fn chevron_alpha(px: u32, py: u32, cell_w: u32, cell_h: u32, down: bool) -> u8 {
    let cw = cell_w.max(1) as f32;
    let ch = cell_h.max(1) as f32;
    let base = cw.min(ch);
    let cx = cw / 2.0;
    let cy = ch / 2.0;
    // The same shape rotated a quarter turn: the open mark is broad and
    // shallow, the closed one tall and narrow.
    let (half_breadth, half_depth) = (base * 0.42, base * 0.25);
    // A polyline in path order: the two strokes meet at the vertex, and
    // only the union of the segments carries ink.
    let pts: [(f32, f32); 3] = if down {
        [
            (cx - half_breadth, cy - half_depth),
            (cx, cy + half_depth),
            (cx + half_breadth, cy - half_depth),
        ]
    } else {
        [
            (cx - half_depth, cy - half_breadth),
            (cx + half_depth, cy),
            (cx - half_depth, cy + half_breadth),
        ]
    };
    let half_stroke = (base * 0.08).max(0.85);
    let x = px as f32 + 0.5;
    let y = py as f32 + 0.5;
    let mut dist = f32::INFINITY;
    for i in 0..2 {
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[i + 1];
        let ex = x1 - x0;
        let ey = y1 - y0;
        let len2 = ex * ex + ey * ey;
        let t = if len2 > 0.0 {
            (((x - x0) * ex + (y - y0) * ey) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let qx = x - (x0 + t * ex);
        let qy = y - (y0 + t * ey);
        dist = dist.min((qx * qx + qy * qy).sqrt());
    }
    antialias(dist - half_stroke)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CW: u32 = 18;
    const CH: u32 = 34;

    #[test]
    fn filled_disc_is_solid_at_center_and_clear_at_corners() {
        assert_eq!(disc_alpha(CW / 2, CH / 2, CW, CH, true), 255);
        assert_eq!(disc_alpha(0, 0, CW, CH, true), 0);
        assert_eq!(disc_alpha(CW - 1, CH - 1, CW, CH, true), 0);
    }

    #[test]
    fn ring_is_hollow_at_center_and_painted_on_the_rim() {
        assert_eq!(disc_alpha(CW / 2, CH / 2, CW, CH, false), 0);
        let rim_x = (CW as f32 / 2.0 + disc_radius(CW, CH) - 0.5) as u32;
        assert!(
            disc_alpha(rim_x, CH / 2, CW, CH, false) > 0,
            "the rim must carry coverage"
        );
    }

    #[test]
    fn disc_fills_the_marker_column_but_never_touches_the_cell_edge() {
        let mut ink_cols = 0;
        for px in 0..CW {
            if disc_alpha(px, CH / 2, CW, CH, true) > 0 {
                ink_cols += 1;
            }
        }
        assert!(ink_cols >= CW * 3 / 4, "the disc must read as a fat dot");
        let edge = disc_alpha(0, CH / 2, CW, CH, true);
        assert_eq!(edge, 0, "cell edge must stay clear");
    }

    #[test]
    fn markers_are_geometry_only_for_the_gutter_set() {
        for ch in MARKER_GLYPHS.iter().copied() {
            assert!(is_marker(ch));
            assert!(
                (0..CW).any(|px| marker_alpha(ch, px, CH / 2, CW, CH) > 0),
                "{ch} must carry ink on the cell's middle row"
            );
        }
        assert!(!is_marker('a') && !is_marker('█') && !is_marker('□'));
        assert_eq!(marker_alpha('a', CW / 2, CH / 2, CW, CH), 0);
    }

    #[test]
    fn indent_guide_line_is_continuous_and_hairline_thin() {
        for py in 0..20 {
            let inked: Vec<u32> = (0..9)
                .filter(|&px| marker_alpha(INDENT_GUIDE_LINE, px, py, 9, 20) == 255)
                .collect();
            assert_eq!(inked.len(), 1, "1x cell must draw a 1px hairline on row {py}");
        }
        for py in 0..CH {
            let inked: Vec<u32> = (0..CW)
                .filter(|&px| marker_alpha(INDENT_GUIDE_LINE, px, py, CW, CH) == 255)
                .collect();
            assert_eq!(
                inked.len(),
                2,
                "2x HiDPI cell must draw a 1-logical-px (2px) hairline on row {py}"
            );
        }
    }

    /// First/last inked column and row of one chevron, as `(left, right,
    /// top, bottom)`.
    fn chevron_ink(cell_w: u32, cell_h: u32, down: bool) -> (u32, u32, u32, u32) {
        let alpha = |px: u32, py: u32| chevron_alpha(px, py, cell_w, cell_h, down);
        let left = (0..cell_w)
            .find(|&px| (0..cell_h).any(|py| alpha(px, py) > 0))
            .expect("chevron has ink");
        let right = (0..cell_w)
            .rev()
            .find(|&px| (0..cell_h).any(|py| alpha(px, py) > 0))
            .unwrap();
        let top = (0..cell_h)
            .find(|&py| (0..cell_w).any(|px| alpha(px, py) > 0))
            .unwrap();
        let bottom = (0..cell_h)
            .rev()
            .find(|&py| (0..cell_w).any(|px| alpha(px, py) > 0))
            .unwrap();
        (left, right, top, bottom)
    }

    #[test]
    fn fold_chevrons_read_as_broad_shallow_fold_controls() {
        for down in [false, true] {
            // Hollow: the wedge is gone, the stroke only feathers the cell
            // centre (the vertex sits off it).
            assert!(
                chevron_alpha(CW / 2, CH / 2, CW, CH, down) < 64,
                "a filled wedge would paint the centre solid"
            );
            // Never touches the cell edges.
            assert_eq!(chevron_alpha(0, 0, CW, CH, down), 0);
            assert_eq!(chevron_alpha(CW - 1, 0, CW, CH, down), 0);
            assert_eq!(chevron_alpha(0, CH - 1, CW, CH, down), 0);
            assert_eq!(chevron_alpha(CW - 1, CH - 1, CW, CH, down), 0);

            let (left, right, top, bottom) = chevron_ink(CW, CH, down);
            let (w, h) = (right - left + 1, bottom - top + 1);
            // The editor fold control is a broad, shallow mark — not the
            // tall down arrow a V spanning the cell's whole height reads as.
            if down {
                assert!(
                    w as f32 >= h as f32 * 1.3,
                    "the open chevron must be broader than deep, got {w}x{h}"
                );
            } else {
                assert!(
                    h as f32 >= w as f32 * 1.3,
                    "the closed chevron is the same shape rotated, got {w}x{h}"
                );
            }
            // Centred both ways.
            let mid_x = (left + right) as f32 / 2.0;
            let mid_y = (top + bottom) as f32 / 2.0;
            assert!(
                (mid_x - CW as f32 / 2.0).abs() <= 1.0,
                "x off centre: {mid_x}"
            );
            assert!(
                (mid_y - CH as f32 / 2.0).abs() <= 1.0,
                "y off centre: {mid_y}"
            );
        }
        // Orientation: the vertex sits below centre when open (▾) and right
        // of centre when folded (▸).
        let depth = CW.min(CH) as f32 * 0.22;
        let down_vertex_y = (CH as f32 / 2.0 + depth) as u32;
        assert!(
            (0..CW).any(|px| chevron_alpha(px, down_vertex_y, CW, CH, true) > 0),
            "the open chevron's vertex must carry ink"
        );
        let right_vertex_x = (CW as f32 / 2.0 + depth) as u32;
        assert!(
            chevron_alpha(right_vertex_x, CH / 2, CW, CH, false) > 0,
            "the folded chevron must point right"
        );
    }

    #[test]
    fn play_marker_is_solid_at_center_and_clear_at_corners() {
        assert_eq!(play_alpha(CW / 2, CH / 2, CW, CH), 255);
        assert_eq!(play_alpha(0, 0, CW, CH), 0);
        assert_eq!(play_alpha(CW - 1, CH - 1, CW, CH), 0);
        let ink_cols = (0..CW)
            .filter(|&px| play_alpha(px, CH / 2, CW, CH) > 0)
            .count();
        assert!(
            ink_cols >= (CW * 2 / 3) as usize,
            "play icon should fill most of the cell"
        );
    }

    #[test]
    fn git_sign_bar_hangs_off_the_left_edge_full_height() {
        assert_eq!(bar_alpha(2, CH / 2, CW, CH), 255);
        assert_eq!(
            bar_alpha(CW - 1, CH / 2, CW, CH),
            0,
            "right half stays clear"
        );
        assert!(bar_alpha(2, 4, CW, CH) > 0 && bar_alpha(2, CH - 5, CW, CH) > 0);
    }
}
