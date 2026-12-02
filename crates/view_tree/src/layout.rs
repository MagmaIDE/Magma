//! Recursive binary split tree for tiling editor panes.

use id::WindowId;

use crate::{Pane, SplitDirection};

/// Geometry of one internal split boundary in cell coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitDivider {
    /// Heap-indexed node ID within `SplitNode` (root = 1).
    pub split_id: u64,
    /// `Horizontal` splits left|right (vertical drag bar); `Vertical` splits top/bottom (horizontal drag bar).
    pub direction: SplitDirection,
    pub x: u16,
    pub y: u16,
    pub length: u16,
    pub container_start: u16,
    pub container_size: u16,
    pub ratio: f32,
}

/// Binary layout tree: each internal node splits its rectangle along
/// `direction` (`Horizontal` = left|right, `Vertical` = top/bottom) at `ratio`.
#[derive(Debug, Clone)]
pub(crate) enum SplitNode {
    Leaf(WindowId),
    Split {
        direction: SplitDirection,
        ratio: f32,
        first: Box<SplitNode>,
        second: Box<SplitNode>,
    },
}

impl SplitNode {
    pub(crate) fn contains(&self, id: WindowId) -> bool {
        match self {
            SplitNode::Leaf(leaf) => *leaf == id,
            SplitNode::Split { first, second, .. } => first.contains(id) || second.contains(id),
        }
    }

    /// Replace leaf `target` with a 50/50 split containing `target` and `new_id`.
    /// When `before` is true, `new_id` becomes `first` (left/top); otherwise `second` (right/bottom).
    pub(crate) fn split_leaf(
        &mut self,
        target: WindowId,
        new_id: WindowId,
        direction: SplitDirection,
        before: bool,
    ) -> bool {
        match self {
            SplitNode::Leaf(leaf) if *leaf == target => {
                let (first, second) = if before {
                    (SplitNode::Leaf(new_id), SplitNode::Leaf(target))
                } else {
                    (SplitNode::Leaf(target), SplitNode::Leaf(new_id))
                };
                *self = SplitNode::Split {
                    direction,
                    ratio: 0.5,
                    first: Box::new(first),
                    second: Box::new(second),
                };
                true
            }
            SplitNode::Leaf(_) => false,
            SplitNode::Split { first, second, .. } => {
                first.split_leaf(target, new_id, direction, before)
                    || second.split_leaf(target, new_id, direction, before)
            }
        }
    }

    /// Remove `target` from the tree, collapsing its parent split to the
    /// surviving sibling. Returns `None` if the whole tree became empty.
    pub(crate) fn remove_leaf(self, target: WindowId) -> Option<SplitNode> {
        match self {
            SplitNode::Leaf(leaf) => {
                if leaf == target {
                    None
                } else {
                    Some(SplitNode::Leaf(leaf))
                }
            }
            SplitNode::Split {
                direction,
                ratio,
                first,
                second,
            } => {
                let f = first.remove_leaf(target);
                let s = second.remove_leaf(target);
                match (f, s) {
                    (Some(a), Some(b)) => Some(SplitNode::Split {
                        direction,
                        ratio,
                        first: Box::new(a),
                        second: Box::new(b),
                    }),
                    (Some(a), None) | (None, Some(a)) => Some(a),
                    (None, None) => None,
                }
            }
        }
    }

    /// Update the split ratio of the immediate parent split containing `target`.
    pub(crate) fn update_ratio_for(&mut self, target: WindowId, panes: &[Pane]) -> bool {
        let SplitNode::Split {
            ratio,
            first,
            second,
            ..
        } = self
        else {
            return false;
        };
        if matches!(first.as_ref(), SplitNode::Leaf(id) if *id == target)
            || matches!(second.as_ref(), SplitNode::Leaf(id) if *id == target)
        {
            let w1 = first.representative_weight(panes);
            let w2 = second.representative_weight(panes);
            *ratio = (w1 / (w1 + w2).max(0.01)).clamp(0.05, 0.95);
            return true;
        }
        first.update_ratio_for(target, panes) || second.update_ratio_for(target, panes)
    }

    fn representative_weight(&self, panes: &[Pane]) -> f32 {
        match self {
            SplitNode::Leaf(id) => panes
                .iter()
                .find(|p| p.id == *id)
                .map(|p| p.weight.max(0.01))
                .unwrap_or(0.5),
            SplitNode::Split { first, second, .. } => {
                (first.representative_weight(panes) + second.representative_weight(panes)) * 0.5
            }
        }
    }

    /// Recursively assign `(x, y, width, height)` to every leaf pane.
    pub(crate) fn layout(&self, x: u16, y: u16, w: u16, h: u16, panes: &mut [Pane]) {
        match self {
            SplitNode::Leaf(id) => {
                if let Some(p) = panes.iter_mut().find(|p| p.id == *id) {
                    p.x = x;
                    p.y = y;
                    p.width = w;
                    p.height = h;
                }
            }
            SplitNode::Split {
                direction,
                ratio,
                first,
                second,
            } => {
                let frac = ratio.clamp(0.05, 0.95);
                match direction {
                    SplitDirection::Horizontal => {
                        let first_w = ((frac * w as f32).round() as u16)
                            .max(1)
                            .min(w.saturating_sub(1).max(1));
                        let second_w = w.saturating_sub(first_w);
                        first.layout(x, y, first_w, h, panes);
                        second.layout(x + first_w, y, second_w, h, panes);
                    }
                    SplitDirection::Vertical => {
                        let first_h = ((frac * h as f32).round() as u16)
                            .max(1)
                            .min(h.saturating_sub(1).max(1));
                        let second_h = h.saturating_sub(first_h);
                        first.layout(x, y, w, first_h, panes);
                        second.layout(x, y + first_h, w, second_h, panes);
                    }
                }
            }
        }
    }

    /// Collect every internal split divider in cell coordinates.
    pub(crate) fn dividers(
        &self,
        id: u64,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        out: &mut Vec<SplitDivider>,
    ) {
        let SplitNode::Split {
            direction,
            ratio,
            first,
            second,
        } = self
        else {
            return;
        };
        let frac = ratio.clamp(0.05, 0.95);
        match direction {
            SplitDirection::Horizontal => {
                let first_w = ((frac * w as f32).round() as u16)
                    .max(1)
                    .min(w.saturating_sub(1).max(1));
                let second_w = w.saturating_sub(first_w);
                out.push(SplitDivider {
                    split_id: id,
                    direction: *direction,
                    x: x + first_w,
                    y,
                    length: h,
                    container_start: x,
                    container_size: w,
                    ratio: frac,
                });
                first.dividers(id * 2, x, y, first_w, h, out);
                second.dividers(id * 2 + 1, x + first_w, y, second_w, h, out);
            }
            SplitDirection::Vertical => {
                let first_h = ((frac * h as f32).round() as u16)
                    .max(1)
                    .min(h.saturating_sub(1).max(1));
                let second_h = h.saturating_sub(first_h);
                out.push(SplitDivider {
                    split_id: id,
                    direction: *direction,
                    x,
                    y: y + first_h,
                    length: w,
                    container_start: y,
                    container_size: h,
                    ratio: frac,
                });
                first.dividers(id * 2, x, y, w, first_h, out);
                second.dividers(id * 2 + 1, x, y + first_h, w, second_h, out);
            }
        }
    }

    /// Set the ratio of the split node identified by `target_id`.
    pub(crate) fn set_ratio(&mut self, id: u64, target_id: u64, new_ratio: f32) -> bool {
        let SplitNode::Split {
            ratio,
            first,
            second,
            ..
        } = self
        else {
            return false;
        };
        if id == target_id {
            *ratio = new_ratio.clamp(0.1, 0.9);
            return true;
        }
        first.set_ratio(id * 2, target_id, new_ratio)
            || second.set_ratio(id * 2 + 1, target_id, new_ratio)
    }

    /// Build a split tree from a slice of panes (used on session restore).
    pub(crate) fn from_panes(panes: &[Pane]) -> Option<SplitNode> {
        let mut iter = panes
            .iter()
            .filter(|p| p.layout != crate::LayoutConstraint::Tab);
        let first = iter.next()?;
        let mut root = SplitNode::Leaf(first.id);
        for p in iter {
            let dir = match p.layout {
                crate::LayoutConstraint::Split(d) => d,
                _ => SplitDirection::Horizontal,
            };
            root = SplitNode::Split {
                direction: dir,
                ratio: 0.5,
                first: Box::new(root),
                second: Box::new(SplitNode::Leaf(p.id)),
            };
        }
        Some(root)
    }
}
