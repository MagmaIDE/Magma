# Magma Icon System — Design Language, Inventory, and Migration

The IDE's icon system: an original visual language for interface icons, a
curated technology-mark collection for file icons, a theme-aware tinting
pipeline, and a central resolution/rendering path that replaces every
hardcoded glyph reference in the shell.

---

## 1. Design language

**Canvas.** Every icon is drawn on a 24×24 grid with a 3px safe margin — an
18×18 content box (coordinates 3..21). The 24px masters scale down to the
render sizes (14/16/18/20px) without redesign.

**Two families, one system.**

| Family | Style | Use |
|---|---|---|
| Interface (`assets/icons/ui/`) | 2px stroke, round caps/joins, no fill | toolbars, rails, docks, panels, dialogs |
| File marks (`assets/icons/file/`) | filled silhouettes with cutout detail | file explorer, tabs, breadcrumbs |

Technology logos (`assets/icons/tech/`) are single-color marks from
simple-icons, plus a few from other open icon sets for technologies
simple-icons lacks (see `assets/icons/ATTRIBUTION.md`); they slot into the
file-mark family unchanged. Every technology uses its `tech/` mark — the
`file/` family is only for generic kinds and formats.

**Stroke grammar.** 2px strokes land on integer coordinates (a stroke at x=5
covers 4..6). Diagonals are 45°. Corners use the rx=4 family; circles are
drawn optically oversized against squares (+0.5).

**Affordance rule.** Things the user triggers *now* (run, stop, breakpoint,
record dot, step-into target, the build hammer's head) are solid-filled; navigational and state icons
are stroked. No other filled shapes appear in the interface family.

**Cutout rule (file marks).** Interior detail (lines, letters, marks) is cut
*through* the silhouette via a luminance mask — never painted as a
semi-transparent color on top. The renderer recolors by replacing RGB and
keeping alpha, so only opacity differences survive; a cutout is an alpha-0
region and shows the background, which keeps detail legible under any theme
tint. Opacity layers (≤75%) are drawn only *outside* a silhouette (open-folder
flap, page fold corner).

**Color rule.** Interface icons and original file marks never contain
final colors — they are tinted with a semantic token at render time
(`icon-*` keys; themes may override any of them). Technology marks
(`tech/…`) are the one deliberate exception: each carries its official
brand hex baked into the asset (simple-icons publishes it) and renders
untinted via the `"brand"` color key, identical on dark and light themes —
with two documented caveats: marks whose official color is pure black
(Rust, Markdown, OpenJDK, GitHub, Angular, Bun, Next.js, Spring) keep the
theme's `icon-primary` tint so they stay visible, and the non-simple-icons
marks (Janet, Cargo, C#, F#, Objective-C, Mojo, Groovy, PowerShell, JSON,
YAML, TOML) are normalized to black and tinted with identity-hue keys
(`icon-<technology>`) that themes can override.

**Naming.** kebab-case, one concept per name (`source-control`, not `git-2`).
Compound concepts get their own mark instead of stacking decorations.

**Layout rule (Slint).** `MIcon` is a stretching wrapper with the raster
pinned to exactly its logical `size` (never the natural buffer size, which
is device-pixel-ratio-scaled) and centered inside whatever room the wrapper
received. Sites that must center inside a fixed parent box bind
`width/height: 100%` on the instance; absolutely-positioned sites set `x/y`
and keep the wrapper at its own size. This is what keeps icons aligned
against taller Text siblings in layouts and inside buttons.

## 2. Semantic color tokens

Icon colors resolve through `Editor::theme_color` with these keys (theme
plugins may override any of them; the values below are fallbacks applied when
a theme does not):

| Token | Fallback | Use |
|---|---|---|
| `icon-primary` | text-secondary | primary interface glyphs |
| `icon-secondary` | text-muted | secondary glyphs |
| `icon-muted` | text-faint | file marks (default), disabled |
| `icon-active` / `icon-accent` | accent | selected, running, highlighted |
| `icon-success` | success | passed, added, healthy |
| `icon-warning` | warning | warnings, dirty state |
| `icon-error` | danger | errors, failed |
| `icon-info` | accent-muted | informational |
| `icon-inverse` | surface | glyphs on accent fills |
| `icon-<technology>` | per-technology identity hue | language/brand file marks |

The shell projects the active palette into these keys on every theme change
(`apply_editor`), so a theme switch retints every icon immediately; no assets
change, no restart.

## 3. Architecture

```
assets/icons/{ui,file,tech}/*.svg     — 24×24 masters (no colors baked in)
assets/icons/tools/gen_icons.py       — regenerates ui+file and the Rust index
crates/icons (IconKind, IconPack)     — resolution: name/extension/dir → kind
crates/slint-shell/src/icons_assets.rs — generated include_str! registry
crates/slint-shell/src/icons.rs       — parse-once + render+cache + tint
crates/slint-shell/ui/ (MIcon)        — the only Slint-level icon component
builtins/icons.janet                  — default pack: file types → asset+tint
```

Flow: `IconKind::Asset { name, color }` → shell resolves the color key
against the theme → `icons::image_for(name, px, rgb)` returns a cached
tinted raster (parsed once, rendered once per name/size/color, DPR-aware).
Theme changes flow through the existing per-frame `sync_theme`; icon cache
keys include the resolved RGB, so retinting needs no invalidation.

`IconKind::Svg { path }` and VS Code theme packs remain supported for
compatibility; the bundled system no longer depends on them.

## 4. Inventory (audit result)

**Already central (IconPack-driven):** explorer file/folder icons
(`projection/tree.rs`), file-buffer tab icons (`kernel/render/tabs.rs`),
Janet overrides (`icons/override`), external VS Code packs.

**Was hardcoded, migrated to the registry:**

- Tool rail (project, commit, debugger, agent, database, build tools) —
  `tool-rail.slint`
- Tool bar (run, debug, stop, build, test, settings) — `tool-bar.slint`
- Bottom dock tabs + empty states + header actions — `bottom-dock.slint`
- Explorer chevron + toolbar (new file/folder, collapse, filter, refresh…) —
  `project-tree.slint`; explorer fallback icons + non-theme RGB —
  `projection/tree.rs`
- Tab strip close button; DB tool tab glyphs in `sync/tool_windows.rs`
- Debugger panel + rows (resume/pause/step/restart/stop, watch removal)
- Database panel + data view (object glyphs, toolbar, pagination)
- Commit panel, diff bar, find bar
- Agent conversation/composer/onboarding status glyphs, provider fallbacks,
  chevrons, close buttons
- Window chrome (minimize/restore/close), welcome recents, overlays
  (severity), settings view, notification close, new-project language glyphs
  (which duplicated the pack mapping), controls (checkbox check, combo
  arrow), build-tools panel
- `sync/tool_windows.rs` hardcoded DB tab glyphs and non-theme RGB

**Deliberately out of scope (editor pane, not shell):** gutter markers
(fold chevrons, breakpoint dots, git sign bars, run arrows) are drawn by the
kernel's glyph/shape atlas with configurable faces and procedural fallbacks
(`crates/gpu/src/shapes.rs`). They are editor-canvas markers, not chrome
icons; migrating them means rebuilding gutter cell rendering and is a
follow-up. Status-line echo symbols from Janet (`✓ ✗ →`) are text, not icons.

**Favicons:** none found anywhere in the codebase; provider brand SVGs
(`ui/assets/providers/`) are the only third-party brand assets and are
covered by ATTRIBUTION.

## 5. Migration plan (phases)

1. **Foundation** — `IconKind::Asset`, dir-name resolution, generated asset
   registry, resvg render+cache, `MIcon` component, icon color tokens.
2. **Default pack** — `builtins/icons.janet` rewritten: asset names + color
   keys + directory icons; `icons/set-pack` accepts assets and dir names.
3. **Shell migration** — every `.slint` glyph site becomes an `MIcon`;
   tree/tabs projections resolve assets; hardcoded RGB replaced by tokens.
4. **Validation** — icon gallery (every asset, both modes, real sizes),
   contact sheets, in-app screenshots on dark and light themes.
5. **Follow-ups (documented, not in this pass)** — gutter marker redesign;
   provider logo provenance normalization; echo-symbol cleanup in builtins.

## 6. Sizing scale

| Context | Size |
|---|---:|
| Dock/tab strip, compact toolbar | 14px |
| File explorer rows, editor tabs, standard toolbar | 16px |
| Tool rail, tool windows, navigation | 18px |
| Large actions, onboarding, empty states | 20–24px |

Rasterization is done at physical pixels (size × device scale factor), so
there is no blurry scaling on hidpi; each (icon, px, color) renders once and
caches.
