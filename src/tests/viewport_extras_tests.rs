//! Tests for soft word-wrap, sticky scroll headers, and the minimap renderer.

use std::collections::HashMap;

use kernel::render::surface::Surface;
use kernel::render::view::Rect;
use kernel::render::viewport_extras::{
    MINIMAP_WIDTH, build_wrapped_visible_rows, paint_minimap, paint_sticky_scroll,
    sticky_header_lines,
};
use kernel::state::id::BufferId;
use kernel::text_engine::Buffer;
use row_layout::RowLayout;
use row_layout::wrap::wrap_segments;

#[test]
fn wrap_segments_breaks_at_word_boundaries_and_hard_wraps_long_tokens() {
    let widths = HashMap::new();
    let layout = RowLayout::build("hello world foo", 1, 4, &widths);
    let segs = wrap_segments(&layout, 10);
    assert_eq!(segs.len(), 2);
    assert_eq!((segs[0].start_byte, segs[0].end_byte), (0, 6));
    assert_eq!((segs[1].start_byte, segs[1].end_byte), (6, 15));

    let long = RowLayout::build("abcdefghij", 1, 4, &widths);
    let hard = wrap_segments(&long, 4);
    assert_eq!(hard.len(), 3);
    assert_eq!(hard[0].cells, 4);
    assert_eq!(hard[1].cells, 4);
    assert_eq!(hard[2].cells, 2);
}

#[test]
fn build_wrapped_visible_rows_splits_long_lines_preserving_line_number() {
    let buf = Buffer::from_string(BufferId(1), "wrap.txt", "alpha beta gamma delta\nshort\n");
    let rows = build_wrapped_visible_rows(&buf, &[], 0, 10, 2, 11, 4, &HashMap::new());
    assert!(rows.len() >= 3);
    assert_eq!(rows[0].line, 0);
    assert_eq!(rows[1].line, 0);
    assert_eq!(rows.last().unwrap().line, 1);
}

#[test]
fn sticky_header_lines_uses_indentation_fallback_and_symbol_outline() {
    let src = "impl Foo {\n    fn bar() {\n        let x = 1;\n        let y = 2;\n    }\n}\n";
    let buf = Buffer::from_string(BufferId(1), "foo.rs", src);
    let headers = sticky_header_lines(&buf, None, 3, 3);
    assert_eq!(headers.len(), 2);
    assert_eq!(headers[0].0, 0);
    assert!(headers[0].1.contains("impl Foo"));
    assert_eq!(headers[1].0, 1);
    assert!(headers[1].1.contains("fn bar"));
}

#[test]
fn minimap_and_sticky_scroll_paint_onto_surface() {
    let ed = crate::tests::helpers::make_editor();
    let buf = Buffer::from_string(
        BufferId(1),
        "demo.rs",
        "fn main() {\n    println!(\"hello world\");\n}\n",
    );
    let mut surface = Surface::new(40, 10);
    let area = Rect {
        x: 0,
        y: 0,
        width: 40,
        height: 10,
    };
    paint_minimap(&ed, &mut surface, area, 0, 3, &buf, 0, 3);
    let map_x = area.width - MINIMAP_WIDTH;
    let first_cell = surface.cell(map_x, 0).map(|c| c.ch).unwrap_or(' ');
    assert_ne!(first_cell, ' ', "minimap should render non-empty density glyphs");

    paint_sticky_scroll(&ed, &mut surface, area, 4, 0, &[(0, "fn main() {".into())]);
    assert_eq!(surface.cell(4, 0).map(|c| c.ch), Some('f'));
}
