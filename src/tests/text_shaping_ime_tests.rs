//! Tests for programming ligatures, IME preedit/commit/cancel, and BiDi hit-testing.

use std::collections::HashMap;

use kernel::command::args::ArgValue;
use kernel::command::execute_command;
use kernel::render::surface::Surface;
use kernel::state::ime::paint_ime_preedit;
use row_layout::RowLayout;

#[test]
fn ligatures_shape_operators_while_preserving_offsets_and_cell_count() {
    let widths = HashMap::new();
    let plain = RowLayout::build("fn f() -> bool { a != b && c <= d }", 1, 4, &widths);
    let shaped =
        RowLayout::build_with_ligatures("fn f() -> bool { a != b && c <= d }", 1, 4, &widths, true);
    assert_eq!(plain.cells(), shaped.cells());
    assert_eq!(plain.offsets, shaped.offsets);
    assert!(shaped.leads.contains(&'→'));
    assert!(shaped.leads.contains(&'≠'));
    assert!(shaped.leads.contains(&'≤'));
}

#[test]
fn bidi_visual_col_maps_back_to_logical_byte_offset() {
    let widths = HashMap::new();
    let layout = RowLayout::build("abc مرحبا xyz", 1, 4, &widths);
    assert!(layout.bidi());
    for (i, &col) in layout.cols.iter().enumerate() {
        assert_eq!(
            layout.logical_byte_of_visual_col(col as usize),
            layout.offsets[i] as usize
        );
    }
}

#[test]
fn ime_preedit_commit_and_cancel_commands_work_and_paint() {
    let mut ed = crate::tests::helpers::make_editor();
    kernel::command::builtin::register_builtin_commands(&mut ed);

    let mut pre = HashMap::new();
    pre.insert("text".into(), ArgValue::String("にほん".into()));
    pre.insert("cursor_start".into(), ArgValue::Integer(0));
    pre.insert("cursor_end".into(), ArgValue::Integer(9));
    execute_command(&mut ed, "ime-preedit", &pre).unwrap();
    assert!(ed.ime.is_active());
    assert_eq!(ed.ime.preedit, "にほん");

    let mut surface = Surface::new(20, 4);
    paint_ime_preedit(&ed, &mut surface, 2, 1, 20);
    let cell = surface.cell(2, 1).unwrap();
    assert_eq!(cell.ch, 'に');
    assert!(cell.style.underline);

    let mut commit = HashMap::new();
    commit.insert("text".into(), ArgValue::String("日本".into()));
    execute_command(&mut ed, "ime-commit", &commit).unwrap();
    assert!(!ed.ime.is_active());

    let buf_id = crate::tests::helpers::focused_key(&ed);
    let text = {
        let arc = ed.buffers.get(buf_id).unwrap();
        let b = arc.lock().unwrap();
        b.slice(0, b.len())
    };
    assert_eq!(text, "日本");

    execute_command(&mut ed, "ime-preedit", &pre).unwrap();
    execute_command(&mut ed, "ime-cancel", &HashMap::new()).unwrap();
    assert!(!ed.ime.is_active());
}
