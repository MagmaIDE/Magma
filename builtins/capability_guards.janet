# Capability guards for Janet core I/O, process, and eval primitives.
#
# Loaded immediately after C-function registration (in Core context).
# Each top-level `def` captures the original built-in inside a private
# closure and rebinds the symbol in the root environment so untrusted
# extensions cannot bypass Magma's capability system.

(def os/execute
  (let [orig os/execute]
    (fn [& args]
      (extension/require-capability :process-execution "os/execute")
      (orig ;args))))

(def os/spawn
  (let [orig os/spawn]
    (fn [& args]
      (extension/require-capability :process-execution "os/spawn")
      (orig ;args))))

(def os/shell
  (let [orig os/shell]
    (fn [& args]
      (extension/require-capability :process-execution "os/shell")
      (orig ;args))))

(def slurp
  (let [orig slurp]
    (fn [& args]
      (extension/require-capability :filesystem "slurp")
      (orig ;args))))

(def spit
  (let [orig spit]
    (fn [& args]
      (extension/require-capability :filesystem "spit")
      (orig ;args))))

(def file/open
  (let [orig file/open]
    (fn [& args]
      (extension/require-capability :filesystem "file/open")
      (orig ;args))))

(def eval-string
  (let [orig eval-string]
    (fn [& args]
      (extension/require-capability :editor-access "eval-string")
      (orig ;args))))
