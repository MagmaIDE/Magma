//! Owned integration/feature services extracted from `Editor`.
//!
//! Keeps non-core IDE integration state (MCP host, out-of-process plugin IPC,
//! Find Usages, inlay hints, staged refactors, test explorer, framework rules)
//! behind typed `&self`/`&mut self` accessors on `Editor`.

use crate::agent::mcp_host::McpHost;
use crate::inlay_hints::InlayState;
use crate::plugin_ipc::PluginProcessHost;
use crate::project::framework::FrameworkRegistry;
use crate::semantic::edit_apply::PendingRefactor;
use crate::semantic::ts_injections::InjectionRegistry;
use crate::state::devtools::TestExplorerState;
use crate::state::usages::UsagesState;
use crate::templates::TemplateJobs;

#[derive(Default)]
pub struct IntegrationsState {
    pub usages: UsagesState,
    pub mcp: McpHost,
    pub plugin_ipc: PluginProcessHost,
    pub pending_refactor: Option<PendingRefactor>,
    pub inlay: InlayState,
    pub tests: TestExplorerState,
    pub frameworks: FrameworkRegistry,
    pub ts_injections: InjectionRegistry,
    pub template_jobs: TemplateJobs,
    /// Structured `(start, old_end, new_end)` byte spans from the latest
    /// transaction per buffer, tagged by `revision_after` so LSP incremental
    /// sync reads typed spans directly instead of reparsing event strings.
    pub last_edit_spans: std::collections::HashMap<usize, (u64, Vec<(usize, usize, usize)>)>,
    pub workspace_index: crate::index::WorkspaceIndex,
}

impl crate::state::Editor {
    pub fn usages(&self) -> &UsagesState {
        &self.integrations.usages
    }
    pub fn usages_mut(&mut self) -> &mut UsagesState {
        &mut self.integrations.usages
    }

    pub fn mcp(&self) -> &McpHost {
        &self.integrations.mcp
    }
    pub fn mcp_mut(&mut self) -> &mut McpHost {
        &mut self.integrations.mcp
    }

    pub fn plugin_ipc(&self) -> &PluginProcessHost {
        &self.integrations.plugin_ipc
    }
    pub fn plugin_ipc_mut(&mut self) -> &mut PluginProcessHost {
        &mut self.integrations.plugin_ipc
    }

    pub fn pending_refactor(&self) -> Option<&PendingRefactor> {
        self.integrations.pending_refactor.as_ref()
    }
    pub fn pending_refactor_mut(&mut self) -> &mut Option<PendingRefactor> {
        &mut self.integrations.pending_refactor
    }

    pub fn inlay(&self) -> &InlayState {
        &self.integrations.inlay
    }
    pub fn inlay_mut(&mut self) -> &mut InlayState {
        &mut self.integrations.inlay
    }

    pub fn tests(&self) -> &TestExplorerState {
        &self.integrations.tests
    }
    pub fn tests_mut(&mut self) -> &mut TestExplorerState {
        &mut self.integrations.tests
    }

    pub fn frameworks(&self) -> &FrameworkRegistry {
        &self.integrations.frameworks
    }
    pub fn frameworks_mut(&mut self) -> &mut FrameworkRegistry {
        &mut self.integrations.frameworks
    }

    pub fn db(&self) -> &crate::db::DbState {
        &self.db
    }
    pub fn db_mut(&mut self) -> &mut crate::db::DbState {
        &mut self.db
    }

    pub fn containers(&self) -> &crate::containers::ContainersState {
        &self.containers
    }
    pub fn containers_mut(&mut self) -> &mut crate::containers::ContainersState {
        &mut self.containers
    }

    pub fn workspace_index(&self) -> &crate::index::WorkspaceIndex {
        &self.integrations.workspace_index
    }
    pub fn workspace_index_mut(&mut self) -> &mut crate::index::WorkspaceIndex {
        &mut self.integrations.workspace_index
    }

    pub fn ts_injections(&self) -> &InjectionRegistry {
        &self.integrations.ts_injections
    }
    pub fn ts_injections_mut(&mut self) -> &mut InjectionRegistry {
        &mut self.integrations.ts_injections
    }

    pub fn template_jobs(&self) -> &TemplateJobs {
        &self.integrations.template_jobs
    }
    pub fn template_jobs_mut(&mut self) -> &mut TemplateJobs {
        &mut self.integrations.template_jobs
    }
}
