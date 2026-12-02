use super::helpers::make_editor;
use kernel::agent::llm::ToolCall;
use kernel::agent::session_ops::{compact_session, fork_session_at_turn, rewind_to_turn};
use kernel::agent::tools::{execute_tool, execute_tool_in_session, requires_approval};
use serde_json::json;

fn temp_project_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "magma_harness_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn grep_search_and_find_files_are_readonly_and_find_matches() {
    let dir = temp_project_dir("search");
    std::fs::write(dir.join("alpha.rs"), "pub fn hello_magma() {}\n").unwrap();
    std::fs::write(dir.join("beta.txt"), "nothing here\n").unwrap();

    let mut ed = make_editor();
    ed.project_manager.project.root = Some(dir.clone());

    let grep_call = ToolCall {
        id: "c1".into(),
        name: "grep_search".into(),
        arguments: json!({ "pattern": "hello_magma" }).to_string(),
    };
    assert!(!requires_approval(&grep_call));
    let out = execute_tool(&mut ed, &grep_call);
    assert!(out.contains("alpha.rs:1: pub fn hello_magma() {}"));

    let find_call = ToolCall {
        id: "c2".into(),
        name: "find_files".into(),
        arguments: json!({ "pattern": "*.rs" }).to_string(),
    };
    assert!(!requires_approval(&find_call));
    let found = execute_tool(&mut ed, &find_call);
    assert!(found.contains("alpha.rs"));
    assert!(!found.contains("beta.txt"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn edit_file_rejects_ambiguous_target_unless_replace_all() {
    let dir = temp_project_dir("edit");
    let file = dir.join("dup.txt");
    std::fs::write(&file, "foo\nbar\nfoo\n").unwrap();

    let mut ed = make_editor();
    ed.project_manager.project.root = Some(dir.clone());

    let ambiguous = ToolCall {
        id: "e1".into(),
        name: "edit_file".into(),
        arguments: json!({ "path": "dup.txt", "target": "foo", "replacement": "baz" }).to_string(),
    };
    let err = execute_tool(&mut ed, &ambiguous);
    assert!(err.starts_with("error:"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "foo\nbar\nfoo\n");

    let all = ToolCall {
        id: "e2".into(),
        name: "edit_file".into(),
        arguments: json!({
            "path": "dup.txt",
            "target": "foo",
            "replacement": "baz",
            "replace_all": true
        })
        .to_string(),
    };
    let ok = execute_tool(&mut ed, &all);
    assert!(ok.starts_with("ok:"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "baz\nbar\nbaz\n");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn todo_write_and_subagent_update_session_state() {
    let mut ed = make_editor();
    let sid = ed.agent.create_session("build feature");

    let todo_call = ToolCall {
        id: "t1".into(),
        name: "todo_write".into(),
        arguments: json!({
            "todos": [
                { "id": "1", "content": "Read files", "status": "completed" },
                { "id": "2", "content": "Write tests", "status": "in_progress" }
            ]
        })
        .to_string(),
    };
    let out = execute_tool_in_session(&mut ed, sid, &todo_call);
    assert!(out.contains("2 item(s)"));
    assert_eq!(ed.agent.sessions[&sid].todos.len(), 2);
    assert_eq!(ed.agent.sessions[&sid].todos[1].status, "in_progress");

    let sub_call = ToolCall {
        id: "s1".into(),
        name: "spawn_subagent".into(),
        arguments: json!({ "role": "Inspector", "prompt": "Check diagnostics" }).to_string(),
    };
    let sub_out = execute_tool_in_session(&mut ed, sid, &sub_call);
    assert!(sub_out.contains("Subagent 'Inspector'"));
    assert_eq!(ed.agent.count(), 2);
}

#[test]
fn compact_rewind_and_fork_manage_session_history() {
    let dir = temp_project_dir("ops");
    let mut ed = make_editor();
    ed.project_manager.project.root = Some(dir.clone());

    let sid = ed.agent.create_session("initial prompt");
    let mut msgs = vec![json!({ "role": "system", "content": "sys" })];
    for i in 0..10 {
        msgs.push(json!({ "role": "user", "content": format!("msg {i}") }));
    }
    ed.agent.begin_messages(sid, msgs);
    ed.agent.push_turn_checkpoint(sid);

    // Add a later message and a second turn checkpoint.
    ed.agent
        .append_messages(sid, vec![json!({ "role": "user", "content": "later" })]);
    ed.agent.push_turn_checkpoint(sid);

    let forked = fork_session_at_turn(&mut ed, sid, Some(0)).unwrap();
    assert_ne!(forked, sid);
    assert_eq!(ed.agent.sessions[&forked].messages.len(), 11);

    let compacted = compact_session(&mut ed, sid).unwrap();
    assert!(compacted.contains("compacted session"));
    assert!(ed.agent.sessions[&sid].messages.len() < 12);

    let rewound = rewind_to_turn(&mut ed, sid, Some(0)).unwrap();
    assert!(rewound.contains("rewound session"));
    assert_eq!(ed.agent.sessions[&sid].turn_checkpoints.len(), 1);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mid_flight_prompt_queue_and_decline_feedback() {
    let mut ed = make_editor();
    let sid = ed.agent.create_session("refactor");
    assert!(ed.agent.queue_prompt(sid, "please also add docs"));
    assert_eq!(ed.agent.sessions[&sid].queued_prompts.len(), 1);
    let drained = ed.agent.take_queued_prompts(sid);
    assert_eq!(drained, vec!["please also add docs"]);
    assert!(ed.agent.sessions[&sid].queued_prompts.is_empty());

    let call = ToolCall {
        id: "c9".into(),
        name: "run_command".into(),
        arguments: json!({ "command": "echo hi" }).to_string(),
    };
    assert!(
        ed.agent
            .park_for_approval(sid, call, "$ echo hi".into(), Vec::new())
    );
    assert!(kernel::agent::loop_::resolve_approval_with_feedback(
        &mut ed,
        false,
        false,
        Some("use cargo check instead")
    ));
    let last_msg = ed.agent.sessions[&sid].messages.last().unwrap();
    assert!(
        last_msg["content"]
            .as_str()
            .unwrap()
            .contains("use cargo check instead")
    );
}
