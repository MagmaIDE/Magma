//! Language-aware import target → candidate file path resolution for
//! Rust, TypeScript/JavaScript, Python, Go, C/C++, Java/Kotlin/C#, and Janet.

use std::path::Path;

pub(crate) fn resolve_import_candidate_paths(from_path: &str, import_target: &str) -> Vec<String> {
    let mut out = Vec::new();
    let parent = Path::new(from_path).parent().unwrap_or_else(|| Path::new(""));
    let from_ext = Path::new(from_path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");

    if import_target.starts_with("./") || import_target.starts_with("../") {
        let joined = normalize_path(&parent.join(import_target));
        for ext in [
            "",
            ".ts",
            ".tsx",
            ".js",
            ".jsx",
            ".mjs",
            ".cjs",
            ".janet",
            "/index.ts",
            "/index.js",
            "/init.janet",
        ] {
            out.push(format!("{joined}{ext}"));
        }
        return out;
    }

    if from_ext == "py" && import_target.starts_with('.') {
        let dots = import_target.bytes().take_while(|&b| b == b'.').count();
        let mut base = parent.to_path_buf();
        for _ in 1..dots {
            if let Some(p) = base.parent() {
                base = p.to_path_buf();
            }
        }
        let rest = import_target[dots..].replace('.', "/");
        if !rest.is_empty() {
            let joined = normalize_path(&base.join(&rest));
            out.push(format!("{joined}.py"));
            out.push(format!("{joined}/__init__.py"));
        }
        return out;
    }

    if import_target.contains("::") {
        let segs: Vec<&str> = import_target.split("::").collect();
        let mod_segs = match segs.first().copied() {
            Some("crate" | "self" | "super") => &segs[1..],
            _ => &segs[..],
        };
        for trim in [1usize, 0usize] {
            if mod_segs.len() > trim {
                let rel = mod_segs[..mod_segs.len() - trim].join("/");
                out.push(format!("src/{rel}.rs"));
                out.push(format!("src/{rel}/mod.rs"));
                out.push(format!("{rel}.rs"));
                out.push(format!("{rel}/mod.rs"));
            }
        }
        return out;
    }

    if matches!(
        from_ext,
        "c" | "cc" | "cpp" | "cxx" | "h" | "hh" | "hpp" | "hxx"
    ) || import_target.ends_with(".h")
        || import_target.ends_with(".hpp")
        || import_target.ends_with(".hh")
    {
        out.push(normalize_path(&parent.join(import_target)));
        out.push(import_target.to_string());
        out.push(format!("include/{import_target}"));
        out.push(format!("src/{import_target}"));
        if let Some(stem) = import_target
            .strip_suffix(".h")
            .or_else(|| import_target.strip_suffix(".hpp"))
            .or_else(|| import_target.strip_suffix(".hh"))
        {
            for ext in [".c", ".cc", ".cpp"] {
                out.push(normalize_path(&parent.join(format!("{stem}{ext}"))));
                out.push(format!("src/{stem}{ext}"));
            }
        }
        return out;
    }

    if from_ext == "go" && import_target.contains('/') {
        let segs: Vec<&str> = import_target.split('/').collect();
        for start in 0..segs.len() {
            let tail = segs[start..].join("/");
            if !tail.is_empty() {
                out.push(format!("{tail}.go"));
                out.push(tail);
            }
        }
        return out;
    }

    if import_target.contains('.') {
        let rel = import_target.replace('.', "/");
        out.push(format!("{rel}.py"));
        out.push(format!("{rel}/__init__.py"));
        out.push(format!("src/{rel}.py"));
        out.push(format!("{rel}.java"));
        out.push(format!("src/main/java/{rel}.java"));
        out.push(format!("{rel}.kt"));
        out.push(format!("src/main/kotlin/{rel}.kt"));
        out.push(format!("{rel}.cs"));
        return out;
    }

    let joined = normalize_path(&parent.join(import_target));
    for ext in [".py", ".rs", ".go", ".janet", ".ts", ".js"] {
        out.push(format!("{joined}{ext}"));
        out.push(format!("{import_target}{ext}"));
    }
    out.push(format!("{joined}/__init__.py"));
    out.push(format!("{joined}/mod.rs"));
    out.push(format!("{joined}/init.janet"));
    out
}

pub(crate) fn path_matches_candidate(path: &str, cand: &str) -> bool {
    if path == cand || path.ends_with(&format!("/{cand}")) {
        return true;
    }
    // Go directory-level package imports match any `.go` file inside `<cand>/`.
    if !cand.contains('.')
        && path.ends_with(".go")
        && (path.starts_with(&format!("{cand}/")) || path.contains(&format!("/{cand}/")))
    {
        return true;
    }
    false
}

fn normalize_path(path: &Path) -> String {
    let mut stack: Vec<String> = Vec::new();
    for comp in path.components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                stack.pop();
            }
            std::path::Component::Normal(s) => stack.push(s.to_string_lossy().into_owned()),
            std::path::Component::RootDir => stack.push("/".to_string()),
            std::path::Component::Prefix(p) => {
                stack.push(p.as_os_str().to_string_lossy().into_owned())
            }
        }
    }
    if stack.first().map(String::as_str) == Some("/") {
        format!("/{}", stack[1..].join("/"))
    } else {
        stack.join("/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_python_go_cpp_java_and_janet_imports() {
        let py = resolve_import_candidate_paths("pkg/app.py", ".helpers");
        assert!(py.contains(&"pkg/helpers.py".to_string()));

        let py_dotted = resolve_import_candidate_paths("main.py", "pkg.sub.mod");
        assert!(py_dotted.contains(&"pkg/sub/mod.py".to_string()));

        let go = resolve_import_candidate_paths("cmd/main.go", "github.com/acme/app/pkg/util");
        assert!(go.contains(&"pkg/util".to_string()));
        assert!(path_matches_candidate("pkg/util/hash.go", "pkg/util"));

        let cpp = resolve_import_candidate_paths("src/main.cpp", "core/math.hpp");
        assert!(cpp.contains(&"include/core/math.hpp".to_string()));
        assert!(cpp.contains(&"src/core/math.cpp".to_string()));

        let java = resolve_import_candidate_paths("src/Main.java", "com.acme.Parser");
        assert!(java.contains(&"src/main/java/com/acme/Parser.java".to_string()));

        let janet = resolve_import_candidate_paths("src/main.janet", "./util");
        assert!(janet.contains(&"src/util.janet".to_string()));
    }
}
