#[cfg(feature = "janet")]
#[macro_use]
mod helpers;

#[cfg(feature = "janet")]
mod tests {
    use super::helpers;

    #[test]
    fn framework_register_and_detect_from_janet() {
        janet_test!(ed, {
            let dir = std::env::temp_dir().join(format!("magma_fw_janet_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("package.json"),
                r#"{"scripts":{"dev":"vite"},"dependencies":{"vite":"6.0.0"}}"#,
            )
            .unwrap();
            std::fs::write(dir.join("astro.config.mjs"), "").unwrap();

            let root = dir.to_string_lossy();
            scripting::eval(
                r#"(framework/register {:id "custom-fw" :name "CustomFW" :kind "web" :files ["astro.config.*"]})"#,
            );
            assert_eq!(ed.frameworks().rules().len(), 1);
            assert_eq!(ed.frameworks().rules()[0].id, "custom-fw");

            scripting::eval(&format!("(project/set-root \"{root}\")"));
            let detected = scripting::eval_result("(length (project/detect-frameworks))").unwrap();
            assert!(detected.trim().parse::<usize>().unwrap() >= 1);

            let targets = scripting::eval_result("(length (project/discover-targets))").unwrap();
            assert!(targets.trim().parse::<usize>().unwrap() >= 1);
            let _ = std::fs::remove_dir_all(&dir);
        });
    }
}
