//! The one redactor for text that may echo a credential: server errors, child-process output.
//!
//! Every caller passes secrets longest first, so a secret that contains another is replaced
//! whole. The marker is the same everywhere, so a test and a reader know it on sight.

use super::profile::Secret;

/// What replaces a secret.
pub(crate) const MARKER: &str = "<redacted>";

/// Words that make a profile field or an environment variable hold a secret.
const SECRET_KEY_WORDS: [&str; 4] = ["PASSWORD", "SECRET", "KEY", "TOKEN"];

/// Tell whether a field called `key` holds a secret. The match ignores case.
pub(crate) fn is_secret_key(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    SECRET_KEY_WORDS.iter().any(|word| upper.contains(word))
}

/// `text` with every secret replaced by [`MARKER`].
///
/// A secret shorter than `whole_word_below` bytes is replaced only where no letter, digit or
/// underscore touches it: replacing `pass` inside `bypass` mangles the text and protects
/// nothing. A longer secret is replaced wherever it occurs. An empty secret is skipped, since
/// it matches everywhere.
pub(crate) fn redact(text: &str, secrets: &[Secret], whole_word_below: usize) -> String {
    let mut out = text.to_string();
    for secret in secrets {
        let value = secret.expose();
        if value.is_empty() {
            continue;
        }
        out = if value.len() < whole_word_below {
            replace_whole_word(&out, value)
        } else {
            out.replace(value, MARKER)
        };
    }
    out
}

fn replace_whole_word(text: &str, value: &str) -> String {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (start, _) in text.match_indices(value) {
        if start < last {
            continue;
        }
        let end = start + value.len();
        let before = text[..start].chars().next_back().is_some_and(is_word);
        let after = text[end..].chars().next().is_some_and(is_word);
        if !before && !after {
            out.push_str(&text[last..start]);
            out.push_str(MARKER);
            last = end;
        }
    }
    out.push_str(&text[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_secret_changes_nothing() {
        let secrets = [Secret::from("")];
        assert_eq!(redact("a b  c", &secrets, 8), "a b  c");
        assert_eq!(redact("a b  c", &secrets, 0), "a b  c");
    }

    #[test]
    fn the_threshold_sets_where_a_short_secret_is_replaced() {
        let secrets = [Secret::from("pass")];
        assert_eq!(redact("bypass pass", &secrets, 8), "bypass <redacted>");
        assert_eq!(
            redact("bypass pass", &secrets, 4),
            "by<redacted> <redacted>"
        );
    }

    #[test]
    fn a_secret_key_is_named_in_any_case() {
        for key in ["password", "TWX_APPKEY", "apiToken", "client_secret", "Key"] {
            assert!(is_secret_key(key), "{key}");
        }
        for key in ["username", "url", "TWACO_PROFILE"] {
            assert!(!is_secret_key(key), "{key}");
        }
    }
}
