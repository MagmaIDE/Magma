//! Custom viewer panes and live preview sessions.
//!
//! Covers non-text file viewers (images, SVGs, CSV/TSV spreadsheets, Markdown,
//! diagrams like `.excalidraw`/`.mmd`) and live web dev-server previews.

use std::path::Path;

pub use crate::state::preview_md::{MarkdownBlock, MarkdownLink, parse_markdown_blocks};
pub use crate::state::preview_parse::{
    detect_dev_server_url, parse_csv_preview, render_markdown_preview,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewerKind {
    Image,
    Svg,
    Markdown,
    Csv,
    WebPreview,
    Diagram,
    Design,
}

impl ViewerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ViewerKind::Image => "image",
            ViewerKind::Svg => "svg",
            ViewerKind::Markdown => "markdown",
            ViewerKind::Csv => "csv",
            ViewerKind::WebPreview => "web",
            ViewerKind::Diagram => "diagram",
            ViewerKind::Design => "design",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "image" => Some(ViewerKind::Image),
            "svg" => Some(ViewerKind::Svg),
            "markdown" | "md" => Some(ViewerKind::Markdown),
            "csv" | "tsv" | "table" => Some(ViewerKind::Csv),
            "web" | "web-preview" | "webview" => Some(ViewerKind::WebPreview),
            "diagram" | "excalidraw" | "mermaid" => Some(ViewerKind::Diagram),
            "design" | "figma" | "tokens" => Some(ViewerKind::Design),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomViewerSpec {
    pub id: String,
    pub kind: ViewerKind,
    pub extensions: Vec<String>,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PreviewSession {
    pub id: u64,
    pub buffer_id: Option<usize>,
    pub kind: ViewerKind,
    pub title: String,
    pub source_path: Option<String>,
    pub url: Option<String>,
    pub content: String,
    pub viewport: String,
    pub zoom: f32,
    pub mode: PreviewMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvPreview {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewMode {
    #[default]
    Editor,
    Split,
    Preview,
}

impl PreviewMode {
    pub fn as_str(self) -> &'static str {
        match self {
            PreviewMode::Editor => "editor",
            PreviewMode::Split => "split",
            PreviewMode::Preview => "preview",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "editor" => Some(PreviewMode::Editor),
            "split" => Some(PreviewMode::Split),
            "preview" | "only" => Some(PreviewMode::Preview),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub struct PreviewRegistry {
    viewers: Vec<CustomViewerSpec>,
    sessions: Vec<PreviewSession>,
    next_id: u64,
    pub active_session: Option<u64>,
    pub mode: PreviewMode,
    pub last_dev_server_url: Option<String>,
}

impl Default for PreviewRegistry {
    fn default() -> Self {
        let mut reg = PreviewRegistry {
            viewers: Vec::new(),
            sessions: Vec::new(),
            next_id: 1,
            active_session: None,
            mode: PreviewMode::Editor,
            last_dev_server_url: None,
        };
        let defaults = [
            (
                "builtin.image",
                ViewerKind::Image,
                &["png", "jpg", "jpeg", "webp", "gif", "bmp"][..],
                "Image Viewer",
            ),
            ("builtin.svg", ViewerKind::Svg, &["svg"][..], "SVG Preview"),
            (
                "builtin.markdown",
                ViewerKind::Markdown,
                &["md", "mdx", "markdown"][..],
                "Markdown Preview",
            ),
            (
                "builtin.csv",
                ViewerKind::Csv,
                &["csv", "tsv"][..],
                "Table Viewer",
            ),
            (
                "builtin.diagram",
                ViewerKind::Diagram,
                &["excalidraw", "drawio", "mmd", "mermaid"][..],
                "Diagram Canvas",
            ),
            (
                "builtin.design",
                ViewerKind::Design,
                &["tokens.json", "fig"][..],
                "Design Inspector",
            ),
        ];
        for (id, kind, exts, title) in defaults {
            reg.viewers.push(CustomViewerSpec {
                id: id.into(),
                kind,
                extensions: exts.iter().map(|s| (*s).into()).collect(),
                title: title.into(),
            });
        }
        reg
    }
}

impl PreviewRegistry {
    pub fn register(&mut self, spec: CustomViewerSpec) -> Result<(), String> {
        if spec.id.is_empty() {
            return Err("viewer :id is required".into());
        }
        if spec.extensions.is_empty() {
            return Err(format!(
                "viewer {}: at least one extension is required",
                spec.id
            ));
        }
        match self.viewers.iter_mut().find(|v| v.id == spec.id) {
            Some(slot) => *slot = spec,
            None => self.viewers.push(spec),
        }
        Ok(())
    }

    pub fn viewer_for_path(&self, path: &str) -> Option<&CustomViewerSpec> {
        let lower = path.to_ascii_lowercase();
        let ext = Path::new(&lower)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        // Plugin-registered viewers win over builtins by scanning in reverse.
        self.viewers.iter().rev().find(|v| {
            v.extensions.iter().any(|candidate| {
                if candidate.contains('.') {
                    lower.ends_with(&format!(".{candidate}")) || lower.ends_with(candidate)
                } else {
                    ext == candidate
                }
            })
        })
    }

    pub fn open_session(
        &mut self,
        kind: ViewerKind,
        title: String,
        source_path: Option<String>,
        url: Option<String>,
        content: String,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let mode = if self.mode == PreviewMode::Editor {
            PreviewMode::Split
        } else {
            self.mode
        };
        self.sessions.push(PreviewSession {
            id,
            buffer_id: None,
            kind,
            title,
            source_path,
            url,
            content,
            viewport: "desktop".into(),
            zoom: 1.0,
            mode,
        });
        self.active_session = Some(id);
        self.mode = mode;
        id
    }

    pub fn open_for_buffer(
        &mut self,
        buffer_id: usize,
        kind: ViewerKind,
        title: String,
        source_path: Option<String>,
        content: String,
        mode: PreviewMode,
    ) -> u64 {
        if let Some(session) = self.session_for_buffer_mut(buffer_id) {
            session.kind = kind;
            session.title = title;
            session.source_path = source_path;
            session.content = content;
            session.mode = mode;
            return session.id;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.sessions.push(PreviewSession {
            id,
            buffer_id: Some(buffer_id),
            kind,
            title,
            source_path,
            url: None,
            content,
            viewport: "desktop".into(),
            zoom: 1.0,
            mode,
        });
        id
    }

    pub fn session_for_buffer(&self, buffer_id: usize) -> Option<&PreviewSession> {
        self.sessions
            .iter()
            .find(|s| s.buffer_id == Some(buffer_id))
    }

    pub fn session_for_buffer_mut(&mut self, buffer_id: usize) -> Option<&mut PreviewSession> {
        self.sessions
            .iter_mut()
            .find(|s| s.buffer_id == Some(buffer_id))
    }

    pub fn mode_for_buffer(&self, buffer_id: usize) -> PreviewMode {
        self.session_for_buffer(buffer_id)
            .map(|s| s.mode)
            .unwrap_or(PreviewMode::Editor)
    }

    pub fn set_buffer_mode(&mut self, buffer_id: usize, mode: PreviewMode) {
        if let Some(session) = self.session_for_buffer_mut(buffer_id) {
            session.mode = mode;
        }
    }

    pub fn close_for_buffer(&mut self, buffer_id: usize) -> bool {
        let before = self.sessions.len();
        self.sessions.retain(|s| s.buffer_id != Some(buffer_id));
        if let Some(active) = self.active_session
            && self.get(active).is_none()
        {
            self.active_session = self
                .sessions
                .iter()
                .rev()
                .find(|s| s.buffer_id.is_none())
                .map(|s| s.id);
        }
        self.sessions.len() < before
    }

    pub fn standalone_session(&self) -> Option<&PreviewSession> {
        if self.mode == PreviewMode::Editor {
            return None;
        }
        self.active_session
            .and_then(|id| self.get(id))
            .filter(|s| s.buffer_id.is_none() && s.mode != PreviewMode::Editor)
    }

    pub fn get(&self, id: u64) -> Option<&PreviewSession> {
        self.sessions.iter().find(|s| s.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut PreviewSession> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    pub fn close_session(&mut self, id: u64) -> bool {
        let before = self.sessions.len();
        self.sessions.retain(|s| s.id != id);
        if self.active_session == Some(id) {
            self.active_session = self
                .sessions
                .iter()
                .rev()
                .find(|s| s.buffer_id.is_none())
                .map(|s| s.id);
        }
        if self.active_session.is_none() {
            self.mode = PreviewMode::Editor;
        }
        self.sessions.len() < before
    }

    pub fn set_viewport(&mut self, id: u64, preset: &str) -> bool {
        if !matches!(preset, "desktop" | "tablet" | "mobile") {
            return false;
        }
        if let Some(s) = self.get_mut(id) {
            s.viewport = preset.to_string();
            true
        } else {
            false
        }
    }

    pub fn sessions(&self) -> &[PreviewSession] {
        &self.sessions
    }
}
