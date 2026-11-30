use super::profile::Secret;
use std::io::Read;
use std::process::{Child, Command, ExitStatus};
use std::time::Duration;

/// What running a child produced.
pub(crate) struct Finished {
    pub(crate) status: Option<ExitStatus>,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    pub(crate) timed_out: bool,
    pub(crate) truncated: bool,
}

/// How long the readers get to reach end of file once the child has exited or been killed.
///
/// A descendant that inherited the pipes keeps them open after the child is gone. Without this
/// bound, the run waits on that descendant forever.
const READER_GRACE: Duration = Duration::from_secs(1);

/// Start the command in its own process group, so a timeout can kill its descendants too.
///
/// Windows has no process groups in `std`. A job object would need a new dependency, so there
/// only the direct child is killed and the reader deadline in `run_to_completion` bounds the wait.
pub(crate) fn isolate(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = command;
}

/// Kill the child, and on Unix every process in the group `isolate` created for it.
fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    if let Ok(pid) = i32::try_from(child.id()) {
        // SAFETY: `kill` takes plain integers. A negative pid addresses the process group,
        // whose id equals the child's pid because `isolate` made the child its leader.
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    let _ = child.kill();
}

/// Run a child to completion, killing it if it outstays the deadline.
///
/// Both pipes are drained on their own threads from the moment the child starts. Waiting first
/// and reading afterwards deadlocks as soon as a child writes more than the operating system's
/// pipe buffer, which is far smaller than the output cap: the child blocks writing, the wait
/// blocks on the child, and the timeout fires on a program that was only being chatty.
///
/// The wait for the readers is bounded too. If a descendant still holds a pipe after the grace
/// period, the run returns what was captured, marks it truncated and leaves the thread detached.
pub(crate) fn run_to_completion(
    mut child: Child,
    timeout: Duration,
    output_cap: usize,
) -> Result<Finished, String> {
    let out_reader = spawn_reader(child.stdout.take(), output_cap);
    let err_reader = spawn_reader(child.stderr.take(), output_cap);

    let deadline = std::time::Instant::now() + timeout;
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    // Killed rather than abandoned: a detached child would outlive the run and
                    // overlap whatever ran next.
                    kill_tree(&mut child);
                    let _ = child.wait();
                    timed_out = true;
                    break None;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(e.to_string()),
        }
    };

    let reader_deadline = std::time::Instant::now() + READER_GRACE;
    let (stdout, out_truncated) = out_reader.collect(reader_deadline);
    let (stderr, err_truncated) = err_reader.collect(reader_deadline);
    Ok(Finished {
        status,
        stdout,
        stderr,
        timed_out,
        truncated: out_truncated || err_truncated,
    })
}

/// Output of one pipe, filled by its reader thread.
pub(crate) struct Reader {
    captured: std::sync::Arc<std::sync::Mutex<(Vec<u8>, bool)>>,
    done: std::sync::mpsc::Receiver<()>,
}

impl Reader {
    /// Wait for end of file until `deadline`, then return what was captured.
    ///
    /// The flag is true when output passed the cap or the pipe was still open at the deadline.
    fn collect(self, deadline: std::time::Instant) -> (Vec<u8>, bool) {
        let wait = deadline.saturating_duration_since(std::time::Instant::now());
        // A closed channel means the thread ended, which also counts as finished.
        let finished = !matches!(
            self.done.recv_timeout(wait),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        );
        let mut guard = self
            .captured
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (bytes, truncated) = std::mem::take(&mut *guard);
        (bytes, truncated || !finished)
    }
}

/// Drain one pipe on its own thread, keeping at most `output_cap` bytes.
///
/// Past the cap the bytes are read and discarded rather than left in the pipe, so a child that
/// will not stop talking still reaches its own exit instead of blocking there forever.
pub(crate) fn spawn_reader<R: Read + Send + 'static>(
    source: Option<R>,
    output_cap: usize,
) -> Reader {
    let captured = std::sync::Arc::new(std::sync::Mutex::new((Vec::new(), false)));
    let (sender, done) = std::sync::mpsc::channel();
    let shared = std::sync::Arc::clone(&captured);
    std::thread::spawn(move || {
        if let Some(mut source) = source {
            let mut buffer = [0u8; 8192];
            loop {
                match source.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let mut guard = shared
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        let (kept, truncated) = &mut *guard;
                        if kept.len() < output_cap {
                            let room = output_cap - kept.len();
                            kept.extend_from_slice(&buffer[..n.min(room)]);
                            if n > room {
                                *truncated = true;
                            }
                        } else {
                            *truncated = true;
                        }
                    }
                }
            }
        }
        let _ = sender.send(());
    });
    Reader { captured, done }
}

/// The secret values twaco reads from its `TWACO_` and `TWX_` environment variables, including
/// URL userinfo whole, its password alone, and a decoded password.
pub(crate) fn credential_values() -> Vec<Secret> {
    let mut values = Vec::new();
    let mut userinfo = Vec::new();
    for (key, value) in std::env::vars() {
        let value = Secret::new(value);
        let key = key.to_ascii_uppercase();
        if !(key.starts_with("TWACO_") || key.starts_with("TWX_")) {
            continue;
        }
        if let Ok(url) = url::Url::parse(value.expose()) {
            if let Some(password) = url.password() {
                // The pair is replaced whatever its length: with the colon it cannot be mistaken.
                userinfo.push(Secret::new(format!("{}:{password}", url.username())));
                values.push(Secret::from(password));
                if let Ok(decoded) = percent_encoding::percent_decode_str(password).decode_utf8() {
                    values.push(Secret::new(decoded.into_owned()));
                }
            }
            // The parsed address holds the password too.
            let mut text: String = url.into();
            zeroize::Zeroize::zeroize(&mut text);
        }
        if ["PASSWORD", "KEY", "SECRET", "TOKEN"]
            .iter()
            .any(|word| key.contains(word))
        {
            values.push(value);
        }
    }
    // An empty value would match everywhere. Short values stay: `redact` replaces them as whole
    // tokens only.
    values.retain(|value| !value.expose().is_empty());
    values.extend(userinfo);
    values.sort_by(|a, b| a.expose().cmp(b.expose()));
    values.dedup();
    // Longest first, so a secret that contains another is replaced whole.
    values.sort_by_key(|value| std::cmp::Reverse(value.expose().len()));
    values
}

/// Remove the environment variables that may contain twaco credentials from a child command.
pub(crate) fn strip_credentials(command: &mut Command) {
    for (key, _) in std::env::vars() {
        let upper = key.to_ascii_uppercase();
        if upper.starts_with("TWACO_") || upper.starts_with("TWX_") {
            command.env_remove(key);
        }
    }
}

/// Secrets shorter than this are replaced only as whole tokens.
const SHORT_SECRET: usize = 4;

/// Replace every known secret with a stable marker before text can leave the process.
///
/// A short secret replaced everywhere would mangle unrelated words, so it is replaced only where
/// no letter, digit or underscore touches the match.
pub(crate) fn redact(text: &str, secrets: &[Secret]) -> String {
    let mut out = text.to_string();
    for secret in secrets {
        let value = secret.expose();
        if value.is_empty() {
            continue;
        }
        out = if value.len() < SHORT_SECRET {
            replace_whole_token(&out, value)
        } else {
            out.replace(value, "<redacted>")
        };
    }
    out
}

fn replace_whole_token(text: &str, value: &str) -> String {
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
            out.push_str("<redacted>");
            last = end;
        }
    }
    out.push_str(&text[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::sync::Mutex;

    static ENVIRONMENT: Mutex<()> = Mutex::new(());

    struct EnvironmentVariable {
        name: &'static str,
        previous: Option<OsString>,
    }

    impl EnvironmentVariable {
        fn set(name: &'static str, value: &str) -> Self {
            let previous = std::env::var_os(name);
            std::env::set_var(name, value);
            Self { name, previous }
        }
    }

    impl Drop for EnvironmentVariable {
        fn drop(&mut self) {
            match &self.previous {
                Some(value) => std::env::set_var(self.name, value),
                None => std::env::remove_var(self.name),
            }
        }
    }

    #[test]
    fn strip_credentials_removes_twaco_and_twx_variables() {
        let _environment = ENVIRONMENT.lock().unwrap();
        let _password = EnvironmentVariable::set("TWACO_CHILD_TEST_PASSWORD", "password");
        let _appkey = EnvironmentVariable::set("TWX_CHILD_TEST_APPKEY", "appkey");
        let _other = EnvironmentVariable::set("CHILD_TEST_KEPT", "kept");
        let mut command = Command::new("test");

        strip_credentials(&mut command);

        let environment = command
            .get_envs()
            .map(|(key, value)| (key.to_os_string(), value.map(|value| value.to_os_string())))
            .collect::<Vec<_>>();
        assert!(environment
            .iter()
            .any(|(key, value)| { key == "TWACO_CHILD_TEST_PASSWORD" && value.is_none() }));
        assert!(environment
            .iter()
            .any(|(key, value)| key == "TWX_CHILD_TEST_APPKEY" && value.is_none()));
        assert!(!environment.iter().any(|(key, _)| key == "CHILD_TEST_KEPT"));
    }

    #[test]
    fn redact_replaces_every_secret() {
        let secrets = vec![Secret::from("first-secret"), Secret::from("second-secret")];
        let redacted = redact(
            "first-secret then second-secret then first-secret",
            &secrets,
        );
        assert_eq!(redacted, "<redacted> then <redacted> then <redacted>");
    }

    #[test]
    fn redact_replaces_short_secret_as_whole_token() {
        let secrets = vec![Secret::from("abc")];
        assert_eq!(
            redact("TWACO_PASSWORD=abc and pw: abc\n", &secrets),
            "TWACO_PASSWORD=<redacted> and pw: <redacted>\n"
        );
    }

    #[test]
    fn redact_leaves_short_secret_inside_longer_word() {
        let secrets = vec![Secret::from("abc")];
        assert_eq!(
            redact("abcdef xabc a_abc abc_ 1abc", &secrets),
            "abcdef xabc a_abc abc_ 1abc"
        );
    }

    #[test]
    fn credential_values_keep_short_secret() {
        let _environment = ENVIRONMENT.lock().unwrap();
        let _password = EnvironmentVariable::set("TWACO_CHILD_SHORT_PASSWORD", "abc");
        let values = credential_values();
        assert!(values.iter().any(|value| value.expose() == "abc"));
    }

    #[cfg(unix)]
    #[test]
    fn short_secret_is_redacted_in_stdout_and_stderr() {
        let _environment = ENVIRONMENT.lock().unwrap();
        let _password = EnvironmentVariable::set("TWACO_CHILD_SHORT_PASSWORD", "abc");
        let mut command = Command::new("sh");
        command
            .args(["-c", "echo pw=abc; echo pw: abc >&2"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let finished =
            run_to_completion(command.spawn().unwrap(), Duration::from_secs(10), 4096).unwrap();
        let secrets = credential_values();
        let stdout = redact(&String::from_utf8_lossy(&finished.stdout), &secrets);
        let stderr = redact(&String::from_utf8_lossy(&finished.stderr), &secrets);
        assert_eq!(stdout, "pw=<redacted>\n");
        assert_eq!(stderr, "pw: <redacted>\n");
    }

    #[cfg(unix)]
    #[test]
    fn timeout_bounds_a_background_descendant_holding_the_pipes() {
        let mut command = Command::new("sh");
        command
            .args(["-c", "sleep 30 & sleep 30"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        isolate(&mut command);
        let started = std::time::Instant::now();
        let finished =
            run_to_completion(command.spawn().unwrap(), Duration::from_millis(300), 4096).unwrap();
        assert!(finished.timed_out);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[cfg(unix)]
    #[test]
    fn reader_deadline_bounds_a_descendant_that_outlives_the_child() {
        let mut command = Command::new("sh");
        // The shell exits at once; the background sleep keeps the pipes open.
        command
            .args(["-c", "echo hi; sleep 30 &"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let started = std::time::Instant::now();
        let finished =
            run_to_completion(command.spawn().unwrap(), Duration::from_secs(20), 4096).unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(finished.stdout, b"hi\n");
        assert!(finished.truncated);
    }
}
