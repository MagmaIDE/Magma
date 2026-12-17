//! Programming font ligature shaping over a laid-out `RowLayout`.
//!
//! Replaces common multi-character operator sequences with their display
//! ligature glyphs while preserving exact byte offsets and total display cell
//! width so cursor placement and mouse hit-testing remain 1:1 with the buffer.

use crate::RowLayout;

const LIGATURES_3: &[(&[char; 3], char)] = &[
    (&['=', '=', '='], '≡'),
    (&['!', '=', '='], '≢'),
    (&['<', '=', '>'], '⇔'),
    (&['.', '.', '.'], '…'),
];

const LIGATURES_2: &[(&[char; 2], char)] = &[
    (&['-', '>'], '→'),
    (&['<', '-'], '←'),
    (&['=', '>'], '⇒'),
    (&['!', '='], '≠'),
    (&['<', '='], '≤'),
    (&['>', '='], '≥'),
    (&[':', ':'], '∷'),
    (&['<', '<'], '«'),
    (&['>', '>'], '»'),
    (&['.', '.'], '‥'),
];

/// Shape multi-character operator ligatures in-place on `layout`.
/// Continuation cells keep their original byte offset and column, with lead
/// replaced by a space so the ligature glyph occupies the operator span cleanly.
pub fn shape_ligatures(layout: &mut RowLayout) {
    let n = layout.leads.len();
    let mut i = 0usize;
    while i < n {
        if i + 3 <= n
            && layout.widths[i] == 1
            && layout.widths[i + 1] == 1
            && layout.widths[i + 2] == 1
        {
            let tri = [layout.leads[i], layout.leads[i + 1], layout.leads[i + 2]];
            if let Some((_, glyph)) = LIGATURES_3.iter().find(|(pat, _)| **pat == tri) {
                layout.leads[i] = *glyph;
                layout.leads[i + 1] = ' ';
                layout.leads[i + 2] = ' ';
                i += 3;
                continue;
            }
        }
        if i + 2 <= n && layout.widths[i] == 1 && layout.widths[i + 1] == 1 {
            let pair = [layout.leads[i], layout.leads[i + 1]];
            if let Some((_, glyph)) = LIGATURES_2.iter().find(|(pat, _)| **pat == pair) {
                layout.leads[i] = *glyph;
                layout.leads[i + 1] = ' ';
                i += 2;
                continue;
            }
        }
        i += 1;
    }
}
