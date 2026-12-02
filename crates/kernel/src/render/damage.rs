//! Typed invalidation flags and pane/line surface damage tracking.

use std::ops::{BitOr, BitOrAssign};

use crate::render::decorations::render_overlays;
use crate::render::editor_view::EditorView;
use crate::render::frame::{frame_panes, render_frame_with};
use crate::render::host::FrameHost;
use crate::render::surface::{Style, Surface};
use crate::render::view::{CursorPaint, Rect, RenderCtx, View};
use crate::state::Editor;
use crate::state::id::WindowId;

/// Fine-grained invalidation mask so noisy background events (LSP progress,
/// task logs, agent deltas, DB/container polls) only dirty the chrome or tool
/// windows they actually affect instead of forcing a full text-surface repaint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DirtyMask(u32);

impl DirtyMask {
    pub const NONE: Self = Self(0);
    pub const EDITOR_CONTENT: Self = Self(1 << 0);
    pub const GUTTER: Self = Self(1 << 1);
    pub const OVERLAYS: Self = Self(1 << 2);
    pub const CHROME_TABS: Self = Self(1 << 3);
    pub const CHROME_STATUS: Self = Self(1 << 4);
    pub const TOOL_WINDOWS: Self = Self(1 << 5);
    pub const MINIMAP: Self = Self(1 << 6);

    pub const SURFACE: Self = Self(Self::EDITOR_CONTENT.0 | Self::GUTTER.0 | Self::OVERLAYS.0);
    pub const ALL: Self = Self(
        Self::EDITOR_CONTENT.0
            | Self::GUTTER.0
            | Self::OVERLAYS.0
            | Self::CHROME_TABS.0
            | Self::CHROME_STATUS.0
            | Self::TOOL_WINDOWS.0
            | Self::MINIMAP.0,
    );

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    pub const fn needs_surface_repaint(self) -> bool {
        self.intersects(Self::SURFACE)
    }
}

impl BitOr for DirtyMask {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for DirtyMask {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// Spatial damage within the text `Surface`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SurfaceDamage {
    #[default]
    None,
    Lines {
        pane: WindowId,
        start_line: usize,
        end_line: usize,
    },
    Pane(WindowId),
    Full,
}

impl SurfaceDamage {
    pub fn merge(&mut self, other: Self) {
        *self = match (std::mem::take(self), other) {
            (Self::Full, _) | (_, Self::Full) => Self::Full,
            (Self::None, x) | (x, Self::None) => x,
            (Self::Pane(a), Self::Pane(b)) if a == b => Self::Pane(a),
            (Self::Pane(a), Self::Lines { pane: b, .. })
            | (Self::Lines { pane: b, .. }, Self::Pane(a))
                if a == b =>
            {
                Self::Pane(a)
            }
            (
                Self::Lines {
                    pane: a,
                    start_line: s1,
                    end_line: e1,
                },
                Self::Lines {
                    pane: b,
                    start_line: s2,
                    end_line: e2,
                },
            ) if a == b => Self::Lines {
                pane: a,
                start_line: s1.min(s2),
                end_line: e1.max(e2),
            },
            _ => Self::Full,
        };
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, Self::None)
    }
}

/// Accumulated invalidation state consumed by the frontend frame loop.
#[derive(Debug, Clone, Default)]
pub struct InvalidationState {
    pub mask: DirtyMask,
    pub surface: SurfaceDamage,
}

impl InvalidationState {
    pub fn full() -> Self {
        Self {
            mask: DirtyMask::ALL,
            surface: SurfaceDamage::Full,
        }
    }

    pub fn mark(&mut self, mask: DirtyMask) {
        self.mask |= mask;
        if mask.needs_surface_repaint() {
            self.surface.merge(SurfaceDamage::Full);
        }
    }

    pub fn mark_pane(&mut self, pane: WindowId, mask: DirtyMask) {
        self.mask |= mask;
        if mask.needs_surface_repaint() {
            self.surface.merge(SurfaceDamage::Pane(pane));
        }
    }

    pub fn mark_lines(&mut self, pane: WindowId, start_line: usize, end_line: usize) {
        self.mask |= DirtyMask::EDITOR_CONTENT | DirtyMask::MINIMAP;
        self.surface.merge(SurfaceDamage::Lines {
            pane,
            start_line,
            end_line,
        });
    }

    pub fn is_dirty(&self) -> bool {
        !self.mask.is_empty()
    }

    pub fn needs_surface_repaint(&self) -> bool {
        self.mask.needs_surface_repaint() && !self.surface.is_empty()
    }

    pub fn take(&mut self) -> (DirtyMask, SurfaceDamage) {
        let mask = std::mem::replace(&mut self.mask, DirtyMask::NONE);
        let surface = std::mem::replace(&mut self.surface, SurfaceDamage::None);
        (mask, surface)
    }
}

/// Paint only the damaged region of `surface`, leaving untouched panes intact.
pub fn render_frame_damaged(
    editor: &Editor,
    surface: &mut Surface,
    cursor: CursorPaint,
    damage: &SurfaceDamage,
) {
    match damage {
        SurfaceDamage::None => {}
        SurfaceDamage::Full => render_frame_with(editor, surface, cursor),
        SurfaceDamage::Pane(target_pane)
        | SurfaceDamage::Lines {
            pane: target_pane, ..
        } => {
            let host: &dyn FrameHost = editor;
            let bg_style = Style {
                fg: host.theme_color("fg"),
                bg: host.theme_color("bg"),
                ..Default::default()
            };
            let mut found = false;
            for (pane, area) in frame_panes(host) {
                if pane.id != *target_pane {
                    continue;
                }
                found = true;
                clear_rect(surface, area, bg_style);
                if let Some(buf_id) = pane.buffer_id {
                    let ctx = RenderCtx {
                        editor,
                        area,
                        cursor,
                    };
                    EditorView {
                        buf_id,
                        pane_id: pane.id,
                    }
                    .render(surface, &ctx);
                }
            }
            if !found {
                render_frame_with(editor, surface, cursor);
                return;
            }
            render_overlays(
                editor,
                &editor.overlays,
                editor.theme_color("bg"),
                editor.theme_color("fg"),
                surface,
            );
        }
    }
}

fn clear_rect(surface: &mut Surface, area: Rect, style: Style) {
    let max_y = (area.y + area.height).min(surface.height);
    let max_x = (area.x + area.width).min(surface.width);
    for y in area.y..max_y {
        for x in area.x..max_x {
            surface.set_cell(x, y, ' ', Some(style));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirty_mask_separates_surface_from_tool_windows() {
        let mut inv = InvalidationState::default();
        inv.mark(DirtyMask::TOOL_WINDOWS | DirtyMask::CHROME_STATUS);
        assert!(inv.is_dirty());
        assert!(!inv.needs_surface_repaint());
        assert!(inv.surface.is_empty());

        inv.mark_lines(WindowId(1), 5, 10);
        assert!(inv.needs_surface_repaint());
        assert_eq!(
            inv.surface,
            SurfaceDamage::Lines {
                pane: WindowId(1),
                start_line: 5,
                end_line: 10
            }
        );
    }

    #[test]
    fn surface_damage_merges_same_pane_and_promotes_cross_pane() {
        let mut dmg = SurfaceDamage::Lines {
            pane: WindowId(1),
            start_line: 4,
            end_line: 8,
        };
        dmg.merge(SurfaceDamage::Lines {
            pane: WindowId(1),
            start_line: 2,
            end_line: 12,
        });
        assert_eq!(
            dmg,
            SurfaceDamage::Lines {
                pane: WindowId(1),
                start_line: 2,
                end_line: 12
            }
        );

        dmg.merge(SurfaceDamage::Pane(WindowId(2)));
        assert_eq!(dmg, SurfaceDamage::Full);
    }

    #[test]
    fn typing_single_character_records_line_level_damage() {
        let mut ed = Editor::new(Box::new(crate::storage::DiskFileSystem));
        let key = ed.create_buffer_from_str("demo.rs", "line 0\nline 1\nline 2\n");
        let wid = ed.view_tree.focused_window().unwrap();
        if let Some(win) = ed.view_tree.focused_window_mut() {
            win.buffer_id = Some(key);
        }
        if let Some(view) = ed.view_of_buffer_mut(key) {
            view.set_cursor(7); // start of line 1
        }
        ed.editor_mode.accepts_text = true;
        let _ = ed.invalidation.take();

        crate::input::dispatch_key(&mut ed, "x");
        assert_eq!(
            ed.invalidation.surface,
            SurfaceDamage::Lines {
                pane: wid,
                start_line: 1,
                end_line: 1,
            }
        );
    }
}
