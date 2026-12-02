//! Synchronize kernel `ToolWindowRegistry` panels into the generic Slint
//! `DockArea` slots (left, right, bottom).

use kernel::state::tool_windows::{PanelContent, ToolWindowSide, ToolWindowSpec, TreeNode};
use slint::{ModelRc, SharedString, VecModel};

use crate::{AppState, AppWindow, DockPanelTab, PanelActionItem, PanelRowItem};

fn flatten_tree(nodes: &[TreeNode], depth: i32, out: &mut Vec<PanelRowItem>) {
    for node in nodes {
        let is_header = !node.children.is_empty();
        out.push(PanelRowItem {
            label: node.label.clone().into(),
            detail: node.detail.clone().into(),
            path: node.path.clone().unwrap_or_default().into(),
            line: node.line.unwrap_or(0) as i32,
            command: SharedString::default(),
            depth,
            is_header,
        });
        flatten_tree(&node.children, depth + 1, out);
    }
}

fn project_content(
    content: &PanelContent,
) -> (
    &'static str,
    Vec<PanelRowItem>,
    Vec<SharedString>,
    Vec<SharedString>,
) {
    match content {
        PanelContent::List(items) => {
            let rows = items
                .iter()
                .map(|it| PanelRowItem {
                    label: it.label.clone().into(),
                    detail: it.detail.clone().into(),
                    path: it.path.clone().unwrap_or_default().into(),
                    line: it.line.unwrap_or(0) as i32,
                    command: it.command.clone().unwrap_or_default().into(),
                    depth: 0,
                    is_header: false,
                })
                .collect();
            ("list", rows, Vec::new(), Vec::new())
        }
        PanelContent::Tree(nodes) => {
            let mut rows = Vec::new();
            flatten_tree(nodes, 0, &mut rows);
            ("tree", rows, Vec::new(), Vec::new())
        }
        PanelContent::Table { columns, rows } => {
            let cols: Vec<SharedString> = columns.iter().cloned().map(Into::into).collect();
            let projected = rows
                .iter()
                .map(|r| PanelRowItem {
                    label: r.cells.first().cloned().unwrap_or_default().into(),
                    detail: r
                        .cells
                        .get(1..)
                        .map(|rest| rest.join("   "))
                        .unwrap_or_default()
                        .into(),
                    path: r.path.clone().unwrap_or_default().into(),
                    line: r.line.unwrap_or(0) as i32,
                    command: SharedString::default(),
                    depth: 0,
                    is_header: false,
                })
                .collect();
            ("table", projected, cols, Vec::new())
        }
        PanelContent::Stream(lines) => {
            let stream: Vec<SharedString> = lines.iter().cloned().map(Into::into).collect();
            ("stream", Vec::new(), Vec::new(), stream)
        }
    }
}

type SideSnapshot = (
    bool,
    Vec<DockPanelTab>,
    String,
    String,
    Vec<PanelActionItem>,
    &'static str,
    Vec<PanelRowItem>,
    Vec<SharedString>,
    Vec<SharedString>,
);

fn side_snapshot(panels: &[&ToolWindowSpec], preferred_id: Option<&str>) -> SideSnapshot {
    let visible_panels: Vec<&ToolWindowSpec> =
        panels.iter().copied().filter(|p| p.visible).collect();
    if visible_panels.is_empty() {
        return (
            false,
            Vec::new(),
            String::new(),
            String::new(),
            Vec::new(),
            "list",
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
    }
    let active = preferred_id
        .and_then(|id| visible_panels.iter().copied().find(|p| p.id == id))
        .unwrap_or(visible_panels[0]);
    let tabs: Vec<DockPanelTab> = visible_panels
        .iter()
        .map(|p| DockPanelTab {
            id: p.id.clone().into(),
            title: p.title.clone().into(),
            icon: p.icon.clone().into(),
            side: p.side.as_str().into(),
        })
        .collect();
    let actions: Vec<PanelActionItem> = active
        .actions
        .iter()
        .map(|a| PanelActionItem {
            id: a.id.clone().into(),
            label: a.label.clone().into(),
            command: a.command.clone().into(),
        })
        .collect();
    let (kind, rows, cols, stream) = project_content(&active.content);
    (
        true,
        tabs,
        active.id.clone(),
        active.title.clone(),
        actions,
        kind,
        rows,
        cols,
        stream,
    )
}

pub(super) fn sync(app: &AppWindow, state: &mut AppState) {
    let all = state.editor.tool_windows.list();
    let left: Vec<&ToolWindowSpec> = all
        .iter()
        .copied()
        .filter(|p| p.side == ToolWindowSide::Left)
        .collect();
    let right: Vec<&ToolWindowSpec> = all
        .iter()
        .copied()
        .filter(|p| p.side == ToolWindowSide::Right)
        .collect();
    let bottom: Vec<&ToolWindowSpec> = all
        .iter()
        .copied()
        .filter(|p| matches!(p.side, ToolWindowSide::Bottom | ToolWindowSide::Floating))
        .collect();

    let (lv, ltabs, lid, ltitle, lacts, lkind, lrows, lcols, lstream) =
        side_snapshot(&left, state.active_dock_panels[0].as_deref());
    app.set_left_dock_panel_visible(lv);
    app.set_left_dock_tabs(ModelRc::new(VecModel::from(ltabs)));
    app.set_left_dock_active_id(lid.into());
    app.set_left_dock_active_title(ltitle.into());
    app.set_left_dock_actions(ModelRc::new(VecModel::from(lacts)));
    app.set_left_dock_content_kind(lkind.into());
    app.set_left_dock_rows(ModelRc::new(VecModel::from(lrows)));
    app.set_left_dock_columns(ModelRc::new(VecModel::from(lcols)));
    app.set_left_dock_stream(ModelRc::new(VecModel::from(lstream)));

    let (rv, rtabs, rid, rtitle, racts, rkind, rrows, rcols, rstream) =
        side_snapshot(&right, state.active_dock_panels[1].as_deref());
    app.set_right_dock_panel_visible(rv);
    app.set_right_dock_tabs(ModelRc::new(VecModel::from(rtabs)));
    app.set_right_dock_active_id(rid.into());
    app.set_right_dock_active_title(rtitle.into());
    app.set_right_dock_actions(ModelRc::new(VecModel::from(racts)));
    app.set_right_dock_content_kind(rkind.into());
    app.set_right_dock_rows(ModelRc::new(VecModel::from(rrows)));
    app.set_right_dock_columns(ModelRc::new(VecModel::from(rcols)));
    app.set_right_dock_stream(ModelRc::new(VecModel::from(rstream)));

    let (bv, btabs, bid, btitle, bacts, bkind, brows, bcols, bstream) =
        side_snapshot(&bottom, state.active_dock_panels[2].as_deref());
    app.set_bottom_dock_panel_visible(bv);
    app.set_bottom_dock_tabs(ModelRc::new(VecModel::from(btabs)));
    app.set_bottom_dock_active_id(bid.into());
    app.set_bottom_dock_active_title(btitle.into());
    app.set_bottom_dock_actions(ModelRc::new(VecModel::from(bacts)));
    app.set_bottom_dock_content_kind(bkind.into());
    app.set_bottom_dock_rows(ModelRc::new(VecModel::from(brows)));
    app.set_bottom_dock_columns(ModelRc::new(VecModel::from(bcols)));
    app.set_bottom_dock_stream(ModelRc::new(VecModel::from(bstream)));
}
