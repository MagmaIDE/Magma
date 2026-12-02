//! ViewTree — manages visible panes with layout constraints (split, tab, float).
//!
//! Absorbs the layout logic previously in kernel/window/mod.rs.
//! WindowTree → ViewTree; Window → Pane.
//!
//! Pure geometry and focus state: panes, splits, tabs, floats, and scroll
//! markers.  Rendering, input routing, and buffer ownership stay in the
//! editor.

mod layout;
pub use layout::SplitDivider;
#[cfg(test)]
mod tests;

use id::WindowId;
use layout::SplitNode;

/// Direction of a split.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitDirection {
    Horizontal,
    Vertical,
}

/// How a pane participates in the layout tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutConstraint {
    /// Side-by-side (Horizontal) or stacked (Vertical) tiling split.
    Split(SplitDirection),
    /// Tabbed group — only one member visible at a time.
    Tab,
    /// Floating overlay at an explicit screen position.
    Float,
}

impl Default for LayoutConstraint {
    fn default() -> Self {
        LayoutConstraint::Split(SplitDirection::Horizontal)
    }
}

/// A single pane in the ViewTree (replaces Window).
#[derive(Debug, Clone)]
pub struct Pane {
    pub id: WindowId,
    pub buffer_id: Option<usize>,
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    pub cursor_row: u16,
    pub cursor_col: u16,
    pub scroll_offset: usize,
    /// First visible content column (0 = line start).  The gutter is fixed;
    /// only text columns pan.
    pub scroll_left: usize,
    /// Fractional layout weight [0.0, 1.0] for proportional horizontal sizing.
    pub weight: f32,
    /// When true, scroll_offset is the explicit top line (not cursor-following).
    pub scroll_pinned: bool,
    /// When true, scroll_left is the explicit first column (not cursor-following).
    pub scroll_left_pinned: bool,
    /// Buffer `scroll_offset`/`scroll_cursor` were computed for; a mismatch
    /// (buffer switch) re-derives the viewport from the cursor.
    pub scroll_buf: Option<usize>,
    /// Cursor offset at the last sync — a change releases a manual scroll pin.
    pub scroll_cursor: Option<usize>,
    /// Panes sharing a link id scroll together (the two halves of a diff).
    pub scroll_link: Option<u32>,
    /// How this pane was created in the layout tree.
    pub layout: LayoutConstraint,
}

impl Pane {
    pub fn new(id: WindowId) -> Self {
        Pane {
            id,
            buffer_id: None,
            x: 0,
            y: 0,
            width: 80,
            height: 24,
            cursor_row: 0,
            cursor_col: 0,
            scroll_offset: 0,
            scroll_left: 0,
            weight: 1.0,
            scroll_pinned: false,
            scroll_left_pinned: false,
            scroll_buf: None,
            scroll_cursor: None,
            scroll_link: None,
            layout: LayoutConstraint::default(),
        }
    }
}

/// ViewTree — manages all visible panes and their geometry.
///
/// The layout engine (redistribute) derives each pane's (x, y, width, height)
/// from fractional weights and terminal dimensions.  Panes tile along ONE
/// axis set by the most recent split — mixed nesting is a documented
/// non-feature until the recursive layout pass lands.
pub struct ViewTree {
    panes: Vec<Pane>,
    split_root: Option<SplitNode>,
    focused: usize,
    next_id: u64,
    term_width: u16,
    term_height: u16,
    /// Axis of the most recent split (kept for inspection/tests).
    pub(crate) layout_axis: SplitDirection,
}

impl Default for ViewTree {
    fn default() -> Self {
        Self::new()
    }
}

impl ViewTree {
    pub fn new() -> Self {
        let pane = Pane::new(WindowId(1));
        ViewTree {
            panes: vec![pane],
            split_root: Some(SplitNode::Leaf(WindowId(1))),
            focused: 0,
            next_id: 2,
            term_width: 80,
            term_height: 24,
            layout_axis: SplitDirection::Horizontal,
        }
    }

    /// Recompute pane geometry from the recursive split tree.
    fn redistribute(&mut self) {
        let tw = self.term_width;
        let th = self.term_height.saturating_sub(1);
        if self.panes.is_empty() {
            return;
        }
        for pane in self
            .panes
            .iter_mut()
            .filter(|p| p.layout == LayoutConstraint::Tab)
        {
            pane.x = 0;
            pane.y = 0;
            pane.width = tw;
            pane.height = th;
        }
        if let Some(root) = &self.split_root {
            root.layout(0, 0, tw, th, &mut self.panes);
        }
    }

    /// Split `target_id` along `direction` (`Horizontal` = left|right,
    /// `Vertical` = top/bottom). When `before` is true, the new pane sits on
    /// the left/top; otherwise on the right/bottom.
    pub fn split_pane(
        &mut self,
        target_id: WindowId,
        direction: SplitDirection,
        before: bool,
    ) -> Option<WindowId> {
        let target = if self.pane(target_id).is_some() {
            target_id
        } else {
            self.focused_window()?
        };
        let buf_id = self.buffer(target);
        if let Some(p) = self.pane_mut(target)
            && p.layout == LayoutConstraint::Tab
        {
            p.layout = LayoutConstraint::Split(direction);
        }
        let new_id = WindowId(self.next_id);
        self.next_id += 1;
        let mut new_pane = Pane::new(new_id);
        new_pane.buffer_id = buf_id;
        new_pane.weight = 0.5;
        new_pane.layout = LayoutConstraint::Split(direction);
        if let Some(p) = self.pane_mut(target) {
            p.weight = 0.5;
        }
        self.panes.push(new_pane);

        match &mut self.split_root {
            Some(root) if root.contains(target) => {
                root.split_leaf(target, new_id, direction, before);
            }
            Some(root) => {
                // Target was a Tab pane not yet in the split tree: attach it.
                let old = root.clone();
                let pair = if before {
                    SplitNode::Split {
                        direction,
                        ratio: 0.5,
                        first: Box::new(SplitNode::Leaf(new_id)),
                        second: Box::new(SplitNode::Leaf(target)),
                    }
                } else {
                    SplitNode::Split {
                        direction,
                        ratio: 0.5,
                        first: Box::new(SplitNode::Leaf(target)),
                        second: Box::new(SplitNode::Leaf(new_id)),
                    }
                };
                *root = SplitNode::Split {
                    direction,
                    ratio: 0.5,
                    first: Box::new(old),
                    second: Box::new(pair),
                };
            }
            None => {
                let (first, second) = if before {
                    (SplitNode::Leaf(new_id), SplitNode::Leaf(target))
                } else {
                    (SplitNode::Leaf(target), SplitNode::Leaf(new_id))
                };
                self.split_root = Some(SplitNode::Split {
                    direction,
                    ratio: 0.5,
                    first: Box::new(first),
                    second: Box::new(second),
                });
            }
        }
        self.layout_axis = direction;
        self.redistribute();
        Some(new_id)
    }

    pub fn resize_weighted(&mut self, id: WindowId, w_weight: f32) {
        if let Some(p) = self.pane_mut(id) {
            p.weight = w_weight.clamp(0.01, 1.0);
        }
        if let Some(root) = &mut self.split_root {
            root.update_ratio_for(id, &self.panes);
        }
        self.redistribute();
    }

    /// Return every internal split divider's geometry in cell coordinates.
    pub fn split_dividers(&self) -> Vec<SplitDivider> {
        let mut out = Vec::new();
        let usable_h = self.term_height.saturating_sub(1).max(1);
        if let Some(root) = &self.split_root {
            root.dividers(1, 0, 0, self.term_width, usable_h, &mut out);
        }
        out
    }

    /// Directly set the split ratio of an internal split node (from mouse drag).
    pub fn set_split_ratio(&mut self, split_id: u64, ratio: f32) -> bool {
        let changed = self
            .split_root
            .as_mut()
            .is_some_and(|root| root.set_ratio(1, split_id, ratio));
        if changed {
            self.redistribute();
        }
        changed
    }

    pub fn focused_index(&self) -> usize {
        self.focused
    }

    pub fn restore(&mut self, panes: Vec<Pane>, focused_idx: usize) {
        self.split_root = SplitNode::from_panes(&panes);
        self.panes = panes;
        self.focused = focused_idx.min(self.panes.len().saturating_sub(1));
        self.redistribute();
    }

    pub fn focused_window(&self) -> Option<WindowId> {
        self.panes.get(self.focused).map(|p| p.id)
    }

    pub fn focused_window_mut(&mut self) -> Option<&mut Pane> {
        self.panes.get_mut(self.focused)
    }

    pub fn pane(&self, id: WindowId) -> Option<&Pane> {
        self.panes.iter().find(|p| p.id == id)
    }

    pub fn pane_mut(&mut self, id: WindowId) -> Option<&mut Pane> {
        self.panes.iter_mut().find(|p| p.id == id)
    }

    /// Alias kept for call-site compatibility.
    pub fn window(&self, id: WindowId) -> Option<&Pane> {
        self.pane(id)
    }

    /// Alias kept for call-site compatibility.
    pub fn window_mut(&mut self, id: WindowId) -> Option<&mut Pane> {
        self.pane_mut(id)
    }

    pub fn buffer(&self, id: WindowId) -> Option<usize> {
        self.pane(id).and_then(|p| p.buffer_id)
    }

    pub fn set_buffer(&mut self, id: WindowId, buf_id: usize) {
        if let Some(p) = self.pane_mut(id) {
            p.buffer_id = Some(buf_id);
        }
    }

    pub fn close(&mut self, id: WindowId) {
        if self.panes.len() <= 1 {
            return;
        }
        if let Some(idx) = self.panes.iter().position(|p| p.id == id) {
            self.panes.remove(idx);
            if let Some(root) = self.split_root.take() {
                self.split_root = root.remove_leaf(id);
            }
            if self.focused >= idx && self.focused > 0 {
                self.focused -= 1;
            }
            self.focused = self.focused.min(self.panes.len().saturating_sub(1));
            self.redistribute();
        }
    }

    pub fn focus_next(&mut self) {
        if !self.panes.is_empty() {
            self.focused = (self.focused + 1) % self.panes.len();
        }
    }

    pub fn focus(&mut self, id: WindowId) {
        if let Some(idx) = self.panes.iter().position(|p| p.id == id) {
            self.focused = idx;
        }
    }

    pub fn split_horizontal(&mut self, id: WindowId) -> Option<WindowId> {
        self.split_pane(id, SplitDirection::Horizontal, false)
    }

    pub fn split_vertical(&mut self, id: WindowId) -> Option<WindowId> {
        self.split_pane(id, SplitDirection::Vertical, false)
    }

    /// Open a new tab: a `Tab`-layout pane showing `buf_id`, stacked over
    /// the other tabs at full editor size, focused immediately.
    pub fn open_tab(&mut self, buf_id: Option<usize>) -> WindowId {
        let new_id = WindowId(self.next_id);
        self.next_id += 1;
        let mut new_pane = Pane::new(new_id);
        new_pane.buffer_id = buf_id;
        new_pane.layout = LayoutConstraint::Tab;
        self.panes.push(new_pane);
        self.focus(new_id);
        self.redistribute();
        new_id
    }

    pub fn close_window(&mut self, id: WindowId) {
        self.close(id);
    }

    pub fn panes(&self) -> &[Pane] {
        &self.panes
    }

    pub fn panes_mut(&mut self) -> &mut [Pane] {
        &mut self.panes
    }

    /// Alias kept for call-site compatibility.
    pub fn windows(&self) -> &[Pane] {
        &self.panes
    }

    /// Alias kept for call-site compatibility.
    pub fn windows_mut(&mut self) -> &mut [Pane] {
        &mut self.panes
    }

    pub fn len(&self) -> usize {
        self.panes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.panes.is_empty()
    }

    pub fn resize(&mut self, width: u16, height: u16) {
        self.term_width = width;
        self.term_height = height;
        self.redistribute();
    }

    /// Buffer ID shown in the focused pane, if any.
    pub fn focused_buffer(&self) -> Option<usize> {
        self.focused_window().and_then(|id| self.buffer(id))
    }

    /// Swap the positions of two panes by ID (used for tab drag-to-reorder).
    pub fn reorder(&mut self, from: WindowId, to: WindowId) {
        if let (Some(a), Some(b)) = (
            self.panes.iter().position(|p| p.id == from),
            self.panes.iter().position(|p| p.id == to),
        ) {
            self.panes.swap(a, b);
        }
    }
}
