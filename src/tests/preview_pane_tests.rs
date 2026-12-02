use kernel::state::preview::{
    CustomViewerSpec, PreviewMode, PreviewRegistry, ViewerKind, detect_dev_server_url,
    parse_csv_preview, parse_markdown_blocks, render_markdown_preview,
};

#[test]
fn resolves_builtin_and_custom_viewers_by_extension() {
    let mut reg = PreviewRegistry::default();
    assert_eq!(
        reg.viewer_for_path("logo.svg").unwrap().kind,
        ViewerKind::Svg
    );
    assert_eq!(
        reg.viewer_for_path("photo.PNG").unwrap().kind,
        ViewerKind::Image
    );
    assert_eq!(
        reg.viewer_for_path("README.md").unwrap().kind,
        ViewerKind::Markdown
    );
    assert_eq!(
        reg.viewer_for_path("data.csv").unwrap().kind,
        ViewerKind::Csv
    );
    assert_eq!(
        reg.viewer_for_path("arch.excalidraw").unwrap().kind,
        ViewerKind::Diagram
    );
    assert_eq!(
        reg.viewer_for_path("brand.tokens.json").unwrap().kind,
        ViewerKind::Design
    );
    assert!(reg.viewer_for_path("main.rs").is_none());

    reg.register(CustomViewerSpec {
        id: "plugin.slint-preview".into(),
        kind: ViewerKind::Design,
        extensions: vec!["slint".into()],
        title: "Slint Live Preview".into(),
    })
    .unwrap();
    assert_eq!(
        reg.viewer_for_path("ui/app.slint").unwrap().id,
        "plugin.slint-preview"
    );
}

#[test]
fn preview_session_lifecycle_and_viewports() {
    let mut reg = PreviewRegistry::default();
    let id = reg.open_session(
        ViewerKind::WebPreview,
        "Vite App".into(),
        None,
        Some("http://localhost:5173".into()),
        String::new(),
    );
    assert_eq!(reg.active_session, Some(id));
    assert_eq!(reg.mode, PreviewMode::Split);
    reg.mode = PreviewMode::Preview;
    assert_eq!(reg.mode.as_str(), "preview");
    assert!(reg.set_viewport(id, "mobile"));
    assert_eq!(reg.get(id).unwrap().viewport, "mobile");
    assert!(!reg.set_viewport(id, "invalid-preset"));
    assert!(reg.close_session(id));
    assert!(reg.sessions().is_empty());
    assert_eq!(reg.active_session, None);
    assert_eq!(reg.mode, PreviewMode::Editor);
}

#[test]
fn detects_dev_server_urls_from_logs() {
    assert_eq!(
        detect_dev_server_url("  ➜  Local:   http://localhost:5173/"),
        Some("http://localhost:5173".into())
    );
    assert_eq!(
        detect_dev_server_url("Listening on http://127.0.0.1:8080 (ready)"),
        Some("http://127.0.0.1:8080".into())
    );
    assert_eq!(detect_dev_server_url("Compiled 42 modules in 120ms"), None);
}

#[test]
fn parses_csv_with_quotes_and_renders_markdown_with_mermaid() {
    let csv = "name,role,note\n\"Ada, L.\",Engineer,\"Likes \"\"Rust\"\"\"\nBob,Designer,UI\n";
    let parsed = parse_csv_preview(csv, 10);
    assert_eq!(parsed.headers, vec!["name", "role", "note"]);
    assert_eq!(parsed.rows.len(), 2);
    assert_eq!(
        parsed.rows[0],
        vec!["Ada, L.", "Engineer", "Likes \"Rust\""]
    );

    let md = "# Spec\n- item one\n```mermaid\ngraph TD;\n  A-->B;\n```\n";
    let html = render_markdown_preview(md);
    assert!(html.contains("<h1>Spec</h1>"), "html={html}");
    assert!(html.contains("<li>item one</li>"), "html={html}");
    assert!(html.contains("<div class=\"mermaid\">"), "html={html}");

    let blocks = parse_markdown_blocks(
        "# Title\n\nHello **world** with [link](https://x.io)\n\n> quote\n\n- bullet\n\n---\n\n```rust\nfn main() {}\n```\n",
    );
    assert_eq!(blocks[0].kind, "heading");
    assert_eq!(blocks[0].level, 1);
    assert_eq!(blocks[0].text, "Title");
    assert_eq!(blocks[1].kind, "paragraph");
    assert_eq!(blocks[1].text, "Hello world with link");
    assert_eq!(blocks[2].kind, "quote");
    assert_eq!(blocks[3].kind, "bullet");
    assert_eq!(blocks[4].kind, "rule");
    assert_eq!(blocks[5].kind, "code");
    assert_eq!(blocks[5].lang, "rust");

    let tbl_blocks = parse_markdown_blocks("| Name | Role |\n|---|---|\n| Ada | **Eng** |\n");
    assert_eq!(tbl_blocks.len(), 2);
    assert_eq!(tbl_blocks[0].kind, "table-header");
    assert_eq!(tbl_blocks[0].cells, vec!["Name", "Role"]);
    assert_eq!(tbl_blocks[1].kind, "table-row");
    assert_eq!(tbl_blocks[1].cells, vec!["Ada", "Eng"]);

    let rich = parse_markdown_blocks(
        "> [!TIP]\n> Check https://example.com/docs\n\n- [x] Done\n- [ ] Todo\n\n1. First step\n",
    );
    assert_eq!(rich[0].kind, "callout");
    assert_eq!(rich[0].lang, "tip");
    assert_eq!(rich[0].links.len(), 1);
    assert_eq!(rich[0].links[0].url, "https://example.com/docs");
    assert_eq!(rich[1].kind, "task");
    assert_eq!(rich[1].level, 1);
    assert_eq!(rich[2].kind, "task");
    assert_eq!(rich[2].level, 0);
    assert_eq!(rich[3].kind, "ordered");
    assert_eq!(rich[3].lang, "1.");
}

#[test]
fn previews_are_tied_to_their_buffer_and_cleaned_up_on_drop() {
    let mut ed = super::helpers::make_editor();
    let buf_a = ed.create_buffer("README.md");
    let buf_b = ed.create_buffer("NOTES.md");

    let id_a = ed.previews.open_for_buffer(
        buf_a,
        ViewerKind::Markdown,
        "Markdown — README.md".into(),
        Some("README.md".into()),
        "# A\n".into(),
        PreviewMode::Split,
    );

    assert_eq!(ed.previews.mode_for_buffer(buf_a), PreviewMode::Split);
    assert_eq!(ed.previews.session_for_buffer(buf_a).unwrap().id, id_a);

    // Opening or switching to another buffer does not inherit buffer A's preview.
    assert_eq!(ed.previews.mode_for_buffer(buf_b), PreviewMode::Editor);
    assert!(ed.previews.session_for_buffer(buf_b).is_none());
    assert!(ed.previews.standalone_session().is_none());

    // Updating buffer A's mode preserves its session and leaves buffer B untouched.
    ed.previews.set_buffer_mode(buf_a, PreviewMode::Preview);
    assert_eq!(ed.previews.mode_for_buffer(buf_a), PreviewMode::Preview);
    assert_eq!(ed.previews.mode_for_buffer(buf_b), PreviewMode::Editor);

    // Dropping buffer A cleans up its preview session.
    ed.drop_buffer(buf_a);
    assert!(ed.previews.session_for_buffer(buf_a).is_none());
    assert_eq!(ed.previews.mode_for_buffer(buf_a), PreviewMode::Editor);
}
