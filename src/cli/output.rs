//! Process-wide record of what the command wrote, so a failed `--json` command still prints one
//! JSON value on stdout.
//!
//! WARNING: Write to stdout only through `out!` and `outln!`, and to stderr error lines only
//! through `errln!` and `err!`. Clippy refuses `println!` and `print!`. A raw write to stdout
//! must call [`mark_stdout`] first. Never write a log to stdout: the MCP server speaks JSON-RPC
//! there and keeps its own writer.
//!
//! The envelope is `{"ok": false, "exit": <code>, "error": "<message>"}`. `error` holds the
//! recorded stderr lines without the `twaco:` prefix. Warnings, progress and the update notice
//! use plain `eprintln!` and never reach the envelope. Credentials never reach it either, because
//! only lines already printed on stderr are recorded.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

static STDOUT_WRITTEN: AtomicBool = AtomicBool::new(false);
static JSON_MODE: AtomicBool = AtomicBool::new(false);
static RECORDED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Print to stdout and remember that stdout holds output.
macro_rules! out {
    ($($arg:tt)*) => {{
        $crate::cli::output::mark_stdout();
        #[allow(clippy::disallowed_macros)]
        {
            print!($($arg)*);
        }
    }};
}

/// Print a line to stdout and remember that stdout holds output.
macro_rules! outln {
    ($($arg:tt)*) => {{
        $crate::cli::output::mark_stdout();
        #[allow(clippy::disallowed_macros)]
        {
            println!($($arg)*);
        }
    }};
}

/// Print an error line to stderr. In JSON mode, record the line for the failure envelope.
macro_rules! errln {
    () => {
        $crate::cli::output::error_text("", true)
    };
    ($($arg:tt)*) => {
        $crate::cli::output::error_text(&format!($($arg)*), true)
    };
}

/// Print error text to stderr without a newline. In JSON mode, record it for the envelope.
macro_rules! err {
    ($($arg:tt)*) => {
        $crate::cli::output::error_text(&format!($($arg)*), false)
    };
}

/// Mark stdout as written. Call it before any write to stdout that skips `out!`.
pub(crate) fn mark_stdout() {
    STDOUT_WRITTEN.store(true, Ordering::SeqCst);
}

/// Turn the failure envelope on or off for this process.
pub(crate) fn set_json_mode(on: bool) {
    JSON_MODE.store(on, Ordering::SeqCst);
}

/// Print error text on stderr and, in JSON mode, record it.
pub(crate) fn error_text(text: &str, newline: bool) {
    if newline {
        eprintln!("{text}");
    } else {
        eprint!("{text}");
    }
    if JSON_MODE.load(Ordering::SeqCst) {
        if let Ok(mut lines) = RECORDED.lock() {
            lines.push(text.to_string());
        }
    }
}

/// Remove ANSI colour sequences, which the styled `twaco:` prefix carries.
fn strip_ansi(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            plain.push(c);
            continue;
        }
        // Skip `ESC [ ... <final byte>`.
        if chars.next() == Some('[') {
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        }
    }
    plain
}

/// Build the message of the envelope: lines without ANSI codes or the `twaco:` prefix.
fn message(lines: &[String]) -> String {
    let joined = lines
        .iter()
        .map(|line| {
            let plain = strip_ansi(line);
            let trimmed = plain.trim_start();
            trimmed
                .strip_prefix("twaco:")
                .unwrap_or(trimmed)
                .trim_start_matches(' ')
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n");
    let joined = joined.trim();
    if joined.is_empty() {
        "failed".to_string()
    } else {
        joined.to_string()
    }
}

/// The envelope for a failure, as one line of JSON.
pub(crate) fn envelope(code: u8, lines: &[String]) -> String {
    serde_json::json!({"ok": false, "exit": code, "error": message(lines)}).to_string()
}

/// Print the failure envelope when JSON mode is on, the command failed and stdout is empty.
pub(crate) fn finish(code: u8) {
    if code == 0 || !JSON_MODE.load(Ordering::SeqCst) || STDOUT_WRITTEN.load(Ordering::SeqCst) {
        return;
    }
    let lines = RECORDED.lock().map(|l| l.clone()).unwrap_or_default();
    outln!("{}", envelope(code, &lines));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_drops_prefix_and_colour() {
        let lines = vec![
            "\u{1b}[31mtwaco:\u{1b}[0m no solution here".to_string(),
            "twaco: second line".to_string(),
        ];
        let value: serde_json::Value = serde_json::from_str(&envelope(2, &lines)).unwrap();
        assert_eq!(value["ok"], false);
        assert_eq!(value["exit"], 2);
        assert_eq!(value["error"], "no solution here\nsecond line");
    }

    #[test]
    fn envelope_without_lines_says_failed() {
        let value: serde_json::Value = serde_json::from_str(&envelope(1, &[])).unwrap();
        assert_eq!(value["error"], "failed");
    }
}
