//! Content-aware framework detection beyond marker filenames.
//!
//! Built-in rules cover common web, backend, mobile, UI, and container
//! frameworks; plugins can register additional rules at runtime through
//! [`FrameworkRegistry`].

use std::collections::HashSet;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameworkRule {
    pub id: String,
    pub name: String,
    /// Broad category: `"web"`, `"backend"`, `"ui"`, `"mobile"`, `"infra"`, `"docs"`.
    pub kind: String,
    /// Root marker files or `"prefix*"` / `"*suffix"` globs.
    pub files: Vec<String>,
    /// Optional dependency manifest (`package.json`, `pyproject.toml`, `Cargo.toml`,
    /// `pubspec.yaml`, `Gemfile`, `requirements.txt`, `pom.xml`, `build.gradle`).
    pub dep_file: Option<String>,
    /// Dependency names whose presence in `dep_file` triggers a match.
    pub dep_keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameworkMatch {
    pub id: String,
    pub name: String,
    pub kind: String,
    /// Which file or dependency triggered the match.
    pub source: String,
}

#[derive(Debug, Default)]
pub struct FrameworkRegistry {
    rules: Vec<FrameworkRule>,
}

impl FrameworkRegistry {
    pub fn register(&mut self, rule: FrameworkRule) -> Result<(), String> {
        if rule.id.is_empty() {
            return Err("framework rule :id is required".to_string());
        }
        if rule.files.is_empty() && (rule.dep_file.is_none() || rule.dep_keys.is_empty()) {
            return Err(format!(
                "framework {}: provide :files or :dep-file + :dep-keys",
                rule.id
            ));
        }
        match self.rules.iter_mut().find(|r| r.id == rule.id) {
            Some(slot) => *slot = rule,
            None => self.rules.push(rule),
        }
        Ok(())
    }

    pub fn rules(&self) -> &[FrameworkRule] {
        &self.rules
    }

    pub fn detect(&self, root: &Path) -> Vec<FrameworkMatch> {
        detect_frameworks(root, &self.rules)
    }
}

pub fn builtin_rules() -> Vec<FrameworkRule> {
    let r = |id: &str,
             name: &str,
             kind: &str,
             files: &[&str],
             dep_file: Option<&str>,
             dep_keys: &[&str]| {
        FrameworkRule {
            id: id.into(),
            name: name.into(),
            kind: kind.into(),
            files: files.iter().map(|s| (*s).into()).collect(),
            dep_file: dep_file.map(Into::into),
            dep_keys: dep_keys.iter().map(|s| (*s).into()).collect(),
        }
    };
    vec![
        r(
            "nextjs",
            "Next.js",
            "web",
            &["next.config.*"],
            Some("package.json"),
            &["next"],
        ),
        r(
            "vite",
            "Vite",
            "web",
            &["vite.config.*"],
            Some("package.json"),
            &["vite"],
        ),
        r(
            "astro",
            "Astro",
            "web",
            &["astro.config.*"],
            Some("package.json"),
            &["astro"],
        ),
        r(
            "svelte",
            "Svelte",
            "web",
            &["svelte.config.*"],
            Some("package.json"),
            &["svelte", "@sveltejs/kit"],
        ),
        r(
            "vue",
            "Vue",
            "web",
            &["nuxt.config.*"],
            Some("package.json"),
            &["vue", "nuxt"],
        ),
        r(
            "react",
            "React",
            "web",
            &[],
            Some("package.json"),
            &["react", "react-dom"],
        ),
        r(
            "tailwindcss",
            "Tailwind CSS",
            "ui",
            &["tailwind.config.*"],
            Some("package.json"),
            &["tailwindcss"],
        ),
        r(
            "storybook",
            "Storybook",
            "ui",
            &[".storybook"],
            Some("package.json"),
            &["storybook", "@storybook/react", "@storybook/vue3"],
        ),
        r(
            "django",
            "Django",
            "backend",
            &["manage.py"],
            Some("pyproject.toml"),
            &["django"],
        ),
        r(
            "fastapi",
            "FastAPI",
            "backend",
            &[],
            Some("pyproject.toml"),
            &["fastapi"],
        ),
        r(
            "flask",
            "Flask",
            "backend",
            &[],
            Some("pyproject.toml"),
            &["flask"],
        ),
        r(
            "fastapi-req",
            "FastAPI",
            "backend",
            &[],
            Some("requirements.txt"),
            &["fastapi"],
        ),
        r(
            "django-req",
            "Django",
            "backend",
            &[],
            Some("requirements.txt"),
            &["django"],
        ),
        r(
            "spring",
            "Spring Boot",
            "backend",
            &[],
            Some("pom.xml"),
            &["spring-boot"],
        ),
        r(
            "rails",
            "Ruby on Rails",
            "backend",
            &["config/routes.rb"],
            Some("Gemfile"),
            &["rails"],
        ),
        r(
            "flutter",
            "Flutter",
            "mobile",
            &[],
            Some("pubspec.yaml"),
            &["flutter"],
        ),
        r(
            "tauri",
            "Tauri",
            "ui",
            &["src-tauri/tauri.conf.json"],
            Some("Cargo.toml"),
            &["tauri"],
        ),
        r("slint", "Slint", "ui", &[], Some("Cargo.toml"), &["slint"]),
        r(
            "dioxus",
            "Dioxus",
            "ui",
            &["Dioxus.toml"],
            Some("Cargo.toml"),
            &["dioxus"],
        ),
        r(
            "docker-compose",
            "Docker Compose",
            "infra",
            &[
                "docker-compose.yml",
                "docker-compose.yaml",
                "compose.yml",
                "compose.yaml",
            ],
            None,
            &[],
        ),
    ]
}

pub fn detect_frameworks(root: &Path, custom_rules: &[FrameworkRule]) -> Vec<FrameworkMatch> {
    let mut matches = Vec::new();
    let mut seen_names = HashSet::new();
    let pkg_deps = read_package_json_deps(root);

    let all_rules = custom_rules.iter().chain(builtin_rules_ref());
    for rule in all_rules {
        if let Some(source) = match_rule(root, rule, pkg_deps.as_ref()) {
            let dedup_id = rule.id.strip_suffix("-req").unwrap_or(&rule.id).to_string();
            if seen_names.insert(dedup_id.clone()) {
                matches.push(FrameworkMatch {
                    id: dedup_id,
                    name: rule.name.clone(),
                    kind: rule.kind.clone(),
                    source,
                });
            }
        }
    }
    matches
}

fn builtin_rules_ref() -> &'static [FrameworkRule] {
    static RULES: std::sync::LazyLock<Vec<FrameworkRule>> = std::sync::LazyLock::new(builtin_rules);
    &RULES
}

fn match_rule(
    root: &Path,
    rule: &FrameworkRule,
    pkg_deps: Option<&HashSet<String>>,
) -> Option<String> {
    for pattern in &rule.files {
        if let Some(found) = match_file_pattern(root, pattern) {
            return Some(found);
        }
    }
    let dep_file = rule.dep_file.as_deref()?;
    if dep_file == "package.json" {
        let deps = pkg_deps?;
        for key in &rule.dep_keys {
            if deps.contains(key) {
                return Some(format!("package.json:{key}"));
            }
        }
        return None;
    }
    let content = std::fs::read_to_string(root.join(dep_file)).ok()?;
    let lower = content.to_ascii_lowercase();
    for key in &rule.dep_keys {
        if dep_present_in_text(&lower, &key.to_ascii_lowercase()) {
            return Some(format!("{dep_file}:{key}"));
        }
    }
    None
}

fn read_package_json_deps(root: &Path) -> Option<HashSet<String>> {
    let raw = std::fs::read_to_string(root.join("package.json")).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let mut deps = HashSet::new();
    for section in ["dependencies", "devDependencies", "peerDependencies"] {
        if let Some(obj) = val.get(section).and_then(|v| v.as_object()) {
            for k in obj.keys() {
                deps.insert(k.clone());
            }
        }
    }
    Some(deps)
}

fn dep_present_in_text(lower_text: &str, needle: &str) -> bool {
    for (idx, _) in lower_text.match_indices(needle) {
        let before = lower_text[..idx].chars().next_back();
        let after = lower_text[idx + needle.len()..].chars().next();
        let boundary = |c: Option<char>| {
            c.is_none_or(|ch| !ch.is_ascii_alphanumeric() && ch != '_' && ch != '-')
        };
        if boundary(before) && boundary(after) {
            return true;
        }
    }
    false
}

fn match_file_pattern(root: &Path, pattern: &str) -> Option<String> {
    if let Some(prefix) = pattern.strip_suffix('*') {
        let entries = std::fs::read_dir(root).ok()?;
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str()
                && name.starts_with(prefix)
            {
                return Some(name.to_string());
            }
        }
        None
    } else if let Some(suffix) = pattern.strip_prefix('*') {
        let entries = std::fs::read_dir(root).ok()?;
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str()
                && name.ends_with(suffix)
            {
                return Some(name.to_string());
            }
        }
        None
    } else if root.join(pattern).exists() {
        Some(pattern.to_string())
    } else {
        None
    }
}
