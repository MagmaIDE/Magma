//! Menu projections: the native menu bar, the fallback popup menu, and the
//! contract test that the Navigate menu keeps its command palette entry.

use crate::MenuItem;

pub fn menu_title(title: &str) -> &'static str {
    match title {
        "Edit" => "Edit",
        "View" => "View",
        "Navigate" => "Navigate",
        "Run" => "Run",
        _ => "File",
    }
}

pub fn menu_items(title: &'static str) -> Vec<MenuItem> {
    let rows: &[(&str, &str)] = match title {
        "File" => &[
            ("New Window", "new-window"),
            ("New Project…", "new-project-dialog"),
            ("Open File…", "open-file-dialog"),
            ("Open Folder…", "open-project-dialog"),
            ("Open Folder in New Window…", "open-project-new-window-dialog"),
            ("Connect to Remote…", "dialog:remote"),
            ("Detect Devcontainer", "remote-detect-devcontainer"),
            ("Disconnect Remote", "remote-disconnect"),
            ("", ""),
            ("Save", "save-buffer"),
            ("Save All", "save-all"),
            ("", ""),
            ("Close Buffer", "close-buffer"),
            ("Quit", "quit"),
        ],
        "Edit" => &[
            ("Undo", "undo"),
            ("Redo", "redo"),
            ("", ""),
            ("Cut", "editor-cut"),
            ("Copy", "editor-copy"),
            ("Paste", "put-after-cursor"),
            ("Select All", "select-all"),
            ("", ""),
            ("Find…", "dialog:find"),
            ("Replace…", "dialog:replace"),
            ("Find in Project…", "dialog:project-find"),
            ("", ""),
            ("Go to Line…", "dialog:goto-line"),
        ],
        "View" => &[
            ("Project", "rail:0"),
            ("Commit", "rail:1"),
            ("Debugger", "rail:2"),
            ("Outline", "rail:3"),
            ("", ""),
            ("Split Right", "window-vsplit"),
            ("Split Down", "window-split"),
            ("Close Split", "window-close"),
            ("", ""),
            ("Preview Current File", "preview-current-file"),
            ("Open Web Preview", "preview-web"),
            ("", ""),
            ("Toggle Theme", "toggle-theme"),
            ("Toggle Word Wrap", "toggle-word-wrap"),
            ("Toggle Sticky Scroll", "toggle-sticky-scroll"),
            ("Toggle Font Ligatures", "toggle-font-ligatures"),
            ("Toggle Minimap", "toggle-minimap"),
            ("Zoom In", "zoom-in"),
            ("Zoom Out", "zoom-out"),
            ("Reset Zoom", "zoom-reset"),
            ("", ""),
            ("Settings…", "dialog:settings"),
            ("Icon Gallery", "dialog:icons-gallery"),
        ],
        "Navigate" => &[
            ("Search Everywhere…", "dialog:search-everywhere"),
            ("", ""),
            ("Go to File…", "dialog:goto-file"),
            ("Go to Symbol…", "dialog:goto-symbol"),
            ("Switch Buffer…", "dialog:buffers"),
            ("Go to Line…", "dialog:goto-line"),
            ("Go to Definition", "goto-definition"),
            ("Call Hierarchy", "lsp-call-hierarchy"),
            ("Type Hierarchy", "lsp-type-hierarchy"),
            ("Document Highlight", "lsp-document-highlight"),
            ("Expand Selection", "lsp-selection-range"),
            ("Code Lens", "lsp-code-lens"),
            ("Pull Diagnostics", "lsp-pull-diagnostics"),
            ("", ""),
            ("Next Tab", "buffer-next"),
            ("Previous Tab", "buffer-prev"),
            ("", ""),
            ("Command Palette…", "dialog:run-command"),
        ],
        _ => &[
            ("Run", "run-config"),
            ("Debug", "debug-config"),
            ("Stop", "stop-config"),
            ("", ""),
            ("Run HTTP Request", "http-run-at-cursor"),
            ("", ""),
            ("Edit Configurations…", "dialog:run-configs"),
            ("", ""),
            ("Refresh Version Control", "vc-refresh"),
            ("3-Way Merge Conflicts…", "dialog:merge"),
            ("Interactive Rebase…", "dialog:rebase"),
            ("", ""),
            ("Profiler & Flamegraph…", "dialog:profiler"),
            ("Code Coverage…", "dialog:coverage"),
            ("Clear Coverage", "coverage-clear"),
        ],
    };
    rows.iter()
        .map(|(label, command)| MenuItem {
            label: (*label).into(),
            command: (*command).into(),
            separator: label.is_empty(),
            shortcut: String::new().into(),
        })
        .collect()
}

#[cfg(test)]
mod menu_tests {
    use super::*;

    #[test]
    fn navigate_menu_offers_run_command() {
        let items = menu_items("Navigate");
        assert!(
            items.iter().any(|i| i.command == "dialog:run-command"),
            "Navigate menu must expose Run Command…, got {:?}",
            items.iter().map(|i| i.label.clone()).collect::<Vec<_>>()
        );
    }

    #[test]
    fn file_menu_offers_open_file() {
        let items = menu_items("File");
        assert!(
            items.iter().any(|i| i.command == "open-file-dialog"),
            "File menu must expose Open File…, got {:?}",
            items.iter().map(|i| i.label.clone()).collect::<Vec<_>>()
        );
        assert!(items.iter().any(|i| i.command == "new-window"));
        assert!(items.iter().any(|i| i.command == "open-project-new-window-dialog"));
        assert!(items.iter().any(|i| i.command == "dialog:remote"));
    }

    #[test]
    fn view_navigate_and_run_menus_expose_new_ide_surfaces() {
        let view = menu_items("View");
        assert!(view.iter().any(|i| i.command == "toggle-word-wrap"));
        assert!(view.iter().any(|i| i.command == "toggle-sticky-scroll"));
        assert!(view.iter().any(|i| i.command == "toggle-font-ligatures"));
        assert!(view.iter().any(|i| i.command == "toggle-minimap"));

        let nav = menu_items("Navigate");
        assert!(nav.iter().any(|i| i.command == "lsp-call-hierarchy"));
        assert!(nav.iter().any(|i| i.command == "lsp-type-hierarchy"));
        assert!(nav.iter().any(|i| i.command == "lsp-selection-range"));

        let run = menu_items("Run");
        assert!(run.iter().any(|i| i.command == "dialog:merge"));
        assert!(run.iter().any(|i| i.command == "dialog:rebase"));
        assert!(run.iter().any(|i| i.command == "dialog:profiler"));
        assert!(run.iter().any(|i| i.command == "dialog:coverage"));
    }
}
