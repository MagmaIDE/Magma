# Icon pack logic — install, overrides, restore.  The bundled mapping lives
# in builtins/icons_default.janet (loaded first, defines `default-pack`).
# Rust only stores the pack and draws it.  Icons are named assets from the
# registry (`file/…` original marks, `tech/…` technology marks); glyph
# codepoints remain valid for custom packs and external VS Code themes.
# See `docs/api/janet-api.md` (icons/).

(var active-spec default-pack)
(var overrides @{})

# Override keys normalize to extension slots: leading dot dropped,
# lowercased — so ".rs", "rs", and ".RS" all target one override.
(defn- norm-key [key]
  (def kl (string/ascii-lower (string key)))
  (if (string/has-prefix? "." kl) (string/slice kl 1) kl))

(defn- install [spec]
  (set active-spec spec)
  (def merged (table/clone spec))
  (def files (table/clone (or (get spec :files) {})))
  (loop [[k v] :pairs overrides]
    # :none marks a cleared override — skipped, so the base value survives.
    (when (not (= v :none))
      (put files k v)))
  (put merged :files files)
  (icons/set-pack "default" merged))

(defn icons/use-default
  "Restore the built-in default icon pack, dropping every override."
  []
  (set overrides @{})
  (install default-pack)
  # Keep the persisted option consistent or the option follower reloads
  # the previous pack on the next frame.
  (option/set "icon-pack" "default"))

(defn icons/override
  "Override the icon for a file extension — \"rs\", \".rs\", \"spec.ts\" —
  with an asset name (\"tech/rust\"), an asset + color key
  [\"tech/rust\" \"icon-rust\"], a codepoint, a [codepoint [r g b]] tuple,
  or nil to drop the override and fall back to the pack default.  Exact
  file names go through `icons/set-pack` instead."
  [key glyph &opt rgb]
  (def spec
    (cond
      (nil? glyph) :none
      (indexed? glyph) glyph
      (or (string? glyph) (keyword? glyph)) glyph
      rgb [glyph rgb]
      glyph))
  (put overrides (norm-key key) spec)
  (install active-spec))

(install default-pack)
(command/define "icons-default" icons/use-default)
