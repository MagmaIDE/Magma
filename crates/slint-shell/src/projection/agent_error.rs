//! Turn a raw provider/session error into something a person can act on.
//!
//! Provider failures arrive as `HTTP <code>: <json body>` with the useful
//! sentence buried in `error.message`.  The transcript shows a short
//! headline, that sentence, and an `HTTP <code>` badge; the raw payload is
//! kept (pretty-printed when it is JSON) behind a "Details" toggle.

/// Transcript index used to key the error card's expanded state.  Real
/// transcript entries never reach it, so it cannot collide with them.
pub const ERROR_ENTRY_IDX: i32 = i32::MAX;

#[derive(Debug, PartialEq)]
pub struct FriendlyError {
    /// Short headline: "Rate limit reached", "Authentication failed", …
    pub title: String,
    /// The provider's own explanation, or the whole error when unstructured.
    pub message: String,
    /// "HTTP 429" when a status code was found, else empty.
    pub badge: String,
    /// Full payload for the details view; empty when it adds nothing.
    pub raw: String,
}

pub fn humanize(raw: &str) -> FriendlyError {
    let raw = raw.trim();
    let (status, body) = split_status(raw);
    let json = body
        .find('{')
        .and_then(|i| serde_json::from_str::<serde_json::Value>(&body[i..]).ok());

    let message = json
        .as_ref()
        .and_then(json_message)
        .unwrap_or_else(|| body.to_string());
    let message = soft_breaks(&message);
    let title = title_for(status, &message);
    let badge = status.map(|s| format!("HTTP {s}")).unwrap_or_default();
    let detail = match &json {
        Some(v) => serde_json::to_string_pretty(v).unwrap_or_else(|_| raw.to_string()),
        None => raw.to_string(),
    };
    let raw = if soft_breaks(detail.trim()) == message.trim() {
        String::new()
    } else {
        detail
    };
    FriendlyError {
        title,
        message,
        badge,
        raw,
    }
}

/// Word-wrap only breaks at spaces, so a long URL or identifier would push
/// the card wider than the panel.  Insert zero-width spaces after URL and
/// path punctuation inside long tokens to give the wrapper break points.
fn soft_breaks(text: &str) -> String {
    const LONG: usize = 24;
    let mut out = String::with_capacity(text.len());
    for (i, word) in text.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        if word.chars().count() <= LONG {
            out.push_str(word);
            continue;
        }
        for c in word.chars() {
            out.push(c);
            if matches!(c, '/' | '?' | '&' | '=' | '_' | '-' | '.' | ',' | ':') {
                out.push('\u{200B}');
            }
        }
    }
    out
}

/// `HTTP 429: {...}` → (Some(429), "{...}").
fn split_status(raw: &str) -> (Option<u16>, &str) {
    let Some(rest) = raw.strip_prefix("HTTP ") else {
        return (None, raw);
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    match digits.parse::<u16>() {
        Ok(code) => {
            let after = rest[digits.len()..].trim_start_matches([':', ' ']);
            (Some(code), after)
        }
        Err(_) => (None, raw),
    }
}

/// `{"error": {"message": …}}`, `{"error": "…"}` or `{"message": …}`.
fn json_message(v: &serde_json::Value) -> Option<String> {
    let err = v.get("error").unwrap_or(v);
    if let Some(s) = err.as_str() {
        return Some(s.to_string());
    }
    err.get("message")
        .and_then(|m| m.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn title_for(status: Option<u16>, message: &str) -> String {
    let lower = message.to_ascii_lowercase();
    let title = match status {
        Some(429) => "Rate limit reached",
        Some(401) | Some(403) => "Authentication failed",
        Some(402) => "Out of credits",
        Some(404) => "Model or endpoint not found",
        Some(408) | Some(504) => "Provider timed out",
        Some(400) | Some(422) => "Request rejected by the provider",
        Some(s) if s >= 500 => "Provider unavailable",
        _ if lower.contains("rate limit") => "Rate limit reached",
        _ if lower.contains("timed out") || lower.contains("timeout") => "Provider timed out",
        _ if lower.contains("connect") || lower.contains("dns") || lower.contains("network") => {
            "Couldn't reach the provider"
        }
        _ if lower.contains("api key") || lower.contains("unauthorized") => "Authentication failed",
        _ => "The agent stopped with an error",
    };
    title.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limit_json_becomes_headline_message_and_details() {
        let raw = r#"HTTP 429: {"error":{"message":"Rate limit exceeded: free-models-per-day. Add 10 credits.","code":429,"metadata":{"headers":{"X-RateLimit-Limit":"50"}}},"user_id":"u_1"}"#;
        let e = humanize(raw);
        assert_eq!(e.title, "Rate limit reached");
        assert_eq!(e.badge, "HTTP 429");
        assert_eq!(
            e.message.replace('\u{200B}', ""),
            "Rate limit exceeded: free-models-per-day. Add 10 credits."
        );
        assert!(
            e.raw.contains("\"X-RateLimit-Limit\": \"50\""),
            "details are pretty-printed"
        );
    }

    #[test]
    fn auth_and_server_statuses_get_their_own_headlines() {
        assert_eq!(
            humanize(r#"HTTP 401: {"error":"bad key"}"#).title,
            "Authentication failed"
        );
        assert_eq!(
            humanize(r#"HTTP 401: {"error":"bad key"}"#).message,
            "bad key"
        );
        assert_eq!(
            humanize("HTTP 503: upstream down").title,
            "Provider unavailable"
        );
    }

    #[test]
    fn long_urls_get_break_points_but_short_words_do_not() {
        let e = humanize("HTTP 429: see https://openrouter.ai/settings/credits?utm_source=api now");
        assert!(
            e.message.contains("https:\u{200B}/\u{200B}/"),
            "{:?}",
            e.message
        );
        assert!(e.message.starts_with("see "), "short words are untouched");
    }

    #[test]
    fn plain_errors_pass_through_without_redundant_details() {
        let e = humanize("connection refused while connecting to api");
        assert_eq!(e.title, "Couldn't reach the provider");
        assert_eq!(e.message, "connection refused while connecting to api");
        assert_eq!(e.badge, "");
        assert_eq!(e.raw, "", "details would only repeat the message");
    }
}
