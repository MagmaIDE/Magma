# Capability guards for Janet core I/O, process, network, and eval primitives.
#
# Loaded immediately after C-function registration (in Core context).
# Each guarded symbol captures the original built-in inside a private closure
# and rebinds it in the root environment so untrusted extensions cannot bypass
# Magma's capability system.

(defn- install-guard [sym cap]
  (def env (curenv))
  (when-let [binding (get env sym)
             orig (get binding :value)]
    (def label (string sym))
    (put env sym
         @{:value (fn [& args]
                    (extension/require-capability cap label)
                    (orig ;args))})))

(each [sym cap]
  [['os/execute   :process-execution]
   ['os/spawn     :process-execution]
   ['os/shell     :process-execution]
   ['os/proc-kill :process-execution]
   ['slurp        :filesystem]
   ['spit         :filesystem]
   ['file/open    :filesystem]
   ['os/rm        :filesystem]
   ['os/mkdir     :filesystem]
   ['os/rmdir     :filesystem]
   ['os/rename    :filesystem]
   ['os/symlink   :filesystem]
   ['os/chmod     :filesystem]
   ['os/cd        :filesystem]
   ['os/dir       :filesystem]
   ['os/stat      :filesystem]
   ['net/connect  :network]
   ['net/listen   :network]
   ['eval-string  :editor-access]
   ['os/setenv    :editor-access]
   ['ffi/native   :editor-access]]
  (install-guard sym cap))

# Allow plugins to load sibling files strictly inside their own :magma/plugin-dir
# without Filesystem capability; require :filesystem for anything outside it.
(let [env (curenv)
      binding (get env 'dofile)
      orig (and binding (get binding :value))]
  (when orig
    (put env 'dofile
         @{:value (fn [path & rest]
                    (def pdir (dyn :magma/plugin-dir))
                    (def own-sibling
                      (and (string? pdir)
                           (string? path)
                           (> (length pdir) 0)
                           (string/has-prefix? (string pdir "/") path)
                           (not (string/find ".." path))))
                    (unless own-sibling
                      (extension/require-capability :filesystem "dofile"))
                    (orig path ;rest))})))
