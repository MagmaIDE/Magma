//! Renderer-agnostic shaped `DisplayList` IR — the foundation for moving
//! Magma off the fixed `char`-cell `Surface` grid onto a proportional
//! glyph-run, variable-line-height, inline-widget GPU pipeline.

use super::gpu_atlas::{GlyphUv, GpuGlyphAtlas};
use super::gpu_instances::{GlyphInstance, RectInstance};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionedGlyph {
    pub ch: char,
    pub x_offset: f32,
    pub x_advance: f32,
    pub bold: bool,
    pub italic: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnderlineStyle {
    Solid,
    Wavy,
    Dotted,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InlineWidgetKind {
    InlayHint(String),
    CodeLens(String),
    ColorSwatch([f32; 4]),
}

#[derive(Debug, Clone, PartialEq)]
pub enum DisplayItem {
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: [f32; 4],
    },
    SelectionRect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: [f32; 4],
    },
    GlyphRun {
        x: f32,
        y: f32,
        line_height: f32,
        color: [f32; 4],
        glyphs: Vec<PositionedGlyph>,
    },
    Underline {
        x: f32,
        y: f32,
        w: f32,
        thickness: f32,
        style: UnderlineStyle,
        color: [f32; 4],
    },
    InlineWidget {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        kind: InlineWidgetKind,
        fg: [f32; 4],
        bg: [f32; 4],
    },
}

#[derive(Debug, Clone, Default)]
pub struct DisplayList {
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub items: Vec<DisplayItem>,
}

impl DisplayList {
    pub fn new(viewport_w: f32, viewport_h: f32) -> Self {
        Self {
            viewport_w,
            viewport_h,
            items: Vec::new(),
        }
    }

    pub fn push_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        self.items.push(DisplayItem::Rect { x, y, w, h, color });
    }

    pub fn push_selection(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        self.items
            .push(DisplayItem::SelectionRect { x, y, w, h, color });
    }

    pub fn push_glyph_run(
        &mut self,
        x: f32,
        y: f32,
        line_height: f32,
        color: [f32; 4],
        glyphs: Vec<PositionedGlyph>,
    ) {
        self.items.push(DisplayItem::GlyphRun {
            x,
            y,
            line_height,
            color,
            glyphs,
        });
    }

    pub fn push_underline(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        thickness: f32,
        style: UnderlineStyle,
        color: [f32; 4],
    ) {
        self.items.push(DisplayItem::Underline {
            x,
            y,
            w,
            thickness,
            style,
            color,
        });
    }

    pub fn push_inline_widget(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        kind: InlineWidgetKind,
        fg: [f32; 4],
        bg: [f32; 4],
    ) {
        self.items.push(DisplayItem::InlineWidget {
            x,
            y,
            w,
            h,
            kind,
            fg,
            bg,
        });
    }

    /// Lower shaped display items into GPU rectangle and glyph instance batches.
    /// Respects per-glyph `x_advance` (proportional fonts/ligatures) and variable
    /// line heights without snapping to a fixed character grid.
    pub fn to_instances(&self, atlas: &GpuGlyphAtlas) -> (Vec<RectInstance>, Vec<GlyphInstance>) {
        let mut rects = Vec::new();
        let mut glyphs = Vec::new();
        let aw = atlas.atlas_width.max(1) as f32;
        let ah = atlas.atlas_height.max(1) as f32;

        let push_char = |out: &mut Vec<GlyphInstance>,
                         ch: char,
                         sx: f32,
                         sy: f32,
                         fg: [f32; 4]| {
            if ch == ' ' || ch == '\0' {
                return;
            }
            let uv: GlyphUv = atlas.glyphs.get(&ch).copied().unwrap_or(GlyphUv {
                x: 0,
                y: 0,
                w: atlas.cell_w,
                h: atlas.cell_h,
            });
            out.push(GlyphInstance {
                screen_x: sx,
                screen_y: sy,
                uv_x: uv.x as f32 / aw,
                uv_y: uv.y as f32 / ah,
                uv_w: uv.w as f32 / aw,
                uv_h: uv.h as f32 / ah,
                fg,
            });
        };

        for item in &self.items {
            match item {
                DisplayItem::Rect { x, y, w, h, color }
                | DisplayItem::SelectionRect { x, y, w, h, color } => {
                    rects.push(RectInstance {
                        x: *x,
                        y: *y,
                        w: *w,
                        h: *h,
                        color: *color,
                    });
                }
                DisplayItem::GlyphRun {
                    x,
                    y,
                    color,
                    glyphs: run,
                    ..
                } => {
                    let mut pen_x = *x;
                    for g in run {
                        push_char(&mut glyphs, g.ch, pen_x + g.x_offset, *y, *color);
                        pen_x += g.x_advance;
                    }
                }
                DisplayItem::Underline {
                    x,
                    y,
                    w,
                    thickness,
                    color,
                    ..
                } => {
                    rects.push(RectInstance {
                        x: *x,
                        y: *y,
                        w: *w,
                        h: *thickness,
                        color: *color,
                    });
                }
                DisplayItem::InlineWidget {
                    x,
                    y,
                    w,
                    h,
                    kind,
                    fg,
                    bg,
                } => {
                    rects.push(RectInstance {
                        x: *x,
                        y: *y,
                        w: *w,
                        h: *h,
                        color: *bg,
                    });
                    match kind {
                        InlineWidgetKind::InlayHint(text) | InlineWidgetKind::CodeLens(text) => {
                            let step = atlas.cell_w.max(1) as f32;
                            for (idx, ch) in text.chars().enumerate() {
                                push_char(&mut glyphs, ch, *x + idx as f32 * step, *y, *fg);
                            }
                        }
                        InlineWidgetKind::ColorSwatch(swatch) => {
                            let pad = 2.0f32;
                            rects.push(RectInstance {
                                x: *x + pad,
                                y: *y + pad,
                                w: (*w - pad * 2.0).max(1.0),
                                h: (*h - pad * 2.0).max(1.0),
                                color: *swatch,
                            });
                        }
                    }
                }
            }
        }
        (rects, glyphs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_list_lowers_proportional_glyphs_selections_and_inline_widgets() {
        let atlas = GpuGlyphAtlas::new();
        let mut dl = DisplayList::new(800.0, 600.0);
        dl.push_selection(10.0, 20.0, 45.0, 18.0, [0.2, 0.4, 0.8, 0.3]);
        dl.push_glyph_run(
            10.0,
            20.0,
            18.0,
            [1.0, 1.0, 1.0, 1.0],
            vec![
                PositionedGlyph {
                    ch: 'W',
                    x_offset: 0.0,
                    x_advance: 12.5,
                    bold: false,
                    italic: false,
                },
                PositionedGlyph {
                    ch: 'i',
                    x_offset: 0.0,
                    x_advance: 4.5,
                    bold: false,
                    italic: false,
                },
            ],
        );
        dl.push_inline_widget(
            30.0,
            20.0,
            40.0,
            16.0,
            InlineWidgetKind::InlayHint(": u32".into()),
            [0.6, 0.6, 0.6, 1.0],
            [0.1, 0.1, 0.1, 1.0],
        );

        let (rects, glyphs) = dl.to_instances(&atlas);
        assert_eq!(rects.len(), 2); // selection + inline widget bg
        assert_eq!(glyphs.len(), 6); // 'W', 'i', ':', 'u', '3', '2' (space skipped)
        assert!((glyphs[0].screen_x - 10.0).abs() < 0.01);
        assert!((glyphs[1].screen_x - 22.5).abs() < 0.01);
    }
}
