# Docker & Kubernetes plugin — container, compose, and cluster management dock.
(plugin/define
  {:name "docker"
   :version "0.1.0"
   :entry "main.janet"
   :description "Docker, Docker Compose, and Kubernetes container management dock"
   :tags ["docker" "compose" "kubernetes" "k8s" "containers"]
   :core true
   :capabilities [:process-execution :filesystem :editor-access]})
