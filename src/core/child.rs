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
    /// Output passed the cap.
    pub(crate) truncated: bool,
    /// A descendant still held the output after the command ended. It was stopped.
    pub(crate) detached: bool,
}

/// How long the readers get to reach end of file once the child has exited or been killed.
///
/// A descendant that inherited the pipes keeps them open after the child is gone. Without this
/// bound, the run waits on that descendant forever.
const READER_GRACE: Duration = Duration::from_secs(1);

/// Start the command in its own process group, so a timeout can kill its descendants too.
///
/// Windows has no process groups in `std`. There the child starts suspended, and `Job::new`
/// places it in a job object before it runs its first instruction. Always call `Job::new` after
/// `spawn` on a command this function prepared, or the child never runs.
pub(crate) fn isolate(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::CREATE_SUSPENDED;
        command.creation_flags(CREATE_SUSPENDED);
    }
    #[cfg(not(any(unix, windows)))]
    let _ = command;
}

/// Kill the child, and every process in the group `isolate` created for it.
///
/// The group id equals the child's pid because `isolate` made the child its leader. The id stays
/// reserved while the leader is unreaped, so the pid cannot name an unrelated group.
///
/// WARNING: Call this only before `child.wait()` or a successful `try_wait()`. After the
/// leader is reaped, the group id can belong to an unrelated process group.
pub(crate) fn kill_tree(child: &mut Child, job: &Job) {
    #[cfg(unix)]
    {
        let _ = job;
        if let Ok(pid) = i32::try_from(child.id()) {
            // SAFETY: `kill` takes plain integers. A negative pid addresses the process group.
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
    }
    #[cfg(windows)]
    job.terminate();
    let _ = child.kill();
}

/// The Windows job object that holds the child and its descendants.
///
/// Closing the handle kills every process still in the job, so no descendant outlives the run.
/// The child starts suspended (see `isolate`) and resumes only after the assignment, so every
/// descendant is in the job.
#[cfg(windows)]
pub(crate) struct Job(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Job {
    /// Put the suspended child into a new job, then let it run.
    ///
    /// On any failure the child is killed and waited for, and the error is returned. The caller
    /// reports it like a spawn failure.
    pub(crate) fn new(child: &mut Child) -> std::io::Result<Job> {
        match Job::assign(child) {
            Ok(job) => match resume_main_thread(child.id()) {
                Ok(()) => Ok(job),
                Err(error) => {
                    drop(job);
                    Self::abandon(child);
                    Err(error)
                }
            },
            Err(error) => {
                Self::abandon(child);
                Err(error)
            }
        }
    }

    fn abandon(child: &mut Child) {
        let _ = child.kill();
        let _ = child.wait();
    }

    fn assign(child: &Child) -> std::io::Result<Job> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        // SAFETY: the calls take a handle this function owns, a zeroed plain-data struct of the
        // size they are told, and the child's live process handle. Every failure closes the job.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let configured = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                std::ptr::addr_of!(limits).cast(),
                u32::try_from(std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>())
                    .expect("a Win32 struct is smaller than 4 GiB"),
            );
            if configured == 0 || AssignProcessToJobObject(job, child.as_raw_handle().cast()) == 0 {
                let error = std::io::Error::last_os_error();
                CloseHandle(job);
                return Err(error);
            }
            Ok(Job(job))
        }
    }

    fn terminate(&self) {
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;
        // SAFETY: the handle is a live job this value owns.
        unsafe {
            TerminateJobObject(self.0, 1);
        }
    }
}

#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: the handle is owned here and closed once.
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

/// Resume the one thread of a process created with `CREATE_SUSPENDED`.
///
/// `std` keeps the thread handle private, so the thread is found through a snapshot. A new
/// suspended process has exactly one thread.
#[cfg(windows)]
fn resume_main_thread(pid: u32) -> std::io::Result<()> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
    };
    use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};
    // SAFETY: every handle is closed once. `entry` is a plain-data struct whose size field is set
    // as the calls require.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error());
        }
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = u32::try_from(std::mem::size_of::<THREADENTRY32>())
            .expect("a Win32 struct is smaller than 4 GiB");
        let mut thread_id = None;
        let mut more = Thread32First(snapshot, &mut entry) != 0;
        while more {
            if entry.th32OwnerProcessID == pid {
                thread_id = Some(entry.th32ThreadID);
                break;
            }
            more = Thread32Next(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        let Some(thread_id) = thread_id else {
            return Err(std::io::Error::other(
                "the suspended process has no thread to resume",
            ));
        };
        let thread = OpenThread(THREAD_SUSPEND_RESUME, 0, thread_id);
        if thread.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let resumed = ResumeThread(thread);
        let error = std::io::Error::last_os_error();
        CloseHandle(thread);
        if resumed == u32::MAX {
            return Err(error);
        }
        Ok(())
    }
}

/// Stands in for the job object where the process group does the work.
#[cfg(not(windows))]
pub(crate) struct Job;

#[cfg(not(windows))]
impl Job {
    pub(crate) fn new(_child: &mut Child) -> std::io::Result<Job> {
        Ok(Job)
    }
}

/// Run a child to completion, killing it if it outstays the deadline.
///
/// Both pipes are drained on their own threads from the moment the child starts. Waiting first
/// and reading afterwards deadlocks as soon as a child writes more than the operating system's
/// pipe buffer, which is far smaller than the output cap: the child blocks writing, the wait
/// blocks on the child, and the timeout fires on a program that was only being chatty.
///
/// The wait for the readers is bounded too. If a descendant still holds a pipe after the grace
/// period, the run stops the descendants, returns what was captured and sets `detached`. Every
/// descendant is stopped when the run ends, whether or not it held a pipe.
pub(crate) fn run_to_completion(
    mut child: Child,
    timeout: Duration,
    output_cap: usize,
) -> Result<Finished, String> {
    let job = Job::new(&mut child).map_err(|error| format!("cannot start the command: {error}"))?;
    let out_reader = spawn_reader(child.stdout.take(), output_cap);
    let err_reader = spawn_reader(child.stderr.take(), output_cap);

    let timed_out = wait_until(&mut child, &job, timeout)?;

    let reader_deadline = std::time::Instant::now() + READER_GRACE;
    let (stdout, out_truncated, out_open) = out_reader.collect(reader_deadline);
    let (stderr, err_truncated, err_open) = err_reader.collect(reader_deadline);
    // A timeout already killed the tree. After a normal exit, a pipe still open means a
    // descendant lives on.
    let detached = !timed_out && (out_open || err_open);
    let status = if timed_out {
        None
    } else {
        finish(&mut child, &job)
    };
    Ok(Finished {
        status,
        stdout,
        stderr,
        timed_out,
        truncated: out_truncated || err_truncated,
        detached,
    })
}

/// Wait for the child until `timeout`. On expiry, kill its tree, reap it and return true.
///
/// On a normal exit this returns false and, on Unix, leaves the exited leader unreaped. The
/// leader's pid then stays allocated, so the group id cannot name an unrelated group. The caller
/// must call `finish` next.
pub(crate) fn wait_until(child: &mut Child, job: &Job, timeout: Duration) -> Result<bool, String> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match has_exited(child) {
            Ok(true) => return Ok(false),
            Ok(false) => {}
            Err(error) => {
                stop_after_wait_error(child, job, &error);
                return Err(error.to_string());
            }
        }
        if std::time::Instant::now() >= deadline {
            kill_tree(child, job);
            let _ = child.wait();
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Stop the child and its descendants after the wait itself failed, so no caller leaks them.
///
/// The leader is normally still unreaped, so the group id is still reserved and the kill is safe.
/// WARNING: `ECHILD` means something else already reaped the leader. The group id may then belong
/// to an unrelated group, so the kill is skipped.
fn stop_after_wait_error(child: &mut Child, job: &Job, error: &std::io::Error) {
    #[cfg(unix)]
    if error.raw_os_error() == Some(libc::ECHILD) {
        return;
    }
    #[cfg(not(unix))]
    let _ = error;
    kill_tree(child, job);
    let _ = child.wait();
}

// An error the next `has_exited` call on this thread returns instead of asking the system.
#[cfg(test)]
thread_local! {
    static INJECTED_WAIT_ERROR: std::cell::Cell<Option<i32>> = const { std::cell::Cell::new(None) };
}

/// Report whether the child has exited, without reaping it on Unix.
fn has_exited(child: &mut Child) -> std::io::Result<bool> {
    #[cfg(test)]
    if let Some(code) = INJECTED_WAIT_ERROR.with(std::cell::Cell::take) {
        return Err(std::io::Error::from_raw_os_error(code));
    }
    #[cfg(unix)]
    {
        // SAFETY: `siginfo_t` is plain data, and zero means no child reported.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        let pid = libc::id_t::try_from(child.id())
            .map_err(|_| std::io::Error::other("the child id does not fit"))?;
        loop {
            // SAFETY: `info` is a valid out pointer. `WNOWAIT` leaves the zombie in place.
            let result = unsafe {
                libc::waitid(
                    libc::P_PID,
                    pid,
                    &mut info,
                    libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
                )
            };
            if result == 0 {
                // `WNOHANG` with no exited child leaves the signal number zero.
                return Ok(info.si_signo != 0);
            }
            let error = std::io::Error::last_os_error();
            if error.kind() != std::io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
    }
    #[cfg(not(unix))]
    child.try_wait().map(|status| status.is_some())
}

/// Stop every descendant of an exited child, then reap the child and return its status.
///
/// On Unix the kill comes first, while the unreaped leader still holds the group id. `ESRCH`
/// means the group is already empty, which is fine. Call this once, after `wait_until` returned
/// false.
pub(crate) fn finish(child: &mut Child, job: &Job) -> Option<ExitStatus> {
    #[cfg(unix)]
    {
        let _ = job;
        if let Ok(pid) = i32::try_from(child.id()) {
            // SAFETY: `kill` takes plain integers. A negative pid addresses the process group.
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
    }
    #[cfg(windows)]
    job.terminate();
    child.wait().ok()
}

/// Output of one pipe, filled by its reader thread.
pub(crate) struct Reader {
    captured: std::sync::Arc<std::sync::Mutex<(Vec<u8>, bool)>>,
    done: std::sync::mpsc::Receiver<()>,
}

impl Reader {
    /// Wait for end of file until `deadline`, then return what was captured.
    ///
    /// The first flag is true when output passed the cap. The second is true when the pipe was
    /// still open at the deadline.
    fn collect(self, deadline: std::time::Instant) -> (Vec<u8>, bool, bool) {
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
        (bytes, truncated, !finished)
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
pub(crate) const SHORT_SECRET: usize = 4;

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

    /// Wait until the process is gone. A killed orphan stays a zombie until init reaps it.
    #[cfg(unix)]
    fn assert_gone(pid_file: &std::path::Path) {
        let pid: i32 = std::fs::read_to_string(pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let gone = (0..100).any(|_| {
            // SAFETY: signal 0 only tests whether the process exists.
            let alive = unsafe { libc::kill(pid, 0) } == 0 && !is_zombie(pid);
            if alive {
                std::thread::sleep(Duration::from_millis(50));
            }
            !alive
        });
        assert!(gone, "background process {pid} survived");
    }

    #[cfg(unix)]
    #[test]
    fn timeout_bounds_a_background_descendant_holding_the_pipes() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let script = format!("sleep 30 & echo $! > '{}'; sleep 30", pid_file.display());
        let mut command = Command::new("sh");
        command
            .args(["-c", &script])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        isolate(&mut command);
        let started = std::time::Instant::now();
        let finished =
            run_to_completion(command.spawn().unwrap(), Duration::from_millis(800), 4096).unwrap();
        assert!(finished.timed_out);
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_gone(&pid_file);
    }

    #[cfg(unix)]
    #[test]
    fn reader_deadline_bounds_a_descendant_that_outlives_the_child() {
        let mut command = Command::new("sh");
        // The shell exits at once; the background sleep keeps the pipes open.
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let script = format!("echo hi; sleep 30 & echo $! > '{}'", pid_file.display());
        command
            .args(["-c", &script])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        isolate(&mut command);
        let started = std::time::Instant::now();
        let finished =
            run_to_completion(command.spawn().unwrap(), Duration::from_secs(20), 4096).unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(finished.stdout, b"hi\n");
        assert!(finished.detached);
        assert!(!finished.truncated);
        assert_gone(&pid_file);
    }

    #[cfg(unix)]
    #[test]
    fn a_background_descendant_is_stopped_after_a_normal_exit() {
        let mut command = Command::new("sh");
        command
            .args(["-c", "sleep 30 & echo $!"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        isolate(&mut command);
        let started = std::time::Instant::now();
        let finished =
            run_to_completion(command.spawn().unwrap(), Duration::from_secs(20), 4096).unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(finished.status.is_some_and(|status| status.success()));
        assert!(finished.detached);
        assert!(!finished.truncated);
        assert!(!finished.timed_out);
        let pid: i32 = String::from_utf8_lossy(&finished.stdout)
            .trim()
            .parse()
            .unwrap();
        // The kill is asynchronous to the reaper, so allow a short time for the process to go.
        let gone = (0..100).any(|_| {
            // SAFETY: signal 0 only tests whether the process exists.
            let alive = unsafe { libc::kill(pid, 0) } == 0 && !is_zombie(pid);
            if alive {
                std::thread::sleep(Duration::from_millis(50));
            }
            !alive
        });
        assert!(gone, "background process {pid} survived");
    }

    /// A killed orphan is reparented and reaped by init; until then `kill(pid, 0)` still succeeds.
    #[cfg(unix)]
    fn is_zombie(pid: i32) -> bool {
        Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .map(|out| {
                String::from_utf8_lossy(&out.stdout)
                    .trim_start()
                    .starts_with('Z')
            })
            .unwrap_or(false)
    }

    #[cfg(unix)]
    #[test]
    fn a_background_process_that_closed_its_output_is_stopped_too() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let script = format!(
            "sleep 30 >/dev/null 2>&1 & echo $! > '{}'",
            pid_file.display()
        );
        let mut command = Command::new("sh");
        command
            .args(["-c", &script])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        isolate(&mut command);
        let finished =
            run_to_completion(command.spawn().unwrap(), Duration::from_secs(20), 4096).unwrap();
        assert!(finished.status.is_some_and(|status| status.success()));
        // The descendant closed the pipes, so the run is not "detached".
        assert!(!finished.detached);
        let pid: i32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // The zombie may need init to reap it, so allow a short time.
        let gone = (0..40).any(|_| {
            // SAFETY: signal 0 only tests whether the process exists.
            let alive = unsafe { libc::kill(pid, 0) } == 0 && !is_zombie(pid);
            if alive {
                std::thread::sleep(Duration::from_millis(50));
            }
            !alive
        });
        assert!(gone, "background process {pid} survived");
    }

    #[cfg(unix)]
    #[test]
    fn the_leader_stays_unreaped_until_the_group_is_killed() {
        let mut command = Command::new("sh");
        command.args(["-c", "exit 7"]);
        isolate(&mut command);
        let mut child = command.spawn().unwrap();
        let job = Job::new(&mut child).unwrap();
        assert!(!wait_until(&mut child, &job, Duration::from_secs(10)).unwrap());
        // The exited leader is still a zombie, so its pid still names the group.
        let pid = i32::try_from(child.id()).unwrap();
        assert!(is_zombie(pid));
        assert_eq!(finish(&mut child, &job).unwrap().code(), Some(7));
        assert!(!is_zombie(pid));
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_wait_kills_the_group_and_reaps_the_leader() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let script = format!("sleep 30 & echo $! > '{}'; sleep 30", pid_file.display());
        let mut command = Command::new("sh");
        command.args(["-c", &script]);
        isolate(&mut command);
        let mut child = command.spawn().unwrap();
        let job = Job::new(&mut child).unwrap();
        // Wait until the script has recorded its background process.
        assert!((0..200).any(|_| {
            let ready =
                std::fs::read_to_string(&pid_file).is_ok_and(|text| !text.trim().is_empty());
            if !ready {
                std::thread::sleep(Duration::from_millis(25));
            }
            ready
        }));
        let leader = i32::try_from(child.id()).unwrap();
        let background: i32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        INJECTED_WAIT_ERROR.with(|cell| cell.set(Some(libc::EINVAL)));
        assert!(wait_until(&mut child, &job, Duration::from_secs(30)).is_err());
        // The leader is reaped, not left as a zombie.
        assert!(!is_zombie(leader));
        // SAFETY: signal 0 only tests whether the process exists.
        assert_ne!(unsafe { libc::kill(leader, 0) }, 0, "the leader is reaped");
        let gone = (0..100).any(|_| {
            // SAFETY: signal 0 only tests whether the process exists.
            let alive = unsafe { libc::kill(background, 0) } == 0 && !is_zombie(background);
            if alive {
                std::thread::sleep(Duration::from_millis(50));
            }
            !alive
        });
        assert!(gone, "background process {background} survived");
    }

    #[cfg(unix)]
    #[test]
    fn a_wait_error_for_a_reaped_leader_does_not_signal_its_group() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        // The leader exits at once and stays a zombie. The background process keeps the group.
        let script = format!("sleep 30 & echo $! > '{}'", pid_file.display());
        let mut command = Command::new("sh");
        command.args(["-c", &script]);
        isolate(&mut command);
        let mut child = command.spawn().unwrap();
        let job = Job::new(&mut child).unwrap();
        assert!((0..200).any(|_| {
            let ready =
                std::fs::read_to_string(&pid_file).is_ok_and(|text| !text.trim().is_empty());
            if !ready {
                std::thread::sleep(Duration::from_millis(25));
            }
            ready
        }));
        let background: i32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        INJECTED_WAIT_ERROR.with(|cell| cell.set(Some(libc::ECHILD)));
        assert!(wait_until(&mut child, &job, Duration::from_secs(10)).is_err());
        // ECHILD means the group id may be foreign, so nothing was signalled.
        // A kill acts at once, so the process must stay alive for a while to prove none ran.
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(50));
            // SAFETY: signal 0 only tests whether the process exists.
            assert_eq!(unsafe { libc::kill(background, 0) }, 0);
            assert!(!is_zombie(background));
        }
        // Clean up: the real leader is still ours, so stopping its group is safe here.
        assert!(finish(&mut child, &job).is_some());
    }

    #[cfg(windows)]
    fn job_processes(job: &Job) -> (u32, u32) {
        use windows_sys::Win32::System::JobObjects::{
            JobObjectBasicAccountingInformation, QueryInformationJobObject,
            JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
        };
        // SAFETY: the job handle is live, and the struct is plain data of the size passed.
        unsafe {
            let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = std::mem::zeroed();
            let ok = QueryInformationJobObject(
                job.0,
                JobObjectBasicAccountingInformation,
                std::ptr::addr_of_mut!(info).cast(),
                u32::try_from(std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>())
                    .expect("a Win32 struct is smaller than 4 GiB"),
                std::ptr::null_mut(),
            );
            assert_ne!(ok, 0);
            (info.TotalProcesses, info.ActiveProcesses)
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_descendant_started_at_once_is_inside_the_job() {
        let mut command = Command::new("cmd");
        command.args(["/C", "start /B ping -n 30 127.0.0.1 >NUL 2>&1"]);
        isolate(&mut command);
        let mut child = command.spawn().unwrap();
        let job = Job::new(&mut child).unwrap();
        assert!(!wait_until(&mut child, &job, Duration::from_secs(20)).unwrap());
        // cmd and ping are both counted: the job held the launcher before it ran.
        let (total, _) = job_processes(&job);
        assert!(total >= 2, "only {total} process(es) entered the job");
        assert!(finish(&mut child, &job).is_some());
        let gone = (0..100).any(|_| {
            let (_, active) = job_processes(&job);
            if active > 0 {
                std::thread::sleep(Duration::from_millis(50));
            }
            active == 0
        });
        assert!(gone, "a process survived the job");
    }

    #[cfg(windows)]
    #[test]
    fn a_launcher_that_starts_a_background_child_ends_the_run_cleanly() {
        let mut command = Command::new("cmd");
        command
            .args(["/C", "start /B ping -n 30 127.0.0.1 >NUL 2>&1"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        isolate(&mut command);
        let started = std::time::Instant::now();
        let finished =
            run_to_completion(command.spawn().unwrap(), Duration::from_secs(20), 4096).unwrap();
        assert!(started.elapsed() < Duration::from_secs(10));
        assert!(finished.status.is_some_and(|status| status.success()));
        assert!(!finished.timed_out);
    }

    #[cfg(unix)]
    #[test]
    fn output_over_the_cap_is_truncated_not_detached() {
        let mut command = Command::new("sh");
        command
            .args(["-c", "head -c 100000 /dev/zero"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        isolate(&mut command);
        let finished =
            run_to_completion(command.spawn().unwrap(), Duration::from_secs(20), 1024).unwrap();
        assert!(finished.truncated);
        assert!(!finished.detached);
    }
}
