# Agent system event handlers and colon verbs (Phase 11).
#
# Agents observe editor state, reason about a goal, and dispatch commands.
# They never block the UI — all work runs on background threads.
#
# Events:
#   agent-thought  {:session-id :thought}
#   agent-action   {:session-id :command :description}
#   agent-result   {:session-id :result}
#   agent-error    {:session-id :error}
#
# Commands (run-command / keybindings):
#   agent-ask  <prompt>  — ask the agent a question
#   agent-task <desc>    — submit a structured task

(event/on "agent-thought"
  (fn [data]
    (let [sid    (get data :session-id "?")
          thought (get data :thought "")]
      (editor/log-message (string "[agent:" sid "] " thought)))))

(event/on "agent-action"
  (fn [data]
    (let [sid  (get data :session-id "?")
          cmd  (get data :command "")
          desc (get data :description "")]
      (editor/log-message (string "[agent:" sid "] action: " desc " (" cmd ")")))))

(event/on "agent-result"
  (fn [data]
    (let [sid    (get data :session-id "?")
          result (get data :result "")]
      (editor/log-message (string "[agent:" sid "] done: " result)))))

(event/on "agent-error"
  (fn [data]
    (let [sid (get data :session-id "?")
          err (get data :error "")]
      (editor/log-message (string "[agent:" sid "] error: " err)))))

# ── agent/on-event helper ─────────────────────────────────────────────────────

(defn agent/on-event
  "Subscribe `callback` to the agent event `kind`.
  Recognised kinds: thought | action | result | error."
  [kind callback]
  (event/on (string "agent-" kind) callback))

# ── Commands ─────────────────────────────────────────────────────────────────

(command/define "agent-ask"
  (fn [prompt]
    (if (empty? prompt)
      (editor/log-message "Usage: agent-ask <prompt>")
      (let [id (agent/ask prompt)]
        (editor/log-message (string "agent session " id " started"))))))

(command/define "agent-task"
  (fn [desc]
    (if (empty? desc)
      (editor/log-message "Usage: agent-task run:<name> | goto:<symbol> | diagnose:<path>")
      (let [id (agent/run-task desc)]
        (editor/log-message (string "agent task " id " submitted"))))))

(command/define "agent-compact"
  (fn [id-str]
    (let [id (scan-number (string/trim id-str))]
      (if id
        (editor/log-message (agent/compact id))
        (editor/log-message "Usage: agent-compact <session-id>")))))

(command/define "agent-rewind"
  (fn [id-str]
    (let [id (scan-number (string/trim id-str))]
      (if id
        (editor/log-message (agent/rewind id))
        (editor/log-message "Usage: agent-rewind <session-id>")))))

(command/define "agent-fork"
  (fn [id-str]
    (let [id (scan-number (string/trim id-str))]
      (if id
        (editor/log-message (string "forked into session " (agent/fork id)))
        (editor/log-message "Usage: agent-fork <session-id>")))))

(command/define "agent-inline-edit"
  (fn [instruction]
    (if (empty? instruction)
      (editor/log-message "Usage: agent-inline-edit <instruction>")
      (let [id (agent/inline-edit instruction)]
        (editor/log-message (string "inline edit session " id " started"))))))
