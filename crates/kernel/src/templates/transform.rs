//! Case transforms for `{{variable:modifier}}` substitutions.
//!
//! A modifier rewrites one variable's value so a single project name can
//! feed every context a scaffold needs: `demo-app` renders `DemoApp` in a
//! Ruby module, `demo_app` in a Python package, `demo-app` in a Cabal file.

/// Apply `modifier` to `value`.  Unknown modifiers are errors — silently
/// emitting the raw value would hide typos in template files, the same
/// policy as unknown variables.
pub fn apply(modifier: &str, value: &str) -> Result<String, String> {
    let rendered = match modifier {
        "snake" => words(value)
            .iter()
            .map(|w| w.to_lowercase())
            .collect::<Vec<_>>()
            .join("_"),
        "kebab" => words(value)
            .iter()
            .map(|w| w.to_lowercase())
            .collect::<Vec<_>>()
            .join("-"),
        "pascal" => words(value).iter().map(|w| capitalize(w)).collect(),
        "camel" => {
            let mut ws = words(value).into_iter();
            match ws.next() {
                None => String::new(),
                Some(first) => {
                    let mut out = first.to_lowercase();
                    for word in ws {
                        out.push_str(&capitalize(&word));
                    }
                    out
                }
            }
        }
        "lower" => value.to_lowercase(),
        "upper" => value.to_uppercase(),
        other => {
            return Err(format!(
                "unknown modifier {other:?} (known: camel, kebab, lower, pascal, snake, upper)"
            ));
        }
    };
    Ok(rendered)
}

/// Split a value into words on separators (`-`, `_`, whitespace) and
/// lower→upper case boundaries (`demoApp` → demo, App), so any naming
/// convention the user typed tokenizes the same way.
fn words(value: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut prev_opens_camel = false;
    for ch in value.chars() {
        if matches!(ch, '-' | '_') || ch.is_whitespace() {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            prev_opens_camel = false;
        } else {
            if prev_opens_camel && ch.is_uppercase() && !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            current.push(ch);
            prev_opens_camel = ch.is_lowercase() || ch.is_numeric();
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::apply;

    #[test]
    fn snake_and_kebab_normalize_separators_and_case() {
        assert_eq!(apply("snake", "demo-app").unwrap(), "demo_app");
        assert_eq!(apply("snake", "DemoApp").unwrap(), "demo_app");
        assert_eq!(apply("snake", "demo app_2").unwrap(), "demo_app_2");
        assert_eq!(apply("kebab", "Demo_App").unwrap(), "demo-app");
        assert_eq!(apply("kebab", "demoApp").unwrap(), "demo-app");
    }

    #[test]
    fn pascal_and_camel_derive_identifier_case() {
        assert_eq!(apply("pascal", "demo-app").unwrap(), "DemoApp");
        assert_eq!(apply("pascal", "HELLO-world").unwrap(), "HelloWorld");
        assert_eq!(apply("camel", "demo-app").unwrap(), "demoApp");
        assert_eq!(apply("camel", "Demo-App").unwrap(), "demoApp");
    }

    #[test]
    fn lower_and_upper_are_whole_value() {
        assert_eq!(apply("lower", "Demo-App").unwrap(), "demo-app");
        assert_eq!(apply("upper", "demo_app").unwrap(), "DEMO_APP");
    }

    #[test]
    fn transforms_are_total_over_edge_values() {
        for modifier in ["snake", "kebab", "pascal", "camel", "lower", "upper"] {
            assert_eq!(apply(modifier, "").unwrap(), "", "{modifier} of empty");
        }
        for modifier in ["snake", "kebab", "pascal", "camel"] {
            assert_eq!(
                apply(modifier, "---").unwrap(),
                "",
                "{modifier} of separators only"
            );
        }
        assert_eq!(apply("lower", "---").unwrap(), "---");
        assert_eq!(apply("upper", "---").unwrap(), "---");
    }

    #[test]
    fn unknown_modifiers_are_errors() {
        let err = apply("pascall", "x").unwrap_err();
        assert!(err.contains("unknown modifier"), "got: {err}");
        assert!(
            err.contains("known:"),
            "error must list the known set: {err}"
        );
    }
}
