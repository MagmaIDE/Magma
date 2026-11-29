//! Async file watcher — uses the `notify` crate (inotify / FSEvents) to detect
//! on-disk changes and forward them as `BackgroundEvent::FileChanged`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc;

use crate::runtime::BackgroundEvent;

/// Coalesce window for duplicate `(path, kind)` notifications.
const DEDUP_WINDOW: Duration = Duration::from_millis(50);
/// Burst window and cap for non-open-file watcher events (e.g. large git checkout).
const BURST_WINDOW: Duration = Duration::from_millis(250);
const BURST_CAP: usize = 512;

/// Manages file-system watches for open files.
/// Detects external changes and notifies the main thread via background events.
pub struct FileWatcher {
    /// The notify watcher (runs on its own thread).
    _watcher: RecommendedWatcher,
    /// Set of watched paths (canonicalized).
    watched: Arc<Mutex<HashSet<String>>>,
    /// Project roots watched recursively (canonicalized, no trailing slash).
    project_roots: Arc<Mutex<HashSet<String>>>,
    /// Input path → canonical path.  Shared with the notify callback and
    /// `buffer_at_path` so steady-state events avoid repeated `canonicalize`
    /// syscalls.
    canon_cache: Arc<Mutex<HashMap<String, PathBuf>>>,
}

impl FileWatcher {
    /// Create a new file watcher. `sender` forwards events to the editor.
    pub fn new(sender: mpsc::UnboundedSender<BackgroundEvent>) -> Result<Self, String> {
        let watched: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));
        let watched_clone = watched.clone();
        let project_roots: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));
        let roots_clone = project_roots.clone();
        let canon_cache: Arc<Mutex<HashMap<String, PathBuf>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let cache_clone = canon_cache.clone();
        let mut recent: HashMap<(String, &'static str), Instant> = HashMap::new();
        let mut burst_start = Instant::now();
        let mut burst_count: usize = 0;

        let watcher = RecommendedWatcher::new(
            move |res: Result<Event, notify::Error>| {
                if let Ok(event) = res {
                    let kind_str = match event.kind {
                        EventKind::Modify(_) | EventKind::Create(_) => "modified",
                        EventKind::Remove(_) => "removed",
                        _ => return,
                    };
                    let paths: Vec<String> = event
                        .paths
                        .iter()
                        .map(|p| {
                            let raw = p.to_string_lossy().into_owned();
                            if kind_str == "removed" {
                                if let Ok(mut cache) = cache_clone.lock() {
                                    cache.remove(&raw);
                                }
                                return raw;
                            }
                            if let Ok(cache) = cache_clone.lock()
                                && let Some(cached) = cache.get(&raw)
                            {
                                return cached.to_string_lossy().into_owned();
                            }
                            match std::fs::canonicalize(p) {
                                Ok(canon) => {
                                    let s = canon.to_string_lossy().into_owned();
                                    if let Ok(mut cache) = cache_clone.lock() {
                                        if cache.len() > 8192 {
                                            cache.clear();
                                        }
                                        cache.insert(raw, canon);
                                    }
                                    s
                                }
                                Err(_) => raw,
                            }
                        })
                        .collect();

                    let now = Instant::now();
                    if now.duration_since(burst_start) >= BURST_WINDOW {
                        burst_start = now;
                        burst_count = 0;
                    }
                    if recent.len() > 4096 {
                        recent.retain(|_, t| now.duration_since(*t) < DEDUP_WINDOW);
                    }

                    let w = watched_clone.lock().unwrap_or_else(|e| e.into_inner());
                    let roots = roots_clone.lock().unwrap_or_else(|e| e.into_inner());
                    for path_str in paths {
                        let is_open = w.contains(&path_str);
                        let is_git_head = path_str.ends_with("/.git/HEAD")
                            || path_str.ends_with("\\.git\\HEAD");
                        let in_root =
                            !is_open && roots.iter().any(|r| path_str.starts_with(r.as_str()));
                        if !is_open && !in_root {
                            continue;
                        }
                        if !is_open && !is_git_head {
                            burst_count += 1;
                            if burst_count > BURST_CAP {
                                continue;
                            }
                        }
                        let key = (path_str.clone(), kind_str);
                        if recent
                            .get(&key)
                            .is_some_and(|t| now.duration_since(*t) < DEDUP_WINDOW)
                        {
                            continue;
                        }
                        recent.insert(key, now);
                        logging::LogErr::log_warn(sender.send(BackgroundEvent::FileChanged {
                            path: path_str,
                            kind: kind_str.to_string(),
                        }));
                    }
                }
            },
            Config::default().with_poll_interval(Duration::from_secs(2)),
        )
        .map_err(|e| format!("Failed to create file watcher: {e}"))?;

        Ok(FileWatcher {
            _watcher: watcher,
            watched,
            project_roots,
            canon_cache,
        })
    }

    /// Canonicalize `path` through the cache; `None` results (missing files)
    /// are never cached so a recreated path canonicalizes normally.
    pub fn canonical_cached(&self, path: &str) -> Option<PathBuf> {
        self.canonical(path)
    }

    fn canonical(&self, path: &str) -> Option<PathBuf> {
        if let Ok(cache) = self.canon_cache.lock()
            && let Some(cached) = cache.get(path)
        {
            return Some(cached.clone());
        }
        let canonical = std::fs::canonicalize(path).ok()?;
        if let Ok(mut cache) = self.canon_cache.lock() {
            cache.insert(path.to_string(), canonical.clone());
        }
        Some(canonical)
    }

    /// Watch a project root recursively: any create/modify/remove underneath
    /// is reported, so the file index can be marked dirty and rescanned.
    /// The error is surfaced to the user — a silently unwatched project
    /// shows a stale tree with no hint why (Linux `max_user_watches`).
    pub fn watch_project(&mut self, root: &str) -> Result<(), String> {
        let canonical = std::fs::canonicalize(root)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| root.to_string());
        {
            let mut roots = self.project_roots.lock().unwrap_or_else(|e| e.into_inner());
            if !roots.insert(canonical.clone()) {
                return Ok(());
            }
        }
        self._watcher
            .watch(std::path::Path::new(&canonical), RecursiveMode::Recursive)
            .map_err(|e| format!("watching {canonical:?}: {e}"))
    }

    /// Drop every watched project root except `keep`: a project switch
    /// must not leave the old root's recursive watch feeding events (and
    /// foreground work) forever.
    pub fn retain_project_roots(&mut self, keep: &str) {
        let canonical_keep = std::fs::canonicalize(keep)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| keep.to_string());
        let stale: Vec<String> = {
            let roots = self.project_roots.lock().unwrap_or_else(|e| e.into_inner());
            roots
                .iter()
                .filter(|r| **r != canonical_keep)
                .cloned()
                .collect()
        };
        for r in &stale {
            logging::LogErr::log_err(self._watcher.unwatch(std::path::Path::new(r)));
            let mut roots = self.project_roots.lock().unwrap_or_else(|e| e.into_inner());
            roots.remove(r);
        }
    }

    /// Forget all individually-watched file entries (and their parent-dir
    /// notify watches).  The frame sync re-watches whatever is open next
    /// frame; outgoing-project files must not stay watched after a switch.
    pub fn clear_watched_files(&mut self) {
        let mut w = self.watched.lock().unwrap_or_else(|e| e.into_inner());
        let roots = self
            .project_roots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let parents: HashSet<PathBuf> = w
            .drain()
            .filter_map(|p| std::path::Path::new(&p).parent().map(Path::to_path_buf))
            .collect();
        for parent in parents {
            if roots.contains(parent.to_string_lossy().as_ref()) {
                continue;
            }
            if let Err(e) = self._watcher.unwatch(&parent)
                && !matches!(e.kind, notify::ErrorKind::WatchNotFound)
            {
                logging::error!("watcher unwatch failed for {parent:?}: {e}");
            }
        }
    }

    /// Start watching a file path. Only watches canonical paths to avoid duplicates.
    pub fn watch(&mut self, path: &str) {
        let Some(canonical) = self.canonical(path) else {
            return;
        };
        let path_str = canonical.to_string_lossy().to_string();

        {
            let mut w = self.watched.lock().unwrap_or_else(|e| e.into_inner());
            if !w.insert(path_str.clone()) {
                return;
            }
        }

        let parent = canonical.parent().unwrap_or(Path::new("."));
        if let Err(e) = self._watcher.watch(parent, RecursiveMode::NonRecursive) {
            debug!("FileWatcher: failed to watch {parent:?}: {e}");
        }
    }

    /// Stop watching a file path.
    pub fn unwatch(&mut self, path: &str) {
        let Some(canonical) = self.canonical(path) else {
            return;
        };
        let path_str = canonical.to_string_lossy().to_string();

        let mut w = self.watched.lock().unwrap_or_else(|e| e.into_inner());
        w.remove(&path_str);
    }

    /// Check if a path is being watched.
    pub fn is_watched(&self, path: &str) -> bool {
        let Some(canonical) = self.canonical(path) else {
            return false;
        };
        let path_str = canonical.to_string_lossy().to_string();
        let w = self.watched.lock().unwrap_or_else(|e| e.into_inner());
        w.contains(&path_str)
    }
}
