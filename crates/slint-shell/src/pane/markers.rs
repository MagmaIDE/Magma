//! Gutter markers drawn at icon size.
//!
//! The kernel paints breakpoints (`●`/`○`) and run markers (`▶`) as single
//! grid cells, and the atlas bakes them as geometry clipped to that one cell
//! — a cell is about half a line tall, so the marks came out pinprick-small
//! and centred on their own cell rather than on their column.  The gutter
//! blit lifts them out of the grid instead and paints them here, sized from
//! the line height and centred on the column they belong to.

use kernel::render::shapes::{disc_alpha, play_alpha};
use kernel::render::surface::Surface;

use super::cell_size;

/// Disc diameter as a fraction of the line height.
const DISC_SCALE: f32 = 0.64;
/// Play-triangle box as a fraction of the line height.
const PLAY_SCALE: f32 = 0.58;
/// Play-triangle box as a fraction of the line height while hovered.
const PLAY_HOVER_SCALE: f32 = 0.74;

/// Effective icon box size as a fraction of the line height.
pub fn marker_scale(ch: char, hovered: bool) -> f32 {
    if ch == '▶' {
        if hovered {
            PLAY_HOVER_SCALE
        } else {
            PLAY_SCALE
        }
    } else {
        DISC_SCALE
    }
}

/// One lifted marker: grid position, the cells it is centred across, the
/// glyph, its final colour, and whether the pointer is hovering over it.
#[derive(Debug, Clone, PartialEq)]
pub struct GutterMarker {
    pub x: u16,
    pub y: u16,
    pub span: u16,
    pub ch: char,
    pub rgb: (u8, u8, u8),
    pub hovered: bool,
}

/// Mark any play (`▶`) marker under `hover_cell` as hovered (brightening it
/// slightly) and return its `(x, y)` so the caller can fold it into the gutter
/// repaint signature.
pub fn apply_hover(
    markers: &mut [GutterMarker],
    hover_cell: Option<(u16, u16)>,
) -> Option<(u16, u16)> {
    let (hx, hy) = hover_cell?;
    for m in markers.iter_mut() {
        if m.ch == '▶' && hy == m.y && hx >= m.x && hx < m.x + m.span.max(1) {
            m.hovered = true;
            m.rgb = (
                m.rgb.0.saturating_add(24),
                m.rgb.1.saturating_add(24),
                m.rgb.2.saturating_add(24),
            );
            return Some((m.x, m.y));
        }
    }
    None
}

fn is_lifted(ch: char) -> bool {
    matches!(ch, '●' | '○' | '▶')
}

/// Remove marker glyphs from `surface` (their cells keep the background) and
/// return them for `paint_markers`.  A marker followed by a blank cell owns
/// both — the breakpoint and run columns are two cells wide — so it centres
/// across the pair.
pub fn take_markers(surface: &mut Surface) -> Vec<GutterMarker> {
    let mut out = Vec::new();
    for y in 0..surface.height {
        for x in 0..surface.width {
            let Some(cell) = surface.cell(x, y).cloned() else {
                continue;
            };
            if !is_lifted(cell.ch) {
                continue;
            }
            let next_blank = surface.cell(x + 1, y).is_some_and(|c| c.ch == ' ');
            let span = if next_blank { 2 } else { 1 };
            let (mut r, mut g, mut b) = cell.style.fg;
            if cell.style.bold {
                r = r.saturating_add(24);
                g = g.saturating_add(24);
                b = b.saturating_add(24);
            }
            if cell.style.dim {
                r /= 2;
                g /= 2;
                b /= 2;
            }
            out.push(GutterMarker {
                x,
                y,
                span,
                ch: cell.ch,
                rgb: (r, g, b),
                hovered: false,
            });
            surface.set_cell(x, y, ' ', Some(cell.style));
        }
    }
    out
}

/// Paint `markers` into an RGBA buffer of width `w` produced by `blit_rgba`
/// with the same cell metrics.
pub fn paint_markers(
    dst: &mut [u8],
    w: u32,
    h: u32,
    markers: &[GutterMarker],
    cell_w: u32,
    cell_h: u32,
    scale: f32,
) {
    let (cw, ch) = cell_size(cell_w, cell_h, scale);
    for m in markers {
        let k = marker_scale(m.ch, m.hovered);
        let size = ((ch as f32 * k).round() as u32).max(4);
        let cx = m.x as f32 * cw as f32 + m.span as f32 * cw as f32 / 2.0;
        let cy = m.y as f32 * ch as f32 + ch as f32 / 2.0;
        let bx = (cx - size as f32 / 2.0).round() as i64;
        let by = (cy - size as f32 / 2.0).round() as i64;
        for py in 0..size {
            for px in 0..size {
                let a = match m.ch {
                    '●' => disc_alpha(px, py, size, size, true),
                    '○' => disc_alpha(px, py, size, size, false),
                    _ => play_alpha(px, py, size, size),
                };
                if a == 0 {
                    continue;
                }
                let (x, y) = (bx + px as i64, by + py as i64);
                if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
                    continue;
                }
                let i = ((y as u32 * w + x as u32) * 4) as usize;
                let o = &mut dst[i..i + 4];
                o[0] = mix(m.rgb.0, o[0], a);
                o[1] = mix(m.rgb.1, o[1], a);
                o[2] = mix(m.rgb.2, o[2], a);
            }
        }
    }
}

fn mix(fg: u8, bg: u8, a: u8) -> u8 {
    ((fg as u32 * a as u32 + bg as u32 * (255 - a as u32)) / 255) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernel::render::surface::Style;

    fn surface_with(text: &str) -> Surface {
        let mut s = Surface::new(text.chars().count() as u16, 1);
        s.set_text(
            0,
            0,
            text,
            Some(Style {
                fg: (200, 40, 40),
                ..Default::default()
            }),
        );
        s
    }

    #[test]
    fn breakpoint_owns_its_trailing_blank_and_leaves_the_grid() {
        let mut s = surface_with("● 12 ▶▾");
        let m = take_markers(&mut s);
        assert_eq!(m.len(), 2);
        assert_eq!((m[0].x, m[0].span, m[0].ch), (0, 2, '●'));
        assert_eq!(
            (m[1].x, m[1].span, m[1].ch),
            (5, 1, '▶'),
            "no blank after: own cell only"
        );
        assert_eq!(s.cell(0, 0).unwrap().ch, ' ');
        assert_eq!(s.cell(5, 0).unwrap().ch, ' ');
        assert_eq!(
            s.cell(6, 0).unwrap().ch,
            '▾',
            "fold chevrons stay atlas glyphs"
        );
    }

    #[test]
    fn disc_is_centred_on_its_two_cell_column_at_icon_size() {
        let (cw, ch) = (8u32, 18u32);
        let (w, h) = (cw * 4, ch);
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let m = [GutterMarker {
            x: 0,
            y: 0,
            span: 2,
            ch: '●',
            rgb: (255, 0, 0),
            hovered: false,
        }];
        paint_markers(&mut buf, w, h, &m, cw, ch, 1.0);
        let inked: Vec<u32> = (0..w)
            .filter(|&x| buf[((h / 2 * w + x) * 4) as usize] > 0)
            .collect();
        let (l, r) = (*inked.first().unwrap(), *inked.last().unwrap());
        assert!(
            r - l + 1 >= 10,
            "disc must be icon-sized, got {}px",
            r - l + 1
        );
        let mid = (l + r) as f32 / 2.0;
        assert!(
            (mid - cw as f32).abs() <= 1.0,
            "centred on the column, got {mid}"
        );
    }

    #[test]
    fn play_marker_scales_up_when_hovered() {
        let (cw, ch) = (10u32, 20u32);
        let (w, h) = (cw * 4, ch);
        let mut base = [GutterMarker {
            x: 0,
            y: 0,
            span: 2,
            ch: '▶',
            rgb: (40, 180, 90),
            hovered: false,
        }];
        let mut buf_idle = vec![0u8; (w * h * 4) as usize];
        paint_markers(&mut buf_idle, w, h, &base, cw, ch, 1.0);
        let idle_ink = (0..w)
            .filter(|&x| buf_idle[((h / 2 * w + x) * 4 + 1) as usize] > 0)
            .count();

        let hit = apply_hover(&mut base, Some((1, 0)));
        assert_eq!(hit, Some((0, 0)));
        assert!(base[0].hovered);

        let mut buf_hover = vec![0u8; (w * h * 4) as usize];
        paint_markers(&mut buf_hover, w, h, &base, cw, ch, 1.0);
        let hover_ink = (0..w)
            .filter(|&x| buf_hover[((h / 2 * w + x) * 4 + 1) as usize] > 0)
            .count();

        assert!(
            hover_ink > idle_ink,
            "hovered play icon must be wider than idle ({hover_ink} vs {idle_ink})"
        );
    }
}
