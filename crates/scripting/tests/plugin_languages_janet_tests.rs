#[macro_use]
mod helpers;

// Project language coverage: every language the project contains gets its
// plugin offered, and accepting lights up buffers that were already open.

fn plugin_root(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "magma_planguages_{}_{}_{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn root_str(path: &std::path::Path) -> String {
    path.to_str().unwrap().replace('\\', "/")
}

/// A minimal language plugin: manifest mapping `.ext` to `<lang>-mode`,
/// and an entry that defines the mode (as real language plugins do).
fn write_plugin(root: &std::path::Path, name: &str, lang: &str, ext: &str) {
    let dir = root.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("manifest.janet"),
        format!(
            r#"(plugin/define {{:name "{name}" :entry "main.janet"
                 :languages ["{lang}"] :extensions {{"{lang}" ["{ext}"]}}}})"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("main.janet"),
        format!(r#"(major-mode/define "{lang}-mode" {{:parent "prog"}})"#),
    )
    .unwrap();
}

fn bootstrap(root: &std::path::Path) {
    scripting::eval(&format!(
        r#"(do (option/set "plugins-root" "{}") (plugin/bootstrap "" ""))"#,
        root_str(root)
    ));
}

fn loaded(name: &str) -> String {
    scripting::eval_result(&format!(
        r#"(string (get (plugin/status "{name}") :loaded))"#
    ))
    .unwrap_or_default()
}

#[test]
fn project_languages_counts_files_per_language() {
    janet_test!(_ed, {
        let root = plugin_root("count");
        write_plugin(&root, "zzpl-a", "zzpla", "zpa");
        bootstrap(&root);
        let got = scripting::eval_result(
            r#"(let [t (plugin/project-languages ["src/a.zpa" "b.zpa" "notes.unknown"])]
                 (string (get t "zzpla") "/" (length t)))"#,
        )
        .unwrap_or_default();
        assert_eq!(
            got, r#""2/1""#,
            "two zpa files, one language, unknown ignored"
        );
        std::fs::remove_dir_all(&root).ok();
    });
}

#[test]
fn finished_walk_offers_every_unloaded_language_in_one_question() {
    janet_test!(ed, {
        let root = plugin_root("walk");
        write_plugin(&root, "zzpl-b", "zzplb", "zpb");
        write_plugin(&root, "zzpl-c", "zzplc", "zpc");
        bootstrap(&root);
        ed.project_manager.project.files =
            vec!["main.zpb".into(), "conf/app.zpc".into(), "README".into()];
        scripting::eval(r#"(event/emit "file-indexed" {"count" "3"})"#);
        ed.dispatch_events_scoped();

        let pending =
            scripting::eval_result(r#"(string (offer/pending "plugin" "zzpl-b,zzpl-c"))"#)
                .unwrap_or_default();
        assert_eq!(
            pending, r#""true""#,
            "one combined offer for both languages"
        );
        assert_eq!(
            loaded("zzpl-b"),
            r#""false""#,
            "nothing loads before the yes"
        );

        // A buffer of one of those languages must not stack a second ask.
        scripting::eval(r#"(event/emit "buffer-created" {"buffer-id" "999" "path" "/p/x.zpb"})"#);
        ed.dispatch_events_scoped();
        let single = scripting::eval_result(r#"(string (offer/pending "plugin" "zzpl-b"))"#)
            .unwrap_or_default();
        assert_eq!(
            single, r#""false""#,
            "already offered in the project question"
        );
        std::fs::remove_dir_all(&root).ok();
    });
}

#[test]
fn accepting_enables_all_and_relights_open_buffers() {
    janet_test!(ed, {
        let root = plugin_root("accept");
        write_plugin(&root, "zzpl-d", "zzpld", "zpd");
        write_plugin(&root, "zzpl-e", "zzple", "zpe");
        bootstrap(&root);

        // Opened before the plugin loads: no mode exists yet.
        let buf = ed.create_buffer_from_str("x.zpd", "hello\n");
        ed.buffers.get(buf).unwrap().lock().unwrap().path = Some("/p/x.zpd".into());
        let before = ed
            .buffers
            .get(buf)
            .unwrap()
            .lock()
            .unwrap()
            .major_mode
            .name()
            .to_string();
        assert_ne!(before, "zzpld-mode");

        kernel::command::execute_command_line(&mut ed, "offer-resolved plugin zzpl-d,zzpl-e yes")
            .expect("offer-resolved runs");
        ed.dispatch_events_scoped();

        assert_eq!(loaded("zzpl-d"), r#""true""#);
        assert_eq!(loaded("zzpl-e"), r#""true""#);
        let after = ed
            .buffers
            .get(buf)
            .unwrap()
            .lock()
            .unwrap()
            .major_mode
            .name()
            .to_string();
        assert_eq!(after, "zzpld-mode", "the open buffer picks up its new mode");
        std::fs::remove_dir_all(&root).ok();
    });
}

#[test]
fn declining_remembers_each_plugin() {
    janet_test!(ed, {
        let root = plugin_root("decline");
        write_plugin(&root, "zzpl-f", "zzplf", "zpf");
        bootstrap(&root);
        kernel::command::execute_command_line(&mut ed, "offer-resolved plugin zzpl-f no")
            .expect("offer-resolved runs");
        ed.dispatch_events_scoped();
        scripting::eval(r#"(event/emit "buffer-created" {"buffer-id" "998" "path" "/p/y.zpf"})"#);
        ed.dispatch_events_scoped();
        let pending = scripting::eval_result(r#"(string (offer/pending "plugin" "zzpl-f"))"#)
            .unwrap_or_default();
        assert_eq!(
            pending, r#""false""#,
            "a declined plugin is not asked again"
        );
        assert_eq!(loaded("zzpl-f"), r#""false""#);
        std::fs::remove_dir_all(&root).ok();
    });
}
