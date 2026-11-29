# Hostile Architecture & Product Review — 29 November 2026

An engineering-grade review of Magma against the target: *a native IDE with
JetBrains-class UX and productivity, better startup, responsiveness, memory,
and simplicity*.

**Method.** Seven parallel deep-dive analyses (text engine, rendering/UI shell,
language intelligence, project model/persistence, concurrency/tasks, plugins,
and build/run/debug/VCS/terminal/search/agent integration), plus independent
verification of every headline claim against the current working tree.
Documentation, README claims, capability-matrix scores, roadmap items, and
TODO comments were treated as **claims to verify, never as evidence**. Every
serious finding carries a current-tree `file:line`. Where the prior review
(`docs/brutal-review-2026-11.md`) or the self-audit
(`docs/audit/capability-matrix.md`) was wrong, this report says so explicitly.

**Scale of the subject:** ~148,794 Rust lines, 728 `.rs`/`.slint` files,
14,653 Janet lines, ~40 workspace crates, 61 bundled plugin directories, 51
tree-sitter grammar roots, 2,570 `#[test]` functions, 402 registered Janet C
functions. This is not a toy. It is also not an IDE.

**Build state at review time.** `cargo check --workspace --features janet` is
clean. `cargo fmt --all -- --check` reports diffs in `tests/janet_lsp_e2e.rs`.
`cargo test` cannot compile because of **untracked WIP** in
`crates/kernel/src/containers/` — that untracked `pub mod containers`
(`crates/kernel/src/lib.rs:15`) reaches private `Buffer.doc` and calls a
nonexistent `switch_to_buffer` (`crates/kernel/src/containers/ops.rs:444-452`).
HEAD has no `containers` module and last compiled clean. A half-written
untracked feature is not counted as a product defect; the fact that the tree
could not run its own test suite is noted for transparency.

---

## 1. Architecture map (as built)

```
src/main.rs:42-57 ──Run──> slint-shell::run        src/main.rs:62-76 ──server──> run_server
src/lib.rs:6 ── re-exports kernel only
                                │
              kernel::boot::bootstrap (boot.rs:39-103)
              Editor::new → register builtins → load history/marks/recent/settings
              → tokio Runtime + UNBOUNDED bg channel → crash recovery
              → 30s autosave heartbeat → ScriptRuntime::init → EDITOR_READY
                                │
                                v
              ┌──────── Editor — SINGLE OWNER THREAD ────────┐
              │ slab<Slab<Arc<Mutex<Buffer>>>>  ropey-backed │
              │ ViewTree + BufferViews + cursors             │
              │ CommandRegistry / EventBus / KeymapManager   │
              │ SemanticEngine / Index / ProjectManager      │
              │ ExtensionRegistry / PluginRegistry           │
              │ Agent / Debug / Task / DB / Search / VCS     │
              └──────────────────────────────────────────────┘
                    ^                            │
       BackgroundEvent                    commands/events
       (unbounded mpsc)                          │
                    │                    Janet VM — ONE GLOBAL
       Tokio blocking pool               thread-local *mut Editor
       lanes + coalescing,               74 capability checks, BUT
       no cancel/preemption              eval/shell/fs ungated
                    │                            │
       LSP / tree-sitter / FS /          builtins/*.janet
       DB / VCS CLI / PTY                plugins/* (61 dirs)
                    │
                    v
       20ms Slint timer, 4ms drain budget (slint-shell/src/lib.rs:428-478)
                    │
                    v
       Slint input callback ──refresh() RUNS INLINE──> AppState (Rc<RefCell>)
                                                          │
                    Surface<char-cell grid> ──CPU blit_rgba──> slint::Image
                    + ~20 chrome model projections          (sync/mod.rs:42-390)
```

The **Rust/Janet split** is the load-bearing wall and it is real: Rust owns
state, buffers, events, registry, keymaps, and FFI; Janet owns keybindings,
modes, LSP policy, UI formatting, and config
(`crates/scripting/src/loader.rs:115-198`, `builtins/`).

The **single-owner editor** is the second load-bearing wall. The comment
claiming `Arc<RwLock<Editor>>` (`crates/kernel/src/state/mod.rs:170`) is stale
— there is no such lock. GUI ownership is `Rc<RefCell<AppState>>`
(`crates/slint-shell/src/app_state.rs:57-60`); headless ownership is a dedicated
`magma-server-foreground` thread (`crates/kernel/src/server/mod.rs:90-92`).

---

## 2. One-character change propagation trace

Type `x`. This is the actual path, not a design doc:

1. **Slint callback** — `editor-view.slint:377-410` → `input::translate_key`
   (`crates/slint-shell/src/input.rs:11-79`) → bare `state.borrow_mut()`
   (`actions/editor.rs:23`).
2. **Dispatch** — `dispatch_key` handles terminal/quickfix/completion, then
   keymap, then `handle_text_input` (`crates/kernel/src/input/mod.rs:178-273,
   327-363`).
3. **View mutation** — `BufferView::insert` snapshots decoration offsets,
   locks buffer, enforces read-only, commits, transforms cursor as an
   `Affinity::After` anchor (`crates/text/src/view.rs:208-224,65-81,185-204`).
4. **Buffer gateway** — `Buffer::insert_with_cursor` → `Buffer::commit`:
   applies `Document::commit`, transforms marks/breakpoints/diagnostic anchors,
   records undo, pushes pending txn, appends to 256-txn recent tail
   (`crates/text/src/buffer.rs:219-239,261-277`).
5. **Document** — `Document::commit` validates bounds and char boundaries,
   captures old text, applies edits back-to-front, bumps `Revision`, retains
   last 4096 txns (`crates/text/src/document.rs:106-173`).
6. **Publication** — `publish_buffer_changes` locks *every* buffer, emits
   `BUFFER_CHANGED` per txn with `revision_before/after` and
   `start:old_end:new_end` spans, schedules tree-sitter parse, may run fallback
   syntax inline (`crates/kernel/src/state/views.rs:153-196`).
7. **Downstream** — Janet `buffer-changed` handlers: incremental LSP
   `didChange` gated on `:revision-after`
   (`builtins/plugins/lsp_sync.janet:88-97`); tree-sitter defers re-highlight
   to `ts-tree-updated` because full-tree query is O(document)
   (`builtins/treesitter.janet:166-182`).
8. **Events** — `dispatch_events_scoped` runs Janet event handlers
   (`crates/kernel/src/state/views.rs:202-206`).
9. **Completion/signature** — triggered inline
   (`crates/kernel/src/completion.rs:29-144`, `signature.rs:46-56`).
10. **Render, still inside the key callback** — `refresh()` is called
    synchronously from `crates/slint-shell/src/actions/editor.rs:92-95`.
    Full pipeline: scroll sync → visible row layouts → full-grid signature hash
    (`pane/blit.rs:219-251`) → allocate `w*h*4` RGBA and per-cell atlas sampling
    (`pane/blit.rs:58-171`) → Slint pixel-buffer upload
    (`sync/render.rs:198-205`) → ~20 model projections (`sync/mod.rs:42-390`).

**Good:** steps 3-5 are genuinely incremental. No whole-buffer copy, no
line-index rebuild, no mark snapshot restore. Revision-checked downstream work
at steps 6-7 is real staleness protection.

**Damning:** there is **no yield point anywhere**. One keystroke can lock every
buffer, parse syntax, serialize LSP edits, allocate a full framebuffer, upload a
texture, and rebuild every UI model before Slint regains control. The 4 ms
event-drain budget (`slint-shell/src/lib.rs:466-478`) protects only background
draining — the entire render/projection pipeline is unbounded.

---

## 3. Editor-scale attack

Take a 100 MB / ~2 million line file and type in the middle.

- The rope insert itself is fine — ropey log-scaled
  (`crates/text/src/rope.rs:1-35`). That is where the good news ends.
- `BufferView::transform_annotations` **rebuilds every highlight vector,
  layer, fold, and fold_range and clones every surviving face string on every
  transaction** (`crates/text/src/view.rs:185-204`). Cost scales with total
  annotations, not changed region.
- A stale fallback-syntax cache forces `slice(0,len)` + full scan
  (`crates/kernel/src/semantic/fallback_syntax.rs:201-215`).
- Diagnostic anchor rebuild is a per-diagnostic line/col scan
  (`crates/text/src/buffer.rs:540-608`).
- `pane_metrics` computes uncached `RowLayout::build` for visible lines every
  frame and `EditorView` then rebuilds cached layouts again
  (`crates/kernel/src/render/host.rs:133`, `frame.rs:241-263`). Long lines are
  segmented over their *full* text and Bidi-analyzed before `scroll_left` skips
  columns (`row_layout/src/lib.rs:36-56`, `editor_view.rs:327-347`).
- The minimap loops **every buffer line** with per-character highlight lookup
  (`crates/slint-shell/src/pane/blit.rs:281,311-373`).
- `surface_signature` hashes the entire grid (`blit.rs:219-251`); blit
  allocates the whole framebuffer (`blit.rs:68`).
- Memory: every committed edit stores `old_text: String`; undo keeps 10k
  entries (`crates/text/src/undo.rs:17`), document history 4096
  (`document.rs:17`), recent txns 256 full clones (`buffer.rs:25`), plus path
  `Vec`+`HashSet` duplication (`kernel/src/project/mod.rs:83-89`) and full
  crash/auto snapshots. 0.5-1 GB+ for many large open buffers is plausible and
  **unmeasured**.

The perf gates stop at 1 MB (`benches/perf_gates.rs:206-248`) and explicitly
note p99 outliers up to ~120 ms under concurrent load (`:222-223`). **There is
no 10 MB or 100 MB gate.** The "flat 1k→100k" claim
(`docs/audit/benchmark.md:13-19`) measures visible-row frame cost only, not
annotation transform, not minimap, not the synchronous input callback. True
about a narrow measurement; misleading about the product.

---

## 4. Subsystem teardown

### 4.1 Language intelligence — the deepest problem

`SemanticEngine` is literally providers + a name-keyed `SymbolIndex` +
`ProjectGraph` + a diagnostics map (`crates/semantic/src/engine.rs:16-25`).
There is **no PSI, no typed AST, no resolution model**. `LanguageProvider` is
synchronous and "never block the UI"; async LSP providers return empty symbols
and rely on events (`crates/semantic/src/provider.rs:96-123`,
`lsp_provider.rs:22-40`).

- `SymbolIndex::add_reference` exists but `index_buffer` never calls it
  (`crates/semantic/src/symbol_index.rs:69-85`, `engine.rs:48-59`). References
  are a stub in the local model; find-usages is LSP-only.
- `ProjectGraph` can hold dependency edges, but kernel only adds file nodes;
  `add_dependency` and `remove_file` are exercised only by tests
  (`crates/semantic/src/project_graph.rs:42,64,124-155`,
  `crates/kernel/src/project/mod.rs:234-249`). Graphs accumulate stale files
  across project switches.
- The project index is a **line/keyword scanner**, storing
  `{name, kind, line}` plus an FNV hash (`crates/index/src/extract.rs:19-146`,
  `crates/index/src/store.rs:10-35`). Queries are prefix/substring scans capped
  at 200 (`crates/index/src/query.rs:10-53`). No types, scopes, imports, call
  graphs, or signatures.
- Symbols come from fixed tree-sitter capture queries like
  `(function_item name: (identifier) @function)`
  (`crates/semantic/src/treesitter_provider.rs:25-53`).
- `(semantic/register-provider lang type)` only selects built-in `"lsp"` or
  `"treesitter"` providers (`crates/scripting/src/semantic_api.rs:151-164`).
  There is **no plugin hook for custom symbol extraction, reference
  resolution, or diagnostics**. This is the single most architectural
  limitation: a third party cannot add real language intelligence without
  patching Rust.
- Rename applies via LSP, but staged edits are applied later with **no
  revision revalidation** (`crates/kernel/src/runtime/handlers/lsp.rs:371-385`,
  `crates/kernel/src/semantic/edit_apply.rs:86-135,150-189`), and
  `apply_workspace_edit` touches only already-open buffers — multi-file rename
  silently misses unopened files and ignores create/delete ops
  (`edit_apply.rs:120-134`).
- Diagnostics with no `version` are accepted (`lsp.rs:111-119`), and multiple
  servers can clobber one path with no provenance or precedence
  (`lsp.rs:126-137`).
- No safe delete, no extract method, no change signature, no intention
  framework (absent across `builtins/**/*.janet` and kernel commands).

Bright spot: the Janet `jlsp` has an error-recovering CST, lexical scopes,
resolved hover/definition/references, and local unused/undefined diagnostics
(`plugins/janet/jlsp/reader.janet:1-6`, `scope.janet:1-15`,
`features.janet:60-101`, `diagnostics.janet:26-62`). It proves the team can
build real semantics — and built it as a separate LSP server rather than a
reusable in-editor model. That is exactly the architectural mistake.

### 4.2 Parsing and indexing — better than advertised, still shallow

Tree-sitter loading is genuinely dynamic and ABI-validated
(`crates/semantic/src/ts_registry.rs:269-324`). Incremental parsing exists
(`Tree::edit` + `parse_with_options`, `:190-257`). Scheduling is coalesced per
buffer, incremental when exactly one cached txn exists, with an 8-entry bounded
handoff and revision gate (`crates/kernel/src/semantic/ts_schedule.rs:21-24,
90-141,148-169`). This is real engineering that directly fixes the old
"highlight the whole document per keystroke" failure.

But: no parse cancellation (stale parses are dropped, not aborted); coalescing
is not debouncing (no timer); and the index is still keyword-level. A good
syntax highlighter with a name list, not a code intelligence index.

### 4.3 Project model — a root path and a file list

`Project` has `modules` and `dependencies` fields
(`crates/kernel/src/project/mod.rs:118-119`) with **no production writer** —
tests assert they are empty by construction
(`src/tests/project_model_tests.rs:9-15`). `ProjectMember`/`Workspace` are
name+root pairs parsed from Cargo/npm/pnpm by line-oriented Janet
(`builtins/project.janet:116-172`). `detect_language` is first-marker-match
(`crates/project/src/detect.rs:9-25`). Target discovery handles `package.json`,
`Makefile`, `justfile`, `Cargo.toml [[bin]]`, docker-compose; Maven/Gradle/CMake
are detected but get no module parsing (`crates/project/src/targets.rs:31-40,
54-220,222-334`).

Fundamental correctness bug: **branch switch on the same root keeps the cached
index**. The path hash excludes VCS/branch, `open_project` no-ops for the same
root, and staleness uses only size + second-resolution mtime
(`crates/index/src/store.rs:25-36`, `crates/kernel/src/index/mod.rs:203-215,
316-321`). Same-size/same-second changes survive as stale symbols. A wrong
project model destroys trust faster than a missing one.

FS change handling is not batch-safe: every watcher event is canonicalized and
queued unbounded (`crates/kernel/src/storage/watcher.rs:38-92`), and each event
calls `buffer_at_path`, canonicalizing every open buffer
(`crates/kernel/src/storage/reload.rs:87-99`), all drained on the foreground
each frame (`slint-shell/src/lib.rs:472-473`). A 50k-file branch switch is an
O(events × open buffers) stall with unbounded queue growth.

Persistence is versionless JSON with non-atomic writes
(`crates/kernel/src/storage/workspace.rs:204-228`), corrupt sessions silently
return `None` (`crates/session/src/lib.rs:35-74`), and crash recovery skips
files >4 MiB and restores them as read-only buffers with no path/cursor
(`crates/crash_recovery/src/lib.rs:21-27,63-92`). No schema version, no
migrations, no durability story.

### 4.4 Concurrency — good single-owner discipline, broken scheduling

- The event channel is `mpsc::unbounded_channel`
  (`crates/kernel/src/runtime/mod.rs:323-327`, `boot.rs:56`). **No
  backpressure.**
- `editor/fs-read`, `editor/fs-write`, and `load_file` call `Pool::block_on()`
  **synchronously from the UI thread**
  (`crates/scripting/src/editor_io_api.rs:35,62`,
  `crates/scripting/src/lib.rs:570`). A saturated blocking pool stalls typing
  indefinitely — a hard violation of the single-owner design's purpose.
- Task cancellation contends on a mutex held across `child.wait()`
  (`crates/kernel/src/task/scheduler.rs:253-259`); `TaskScheduler::cancel()`
  locks that same mutex on the foreground (`:311-318`). Cancelling a runaway
  build can freeze the UI until the child exits.
- Every command locks **all buffers** to close undo sessions
  (`crates/kernel/src/command/mod.rs:180-185,205-218`);
  `publish_buffer_changes` locks all buffers every frame
  (`views.rs:153-196`).
- `bgpool::Pool` is priority lanes + coalescing tickets
  (`crates/bgpool/src/lib.rs:43-129`), not a scheduler: no timers, no work
  stealing, no preemption, no running-job cancellation. Most call sites bypass
  lanes via raw `spawn_blocking`.
- Tool/task diagnostics have **no generation guard** — late completions from
  cancelled/redefined tasks overwrite quickfix and every open buffer's
  diagnostics (`crates/kernel/src/runtime/handlers/task.rs:196-225`,
  `crates/kernel/src/task/mod.rs:93-144`).
- Panics in `spawn_blocking` are swallowed; no `WorkFailed` event; tracked
  items stay `Running` forever and are never removed
  (`crates/scheduler/src/lib.rs:153-158,190-199,306-318`).
- The nested-fiber constraint is a known, documented limitation
  (`AGENTS.md`, `crates/scripting/src/event_api.rs:50-70`). Event handlers
  cannot safely invoke other Janet commands — a permanent tax on userland
  composition.

Where staleness guards exist, they are solid: LSP responses check exact
revision (`runtime/handlers/lsp.rs:15-23,168-182,262-282`), diagnostics drop
older publishes (`:102-119`), index arrivals check generation + `walk_id`
(`handlers/index.rs:43-116`), saves mark only the exact revision clean
(`handlers/fs.rs:103-118,185-194`). The team understands the problem; it is
not applied consistently.

### 4.5 Rendering and UI — a terminal renderer wearing a GUI shell

`Surface` is a fixed grid of `Cell { ch: char, style: Style }`
(`crates/surface/src/lib.rs:36-56`). `set_text` enumerates `text.chars()` into
one cell per char (`:105-109`). The `gpu` crate explicitly contains "no wgpu
types" (`crates/gpu/src/lib.rs:1-4`) and is CPU-side atlas/instance builders.
The shipped frontend rasterizes the grid to a fresh `Vec<u8>` RGBA buffer with
per-pixel atlas sampling (`crates/slint-shell/src/pane/blit.rs:15-171`) and
uploads it as `slint::Image` (`sync/render.rs:198-205`). Slint's wgpu/Skia
features are enabled but not used for editor text.

Consequences no amount of feature work fixes at the margins: **no proportional
fonts, no ligatures, no variable line height, no arbitrary inline widgets, no
true selection rendering, no CJK/emoji beyond cell-fitting, no BIDI/IME
composition in the core.** The capability matrix's "Unicode/graphemes 4/5"
(`docs/audit/capability-matrix.md:18`) refers to layout utilities
(`crates/text/src/text_layout.rs`), not to what the renderer can draw.

Additional UI defects:

- `refresh()` runs inside the Slint input callback
  (`actions/editor.rs:92-95`); the timer skips work when `RefCell` is borrowed
  (`slint-shell/src/lib.rs:436-438`), but input uses bare `borrow_mut()` — any
  re-entrant callback during refresh panics.
- UI-thread blockers: `rfd::FileDialog::pick_folder()`
  (`actions/mod.rs:71-76`), macOS `defaults read` at boot
  (`app_state.rs:263-274`), synchronous settings writes (`settings.rs:63-73`).
- Poisoned buffer locks are silently recovered with `into_inner()` everywhere,
  hiding corruption.
- Keymap rebinding mutates live keymaps but never persists them
  (`settings.rs:152-167` vs `:63-73`).
- Accessibility is nominal: one `TextInput` labeled "Code Editor"; screen
  readers receive no buffer text (`editor-view.slint:388-398`). Self-score 0.5/5
  (`capability-matrix.md:36`) is honest.
- High-DPI is genuinely handled, but atlas rebuild is a synchronous
  UI-callback stall (`sync/mod.rs:114-158`).

### 4.6 Plugins — an honor system with a loaded gun

There is no stable, versioned plugin ABI. `init_vm` registers ~72 C-function
modules into one global Janet environment
(`crates/scripting/src/loader.rs:115-198`); 402 C functions total. One VM, one
process, one thread-local raw `*mut Editor` whose own comment admits aliasing
UB "in practice" (`crates/scripting/src/lib.rs:15-38`).

Capabilities are four self-declared strings
(`crates/extension/src/lib.rs:14-23`), declared by the caller
(`extension_api.rs:98-145`, `plugin_api.rs:55-58`), with `Core` bypassing all
checks (`extension_api.rs:73-82`). There are 74 enforcement sites — more than
first expected — covering fs, net, process, task, buffer, option, command,
containers. **But the dangerous APIs are ungated**: zero `check_capability`
calls exist in `crates/scripting/src/eval_api.rs` and
`crates/scripting/src/editor_io_api.rs`. `editor/eval` (arbitrary Janet in the
live VM), `editor/shell`, `editor/fs-write`, `editor/fs-read`,
`editor/load-file`, and `editor/run-command` are all callable with no capability
context at all (`:12-28`, `:24-143`). A plugin can declare zero capabilities
and still execute shell commands or rewrite the editor's own source.

No sandbox, no handler timeout, no execution budget — an infinite loop in a
plugin handler hangs the editor. Manifests are self-authored; `:lsp`/`:install`
checks are author-satisfiable keywords (`builtins/plugin_manifest.janet:76-87`).
No signatures, no runtime user consent, no revocation on unload. Reload is
non-atomic unload→re-eval and retained state is never undone
(`builtins/plugin_verbs.janet:3-43`, `plugin_api.rs:231-320`).

The *ordinary* plugin experience is surprisingly good: a directory with
`manifest.janet` + `main.janet` delivers file associations, major modes,
snippets, LSP policy, formatters, toolchains, and templates with zero Rust
changes. "50+ languages" is numerically true (51 grammar roots), but depth
varies from a full Rust bundle with `.dylib` grammar to a 12-line YAML manifest
and keyword fallback (`plugins/ini/main.janet:5-26`).

There is **no extension point for custom tool windows, sidebars, inspectors,
intentions, refactorings, or project model contributions**. That is the
JetBrains plugin moat, and Magma has no door into it.

### 4.7 Build, VCS, terminal, debugger, search, agent

- **VCS** is broader than the prior review credited: four real CLI backends —
  Git, Hg, Svn, Jj (`crates/vcs/src/backends/{git,hg,svn,jj}.rs`) — plus a
  shell-template backend for user-registered ones
  (`crates/vcs/src/lib.rs:13-67,88-101`, `kernel/src/vc/mod.rs:24-31`). Git
  parses `status --porcelain -z` including conflicts and implements log/diff/
  blame/stash/push/pull (`git.rs:8-199`). Hunk and blame commands are wired
  (`vc_actions.rs`, `vc_hunks.rs`, `vc_diff.rs`, `vc_blame.rs`). It remains
  process-and-parser based: no libgit2/object model, no merge engine, no
  conflict-resolution toolchain, no auth UX; correctness depends on CLI
  presence, locale, and output format.
- **Terminal** is the strongest subsystem: genuine VT with alt-screen swap,
  bounded scrollback, scroll regions, OSC title handling, PTY with
  reader/waiter threads and process-group kill
  (`crates/vt/src/screen.rs:4-8,199-320`, `crates/kernel/src/terminal/mod.rs:71-132`).
  Honest "no reflow" limitation (`screen.rs:320`). No terminal find, OSC8
  hyperlinks, shell-integration markers, or session persistence.
- **Debugger**: real stdio DAP client with read/write threads, initialize
  ordering, request/seq correlation (`crates/kernel/src/debug/dap_client.rs:1-289`),
  anchored breakpoints, frames/scopes/variables/watches
  (`crates/kernel/src/debug/mod.rs:21-381`, `runtime_dap.rs:4-160`,
  `debug_cmds.rs:11-120`). Conditional breakpoints are real: conditions are
  built into `setBreakpoints` args and sent to the adapter
  (`debug/mod.rs:161-174,220-227,232-241`). There are **no logpoints or hit
  conditions** — `logMessage`/`hitCondition` appear nowhere in `crates/`.
  Thin multi-thread UX and no proof of full exception-breakpoint, memory,
  disassembly, or attach workflows beyond protocol fields.
- **Build/tasks**: real scheduler with dependencies, cooperative cancellation,
  streaming, and two concurrent pipe drainers that avoid the classic 64 KiB
  stderr deadlock (`crates/kernel/src/task/scheduler.rs:128-140,175-259`,
  regression `src/tests/task_system_tests.rs:227-272`). Dependency model is a
  shallow `build_before_run` chain, not a DAG with caching/reuse. Compiler
  output → diagnostics is pattern-based
  (`crates/tool_diag/src/lib.rs:5-13,98-103`); the `command` argument is
  literally ignored — every pattern runs (`:99-102`).
- **Search** is better than the self-audit claims. `docs/audit/capability-matrix.md:11`
  says "substring only"; the code has a literal chunk-scan fast path, a regex
  mode, and smart case (`crates/kernel/src/command/builtin/search_query.rs:1-35`).
  The real limitation: regex mode materializes the buffer tail per call
  (`:43-56`) and the find-bar compiles a regex and calls `find_all(&buf, 0,
  10_000)` under a buffer lock (`command/builtin/search.rs:258-270`). Project
  text search is effectively an async scan over files, not an indexed engine
  (`crates/kernel/src/project/search.rs`). Two separate worlds: editor search
  and agent filesystem tools (`crates/kernel/src/agent/search_tools.rs`), with
  no shared indexed symbol service.
- **Agent** is a large platform with weak consumers: providers, MCP, ACP,
  policy, persistence, checkpoints, worktrees, subagents
  (`crates/agent/src/{providers,mcp,acp,policy,persist}.rs`,
  `crates/kernel/src/agent/*`, `builtins/agent.janet:1-91`). A grep of
  `crates/kernel/src` for `McpClient`, `mcp__`, `load_mcp_configs`,
  `AcpClient`, `session/new`, `session/prompt` returns **zero matches**. MCP/ACP
  protocol clients exist in a crate but are not wired into kernel runtime or
  commands. Agent search uses filesystem grep/find, not the editor index. This
  is *agent beside the IDE*, not *agent inside an IDE platform*.

### 4.8 Security

Server mode is **better than the self-assessment claims**.
`docs/audit/capability-matrix.md:37` says "unauthenticated eval = local RCE" —
stale. Every op requires a random-per-run bearer token (or
`MAGMA_SERVER_TOKEN`) printed once to stderr, with a mandatory first-line
`auth <token>` handshake (`crates/kernel/src/server/mod.rs:73-86,313-320`). The
old peer-broadcast "collaboration" layer was correctly deleted as
corrupt-by-design (`:6-8`).

The real security hole is plugins: ungated `editor/eval` + `editor/shell` mean
the capability system cannot contain a malicious or compromised plugin.

### 4.9 CI

Real: Linux + macOS run the full Janet suite, Windows compiles all targets,
grammar libraries built per commit (`.github/workflows/ci.yml:36-39,56-59,74`).

---

## 5. Performance claim separation

| Claim | What is actually measured | Verdict |
|---|---|---|
| "typing p99 ≤ 5ms flat" | `benches/perf_gates.rs:138-156,224-242`: key→render in a **headless kernel** at 10KB/100KB/1MB, no Slint, no LSP, no plugins, no diagnostics | True for the harness; not a product latency number. |
| "render O(visible)" | `docs/audit/benchmark.md:13-19`: synthetic frames over 1k/10k/100k lines | True for frame cost only; ignores annotation transform, minimap, synchronous callback. |
| "flat 100KB–10MB" | `benches/perf_gates.rs:218-223` cites isolated editor_workloads; gate file stops at 1MB | Extrapolation, not a measurement at 10MB. |
| "startup 1MB < 50ms" | `bench_startup`: editor + builtins + first frame in-process, 10 runs (`perf_gates.rs:110-133,224`) | Not GUI launch. `magma --version` is 18-22 ms warm — proves CLI parsing is cheap only. |
| GUI startup / TTI | **Explicitly unmeasured** — "startup path is fully synchronous today (Janet init of 50 files + project reopen before first frame)" (`docs/audit/benchmark.md:39-44`) | The doc is honest. Stop quoting other numbers as if they cover this. |
| JetBrains comparison | "no comparative claims are made" (`benchmark.md:6-9,50-56`) | Correct. Anyone claiming a speed advantage has no data. |

The bench file itself warns of ~120 ms p99 outliers under load
(`perf_gates.rs:222-223`). A JetBrains-class product is judged on
**time-to-interactive and p99 under a real project with real servers**; Magma
has zero measurements there.

---

## 6. Parity matrix (this report's scores, not the project's)

Scale: 0 absent · 1 stub · 2 functional-but-deficient · 3 competent ·
4 professional · 5 excellent. Where a score differs from
`docs/audit/capability-matrix.md`, the reason is stated.

| Area | Claimed | This report | Why |
|---|---|---|---|
| Text buffer / rope / txn / undo | 4 | **4** | Real, tested, bounded, revisioned. Genuinely strong. |
| Cursor / multi-cursor | 3.5 | **2.5** | Byte-offset cursors, minimal selection model, no grapheme-cluster editing semantics. |
| Buffer search | 2.5 | **2.5** | Corrected: regex + smart case exist (`search_query.rs:1-35`); regex materializes buffer tail, find-bar scans 10k under lock. |
| Project search | 3 | **3** | `rg`-backed, generation-gated. Fine. |
| Syntax highlighting | 3 | **3.5** | Incremental tree-sitter with revision gating is better than claimed. |
| Rendering | 3.5 | **1.5** | Fixed char grid, CPU blit, no ligatures/proportional/BIDI. Terminal-grade. |
| Unicode / IME / accessibility | 4 / 0 / 0.5 | **1 / 0 / 0.5** | Layout utilities ≠ rendering support. No preedit. No SR semantics. |
| LSP client core | 4 | **3.5** | Real correlation, cancel, revision gates; no-version diagnostics accepted, multi-server clobber. |
| LSP UX / code actions / hover | 2 | **1.5** | Hover and actions stabilize to log messages (`builtins/plugins/lsp.janet:75-82`). |
| Semantic model | — | **1** | Name map + keyword index. No types/scopes/resolution. No plugin hook. |
| Refactoring | 1.5 | **1** | Rename only, LSP-only, no revision revalidation, misses unopened files. |
| Project model / index | 4 | **2** | Root + file list; vestigial fields; stale on branch switch; no build graph. |
| Session / persistence | 3 | **2** | Versionless, non-atomic, silent corruption recovery. |
| File watching / reload | 3.5 | **2** | Correct guards, but unbounded queue + O(events×buffers) branch-switch stall. |
| VCS | 2.5 | **2.5** | Corrected: four real CLI backends + hunk/blame wiring; still no object model or merge engine. |
| Terminal | 4.5 | **4.5** | Deserved. Real VT + PTY. |
| Tasks / build | 3 | **2.5** | Solid scheduler, brittle output parsing, no build model. |
| Debugger | 3.5 | **3** | Corrected: conditions are sent via `setBreakpoints`; no logpoints/hit conditions, thin UX. |
| Plugin system | 2 | **1.5** | Good first-party UX; no ABI, no sandbox, no UI extension points. |
| Agent integration | — | **1** | Large platform, zero MCP/ACP kernel wiring, no shared index. |
| Concurrency / failure handling | — | **2** | Single-owner is right; block_on-from-UI, unbounded channel, swallowed panics, no watchdog. |
| Security | 2.5 | **2** | Server auth fixed; plugin isolation is fiction. |
| Startup / memory honesty | — | **2** | Narrow harness; gaps admitted but not closed. |

**Overall:** the self-assessment's "kernel 4/5, IDE integration 2/5" is roughly
fair for the kernel and generous above the buffer. My read: text/terminal 4,
editor 2.5, language intelligence 1, IDE integration 1.5, ecosystem 1.

---

## 7. The kill list — ten things that will stop JetBrains-class parity

| # | Problem | Where | Why fatal | Fix difficulty |
|---|---|---|---|---|
| 1 | **No real semantic model or plugin hook for one** | `semantic/src/engine.rs:16-25`, `semantic_api.rs:151-164` | An IDE is a semantic engine with a UI. Types/scopes/resolution cannot be added from Janet. Every language requires a core Rust patch. | **Rewrite semantic layer** |
| 2 | **Fixed `char` cell grid + CPU blit** | `surface/src/lib.rs:36-56`, `pane/blit.rs:58-171` | Caps rendering at terminal fidelity forever: no ligatures, proportional text, inline widgets, real selection. | **Rewrite renderer + every view writing to Surface** |
| 3 | **Ungated `editor/eval` and `editor/shell`** | `eval_api.rs:12-28`, `editor_io_api.rs:24-143` | No third-party ecosystem and no enterprise install base with zero-consent script→shell. | Hard: process isolation + versioned ABI + consent UX |
| 4 | **Synchronous `refresh()` in the input callback** | `slint-shell/src/actions/editor.rs:92-95` | Bounded latency impossible; every key pays full layout+blit+projection. | Medium-hard: separate frame scheduler, incremental model projection |
| 5 | **`block_on` from UI thread + unbounded channels** | `editor_io_api.rs:35,62`, `lib.rs:570`, `runtime/mod.rs:327` | Breaks single-owner invariant; slow FS/pool freezes typing; no backpressure. | Medium: async I/O boundary, bounded channels, cancellation |
| 6 | **Branch-switch index staleness** | `index/src/store.rs:25-36`, `kernel/src/index/mod.rs:203-215,316-321` | Wrong symbols after checkout destroy trust faster than missing symbols. | Medium: VCS-aware identity, real invalidation |
| 7 | **Whole-layer annotation transform per keystroke** | `text/src/view.rs:185-204` | Editor-scale failure: 100 MB files degrade with total annotations. | Hard: region-indexed derived state |
| 8 | **Versionless persistence, no migrations** | `storage/workspace.rs:204-228`, `session/src/lib.rs:35-74` | Every schema change risks user data; no upgrade path. | Medium: versioned schema + migrations + atomic writes |
| 9 | **No UI extension points for plugins** | No tool-window/sidebar/inspection API in `scripting/src` | JetBrains' ecosystem advantage is unreachable. | Hard: new shell abstractions |
| 10 | **Unwired agent platform + no GUI performance measurement** | zero MCP/ACP kernel wiring; `docs/audit/benchmark.md:39-56` | Building a platform nobody can extend through the IDE, and no number to defend on the dimension competitors are judged by. | Medium (harness) plus unknown engineering |

Honorable mention: 1,078-line test files and 1,076-line `agent/loop.rs` violate
the repo's own ~400-line gate (`AGENTS.md`); the gate is written but not
enforced.

---

## 8. What is genuinely good

- The **Rust/Janet split** is coherent and mostly respected across 149k lines.
- The **transaction/revision/anchor core** is real engineering
  (`transaction.rs`, `document.rs`, `undo.rs`, `view.rs`) with tests in
  `src/tests/transaction_core_tests.rs`.
- **Single-owner editor** with a clean headless proxy and the courage to delete
  fake collaboration (`server/mod.rs:1-8`).
- **Incremental tree-sitter** with revision-gated handoff
  (`ts_schedule.rs`, `builtins/treesitter.janet:166-182`).
- **Staleness discipline** wherever applied: LSP `$/cancelRequest`, exact
  revision equality, generation-guarded index/session/search, exact-revision
  save clean.
- **Terminal** is production-grade VT/PTY work.
- **Server bearer-token auth** was fixed but not documented as fixed.
- **CI is real**: Linux + macOS Janet suites, Windows all-targets, grammars per
  commit.
- **Janet `jlsp`** proves the team can build genuine language semantics.

## 9. False advantages

- **"50+ tree-sitter grammars"** — numerically true, mostly thin manifests.
- **"Multi-LSP"** — real transport; hover/actions stabilize to log messages.
- **"Capability-gated extensions"** — self-declared strings with ungated
  eval/shell is an honor system, not a sandbox.
- **"GPU path"** — the crate is named `gpu` and contains no wgpu types.
- **"Flat scaling benchmark"** — narrow measurement, not product latency.
- **"Persistent project index"** — keyword scanner with a JSONL file.
- **"Plugin ecosystem"** — 61 first-party directories is a bundle, not an
  ecosystem.
- **"Refactoring via LSP rename"** — no revision revalidation, misses unopened
  files, ignores create/delete.
- **"Native JetBrains alternative"** — closer to a capable terminal editor
  with GUI chrome than to IntelliJ.

---

## 10. Distance scores

0 = nowhere near, 1 = parity.

| Dimension | Score | Note |
|---|---|---|
| Text editing core | **0.85** | Genuinely close; a rewrite would be a loss. |
| Editor experience (palette, splits, terminal, search) | **0.55** | Broad surface, shallow polish, synchronous callback. |
| Rendering fidelity | **0.20** | Terminal-grade ceiling. |
| Language intelligence | **0.15** | LSP client + keyword list; no semantic core. |
| Refactoring / intentions | **0.10** | Rename only, with correctness holes. |
| Project / build model | **0.20** | File list; no build graph; stale on branch switch. |
| Plugin ecosystem | **0.12** | Good first-party UX, no third-party safety or ABI. |
| Startup / responsiveness under load | **0.15** | Unmeasured; synchronous 50-file init; block_on from UI. |
| IDE integration (VCS/debug/build/agent) | **0.35** | Real primitives, thin models, weak wiring. |
| **Overall** | **≈0.30** | A very good editor kernel with an IDE-shaped shell. |

---

## 11. Rewrite verdict

**Partial rewrite.**

Not "start over" — the rope/transaction/undo core, terminal, LSP transport,
command/keymap/Janet userland, and single-owner boot are 149k lines of tested
work. Throwing them away is vandalism.

Not "continue" or "continue, but restructure" — the two things that define an
IDE (a semantic model and a rendering model that can display it) are not
reorganizable. They do not exist. Restructuring files cannot create types,
scopes, intentions, inline widgets, or proportional text.

**Rewrite four subsystems; keep everything else:**

1. **Renderer** — replace `Surface`/`blit` with a layout-and-glyph-run pipeline
   (variable metrics, ligatures, inline widgets, real selection), and move
   `refresh()` off the input callback onto a bounded frame scheduler.
2. **Semantic core** — build a real, language-pluggable resolution/index model
   with an extension point third parties can implement (not just
   `"lsp" | "treesitter"`), and make rename/workspace-edit revision-safe.
3. **Plugin runtime** — versioned ABI, process isolation for untrusted code,
   gate/remove `editor/eval`/`editor/shell`, handler timeouts, tool-window and
   inspection extension points.
4. **Project & concurrency plumbing** — VCS-aware project identity with real
   invalidation, versioned persistence with migrations, bounded channels, no
   `block_on` from the UI thread, bounded event drain with cancellation.

Even then, "credible JetBrains alternative" is not guaranteed. JetBrains' moat
is thousands of person-years of per-language semantics. Magma can be credible
in narrow domains (Janet, Rust, SQL tooling) where its scripting model is an
advantage. Broad parity is a funding question, not an architecture question.

---

## Correction log

This report supersedes `docs/brutal-review-2026-11.md` and parts of
`docs/audit/capability-matrix.md`. Claims found stale by direct source reading:

| Prior claim | Reality | Evidence |
|---|---|---|
| "No catch_unwind anywhere" | Panic boundaries exist | `scripting/src/lib.rs:238`, `event_api.rs:39` |
| "No LSP references" | References land in quickfix via kernel | `lsp_api.rs:349-367`, `runtime/handlers/lsp.rs:454-504` |
| "512-file index bug" | 512 is an incremental batch size | `kernel/src/project/walk.rs:20,78-98` |
| "Gateway not yet the live path" | `Document::commit` is the mutation path | `text/src/document.rs:106-173` |
| "No incremental parsing" | Scheduled incremental tree-sitter exists | `ts_schedule.rs:74-169` |
| "Unauthenticated eval = local RCE" | Bearer token handshake required | `server/mod.rs:73-86,313-320` |
| "Buffer search: substring only" | Regex mode + smart case exist | `search_query.rs:1-35` |
| "VCS = shell-template backend" | Four real CLI backends + template | `vcs/src/backends/{git,hg,svn,jj}.rs` |
| "No breakpoint conditions" | Conditions are sent in `setBreakpoints` | `kernel/src/debug/mod.rs:161-174,220-227` |
| "GPU path" | No wgpu types; CPU atlas + instance builders | `gpu/src/lib.rs:1-4` |

Methodological lesson: the project's own audit document was wrong in both
directions. Treat every score in it as unverified — including the ones that
flatter and the ones that apologize.

---

## Final Verdict

### What You Actually Have

A genuinely capable, well-tested **editor kernel**: a rope-and-transaction text
engine with revisioned, anchored, undoable edits; a real VT/PTY terminal; a
correct LSP protocol client with cancellation and staleness guards; incremental
tree-sitter highlighting; a coherent Rust/Janet split; a single-owner
concurrency model; 2,570 tests and real cross-platform CI. On top sits a Slint
shell rendering a fixed character grid to a CPU framebuffer — a terminal
renderer with GUI chrome — plus a name-and-keyword "semantic" layer, a
root-and-file-list "project" model, CLI-backed VCS, and a plugin system whose
capabilities are voluntary and whose eval/shell doors are open.

### What You Think You Have

A modern native IDE: "50+ grammars," "multi-LSP," "capability-gated extensions,"
"GPU glyph path," "persistent project index," "flat-scaling renderer," "kernel
4/5." The capability matrix grades an editor kernel and calls it an IDE. The
benchmark measures in-process frame cost at ≤1 MB and the surrounding
conversation treats it as product latency. The `gpu` crate's name does more
work than its code. `Project.modules` is a museum exhibit of an unbuilt model.

### What You Are Underestimating

That an IDE *is* its semantic model, and it cannot be assembled from LSP
responses and capture queries. That a char-cell grid permanently caps what the
UI can express. That a synchronous `refresh()` inside the input callback makes
bounded latency impossible. That an unbounded channel converts slow consumers
into memory growth. That a branch switch keeping stale symbols destroys trust
faster than a missing feature. That 100 MB files are where annotation rebuild
and minimap loops die, and there is no benchmark there. That plugins can call
`editor/eval` with no capability. That the nested-fiber limitation is a
permanent ceiling on userland composition.

### What Will Kill This Project

Not lack of features — they keep arriving. It will die from the **credibility
gap**: claiming IDE intelligence while delivering a keyword index; users on a
real multi-language project feel the difference in ten minutes. Then the
**extension ceiling**: nobody can add deep language support or a custom tool
window without a core patch, so no ecosystem forms. Then specific reproducible
failures: stale symbols after branch switch, multi-file rename that silently
misses unopened files, a UI that freezes when cancelling a build or opening a
slow drive, and 50k watcher events after checkout. Finally **unmeasured
startup**: a fully synchronous 50-file Janet init before first frame, in a
category judged on time-to-interactive with no number to defend.

### What Is Surprisingly Strong

The transaction/revision/anchor core — genuinely excellent and worth
preserving. Single-owner editor architecture with a clean headless proxy and
the judgment to delete fake collaboration. The terminal. Incremental
tree-sitter with revision-gated handoff. Staleness guards wherever applied.
Server auth, fixed but undocumented. Cross-platform CI with real Janet tests.
The Janet `jlsp`, proving semantics can be built when LSP stops being treated
as the whole answer.

### The Three Things I Would Fix First

1. **Rewrite the semantic core into a pluggable resolution model with a real
   extension point**, and make rename/workspace-edit revision-safe. Without
   this nothing else matters.
2. **Move `refresh()` off the input callback and replace the `char`-cell
   `Surface` with a glyph-run layout pipeline.** Do both in one project; doing
   one alone wastes the other.
3. **Close the plugin security hole and add UI extension points**: gate or
   remove ungated `editor/eval`/`editor/shell`/`fs-write`, introduce a versioned
   manifest with explicit consent, process-isolate untrusted handlers with
   timeouts, expose tool-window/inspection/intention extension points.

### What I Would Stop Building Immediately

- More language plugins with 12-line manifests that inflate "50+".
- More `gpu` instance builders no shipped renderer consumes.
- More LSP verbs while hover and code actions still log to a message area.
- More first-party tool windows before a third party can add one.
- More LSP-based refactoring while apply ignores unopened files and skips
  invalid ranges.
- More headless perf numbers presented as product latency.
- More agent platform (MCP/ACP/checkpoints) while the kernel has zero MCP/ACP
  wiring and agent search bypasses the editor's own index.

### What Must Exist Before Calling This an IDE

- A semantic model with types/scopes/resolution per language, extensible from
  plugins; not a name map and a keyword scanner.
- Real find-usages, safe delete, and at least extract-method/inline
  refactoring, all revision-safe and multi-file correct.
- A renderer with proportional text, ligatures, real selection, and inline
  widgets, driven by a bounded frame scheduler independent of input.
- VCS with a native repository model: hunk staging, merge/conflict resolution,
  branches UI.
- A versioned, durable project model with real build-system awareness and
  correct invalidation on VCS changes.
- A sandboxed, versioned plugin ABI with tool-window/inspection/intention
  extension points.
- Measured GUI cold/warm startup, time-to-interactive, and p99 under load on a
  real project — with honest JetBrains comparisons or none.
- Versioned persistence with migrations, bounded channels with backpressure,
  no `block_on` from the UI thread, and cancellation that actually cancels.
- Accessibility exposing buffer text to screen readers, and core IME preedit
  and grapheme-cluster editing.

### Final Verdict

Magma is a serious, well-engineered **editor kernel** with an IDE-shaped shell,
not an IDE. The text engine, terminal, LSP client, and Rust/Janet split are
worth keeping and are better than the project's own documentation credits them
for. The semantic model, renderer, plugin runtime, and project model are not
fixable by adding features — they are the wrong designs and account for most of
the gap to JetBrains parity. Distance to a credible native JetBrains-class
alternative is roughly **30%**, most of it in the parts a rewrite should
preserve.

**Choice: Partial rewrite.** Keep the buffer core, terminal, LSP transport,
userland, and single-owner boot. Rewrite the renderer, semantic core, plugin
runtime, and project/concurrency plumbing. Then measure GUI startup and p99
under load before making any claim you cannot defend. Until that work is done,
call it what it is — an excellent extensible code editor — and stop calling it
an IDE.
