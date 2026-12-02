//! Phase 4 pure Rust tests: plugin ToolWindowRegistry, DAP logpoints & hit
//! conditions, and VT scrollback find / OSC 8 hyperlinks / OSC 133 markers.

use crate::kernel::debug::{set_breakpoint_hit_condition, set_breakpoint_log_message};
use crate::kernel::state::tool_windows::{ToolWindowItem, ToolWindowRegistry, ToolWindowSide};
use crate::tests::helpers;

#[test]
fn tool_window_registry_manages_panels_items_and_owner_cleanup() {
    let mut reg = ToolWindowRegistry::default();
    reg.register(
        "todo".into(),
        "TODOs".into(),
        ToolWindowSide::Bottom,
        "list".into(),
        Some("todo-plugin".into()),
    );
    reg.register(
        "metrics".into(),
        "Metrics".into(),
        ToolWindowSide::Right,
        "chart".into(),
        None,
    );
    assert!(reg.set_items(
        "todo",
        vec![ToolWindowItem {
            label: "Fix parser".into(),
            detail: "src/lib.rs:42".into(),
            path: Some("src/lib.rs".into()),
            line: Some(42),
            command: None,
        }]
    ));
    assert_eq!(reg.list().len(), 2);
    assert_eq!(reg.get("todo").unwrap().items.len(), 1);
    assert_eq!(reg.unregister_by_owner("todo-plugin"), 1);
    assert!(reg.get("todo").is_none());
    assert!(reg.get("metrics").is_some());
}

#[test]
fn debugger_serializes_hit_condition_and_log_message_in_set_breakpoints() {
    let mut ed = helpers::make_editor();
    ed.debug.add_breakpoint("/repo/src/main.rs".into(), 15);
    set_breakpoint_hit_condition(&mut ed, "/repo/src/main.rs", 15, Some(">= 3".into()));
    set_breakpoint_log_message(&mut ed, "/repo/src/main.rs", 15, Some("hit x={x}".into()));

    let args = ed.debug.set_breakpoints_args("/repo/src/main.rs");
    let v: serde_json::Value = serde_json::from_str(&args).unwrap();
    let bp = &v["breakpoints"][0];
    assert_eq!(bp["line"], 15);
    assert_eq!(bp["hitCondition"], ">= 3");
    assert_eq!(bp["logMessage"], "hit x={x}");
}

#[test]
fn terminal_parses_osc_title_hyperlinks_shell_markers_and_finds_scrollback() {
    let mut screen = vt::TerminalScreen::with_size(40, 3);
    screen.apply("\x1b]2;my-shell\x07");
    assert_eq!(screen.osc_title.as_deref(), Some("my-shell"));

    screen.apply("\x1b]133;A\x07$ \x1b]133;B\x07echo hi\r\n");
    screen.apply("\x1b]133;C\x07See \x1b]8;;https://example.com\x07Docs\x1b]8;;\x07!\r\n");
    screen.apply("line2\r\nline3\r\nline4\x1b]133;D;0\x07");

    assert_eq!(screen.hyperlinks.len(), 1);
    assert_eq!(screen.hyperlinks[0].uri, "https://example.com");
    assert_eq!(screen.hyperlinks[0].start_col, 4);
    assert_eq!(screen.hyperlinks[0].end_col, 8);

    assert_eq!(screen.shell_markers.len(), 4);
    assert_eq!(
        screen.shell_markers[0].kind,
        vt::ShellMarkerKind::PromptStart
    );
    assert_eq!(
        screen.shell_markers[1].kind,
        vt::ShellMarkerKind::CommandStart
    );
    assert_eq!(
        screen.shell_markers[2].kind,
        vt::ShellMarkerKind::OutputStart
    );
    assert_eq!(
        screen.shell_markers[3].kind,
        vt::ShellMarkerKind::CommandFinished(Some(0))
    );

    // "Docs" scrolled into scrollback; case-insensitive search must find it.
    let hits = screen.find_in_scrollback("docs", true);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].1, 4);
    assert!(screen.find_in_scrollback("docs", false).is_empty());
}
