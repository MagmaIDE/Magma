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
    fn core_containers_fixture_plugin_loads_and_registers_commands() {
        janet_test!(ed, {
            let dir = std::env::temp_dir()
                .join(format!("magma_containers_plugin_{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            let pdir = dir.join("zzdocker");
            fs::create_dir_all(&pdir).unwrap();
            fs::write(
                pdir.join("manifest.janet"),
                r#"(plugin/define
                     {:name "zzdocker"
                      :version "0.1.0"
                      :entry "main.janet"
                      :core true
                      :capabilities [:process-execution :filesystem :editor-access]})"#,
            )
            .unwrap();
            fs::write(
                pdir.join("main.janet"),
                r#"(command/define "zzdocker-open" (fn [_] (containers/open-dock "compose")))"#,
            )
            .unwrap();

            let res = scripting::eval(&format!(
                r#"(do
                     (plugin/discover "{}")
                     (assert (= :ok (plugin/enable "zzdocker")))
                     (def st (plugin/status "zzdocker"))
                     (assert (get st :loaded)))"#,
                dir.to_string_lossy().replace('\\', "/")
            ));
            assert_eq!(res, "ok");

            let rec = ed
                .plugin_registry
                .get("zzdocker")
                .expect("zzdocker plugin registered");
            assert!(rec.loaded, "zzdocker plugin should be loaded");
            assert!(rec.core, "zzdocker plugin should be marked :core");
            assert!(ed.commands.exists("zzdocker-open"));
            let _ = fs::remove_dir_all(&dir);
        });
    }
}
