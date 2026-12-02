#[cfg(feature = "janet")]
#[macro_use]
mod helpers;

#[cfg(feature = "janet")]
mod tests {
    use super::helpers;
    use std::fs;

    #[test]
    fn containers_janet_api_detects_project_and_opens_dock() {
        janet_test!(ed, {
            let dir =
                std::env::temp_dir().join(format!("magma_containers_janet_{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(dir.join("k8s")).unwrap();
            fs::write(
                dir.join("docker-compose.yml"),
                "services:\n  web:\n    image: nginx:alpine\n",
            )
            .unwrap();
            fs::write(
                dir.join("k8s/svc.yaml"),
                "apiVersion: v1\nkind: Service\nmetadata:\n  name: web\n",
            )
            .unwrap();

            ed.project_manager.project.root = Some(dir.clone());

            let res = scripting::eval(
                r#"(do
                     (def info (containers/detect-project))
                     (assert (= (length (get info :services)) 1))
                     (assert (= (first (get info :services)) "web"))
                     (assert (= (length (get info :k8s-manifests)) 1))
                     (def st (containers/status))
                     (assert (= (get st :compose-services) 1))
                     (assert (= (get st :k8s-manifests) 1))
                     (containers/open-dock "k8s"))"#,
            );
            assert_eq!(res, "ok");

            assert!(ed.containers.compose.is_some());
            assert_eq!(ed.containers.k8s_manifests.len(), 1);
            assert!(ed.ui_requests.iter().any(|r| r == "containers:k8s"));

            let _ = fs::remove_dir_all(&dir);
        });
    }

    #[test]
    fn bundled_docker_plugin_loads_and_registers_commands() {
        janet_test!(ed, {
            let cwd = std::env::current_dir().unwrap();
            let plugins_dir = cwd
                .ancestors()
                .find(|p| p.join("plugins/docker/manifest.janet").is_file())
                .expect("repo root with plugins/docker")
                .join("plugins");

            let res = scripting::eval(&format!(
                r#"(do
                     (plugin/discover "{}")
                     (assert (= :ok (plugin/enable "docker")))
                     (def st (plugin/status "docker"))
                     (assert (get st :loaded)))"#,
                plugins_dir.to_string_lossy().replace('\\', "/")
            ));
            assert_eq!(res, "ok");

            let rec = ed
                .plugin_registry
                .get("docker")
                .expect("docker plugin registered");
            assert!(rec.loaded, "docker plugin should be loaded");
            assert!(rec.core, "docker plugin should be marked :core");
        });
    }
}
