//! Side-by-side editor diff — hunk parsing, changed-line marks, and the
//! cursor→hunk resolution behind per-hunk stage/discard.
//!
//! These are the pure functions the two-pane diff is built from: the `@@`
//! headers give both the colour marks and the hunk the cursor addresses.
//! The fixture is a real zero-context patch, so each header's lengths match
//! the lines in its body.

use crate::kernel::command::builtin::vc_hunks::{
    changed_lines, current_hunk_index, diff_stats, hunk_covers, next_hunk_index, parse_hunks,
    prev_hunk_index,
};

/// Two hunks: a replace-with-addition and a pure deletion (no new-side lines).
const PATCH: &str = "\
diff --git a/work.txt b/work.txt
index 111..222 100644
--- a/work.txt
+++ b/work.txt
@@ -2,1 +2,2 @@
-old
+new
+extra
@@ -10,3 +11,0 @@
-gone1
-gone2
-gone3
";

#[test]
fn parse_hunks_reads_ranges() {
    let hunks = parse_hunks(PATCH);
    assert_eq!(hunks.len(), 2);
    assert_eq!((hunks[0].old_start, hunks[0].old_len), (2, 1));
    assert_eq!((hunks[0].new_start, hunks[0].new_len), (2, 2));
    // A pure deletion reports a zero new-side length.
    assert_eq!((hunks[1].old_start, hunks[1].old_len), (10, 3));
    assert_eq!((hunks[1].new_start, hunks[1].new_len), (11, 0));
}

#[test]
fn parse_hunks_single_line_length_is_implicit() {
    let hunks = parse_hunks("@@ -5 +5 @@\n-x\n+y\n");
    assert_eq!(hunks.len(), 1);
    assert_eq!((hunks[0].old_start, hunks[0].old_len), (5, 1));
    assert_eq!((hunks[0].new_start, hunks[0].new_len), (5, 1));
}

#[test]
fn changed_lines_map_to_each_side() {
    let hunks = parse_hunks(PATCH);
    // Left (0-based): hunk 1's removed line, then hunk 2's three deleted lines.
    assert_eq!(changed_lines(&hunks, true), vec![1, 9, 10, 11]);
    // Right (0-based): hunk 1's two added lines; hunk 2 adds nothing.
    assert_eq!(changed_lines(&hunks, false), vec![1, 2]);
}

#[test]
fn hunk_covers_resolves_the_cursor_line() {
    let hunks = parse_hunks(PATCH);
    // Right side: new-side lines 2 and 3 (1-based) → 0-based 1 and 2.
    assert!(hunk_covers(&hunks[0], 1));
    assert!(hunk_covers(&hunks[0], 2));
    assert!(!hunk_covers(&hunks[0], 3), "past the added block");
    // A pure deletion has no new-side line; it matches where its lines were.
    assert!(
        hunk_covers(&hunks[1], 10),
        "0-based line 10 is new-side line 11"
    );
    assert!(!hunk_covers(&hunks[1], 11));
}

#[test]
fn diff_stats_and_hunk_navigation_wrap() {
    let hunks = parse_hunks(PATCH);
    assert_eq!(diff_stats(&hunks), (2, 4));
    assert_eq!(current_hunk_index(&hunks, 1), Some(0));
    assert_eq!(current_hunk_index(&hunks, 5), None);
    assert_eq!(current_hunk_index(&hunks, 10), Some(1));

    // Forward navigation wraps from the last hunk back to 0.
    assert_eq!(next_hunk_index(&hunks, 0), Some(0));
    assert_eq!(next_hunk_index(&hunks, 1), Some(1));
    assert_eq!(next_hunk_index(&hunks, 10), Some(0));

    // Backward navigation wraps from before the first hunk to the last.
    assert_eq!(prev_hunk_index(&hunks, 0), Some(1));
    assert_eq!(prev_hunk_index(&hunks, 1), Some(1));
    assert_eq!(prev_hunk_index(&hunks, 10), Some(0));
    assert_eq!(prev_hunk_index(&hunks, 20), Some(1));
}

#[test]
fn vc_next_and_prev_hunk_move_cursor_and_survive_viewport_sync() {
    use crate::kernel::command::builtin::vc_diff::{diff_bar_state, open_diff};
    use crate::kernel::command::execute_command;
    use crate::kernel::render::frame::sync_viewport_scroll;
    use crate::kernel::state::Editor;
    use crate::kernel::vc::DiffData;
    use std::collections::HashMap;

    let mut ed = Editor::new(Box::new(crate::kernel::storage::DiskFileSystem::new()));
    crate::kernel::command::builtin::register_builtin_commands(&mut ed);
    ed.view_tree.resize(100, 12);

    let head = (1..=60).map(|i| format!("line{i}\n")).collect::<String>();
    let work = (1..=60)
        .map(|i| match i {
            10 => "CHANGED10\n".to_string(),
            50 => "CHANGED50\n".to_string(),
            _ => format!("line{i}\n"),
        })
        .collect::<String>();
    let patch = "@@ -10,1 +10,1 @@\n-line10\n+CHANGED10\n@@ -50,1 +50,1 @@\n-line50\n+CHANGED50\n"
        .to_string();

    open_diff(&mut ed, "big.txt", DiffData { head, work, patch });
    sync_viewport_scroll(&mut ed);

    let bar = diff_bar_state(&ed).expect("diff bar active");
    assert_eq!(bar.hunk_count, 2);
    assert_eq!(bar.current_hunk, Some(0));
    let view = ed.vc.diff_view.clone().unwrap();
    assert_eq!(ed.view_tree.pane(view.right).unwrap().scroll_offset, 5);

    execute_command(&mut ed, "vc-next-hunk", &HashMap::new()).unwrap();
    sync_viewport_scroll(&mut ed);
    assert_eq!(diff_bar_state(&ed).unwrap().current_hunk, Some(1));
    assert_eq!(ed.view_tree.pane(view.right).unwrap().scroll_offset, 45);
    assert_eq!(ed.view_tree.pane(view.left).unwrap().scroll_offset, 45);

    execute_command(&mut ed, "vc-prev-hunk", &HashMap::new()).unwrap();
    sync_viewport_scroll(&mut ed);
    assert_eq!(diff_bar_state(&ed).unwrap().current_hunk, Some(0));
    assert_eq!(ed.view_tree.pane(view.right).unwrap().scroll_offset, 5);

    // Opening a diff with an empty side (e.g. a new file) unlinks scrolling.
    open_diff(
        &mut ed,
        "new.txt",
        DiffData {
            head: String::new(),
            work: "hello\nworld\n".to_string(),
            patch: String::new(),
        },
    );
    let view = ed.vc.diff_view.clone().unwrap();
    assert_eq!(ed.view_tree.pane(view.left).unwrap().scroll_link, None);
    assert_eq!(ed.view_tree.pane(view.right).unwrap().scroll_link, None);
}

#[test]
fn diff_selection_paints_only_in_focused_pane() {
    use crate::kernel::command::builtin::vc_diff::open_diff;
    use crate::kernel::render::CursorPaint;
    use crate::kernel::render::frame::render_frame_with;
    use crate::kernel::render::surface::Surface;
    use crate::kernel::state::Editor;
    use crate::kernel::state::mode::Selection;
    use crate::kernel::vc::DiffData;

    let mut ed = Editor::new(Box::new(crate::kernel::storage::DiskFileSystem::new()));
    ed.view_tree.resize(80, 10);
    open_diff(
        &mut ed,
        "sel.txt",
        DiffData {
            head: "alpha beta\n".to_string(),
            work: "alpha gamma\n".to_string(),
            patch: "@@ -1,1 +1,1 @@\n-alpha beta\n+alpha gamma\n".to_string(),
        },
    );
    let view = ed.vc.diff_view.clone().unwrap();
    ed.view_tree.focus(view.right);
    ed.selection = Some(Selection::char(0));
    ed.view_of_buffer_mut(view.right_buf).unwrap().set_cursor(4);
    ed.view_of_buffer_mut(view.left_buf).unwrap().set_cursor(4);

    let mut surface = Surface::new(80, 10);
    render_frame_with(&ed, &mut surface, CursorPaint::Skip);

    let sel_bg = ed.theme_color("selection-bg");
    let left_pane = ed.view_tree.pane(view.left).unwrap();
    let right_pane = ed.view_tree.pane(view.right).unwrap();
    let left_has_sel = (left_pane.x..left_pane.x + left_pane.width)
        .any(|x| surface.cell(x, 1).is_some_and(|c| c.style.bg == sel_bg));
    let right_has_sel = (right_pane.x..right_pane.x + right_pane.width)
        .any(|x| surface.cell(x, 1).is_some_and(|c| c.style.bg == sel_bg));
    assert!(right_has_sel, "focused right pane must show selection");
    assert!(
        !left_has_sel,
        "unfocused left pane must not mirror the selection"
    );
}
