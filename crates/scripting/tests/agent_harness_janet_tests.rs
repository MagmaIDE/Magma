#[macro_use]
mod helpers;

#[cfg(feature = "janet")]
mod tests {
    use super::helpers;
    use serde_json::json;

    #[test]
    fn janet_register_list_and_unregister_custom_tool() {
        janet_test!(ed, {
            scripting::eval(
                r#"(agent/register-tool "my_tool" "My custom tool" "{\"type\":\"object\"}" "noop-cmd" false)"#,
            );
            let list_len = scripting::eval_result("(length (agent/list-tools))").unwrap();
            assert_eq!(list_len, "1");
            let removed = scripting::eval_result(r#"(agent/unregister-tool "my_tool")"#).unwrap();
            assert_eq!(removed, "true");
            assert!(ed.agent.custom_tools.is_empty());
        });
    }

    #[test]
    fn janet_permission_policy_rules_update_rust_state() {
        janet_test!(ed, {
            scripting::eval(r#"(agent/allow-rule "shell:cargo test*")"#);
            scripting::eval(r#"(agent/deny-rule "shell:rm *")"#);
            assert!(
                ed.agent
                    .policy
                    .allow_rules
                    .contains(&"shell:cargo test*".to_string())
            );
            assert!(
                ed.agent
                    .policy
                    .deny_rules
                    .contains(&"shell:rm *".to_string())
            );
        });
    }

    #[test]
    fn janet_usage_todos_compact_and_fork() {
        janet_test!(ed, {
            let sid = ed.agent.create_session("test janet ops");
            ed.agent.record_usage(sid, 10_000, 2_000, Some(100_000));
            ed.agent.set_todos(
                sid,
                vec![kernel::agent::TodoItem {
                    id: "1".into(),
                    content: "Step one".into(),
                    status: "completed".into(),
                }],
            );
            let mut msgs = vec![json!({ "role": "system", "content": "sys" })];
            for i in 0..10 {
                msgs.push(json!({ "role": "user", "content": format!("turn {i}") }));
            }
            ed.agent.begin_messages(sid, msgs);
            ed.agent.push_turn_checkpoint(sid);

            let fill =
                scripting::eval_result(&format!("(get (agent/usage {sid}) :fill-percent)"))
                    .unwrap();
            assert_eq!(fill, "10");

            let todo_len =
                scripting::eval_result(&format!("(length (agent/todos {sid}))")).unwrap();
            assert_eq!(todo_len, "1");

            let forked_str = scripting::eval_result(&format!("(agent/fork {sid})")).unwrap();
            assert!(forked_str.parse::<i32>().unwrap() > sid as i32);

            let compact_msg = scripting::eval_result(&format!("(agent/compact {sid})")).unwrap();
            assert!(compact_msg.contains("compacted session"));
            assert_eq!(ed.agent.count(), 2);
        });
    }
}
