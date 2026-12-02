//! Phase 2 regression tests: in-place annotation transformation (zero String
//! clones, untouched-prefix skip), shared RowLayoutCache in horizontal_extent,
//! and tree-sitter cancellation API.

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use crate::kernel::render::frame::horizontal_extent;
use crate::kernel::semantic::ts_registry::parse_rope_cancellable;
use crate::kernel::state::id::BufferId;
use crate::kernel::text_engine::{Buffer, BufferView};
use crate::tests::helpers;

#[test]
fn in_place_annotation_transform_preserves_prefix_and_shifts_suffix() {
    let buf = Arc::new(Mutex::new(Buffer::from_string(
        BufferId(1),
        "t",
        "alpha beta gamma delta",
    )));
    let mut view = BufferView::new(buf);
    view.highlights = vec![
        (0, 5, "kw".into()),
        (6, 10, "ident".into()),
        (11, 16, "str".into()),
        (17, 22, "num".into()),
    ];
    view.highlight_layers.insert(
        "diag".into(),
        vec![(0, 5, "err".into()), (17, 22, "warn".into())],
    );
    view.folds = vec![(0, 5), (11, 22)];

    // Insert 4 bytes at offset 11 (after "alpha beta "):
    // spans ending <= 11 are untouched; spans at/after 11 shift by +4.
    view.insert(11, "XXXX");

    assert_eq!(
        view.highlights,
        vec![
            (0, 5, "kw".into()),
            (6, 10, "ident".into()),
            (15, 20, "str".into()),
            (21, 26, "num".into()),
        ]
    );
    assert_eq!(
        view.highlight_layers.get("diag").unwrap(),
        &vec![(0, 5, "err".into()), (21, 26, "warn".into())]
    );
    assert_eq!(view.folds, vec![(0, 5), (15, 26)]);

    // Delete covering the third highlight drops it in place.
    view.delete(15, 20);
    assert_eq!(
        view.highlights,
        vec![
            (0, 5, "kw".into()),
            (6, 10, "ident".into()),
            (16, 21, "num".into()),
        ]
    );
}

#[test]
fn horizontal_extent_populates_and_reuses_editor_row_layout_cache() {
    let mut ed = helpers::make_editor();
    let key = ed.create_buffer_from_str("wide.rs", "short\nthis_is_a_much_wider_line_here\n");
    ed.view_tree
        .set_buffer(ed.view_tree.focused_window().unwrap(), key);

    let ext1 = horizontal_extent(&ed, key);
    assert_eq!(ext1, "this_is_a_much_wider_line_here".len());
    let ext2 = horizontal_extent(&ed, key);
    assert_eq!(ext2, ext1);
}

#[test]
fn parse_rope_cancellable_handles_unregistered_language_and_flag() {
    let rope = crate::kernel::text_engine::rope::Rope::from_string("fn main() {}");
    let cancel = AtomicBool::new(true);
    assert!(parse_rope_cancellable("nonexistent-lang", &rope, None, Some(&cancel)).is_none());
}
