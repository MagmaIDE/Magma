//! Owned UI-chrome and transient modal state extracted from `Editor`.
//!
//! Groups status-bar segments, LSP progress pills, user offer modals,
//! external file-reload conflicts, session-restore progress, and the
//! quick-fix code-action menu behind typed accessors on `Editor`.

use std::collections::HashMap;

use crate::state::offers::OfferQueue;
use crate::state::overlay::QuickfixMenu;
use crate::state::status_segment::StatusSegment;
use crate::storage::reload::FileConflict;

#[derive(Default)]
pub struct ChromeState {
    pub status_segments: Vec<StatusSegment>,
    pub lsp_progress: HashMap<String, String>,
    pub offers: OfferQueue,
    pub file_conflicts: Vec<FileConflict>,
    pub session_restore_pending: usize,
    pub quickfix_menu: Option<QuickfixMenu>,
}

impl crate::state::Editor {
    pub fn chrome(&self) -> &ChromeState {
        &self.chrome
    }

    pub fn chrome_mut(&mut self) -> &mut ChromeState {
        &mut self.chrome
    }
}
