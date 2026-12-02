//! Destination safety for template generation.
//!
//! The destination must be absolute, absent or an empty directory, and
//! outside the template source (so generation can never write into the
//! plugin package or delete from it).

use std::path::{Path, PathBuf};

use super::ProjectTemplate;

/// The destination must be absolute, absent or an empty directory, and
/// outside the template source (so generation can never write into the
/// plugin package or delete-from it).
pub(super) fn check_destination(template: &ProjectTemplate, dest: &Path) -> Result<(), String> {
    if !dest.is_absolute() {
        return Err(format!(
            "destination must be an absolute path: {}",
            dest.display()
        ));
    }
    if dest.components().count() <= 1 {
        return Err("refusing to use a filesystem root as destination".to_string());
    }
    let source = std::fs::canonicalize(&template.source)
        .map_err(|e| format!("template source {}: {e}", template.source.display()))?;
    // The destination itself usually does not exist yet — and even when a
    // path prefix is, it may differ lexically through symlinks (macOS
    // /var → /private/var) — so reconstruct the would-be canonical path
    // from the deepest existing ancestor before comparing.  The relative
    // suffix comes off the raw path, before canonicalization changes the
    // prefix out from under strip_prefix.
    let existing_raw = deepest_existing(dest);
    let suffix = dest.strip_prefix(&existing_raw).unwrap_or(dest);
    let existing = std::fs::canonicalize(&existing_raw).unwrap_or(existing_raw);
    let resolved = existing.join(suffix);
    if resolved.starts_with(&source) || source.starts_with(&resolved) {
        return Err(format!(
            "destination {} overlaps the template source {}",
            dest.display(),
            source.display()
        ));
    }
    match std::fs::symlink_metadata(dest) {
        Err(e) => {
            logging::error!("destination.rs:39: {e}");
            Ok(())
        }
        Ok(meta) if meta.is_dir() => {
            let empty = std::fs::read_dir(dest)
                .map(|mut d| d.next().is_none())
                .unwrap_or(false);
            if empty {
                Ok(())
            } else {
                Err(format!("destination {} is not empty", dest.display()))
            }
        }
        Ok(_) => Err(format!(
            "destination {} exists and is not a directory",
            dest.display()
        )),
    }
}

/// The nearest existing ancestor of `path`, including `path` itself.
fn deepest_existing(path: &Path) -> PathBuf {
    let mut current = path.to_path_buf();
    loop {
        if current.exists() {
            return current;
        }
        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => return current,
        }
    }
}
