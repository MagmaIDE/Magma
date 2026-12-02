//! Typed ServiceRegistry and narrow domain-slice contexts for `Editor`.
//!
//! New IDE subsystems register into `ServiceRegistry` instead of adding fields
//! to `Editor`, and functions take narrow borrowed contexts (`WorkspaceView`,
//! `LanguageMut`, `UiProjectionView`, …) instead of `&mut Editor`.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::render::damage::InvalidationState;
use crate::render::view_tree::ViewTree;
use crate::state::Editor;
use crate::state::id::WindowId;
use crate::state::tool_windows::ToolWindowRegistry;
use crate::text_engine::{Buffer, BufferView};

/// Type-erased registry of optional IDE subsystem services owned by the kernel.
#[derive(Default)]
pub struct ServiceRegistry {
    services: HashMap<TypeId, Box<dyn Any + Send>>,
}

impl std::fmt::Debug for ServiceRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServiceRegistry")
            .field("count", &self.services.len())
            .finish()
    }
}

impl ServiceRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register<T: Send + 'static>(&mut self, service: T) -> Option<T> {
        self.services
            .insert(TypeId::of::<T>(), Box::new(service))
            .and_then(|old| old.downcast::<T>().ok().map(|b| *b))
    }

    pub fn get<T: Send + 'static>(&self) -> Option<&T> {
        self.services
            .get(&TypeId::of::<T>())
            .and_then(|b| b.downcast_ref::<T>())
    }

    pub fn get_mut<T: Send + 'static>(&mut self) -> Option<&mut T> {
        self.services
            .get_mut(&TypeId::of::<T>())
            .and_then(|b| b.downcast_mut::<T>())
    }

    pub fn get_or_default<T: Default + Send + 'static>(&mut self) -> &mut T {
        self.services
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(T::default()))
            .downcast_mut::<T>()
            .expect("TypeId key guarantees concrete type")
    }

    pub fn remove<T: Send + 'static>(&mut self) -> Option<T> {
        self.services
            .remove(&TypeId::of::<T>())
            .and_then(|b| b.downcast::<T>().ok().map(|b| *b))
    }

    pub fn contains<T: Send + 'static>(&self) -> bool {
        self.services.contains_key(&TypeId::of::<T>())
    }

    pub fn len(&self) -> usize {
        self.services.len()
    }

    pub fn is_empty(&self) -> bool {
        self.services.is_empty()
    }
}

/// Narrow read-only slice over workspace buffers and pane layout.
pub struct WorkspaceView<'a> {
    pub buffers: &'a slab::Slab<Arc<Mutex<Buffer>>>,
    pub views: &'a HashMap<usize, BufferView>,
    pub window_views: &'a HashMap<(WindowId, usize), BufferView>,
    pub view_tree: &'a ViewTree,
}

/// Narrow mutable slice over language-intelligence state.
pub struct LanguageMut<'a> {
    pub semantic: &'a mut crate::semantic::SemanticEngine,
    pub lsp: &'a mut crate::semantic::lsp::LspRegistry,
    pub index: &'a mut crate::index::IndexStore,
    pub ts_trees: &'a mut HashMap<usize, crate::semantic::ts_registry::TsTreeState>,
    pub outline: &'a mut crate::outline::OutlineState,
}

/// Narrow mutable slice over UI projection and invalidation state.
pub struct UiProjectionMut<'a> {
    pub invalidation: &'a mut InvalidationState,
    pub frame_dirty: &'a mut bool,
    pub tool_windows: &'a mut ToolWindowRegistry,
    pub notifications: &'a mut crate::state::notifications::NotificationCenter,
    pub status_message: &'a mut Option<crate::state::StatusMessage>,
}

/// Disjoint mutable views into the three core domains of `Editor`, proving
/// borrow separation without cloning or locking.
pub struct EditorDomainsMut<'a> {
    pub workspace: WorkspaceView<'a>,
    pub language: LanguageMut<'a>,
    pub ui: UiProjectionMut<'a>,
    pub services: &'a mut ServiceRegistry,
}

impl Editor {
    pub fn workspace_view(&self) -> WorkspaceView<'_> {
        WorkspaceView {
            buffers: &self.buffers,
            views: &self.views,
            window_views: &self.window_views,
            view_tree: &self.view_tree,
        }
    }

    pub fn language_mut(&mut self) -> LanguageMut<'_> {
        LanguageMut {
            semantic: &mut self.semantic,
            lsp: &mut self.lsp,
            index: &mut self.index,
            ts_trees: &mut self.ts_trees,
            outline: &mut self.outline,
        }
    }

    pub fn ui_projection_mut(&mut self) -> UiProjectionMut<'_> {
        UiProjectionMut {
            invalidation: &mut self.invalidation,
            frame_dirty: &mut self.frame_dirty,
            tool_windows: &mut self.tool_windows,
            notifications: &mut self.notifications,
            status_message: &mut self.status_message,
        }
    }

    pub fn split_domains_mut(&mut self) -> EditorDomainsMut<'_> {
        EditorDomainsMut {
            workspace: WorkspaceView {
                buffers: &self.buffers,
                views: &self.views,
                window_views: &self.window_views,
                view_tree: &self.view_tree,
            },
            language: LanguageMut {
                semantic: &mut self.semantic,
                lsp: &mut self.lsp,
                index: &mut self.index,
                ts_trees: &mut self.ts_trees,
                outline: &mut self.outline,
            },
            ui: UiProjectionMut {
                invalidation: &mut self.invalidation,
                frame_dirty: &mut self.frame_dirty,
                tool_windows: &mut self.tool_windows,
                notifications: &mut self.notifications,
                status_message: &mut self.status_message,
            },
            services: &mut self.services,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::damage::DirtyMask;
    use crate::storage::DiskFileSystem;

    #[derive(Debug, Default, PartialEq, Eq)]
    struct DummyService {
        hits: usize,
    }

    #[test]
    fn service_registry_stores_mutates_and_removes_typed_services() {
        let mut reg = ServiceRegistry::new();
        assert!(reg.is_empty());
        assert!(!reg.contains::<DummyService>());

        reg.get_or_default::<DummyService>().hits += 1;
        assert_eq!(reg.get::<DummyService>(), Some(&DummyService { hits: 1 }));

        let old = reg.register(DummyService { hits: 5 });
        assert_eq!(old, Some(DummyService { hits: 1 }));
        assert_eq!(reg.len(), 1);

        let removed = reg.remove::<DummyService>();
        assert_eq!(removed, Some(DummyService { hits: 5 }));
        assert!(reg.is_empty());
    }

    #[test]
    fn split_domains_mut_allows_disjoint_borrows_across_subsystems() {
        let mut ed = Editor::new(Box::new(DiskFileSystem));
        let domains = ed.split_domains_mut();

        let buf_count = domains.workspace.buffers.len();
        domains.language.semantic.clear_workspace_state();
        domains.ui.invalidation.mark(DirtyMask::TOOL_WINDOWS);
        domains.services.get_or_default::<DummyService>().hits = buf_count + 1;

        assert_eq!(
            domains.services.get::<DummyService>(),
            Some(&DummyService { hits: 1 })
        );
        assert!(
            domains
                .ui
                .invalidation
                .mask
                .contains(DirtyMask::TOOL_WINDOWS)
        );
    }
}
