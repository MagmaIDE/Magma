# Docker & Kubernetes plugin entry — registers dock commands, Compose and
# Kubernetes verbs, and automatic project detection on project open.

# ── Dock navigation ──────────────────────────────────────────────────────────

(command/define "docker-toggle"
  (fn [&] (containers/open-dock "toggle")))

(command/define "docker-open"
  (fn [&] (containers/open-dock "docker")))

(command/define "k8s-open"
  (fn [&] (containers/open-dock "k8s")))

# ── Docker & Compose commands ────────────────────────────────────────────────

(command/define "docker-refresh"
  (fn [&]
    (containers/detect-project)
    (containers/refresh-docker)
    (editor/echo "Refreshing Docker…")))

(command/define "docker-compose-up"
  (fn [& args]
    (def svc (first args))
    (if svc
      (containers/compose-action "up" svc)
      (containers/compose-action "up"))
    (editor/echo (if svc (string "Compose up: " svc) "Compose up…"))))

(command/define "docker-compose-build"
  (fn [& args]
    (def svc (first args))
    (if svc
      (containers/compose-action "up-build" svc)
      (containers/compose-action "up-build"))
    (editor/echo "Compose up --build…")))

(command/define "docker-compose-down"
  (fn [&]
    (containers/compose-action "down")
    (editor/echo "Compose down…")))

(command/define "docker-compose-restart"
  (fn [& args]
    (def svc (first args))
    (if svc
      (containers/compose-action "restart" svc)
      (containers/compose-action "restart"))
    (editor/echo "Compose restart…")))

(command/define "docker-compose-logs"
  (fn [& args]
    (def svc (first args))
    (if svc
      (containers/compose-action "logs" svc)
      (containers/compose-action "logs"))))

# ── Kubernetes commands ──────────────────────────────────────────────────────

(command/define "k8s-refresh"
  (fn [&]
    (containers/detect-project)
    (containers/refresh-k8s)
    (editor/echo "Refreshing Kubernetes…")))

(command/define "k8s-context"
  (fn [& args]
    (def ctx (string/trim (or (first args) "")))
    (if (= ctx "")
      (editor/echo "Usage: k8s-context <context-name>")
      (do
        (containers/k8s-set-context ctx)
        (editor/echo (string "Switching kubectl context to " ctx "…"))))))

(command/define "k8s-namespace"
  (fn [& args]
    (def ns (string/trim (or (first args) "")))
    (if (= ns "")
      (editor/echo "Usage: k8s-namespace <namespace|all>")
      (do
        (containers/k8s-set-namespace ns)
        (editor/echo (string "Kubernetes namespace: " ns))))))

# ── Project detection hook ───────────────────────────────────────────────────

(event/on "project-opened"
  (fn [_]
    (def info (containers/detect-project))
    (def svcs (get info :services @[]))
    (def manifests (get info :k8s-manifests @[]))
    (when (> (length svcs) 0)
      (editor/log-message
        (string "[docker] detected " (length svcs) " compose service(s)")))
    (when (> (length manifests) 0)
      (editor/log-message
        (string "[docker] detected " (length manifests) " Kubernetes manifest(s)")))))

# ── Frameworks ───────────────────────────────────────────────────────────────

(framework/register {:id "docker-compose" :name "Docker Compose" :kind "infra" :files ["docker-compose.yml" "docker-compose.yaml" "compose.yml" "compose.yaml"]})
