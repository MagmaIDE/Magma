//! Tiered semantic capabilities and module-aware LSP routing.

use std::path::{Path, PathBuf};

use crate::provider::{LanguageProvider, ParseResult, Symbol};
use crate::snapshot::FileSnapshot;
use crate::treesitter_provider::TreesitterLanguageProvider;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnalysisTier {
    Lexical,
    Structural,
    Semantic,
    Inspection,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SemanticCapabilities {
    pub hover: bool,
    pub definition: bool,
    pub references: bool,
    pub rename: bool,
    pub diagnostics: bool,
    pub semantic_tokens: bool,
    pub inlay_hints: bool,
    pub code_actions: bool,
    pub formatting: bool,
}

impl SemanticCapabilities {
    pub fn structural_default() -> Self {
        Self {
            diagnostics: true,
            ..Self::default()
        }
    }

    pub fn full_lsp() -> Self {
        Self {
            hover: true,
            definition: true,
            references: true,
            rename: true,
            diagnostics: true,
            semantic_tokens: true,
            inlay_hints: true,
            code_actions: true,
            formatting: true,
        }
    }
}

/// Tier 1 synchronous structural analyzer (Tree-sitter / CST).
pub trait StructuralAnalyzer: Send + Sync {
    fn language_id(&self) -> &str;
    fn parse(&self, file: &FileSnapshot) -> ParseResult;
    fn extract_symbols(&self, file: &FileSnapshot) -> Vec<Symbol>;
}

pub struct TreesitterStructuralAnalyzer {
    inner: TreesitterLanguageProvider,
}

impl TreesitterStructuralAnalyzer {
    pub fn new(language_id: impl Into<String>) -> Self {
        Self {
            inner: TreesitterLanguageProvider::new(language_id),
        }
    }
}

impl StructuralAnalyzer for TreesitterStructuralAnalyzer {
    fn language_id(&self) -> &str {
        &self.inner.language_name
    }

    fn parse(&self, file: &FileSnapshot) -> ParseResult {
        self.inner.parse(&file.text)
    }

    fn extract_symbols(&self, file: &FileSnapshot) -> Vec<Symbol> {
        let mut syms = self.inner.symbols(&file.text);
        for sym in &mut syms {
            sym.file = file.path.clone();
        }
        syms
    }
}

/// Resolved module-scoped LSP server target for a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticRoute {
    pub module_name: String,
    pub module_root: PathBuf,
    pub language_id: String,
    pub server_key: String,
}

/// Routes files to module-scoped LSP server keys using longest-prefix matching
/// so monorepo subprojects can run isolated language servers per root.
#[derive(Debug, Default, Clone)]
pub struct ModuleLspRouter {
    modules: Vec<(String, PathBuf, String)>,
}

impl ModuleLspRouter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_modules(&mut self, modules: Vec<(String, PathBuf, String)>) {
        self.modules = modules;
    }

    pub fn route(&self, file_path: &Path, language_id: &str) -> SemanticRoute {
        let matched = self
            .modules
            .iter()
            .filter(|(_, root, _)| file_path.starts_with(root))
            .max_by_key(|(_, root, _)| root.as_os_str().len());

        match matched {
            Some((name, root, _)) => SemanticRoute {
                module_name: name.clone(),
                module_root: root.clone(),
                language_id: language_id.to_string(),
                server_key: format!("{}::{}", root.to_string_lossy(), language_id),
            },
            None => SemanticRoute {
                module_name: String::new(),
                module_root: PathBuf::new(),
                language_id: language_id.to_string(),
                server_key: language_id.to_string(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_lsp_router_selects_longest_matching_module_root() {
        let mut router = ModuleLspRouter::new();
        router.set_modules(vec![
            ("root".into(), PathBuf::from("/repo"), "rust".into()),
            ("web".into(), PathBuf::from("/repo/web"), "node".into()),
        ]);

        let web_route = router.route(Path::new("/repo/web/src/app.ts"), "typescript");
        assert_eq!(web_route.module_name, "web");
        assert_eq!(web_route.server_key, "/repo/web::typescript");

        let rust_route = router.route(Path::new("/repo/src/main.rs"), "rust");
        assert_eq!(rust_route.module_name, "root");
        assert_eq!(rust_route.server_key, "/repo::rust");

        let ext_route = router.route(Path::new("/other/scratch.py"), "python");
        assert_eq!(ext_route.server_key, "python");
    }
}
