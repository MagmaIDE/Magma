//! Soft/word-wrap segmentation for a laid-out row.

use crate::RowLayout;

/// One visual wrapped segment of a logical line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrapSegment {
    /// Start grapheme index (inclusive) in `RowLayout`.
    pub start_idx: usize,
    /// End grapheme index (exclusive) in `RowLayout`.
    pub end_idx: usize,
    /// Start byte offset (inclusive) relative to line start.
    pub start_byte: usize,
    /// End byte offset (exclusive) relative to line start.
    pub end_byte: usize,
    /// Total display cells in this segment.
    pub cells: usize,
}

/// Split `layout` into visual segments of at most `max_cols` display cells.
/// Prefers breaking after whitespace/punctuation; falls back to a hard break
/// when a single token exceeds `max_cols`.
pub fn wrap_segments(layout: &RowLayout, max_cols: usize) -> Vec<WrapSegment> {
    let max_cols = max_cols.max(1);
    let n = layout.widths.len();
    if n == 0 {
        return vec![WrapSegment {
            start_idx: 0,
            end_idx: 0,
            start_byte: 0,
            end_byte: layout.line_len,
            cells: 0,
        }];
    }

    let mut segments = Vec::new();
    let mut seg_start = 0usize;

    while seg_start < n {
        let mut cells = 0usize;
        let mut idx = seg_start;
        let mut last_break: Option<(usize, usize)> = None;

        while idx < n {
            let w = (layout.widths[idx] as usize).max(1);
            if idx > seg_start && cells + w > max_cols {
                break;
            }
            cells += w;
            let ch = layout.leads[idx];
            if ch.is_whitespace() || matches!(ch, '-' | '/' | ',' | ';' | ')' | ']' | '}') {
                last_break = Some((idx + 1, cells));
            }
            idx += 1;
        }

        let (seg_end, seg_cells) = if idx < n {
            if let Some((b_end, b_cells)) = last_break {
                if b_end > seg_start {
                    (b_end, b_cells)
                } else {
                    (idx, cells)
                }
            } else {
                (idx, cells)
            }
        } else {
            (idx, cells)
        };

        let start_byte = layout.offsets[seg_start] as usize;
        let end_byte = if seg_end < n {
            layout.offsets[seg_end] as usize
        } else {
            layout.line_len
        };

        segments.push(WrapSegment {
            start_idx: seg_start,
            end_idx: seg_end,
            start_byte,
            end_byte,
            cells: seg_cells,
        });
        seg_start = seg_end;
    }

    segments
}
