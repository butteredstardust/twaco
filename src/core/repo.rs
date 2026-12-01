//! A server's file repositories: listed, read, and compared with a tree kept in source control.
//!
//! A FileRepository is a Thing whose own services list and change its files.
//! Composer's Repository page lists a folder with `ListDirectories` and `GetFileListing`, and
//! downloads through the `FileRepositories` servlet; twaco does the same. Projects commit a
//! repository's content under `filerepository/<repo>/`, so the useful
//! question is how that tree and the server's differ.

use super::codes::{Coded, ErrorCode};
use super::entity::key::ServiceTarget;
use super::lock::WorkspaceLock;
use super::progress::{self, Progress, NONE};
use super::server::{Client, ServerError};
use super::transaction::Transaction;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(300);
/// Where a repository's tree lives in a solution.
pub(crate) const DEFAULT_ROOT: &str = "filerepository";

/// What this module asks of a server, as a trait so it is tested offline. `Sync`, because
/// status downloads in parallel.
pub trait Remote: Sync {
    fn service(
        &self,
        repository: &str,
        service: &str,
        body: &Value,
    ) -> Result<Option<Value>, ServerError>;
    fn download(&self, repository: &str, path: &str) -> Result<Vec<u8>, ServerError>;
    fn repositories(&self) -> Result<Vec<String>, ServerError>;
}

impl Remote for Client {
    fn service(
        &self,
        repository: &str,
        service: &str,
        body: &Value,
    ) -> Result<Option<Value>, ServerError> {
        let target = ServiceTarget::entity("Things", repository)?;
        self.call_service(&target, service, body, TIMEOUT)
    }

    fn download(&self, repository: &str, path: &str) -> Result<Vec<u8>, ServerError> {
        self.download_file(repository, path)
    }

    fn repositories(&self) -> Result<Vec<String>, ServerError> {
        let reply = self.call_service(
            &ServiceTarget::platform("ThingTemplates", "FileRepository"),
            "GetImplementingThings",
            &json!({}),
            TIMEOUT,
        )?;
        // The platform answers an empty InfoTable with no body, so no reply is an empty listing.
        // A reply that has a body but no `rows` is an error: it is not a listing.
        let reply = reply.unwrap_or_else(|| json!({ "rows": [] }));
        let rows = super::server::info_table_rows(Some(&reply), "GetImplementingThings").map_err(
            |why| ServerError::InvalidResponse {
                method: super::server::Method::Post,
                url: "FileRepository/Services/GetImplementingThings".to_string(),
                why,
            },
        )?;
        let mut names: Vec<String> = rows
            .iter()
            .filter_map(|row| row.get("name").and_then(Value::as_str).map(str::to_string))
            .collect();
        names.sort();
        Ok(names)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum RepoError {
    #[error("{0}")]
    Remote(ServerError),
    #[error("unexpected repository response: {0}")]
    Shape(String),
    #[error("{0}")]
    Invalid(String),
    #[error("{}: {why}", .path.display())]
    Local { path: PathBuf, why: String },
}

/// A repository path as the server takes it: `/`-rooted, slash-separated, with no empty, `.`
/// or `..` segment. The server refuses a climbing path itself; refusing it here says so plainly.
pub fn remote_path(text: &str) -> Result<String, RepoError> {
    normalised_path(text, true)
}

/// A path the server listed, as the server takes it back. A server name may hold `\`, so only
/// `/` separates segments. Listing, status and push accept such a name; only a pull refuses it.
fn listed_path(text: &str) -> Result<String, RepoError> {
    normalised_path(text, false)
}

fn normalised_path(text: &str, backslash_separates: bool) -> Result<String, RepoError> {
    refuse_windows_path(text)?;
    let segments: Vec<&str> = text
        .split(|c| c == '/' || (backslash_separates && c == '\\'))
        .filter(|segment| !segment.is_empty())
        .collect();
    if segments
        .iter()
        .any(|segment| *segment == "." || *segment == "..")
    {
        return Err(RepoError::Invalid(format!(
            "{text:?} leaves the repository; paths are inside it, such as /Thumbnails/a.png"
        )));
    }
    Ok(format!("/{}", segments.join("/")))
}

/// Refuses a server path that starts with a drive: Git Bash turns `/a/b` into
/// `C:/Program Files/Git/a/b` before twaco sees it. A `/`-rooted path such as `/C:/archive` is
/// a folder named `C:` and stays allowed.
pub(crate) fn refuse_windows_path(text: &str) -> Result<(), RepoError> {
    let bytes = text.as_bytes();
    if bytes.len() >= 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes.get(2), None | Some(b'/' | b'\\'))
    {
        return Err(RepoError::Invalid(format!(
            "{text:?} is a Windows path, not a repository path; Git Bash rewrites an argument that starts with /: set MSYS_NO_PATHCONV=1, or write //a/b.md"
        )));
    }
    Ok(())
}

/// Refuses drive paths through a Git installation, including strings nested in JSON values.
pub(crate) fn refuse_git_bash_value(value: &Value) -> Result<(), RepoError> {
    match value {
        Value::String(text) => {
            let bytes = text.as_bytes();
            if bytes.len() >= 3
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && matches!(bytes[2], b'/' | b'\\')
                && runs_through_git_install(&text[3..])
            {
                return Err(RepoError::Invalid(format!(
                    "{text} looks rewritten by Git Bash (it turns /a/b into <Git>/a/b); set MSYS_NO_PATHCONV=1 and run again"
                )));
            }
            if let Ok(parsed) = serde_json::from_str::<Value>(text) {
                refuse_git_bash_value(&parsed)?;
            }
        }
        Value::Array(values) => {
            for value in values {
                refuse_git_bash_value(value)?;
            }
        }
        Value::Object(values) => {
            for value in values.values() {
                refuse_git_bash_value(value)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// A literal MSYS escape is also a protocol-relative URL. Keep the value, but make its meaning
/// explicit so callers do not silently treat a host name as a local ThingWorx path.
pub(crate) fn git_bash_path_note(value: &Value) -> Option<&'static str> {
    let found = match value {
        Value::String(text) => text
            .get(..12)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("//Thingworx/")),
        Value::Array(items) => items.iter().any(|v| git_bash_path_note(v).is_some()),
        Value::Object(items) => items.values().any(|v| git_bash_path_note(v).is_some()),
        _ => false,
    };
    found.then_some("//Thingworx/ is a protocol-relative URL (host Thingworx), not a local server path; use MSYS_NO_PATHCONV=1 with /Thingworx/ and run again")
}

/// A `Git` folder is a Git for Windows install when it sits where installers put it (Program
/// Files, a per-user Programs folder, scoop) or holds the install's own `usr`/`mingw64` tree; a
/// folder that is merely named Git (`D:/data/Git/archive.csv`) is not one.
fn runs_through_git_install(path: &str) -> bool {
    let parts: Vec<&str> = path.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    parts.iter().enumerate().any(|(i, part)| {
        if !part.eq_ignore_ascii_case("git") {
            return false;
        }
        let before = i.checked_sub(1).map(|j| parts[j].to_ascii_lowercase());
        let after = parts.get(i + 1).map(|p| p.to_ascii_lowercase());
        matches!(
            before.as_deref(),
            Some("program files" | "program files (x86)" | "programs" | "apps")
        ) || matches!(
            after.as_deref(),
            Some("usr" | "mingw64" | "mingw32" | "current")
        )
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// From the repository root, `/`-rooted.
    pub path: String,
    pub size: u64,
    /// Epoch milliseconds.
    pub modified: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Listing {
    pub folders: Vec<String>,
    pub files: Vec<File>,
}

fn rows(reply: Option<Value>, what: &str) -> Result<Vec<Value>, RepoError> {
    super::server::info_table_rows(reply.as_ref(), what)
        .cloned()
        .map_err(RepoError::Shape)
}

fn text(row: &Value, key: &str) -> String {
    row.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// One folder, or with `recursive` everything under it, sorted by path.
pub(crate) fn list(
    remote: &dyn Remote,
    repository: &str,
    folder: &str,
    recursive: bool,
) -> Result<Listing, RepoError> {
    list_with_progress(remote, repository, folder, recursive, &NONE)
}

/// Like [`list`], and report one step per folder listed. The total is unknown, because a
/// recursive listing finds folders as it goes. Messages hold folder paths only.
pub(crate) fn list_with_progress(
    remote: &dyn Remote,
    repository: &str,
    folder: &str,
    recursive: bool,
    progress: &dyn Progress,
) -> Result<Listing, RepoError> {
    let folder = remote_path(folder)?;
    let _phase = progress::phase(progress, "listing folders", None);
    let mut listing = Listing::default();
    let mut visited = std::collections::BTreeSet::new();
    let mut pending = vec![folder];
    while let Some(folder) = pending.pop() {
        if !visited.insert(folder.clone()) {
            continue;
        }
        let body = json!({ "path": folder });
        // A path the server lists is where a pull writes, so it is checked like one typed in:
        // no climbing, and under the folder it was listed in.
        let inside = |path: String| -> Result<String, RepoError> {
            let checked = listed_path(&path).map_err(|_| {
                RepoError::Shape(format!(
                    "the server listed {path:?} in {folder}, which leaves the repository"
                ))
            })?;
            let prefix = if folder == "/" {
                "/".to_string()
            } else {
                format!("{folder}/")
            };
            if !checked.starts_with(&prefix) || checked == folder {
                return Err(RepoError::Shape(format!(
                    "the server listed {path:?} in {folder}, which is not inside it"
                )));
            }
            Ok(checked)
        };
        let folders = rows(
            remote
                .service(repository, "ListDirectories", &body)
                .map_err(RepoError::Remote)?,
            "ListDirectories",
        )?;
        for row in &folders {
            let path = inside(text(row, "path"))?;
            if recursive {
                pending.push(path.clone());
            }
            listing.folders.push(path);
        }
        let files = rows(
            remote
                .service(repository, "GetFileListing", &body)
                .map_err(RepoError::Remote)?,
            "GetFileListing",
        )?;
        for row in &files {
            listing.files.push(File {
                path: inside(text(row, "path"))?,
                size: crate::core::number::saturating_u64(
                    row.get("size").and_then(Value::as_f64).unwrap_or(0.0),
                ),
                modified: crate::core::number::saturating_i64(
                    row.get("lastModifiedDate")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0),
                ),
            });
        }
        progress.advance(1);
    }
    listing.folders.sort();
    listing.files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(listing)
}

/// A file's bytes, exactly as stored.
pub(crate) fn get(remote: &dyn Remote, repository: &str, path: &str) -> Result<Vec<u8>, RepoError> {
    let path = remote_path(path)?;
    if path == "/" {
        return Err(RepoError::Invalid(
            "give a file's path, not the repository root".to_string(),
        ));
    }
    remote
        .download(repository, &path)
        .map_err(RepoError::Remote)
}

// ---- single changes, planned before they are made ---------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    File,
    Folder,
}

/// Whether a path exists, and as what. The server answers a missing path with a 404.
pub(crate) fn kind(
    remote: &dyn Remote,
    repository: &str,
    path: &str,
) -> Result<Option<(Kind, u64)>, RepoError> {
    match remote.service(repository, "GetFileInfo", &json!({ "path": path })) {
        Ok(reply) => {
            let row = rows(reply, "GetFileInfo")?.into_iter().next();
            Ok(row.map(|row| {
                let kind = if text(&row, "fileType") == "D" {
                    Kind::Folder
                } else {
                    Kind::File
                };
                (
                    kind,
                    crate::core::number::saturating_u64(
                        row.get("size").and_then(Value::as_f64).unwrap_or(0.0),
                    ),
                )
            }))
        }
        Err(error) if error.is_not_found() => Ok(None),
        Err(error) => Err(RepoError::Remote(error)),
    }
}

/// One change to a repository. Every guard here exists because the server lacks it, as
/// measured on a throwaway repository: SaveBinary overwrites silently, DeleteFolder removes a
/// non-empty folder whole, CreateFolder on an existing folder is a server error, and DeleteFile
/// or DeleteFolder on the other kind is one too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Put {
        path: String,
        bytes: Vec<u8>,
        overwrite: bool,
    },
    Mkdir {
        path: String,
    },
    Remove {
        path: String,
        recursive: bool,
    },
    Move {
        from: String,
        to: String,
        overwrite: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    /// What the change does, in words.
    pub plan: String,
    /// Nothing to do: the repository already says what was asked.
    pub nothing: bool,
    pub applied: bool,
    /// What happened to the local copy under `filerepository/`, when anything did.
    pub local: Option<String>,
}

/// Path rule, in one place. A path typed by a user goes through [`remote_path`], where `\` and
/// `/` both separate segments (Windows users type `\`). A path the server lists goes through
/// `listed_path`, where only `/` separates and `\` belongs to the name. [`checked`] applies the
/// first rule. Push already holds listed-style paths, so it calls `carry_out` and skips `checked`.
///
/// A change with its paths normalised by [`remote_path`]. It refuses a path that leaves the
/// repository and a removal of the repository root. Both adapters and [`change`] rely on it, so
/// the guards live in one place.
pub(crate) fn checked(change: &Change) -> Result<Change, RepoError> {
    Ok(match change {
        Change::Put {
            path,
            bytes,
            overwrite,
        } => Change::Put {
            path: remote_path(path)?,
            bytes: bytes.clone(),
            overwrite: *overwrite,
        },
        Change::Mkdir { path } => Change::Mkdir {
            path: remote_path(path)?,
        },
        Change::Remove { path, recursive } => {
            let path = remote_path(path)?;
            if path == "/" {
                return Err(RepoError::Invalid(
                    "the repository root cannot be deleted".to_string(),
                ));
            }
            Change::Remove {
                path,
                recursive: *recursive,
            }
        }
        Change::Move {
            from,
            to,
            overwrite,
        } => Change::Move {
            from: remote_path(from)?,
            to: remote_path(to)?,
            overwrite: *overwrite,
        },
    })
}

/// The bytes of a local file that a put uploads, from anywhere the user names. The CLI uses it:
/// its user chooses the file. An agent must not, so MCP calls [`read_solution_file`] instead.
pub fn read_file(file: &Path) -> Result<Vec<u8>, RepoError> {
    std::fs::read(file).map_err(|e| RepoError::Local {
        path: file.to_path_buf(),
        why: e.to_string(),
    })
}

/// The bytes of a local file that a put uploads, from inside the solution only. A path that
/// climbs out or follows a link out is refused.
pub fn read_solution_file(solution_root: &Path, local: &str) -> Result<Vec<u8>, RepoError> {
    let failed = |why: String| RepoError::Local {
        path: PathBuf::from(local),
        why,
    };
    let real =
        std::fs::canonicalize(solution_root.join(local)).map_err(|e| failed(e.to_string()))?;
    let root = std::fs::canonicalize(solution_root).map_err(|e| failed(e.to_string()))?;
    if !real.starts_with(&root) {
        return Err(RepoError::Invalid(format!(
            "{local} is outside the solution"
        )));
    }
    std::fs::read(&real).map_err(|e| failed(e.to_string()))
}

/// Check a change against the repository, and unless `apply`, stop at the plan. Applied, the
/// result is read back: an upload must download as the same bytes, a removed path must be
/// gone, a moved file must be at its target and not at its source.
pub(crate) fn change(
    remote: &dyn Remote,
    repository: &str,
    change: &Change,
    apply: bool,
) -> Result<Planned, RepoError> {
    carry_out(remote, repository, &checked(change)?, apply)
}

/// [`change`] for paths already checked (see the path rule at [`checked`]).
fn carry_out(
    remote: &dyn Remote,
    repository: &str,
    change: &Change,
    apply: bool,
) -> Result<Planned, RepoError> {
    let refuse = |why: String| Err(RepoError::Invalid(format!("{why}; nothing was sent")));
    let mut planned_kind = None;
    let (plan, nothing) = match change {
        Change::Put {
            path,
            bytes,
            overwrite,
        } => match kind(remote, repository, path)? {
            Some((Kind::Folder, _)) => return refuse(format!("{path} is a folder")),
            Some((Kind::File, size)) if !overwrite => {
                return refuse(format!(
                    "{path} exists ({size} bytes); pass --overwrite to replace it"
                ))
            }
            Some((Kind::File, size)) => (
                format!("replace {path} ({size} bytes) with {} bytes", bytes.len()),
                false,
            ),
            None => (format!("upload {} bytes to {path}", bytes.len()), false),
        },
        Change::Mkdir { path } => match kind(remote, repository, path)? {
            Some((Kind::Folder, _)) => (format!("{path} already exists"), true),
            Some((Kind::File, _)) => return refuse(format!("{path} is a file")),
            None => (format!("create the folder {path}"), false),
        },
        Change::Remove { path, recursive } => match kind(remote, repository, path)? {
            None => return refuse(format!("{path} does not exist")),
            Some((Kind::File, size)) => {
                planned_kind = Some(Kind::File);
                (format!("delete {path} ({size} bytes)"), false)
            }
            Some((Kind::Folder, _)) => {
                planned_kind = Some(Kind::Folder);
                let inside = list(remote, repository, path, true)?;
                let (files, folders) = (inside.files.len(), inside.folders.len());
                if files + folders > 0 && !recursive {
                    return refuse(format!(
                        "{path} holds {files} file(s) and {folders} folder(s); pass --recursive to delete them all"
                    ));
                }
                (format!("delete the folder {path} with {files} file(s) and {folders} folder(s) in it"), false)
            }
        },
        Change::Move {
            from,
            to,
            overwrite,
        } => {
            match kind(remote, repository, from)? {
                None => return refuse(format!("{from} does not exist")),
                Some((Kind::Folder, _)) => {
                    return refuse(format!("{from} is a folder; only files can be moved"))
                }
                Some((Kind::File, _)) => {}
            }
            match kind(remote, repository, to)? {
                Some((Kind::Folder, _)) => {
                    return refuse(format!(
                        "{to} is a folder; give the file's new path, such as {to}/name"
                    ))
                }
                Some((Kind::File, size)) if !overwrite => {
                    return refuse(format!(
                        "{to} exists ({size} bytes); pass --overwrite to replace it"
                    ))
                }
                Some((Kind::File, _)) => (format!("move {from} to {to}, replacing it"), false),
                None => (format!("move {from} to {to}"), false),
            }
        }
    };
    if !apply || nothing {
        return Ok(Planned {
            plan,
            nothing,
            applied: false,
            local: None,
        });
    }
    let sent = |service: &str, body: Value| {
        remote
            .service(repository, service, &body)
            .map(|_| ())
            .map_err(RepoError::Remote)
    };
    let failed = |why: String| Err(RepoError::Shape(format!("{plan} was sent, but {why}")));
    match change {
        Change::Put { path, bytes, .. } => {
            use base64::Engine;
            sent(
                "SaveBinary",
                json!({ "path": path, "content": base64::engine::general_purpose::STANDARD.encode(bytes) }),
            )?;
            if remote
                .download(repository, path)
                .map_err(RepoError::Remote)?
                != *bytes
            {
                return failed(format!("{path} does not download as the bytes sent"));
            }
        }
        Change::Mkdir { path } => {
            sent("CreateFolder", json!({ "path": path }))?;
            if kind(remote, repository, path)?.map(|(k, _)| k) != Some(Kind::Folder) {
                return failed(format!("{path} is not a folder afterwards"));
            }
        }
        Change::Remove { path, .. } => {
            // The kind the plan checked, not a second look: a file replaced by a full folder
            // in between must not be deleted as a folder without --recursive.
            let service = match planned_kind {
                Some(Kind::Folder) => "DeleteFolder",
                _ => "DeleteFile",
            };
            if kind(remote, repository, path)?.map(|(k, _)| k) != planned_kind {
                return Err(RepoError::Invalid(format!(
                    "{path} changed since the plan was made; nothing was sent, plan again"
                )));
            }
            sent(service, json!({ "path": path }))?;
            if kind(remote, repository, path)?.is_some() {
                return failed(format!("{path} still exists"));
            }
        }
        Change::Move {
            from,
            to,
            overwrite,
        } => {
            sent(
                "MoveFile",
                json!({ "sourcePath": from, "targetPath": to, "overwrite": overwrite }),
            )?;
            if kind(remote, repository, from)?.is_some() || kind(remote, repository, to)?.is_none()
            {
                return failed(format!("{to} is not there, or {from} still is"));
            }
        }
    }
    Ok(Planned {
        plan,
        nothing,
        applied: true,
        local: None,
    })
}

// ---- status: a local tree against the server -------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Same,
    Differs,
    LocalOnly,
    RemoteOnly,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            State::Same => "same",
            State::Differs => "differs",
            State::LocalOnly => "local-only",
            State::RemoteOnly => "remote-only",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compared {
    pub path: String,
    pub state: State,
    pub local_size: Option<u64>,
    pub remote_size: Option<u64>,
}

/// Whether a file or folder name is outside the repository tree: a leading `.` marks it hidden.
/// The local walk and the server listing both use this rule, so a hidden file is never one-sided.
fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

/// Every file under a local folder, by its `/`-rooted path relative to it. Hidden files and
/// folders (see [`is_hidden`]) are not repository content.
pub(crate) fn local_files(root: &Path) -> Result<BTreeMap<String, PathBuf>, RepoError> {
    let mut found = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(folder) = pending.pop() {
        let entries = std::fs::read_dir(&folder).map_err(|e| RepoError::Local {
            path: folder.clone(),
            why: e.to_string(),
        })?;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_hidden(&name) {
                continue;
            }
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() {
                let relative = path.strip_prefix(root).expect("walked from root");
                // Join the components rather than replace `\`: on Unix a `\` belongs to the name.
                let key = relative.components().fold(String::new(), |mut key, part| {
                    key.push('/');
                    key.push_str(&part.as_os_str().to_string_lossy());
                    key
                });
                found.insert(key, path);
            }
        }
    }
    Ok(found)
}

/// [`status_with_progress`] without a progress reporter.
#[cfg(test)]
pub(crate) fn status(
    remote: &dyn Remote,
    repository: &str,
    local_root: &Path,
) -> Result<Vec<Compared>, RepoError> {
    status_with_progress(remote, repository, local_root, &NONE)
}

/// The local tree against the server's, file by file. Sizes decide first; equal sizes are
/// settled by downloading and hashing, so `same` means the same bytes.
///
/// It reports the listing, then one step per file downloaded to settle equal sizes. Messages hold
/// paths only.
pub(crate) fn status_with_progress(
    remote: &dyn Remote,
    repository: &str,
    local_root: &Path,
    progress: &dyn Progress,
) -> Result<Vec<Compared>, RepoError> {
    let local = if local_root.is_dir() {
        local_files(local_root)?
    } else {
        BTreeMap::new()
    };
    let remote_files: BTreeMap<String, u64> =
        list_with_progress(remote, repository, "/", true, progress)?
            .files
            .into_iter()
            .filter(|file| !file.path.split('/').any(is_hidden))
            .map(|file| (file.path, file.size))
            .collect();
    let mut paths: Vec<&String> = local.keys().chain(remote_files.keys()).collect();
    paths.sort();
    paths.dedup();
    let mut out = Vec::new();
    // Equal sizes are settled by content, downloaded in parallel: a tree of thumbnails is
    // mostly equal sizes, and one at a time took 8.5 s for 28 files.
    let mut to_hash: Vec<usize> = Vec::new();
    for path in paths {
        let local_size = match local.get(path) {
            Some(file) => Some(
                std::fs::metadata(file)
                    .map_err(|e| RepoError::Local {
                        path: file.clone(),
                        why: e.to_string(),
                    })?
                    .len(),
            ),
            None => None,
        };
        let remote_size = remote_files.get(path).copied();
        let state = match (local_size, remote_size) {
            (Some(_), None) => State::LocalOnly,
            (None, Some(_)) => State::RemoteOnly,
            (Some(l), Some(r)) if l != r => State::Differs,
            (Some(_), Some(_)) => {
                to_hash.push(out.len());
                State::Same
            }
            (None, None) => continue,
        };
        out.push(Compared {
            path: path.clone(),
            state,
            local_size,
            remote_size,
        });
    }
    let _phase = progress::phase(progress, "comparing files", Some(to_hash.len() as u64));
    let verdicts =
        super::parallel::map_progress(&to_hash, progress, |&at| -> Result<bool, RepoError> {
            let path = &out[at].path;
            let file = &local[path];
            let mine = std::fs::read(file).map_err(|e| RepoError::Local {
                path: file.clone(),
                why: e.to_string(),
            })?;
            let theirs = remote
                .download(repository, path)
                .map_err(RepoError::Remote)?;
            Ok(Sha256::digest(&mine) == Sha256::digest(&theirs))
        });
    for (at, verdict) in to_hash.into_iter().zip(verdicts) {
        if !verdict? {
            out[at].state = State::Differs;
        }
    }
    Ok(out)
}

// ---- tree sync -------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// The local tree to the server.
    Push,
    /// The server to the local tree.
    Pull,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Synced {
    /// Paths copied, or to be copied by a plan.
    pub copied: Vec<String>,
    /// Paths on the far side only, which a sync never deletes.
    pub left: Vec<String>,
    pub same: usize,
    pub(crate) applied: bool,
}

/// [`sync_with_progress`] without a progress reporter.
#[cfg(test)]
pub(crate) fn sync(
    remote: &dyn Remote,
    repository: &str,
    local_root: &Path,
    direction: Direction,
    overwrite: bool,
    apply: bool,
    lock: Option<&WorkspaceLock>,
) -> Result<Synced, RepoError> {
    sync_with_progress(
        remote, repository, local_root, direction, overwrite, apply, lock, &NONE,
    )
}

/// Copy what one side has that the other lacks, or holds differently. Never deletes, on
/// either side: a file present only where the copy goes is reported in `left`. A file that
/// differs on both sides is a conflict, and any conflict refuses the whole sync unless
/// `overwrite`, so a sync never half-happens over a decision nobody made.
///
/// An applied pull writes under `lock`, the workspace's lock, and `local_root` must be inside
/// that workspace: every file is downloaded first, then all are written as one transaction.
///
/// It reports the status steps, then one step per file copied.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_with_progress(
    remote: &dyn Remote,
    repository: &str,
    local_root: &Path,
    direction: Direction,
    overwrite: bool,
    apply: bool,
    lock: Option<&WorkspaceLock>,
    progress: &dyn Progress,
) -> Result<Synced, RepoError> {
    if direction == Direction::Pull && apply {
        let lock = lock.ok_or_else(|| {
            RepoError::Invalid("an applied pull needs the workspace lock".to_string())
        })?;
        crate::core::transaction::check_inside(lock.root(), local_root).map_err(|why| {
            RepoError::Local {
                path: local_root.to_path_buf(),
                why: format!(
                    "{why}; [repositories] root must be a folder inside the solution for a pull"
                ),
            }
        })?;
    }
    let compared = status_with_progress(remote, repository, local_root, progress)?;
    let (source_only, target_only) = match direction {
        Direction::Push => (State::LocalOnly, State::RemoteOnly),
        Direction::Pull => (State::RemoteOnly, State::LocalOnly),
    };
    // Two server paths that differ only in case are one file on Windows and macOS: a pull would
    // write both there and keep whichever came last, and a checkout of the solution would fail
    // the same way on such a machine. Refuse rather than lose one.
    if direction == Direction::Pull {
        let clashes = case_clashes(&compared);
        if !clashes.is_empty() {
            return Err(RepoError::Invalid(format!(
                "paths that differ only in case ({}) are one file or folder on Windows and macOS; \
                 rename one on the server or locally; nothing was copied",
                clashes.join("; ")
            )));
        }
    }
    let conflicts: Vec<&str> = compared
        .iter()
        .filter(|c| c.state == State::Differs)
        .map(|c| c.path.as_str())
        .collect();
    if !conflicts.is_empty() && !overwrite {
        return Err(RepoError::Invalid(format!(
            "{} file(s) differ on both sides ({}); pass --overwrite to replace the {} copies; nothing was copied",
            conflicts.len(),
            conflicts.iter().take(5).copied().collect::<Vec<_>>().join(", "),
            if direction == Direction::Push { "server's" } else { "local" }
        )));
    }
    let mut synced = Synced {
        same: compared.iter().filter(|c| c.state == State::Same).count(),
        ..Synced::default()
    };
    // Each differing file with the size the comparison saw locally.
    let mut differs: BTreeMap<String, Option<u64>> = BTreeMap::new();
    for item in &compared {
        if item.state == source_only || item.state == State::Differs {
            synced.copied.push(item.path.clone());
            if item.state == State::Differs {
                differs.insert(item.path.clone(), item.local_size);
            }
        } else if item.state == target_only {
            synced.left.push(item.path.clone());
        }
    }
    // A pull writes through the workspace transaction, which stores `/` only. A `\` in a server
    // name would land as a folder, so the pull refuses it in the plan and in the apply.
    if direction == Direction::Pull {
        if let Some(path) = synced.copied.iter().find(|path| path.contains('\\')) {
            return Err(RepoError::Invalid(format!(
                "{path} holds a backslash, which a pull cannot write as one file name; \
                 rename it on the server; nothing was copied"
            )));
        }
    }
    if !apply {
        return Ok(synced);
    }
    let _phase = progress::phase(progress, "copying files", Some(synced.copied.len() as u64));
    if direction == Direction::Pull {
        let lock = lock.expect("checked before the comparison");
        pull_all(
            remote,
            repository,
            local_root,
            &synced.copied,
            &differs,
            lock,
            progress,
        )?;
        synced.applied = true;
        return Ok(synced);
    }
    let local = local_files(local_root)?;
    let mut done: Vec<String> = Vec::new();
    for path in &synced.copied {
        let result = push_one(
            remote,
            repository,
            &local[path],
            path,
            differs.contains_key(path),
        );
        if let Err(error) = result {
            return Err(RepoError::Invalid(format!(
                "{} of {} file(s) were copied before {path} failed ({error}); copied: {}",
                done.len(),
                synced.copied.len(),
                if done.is_empty() {
                    "none".to_string()
                } else {
                    done.join(", ")
                }
            )));
        }
        done.push(path.clone());
        progress.advance(1);
    }
    synced.applied = true;
    Ok(synced)
}

/// Pairs a pull would write to one place on a case-insensitive filesystem: a server path and any
/// other path, the server's or a local one, equal apart from case, or one naming a folder of the
/// other apart from case (`/A` and `/a/x`). Unicode normalisation (a macOS volume storing `é`
/// decomposed) is not compared.
fn case_clashes(compared: &[Compared]) -> Vec<String> {
    let lowered: Vec<(String, &Compared)> = compared
        .iter()
        .map(|item| (item.path.to_lowercase(), item))
        .collect();
    let mut clashes = Vec::new();
    for (index, (lower, item)) in lowered.iter().enumerate() {
        for (other_lower, other) in &lowered[index + 1..] {
            // Only what the pull writes can clash; two local files are the local disk's business.
            if item.state == State::LocalOnly && other.state == State::LocalOnly {
                continue;
            }
            let same = lower == other_lower;
            let nested = other_lower.starts_with(&format!("{lower}/"))
                && !other.path.starts_with(&format!("{}/", item.path))
                || lower.starts_with(&format!("{other_lower}/"))
                    && !item.path.starts_with(&format!("{}/", other.path));
            if same || nested {
                clashes.push(format!("{} and {}", item.path, other.path));
            }
        }
    }
    clashes
}

/// One file of a push. It replaces a server file only when the plan found it differing: one
/// that appeared since is not overwritten.
fn push_one(
    remote: &dyn Remote,
    repository: &str,
    local: &Path,
    path: &str,
    planned_differing: bool,
) -> Result<(), RepoError> {
    let path = listed_path(path)?;
    let bytes = std::fs::read(local).map_err(|e| RepoError::Local {
        path: local.to_path_buf(),
        why: e.to_string(),
    })?;
    carry_out(
        remote,
        repository,
        &Change::Put {
            path,
            bytes,
            overwrite: planned_differing,
        },
        true,
    )?;
    Ok(())
}

/// Download every file a pull copies, then write them all in one transaction: a failed
/// download or a failed write leaves the local tree as it was, and a process killed midway is
/// finished or undone by the next command to take the lock. The downloads are held in memory
/// until written. A file planned as new locally must still not exist when written. A file
/// planned as differing is read before the first download, must still have the size the
/// comparison saw, and must still hold those bytes when it is replaced. Links are never written
/// through.
fn pull_all(
    remote: &dyn Remote,
    repository: &str,
    local_root: &Path,
    copied: &[String],
    differs: &BTreeMap<String, Option<u64>>,
    lock: &WorkspaceLock,
    progress: &dyn Progress,
) -> Result<(), RepoError> {
    let nothing = |why: String| RepoError::Invalid(format!("{why}; nothing was copied"));
    let mut before: BTreeMap<&str, Vec<u8>> = BTreeMap::new();
    for (listed, size) in differs {
        let local = local_file(local_root, &listed_path(listed)?);
        let bytes = std::fs::read(&local).map_err(|e| RepoError::Local {
            path: local.clone(),
            why: e.to_string(),
        })?;
        if Some(bytes.len() as u64) != *size {
            return Err(nothing(format!(
                "{listed} changed locally since it was compared"
            )));
        }
        before.insert(listed, bytes);
    }
    let mut transaction = Transaction::new(lock.root(), "repo pull");
    for listed in copied {
        let path = listed_path(listed)?;
        let local = local_file(local_root, &path);
        let bytes = remote
            .download(repository, &path)
            .map_err(|error| nothing(format!("downloading {path} failed ({error})")))?;
        match before.get(listed.as_str()) {
            Some(held) => transaction.replace_file(&local, held, bytes),
            None => transaction.create_file(&local, bytes),
        }
        .map_err(|error| nothing(format!("{path}: {error}")))?;
        progress.advance(1);
    }
    transaction.apply(lock).map_err(|error| {
        if error.changed_nothing() {
            nothing(error.to_string())
        } else if error.installed_everything() {
            RepoError::Invalid(format!("every pulled file was written: {error}"))
        } else {
            RepoError::Invalid(format!("the pull was left part-written: {error}"))
        }
    })?;
    Ok(())
}

/// Where a checked repository path lives under the local tree.
fn local_file(local_root: &Path, path: &str) -> PathBuf {
    local_root.join(
        path.trim_start_matches('/')
            .replace('/', std::path::MAIN_SEPARATOR_STR),
    )
}

/// A file's SHA-256, as lowercase hex.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    super::normalise::hex(&Sha256::digest(bytes))
}

/// Where a repository's tree is kept in a solution: `<root>/<repository>/`.
pub(crate) fn local_root(
    solution_root: &Path,
    configured: Option<&str>,
    repository: &str,
) -> PathBuf {
    solution_root
        .join(configured.unwrap_or(DEFAULT_ROOT))
        .join(repository)
}

impl Coded for RepoError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Remote(error) => error.code(),
            Self::Shape(_) => ErrorCode::InvalidData,
            Self::Invalid(_) => ErrorCode::InvalidArguments,
            Self::Local { .. } => ErrorCode::IoError,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A repository held in memory, answering as the platform was observed to.
    struct Fake {
        files: BTreeMap<String, Vec<u8>>,
        downloads: AtomicUsize,
    }

    impl Fake {
        fn with(files: &[(&str, &[u8])]) -> Self {
            Fake {
                files: files
                    .iter()
                    .map(|(p, b)| (p.to_string(), b.to_vec()))
                    .collect(),
                downloads: AtomicUsize::new(0),
            }
        }

        fn folders(&self) -> Vec<String> {
            let mut out: Vec<String> = Vec::new();
            for path in self.files.keys() {
                let mut parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
                parts.pop();
                for depth in 1..=parts.len() {
                    let folder = format!("/{}", parts[..depth].join("/"));
                    if !out.contains(&folder) {
                        out.push(folder);
                    }
                }
            }
            out
        }
    }

    fn parent(path: &str) -> String {
        match path.rfind('/') {
            Some(0) | None => "/".to_string(),
            Some(at) => path[..at].to_string(),
        }
    }

    impl Remote for Fake {
        fn service(
            &self,
            _: &str,
            service: &str,
            body: &Value,
        ) -> Result<Option<Value>, ServerError> {
            let folder = body["path"].as_str().unwrap().to_string();
            let rows: Vec<Value> = match service {
                "ListDirectories" => self
                    .folders()
                    .into_iter()
                    .filter(|f| parent(f) == folder)
                    .map(|f| json!({ "path": f, "name": f.rsplit('/').next() }))
                    .collect(),
                "GetFileListing" => self
                    .files
                    .iter()
                    .filter(|(p, _)| parent(p) == folder)
                    .map(|(p, b)| json!({ "path": p, "size": b.len() as f64, "lastModifiedDate": 1.0, "fileType": "F" }))
                    .collect(),
                other => panic!("unexpected {other}"),
            };
            Ok(Some(json!({ "rows": rows })))
        }

        fn download(&self, _: &str, path: &str) -> Result<Vec<u8>, ServerError> {
            self.downloads.fetch_add(1, Ordering::SeqCst);
            Ok(self.files[path].clone())
        }

        fn repositories(&self) -> Result<Vec<String>, ServerError> {
            Ok(vec!["R".into()])
        }
    }

    /// A repository that changes, behaving as the platform was measured to: SaveBinary
    /// overwrites, DeleteFolder removes everything under it, the wrong delete for the kind is a
    /// server error, and a missing path is a 404.
    pub(crate) struct Live {
        files: std::sync::Mutex<BTreeMap<String, Vec<u8>>>,
        folders: std::sync::Mutex<Vec<String>>,
        writes: std::sync::Mutex<Vec<String>>,
    }

    impl Live {
        pub(crate) fn with(files: &[(&str, &[u8])], folders: &[&str]) -> Self {
            Live {
                files: std::sync::Mutex::new(
                    files
                        .iter()
                        .map(|(p, b)| (p.to_string(), b.to_vec()))
                        .collect(),
                ),
                folders: std::sync::Mutex::new(folders.iter().map(|f| f.to_string()).collect()),
                writes: std::sync::Mutex::new(Vec::new()),
            }
        }
    }

    fn http(status: u16) -> ServerError {
        ServerError::Http {
            method: crate::core::server::Method::Post,
            status,
            url: "u".into(),
            body: String::new(),
        }
    }

    impl Remote for Live {
        fn service(
            &self,
            _: &str,
            service: &str,
            body: &Value,
        ) -> Result<Option<Value>, ServerError> {
            let mut files = self.files.lock().unwrap();
            let mut folders = self.folders.lock().unwrap();
            let path = |key: &str| body[key].as_str().unwrap_or_default().to_string();
            if !matches!(
                service,
                "GetFileInfo" | "ListDirectories" | "GetFileListing"
            ) {
                self.writes.lock().unwrap().push(service.to_string());
            }
            match service {
                "GetFileInfo" => {
                    let p = path("path");
                    if let Some(bytes) = files.get(&p) {
                        Ok(Some(
                            json!({ "rows": [{ "path": p, "fileType": "F", "size": bytes.len() as f64 }] }),
                        ))
                    } else if folders.contains(&p) {
                        Ok(Some(
                            json!({ "rows": [{ "path": p, "fileType": "D", "size": 0.0 }] }),
                        ))
                    } else {
                        Err(http(404))
                    }
                }
                "ListDirectories" => {
                    let p = path("path");
                    let rows: Vec<Value> = folders
                        .iter()
                        .filter(|f| parent(f) == p)
                        .map(|f| json!({ "path": f }))
                        .collect();
                    Ok(Some(json!({ "rows": rows })))
                }
                "GetFileListing" => {
                    let p = path("path");
                    let rows: Vec<Value> = files
                        .iter()
                        .filter(|(f, _)| parent(f) == p)
                        .map(|(f, b)| json!({ "path": f, "size": b.len() as f64 }))
                        .collect();
                    Ok(Some(json!({ "rows": rows })))
                }
                "SaveBinary" => {
                    use base64::Engine;
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(path("content"))
                        .unwrap();
                    files.insert(path("path"), bytes);
                    Ok(None)
                }
                "CreateFolder" if folders.contains(&path("path")) => Err(http(500)),
                "CreateFolder" => {
                    folders.push(path("path"));
                    Ok(None)
                }
                "DeleteFile" if files.remove(&path("path")).is_some() => Ok(None),
                "DeleteFile" => Err(http(500)),
                "DeleteFolder" if folders.contains(&path("path")) => {
                    let p = path("path");
                    files.retain(|f, _| !f.starts_with(&format!("{p}/")));
                    folders.retain(|f| f != &p && !f.starts_with(&format!("{p}/")));
                    Ok(None)
                }
                "DeleteFolder" => Err(http(500)),
                "MoveFile" => {
                    let (from, to) = (path("sourcePath"), path("targetPath"));
                    if files.contains_key(&to) && !body["overwrite"].as_bool().unwrap_or(false) {
                        return Err(http(406));
                    }
                    let bytes = files.remove(&from).ok_or_else(|| http(404))?;
                    files.insert(to, bytes);
                    Ok(None)
                }
                other => panic!("unexpected {other}"),
            }
        }

        fn download(&self, _: &str, path: &str) -> Result<Vec<u8>, ServerError> {
            self.files
                .lock()
                .unwrap()
                .get(path)
                .cloned()
                .ok_or_else(|| http(404))
        }

        fn repositories(&self) -> Result<Vec<String>, ServerError> {
            Ok(Vec::new())
        }
    }

    #[test]
    fn git_bash_values_are_refused_without_rejecting_other_windows_paths() {
        for path in [
            "C:/Program Files/Git/Thingworx/MediaEntities/X",
            r"c:\Tools\gIt\usr\share",
            "Z:/Tools/GIT/mingw64/share",
            "C:/Users/me/AppData/Local/Programs/Git/Thingworx/X",
        ] {
            let error = refuse_git_bash_value(&json!({"rows":[{"value":path}]})).unwrap_err();
            assert!(error.to_string().contains("MSYS_NO_PATHCONV=1"));
        }
        for path in [
            "D:/data/file.csv",
            "D:/data/Git/archive.csv",
            "C:/git/project/data.csv",
            "/Thingworx/MediaEntities/X",
            "C:/GitHub/file",
            "/Git/file",
        ] {
            refuse_git_bash_value(&json!(path)).unwrap();
        }
    }

    #[test]
    fn a_change_is_a_plan_unless_applied_and_is_read_back_when_it_is() {
        let live = Live::with(&[], &[]);
        let put = Change::Put {
            path: "/A/new.bin".into(),
            bytes: b"bytes".to_vec(),
            overwrite: false,
        };
        let planned = change(&live, "R", &put, false).unwrap();
        assert_eq!(planned.plan, "upload 5 bytes to /A/new.bin");
        assert!(
            live.writes.lock().unwrap().is_empty(),
            "a plan sends nothing"
        );
        assert!(change(&live, "R", &put, true).unwrap().applied);
        assert_eq!(live.files.lock().unwrap()["/A/new.bin"], b"bytes");
    }

    #[test]
    fn nothing_is_overwritten_without_being_asked() {
        let live = Live::with(&[("/a.bin", b"old"), ("/b.bin", b"b")], &[]);
        let put = Change::Put {
            path: "/a.bin".into(),
            bytes: b"new".to_vec(),
            overwrite: false,
        };
        let error = change(&live, "R", &put, true).unwrap_err();
        assert!(error.to_string().contains("pass --overwrite"), "{error}");
        let mv = Change::Move {
            from: "/b.bin".into(),
            to: "/a.bin".into(),
            overwrite: false,
        };
        assert!(change(&live, "R", &mv, true).is_err());
        assert!(live.writes.lock().unwrap().is_empty());
        assert_eq!(live.files.lock().unwrap()["/a.bin"], b"old");

        let put = Change::Put {
            path: "/a.bin".into(),
            bytes: b"new".to_vec(),
            overwrite: true,
        };
        assert_eq!(
            change(&live, "R", &put, true).unwrap().plan,
            "replace /a.bin (3 bytes) with 3 bytes"
        );
        let mv = Change::Move {
            from: "/b.bin".into(),
            to: "/c.bin".into(),
            overwrite: false,
        };
        change(&live, "R", &mv, true).unwrap();
        assert!(live.files.lock().unwrap().contains_key("/c.bin"));
    }

    #[test]
    fn a_folder_with_content_is_deleted_only_when_that_is_asked_for() {
        let live = Live::with(&[("/F/a.bin", b"a"), ("/F/G/b.bin", b"b")], &["/F", "/F/G"]);
        let error = change(
            &live,
            "R",
            &Change::Remove {
                path: "/F".into(),
                recursive: false,
            },
            true,
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("2 file(s) and 1 folder(s)"),
            "{error}"
        );
        assert!(live.writes.lock().unwrap().is_empty());
        change(
            &live,
            "R",
            &Change::Remove {
                path: "/F".into(),
                recursive: true,
            },
            true,
        )
        .unwrap();
        assert!(live.files.lock().unwrap().is_empty());
        // A file is deleted as a file, which the server requires.
        let live = Live::with(&[("/x.bin", b"x")], &[]);
        change(
            &live,
            "R",
            &Change::Remove {
                path: "/x.bin".into(),
                recursive: false,
            },
            true,
        )
        .unwrap();
        assert_eq!(*live.writes.lock().unwrap(), ["DeleteFile"]);
    }

    /// The lock of the workspace a test tree stands for.
    fn lock(dir: &Path) -> WorkspaceLock {
        crate::core::lock::acquire(dir, "test", &[]).unwrap()
    }

    fn tree(files: &[(&str, &[u8])]) -> (tempfile::TempDir, PathBuf) {
        let dir_guard = tempfile::Builder::new()
            .prefix("twaco-sync-")
            .tempdir()
            .unwrap();
        let dir = dir_guard.path().to_path_buf();
        for (path, bytes) in files {
            let file = dir.join(path.trim_start_matches('/'));
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, bytes).unwrap();
        }
        std::fs::create_dir_all(&dir).unwrap();
        (dir_guard, dir)
    }

    #[test]
    fn push_copies_what_is_new_and_never_deletes() {
        let (_dir, dir) = tree(&[("/same.bin", b"s"), ("/A/new.bin", b"n")]);
        let live = Live::with(&[("/same.bin", b"s"), ("/server-only.bin", b"r")], &[]);
        let plan = sync(&live, "R", &dir, Direction::Push, false, false, None).unwrap();
        assert_eq!(
            (plan.copied.clone(), plan.left.clone(), plan.same),
            (
                vec!["/A/new.bin".to_string()],
                vec!["/server-only.bin".to_string()],
                1
            )
        );
        assert!(
            live.writes.lock().unwrap().is_empty(),
            "a plan sends nothing"
        );
        sync(&live, "R", &dir, Direction::Push, false, true, None).unwrap();
        let files = live.files.lock().unwrap();
        assert_eq!(files["/A/new.bin"], b"n");
        assert!(files.contains_key("/server-only.bin"), "never deleted");
    }

    #[test]
    fn pull_writes_what_is_new_locally_and_never_deletes() {
        let (_dir, dir) = tree(&[("/local-only.bin", b"l")]);
        let live = Live::with(&[("/B/deep/r.bin", b"remote")], &["/B", "/B/deep"]);
        sync(
            &live,
            "R",
            &dir,
            Direction::Pull,
            false,
            true,
            Some(&lock(&dir)),
        )
        .unwrap();
        assert_eq!(std::fs::read(dir.join("B/deep/r.bin")).unwrap(), b"remote");
        assert!(dir.join("local-only.bin").exists(), "never deleted");
    }

    #[test]
    fn a_hidden_server_file_is_not_repository_content_so_a_second_pull_succeeds() {
        let (_dir, dir) = tree(&[]);
        let live = Live::with(
            &[
                ("/.keep", b"k"),
                ("/A/.x", b"x"),
                ("/.git/f", b"g"),
                ("/A/b", b"b"),
            ],
            &["/A", "/.git"],
        );
        for _ in 0..2 {
            sync(
                &live,
                "R",
                &dir,
                Direction::Pull,
                false,
                true,
                Some(&lock(&dir)),
            )
            .unwrap();
        }
        assert_eq!(std::fs::read(dir.join("A/b")).unwrap(), b"b");
        assert!(!dir.join(".keep").exists());
        let states: Vec<String> = status(&live, "R", &dir)
            .unwrap()
            .into_iter()
            .map(|c| format!("{} {}", c.state.label(), c.path))
            .collect();
        assert_eq!(states, ["same /A/b"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_backslash_in_a_file_name_is_part_of_the_name_for_a_push() {
        let (_dir, dir) = tree(&[("/a\\b.bin", b"local"), ("/A/c.bin", b"c")]);
        let live = Live::with(&[], &["/A"]);
        sync(&live, "R", &dir, Direction::Push, false, true, None).unwrap();
        {
            let files = live.files.lock().unwrap();
            assert_eq!(files["/a\\b.bin"], b"local");
            assert_eq!(files["/A/c.bin"], b"c");
        }
        let states = status(&live, "R", &dir).unwrap();
        assert!(states.iter().all(|c| c.state == State::Same), "{states:?}");
    }

    #[test]
    fn a_server_name_with_a_backslash_is_listed_and_compared_on_every_platform() {
        let (_dir, dir) = tree(&[]);
        let live = Live::with(&[("/s\\t.bin", b"remote"), ("/A/u\\v.bin", b"r")], &["/A"]);
        let listing = list(&live, "R", "/", true).unwrap();
        let names: Vec<&str> = listing.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(names, ["/A/u\\v.bin", "/s\\t.bin"]);
        let states = status(&live, "R", &dir).unwrap();
        assert!(
            states.iter().all(|c| c.state == State::RemoteOnly),
            "{states:?}"
        );
        let plan = sync(&live, "R", &dir, Direction::Push, false, false, None).unwrap();
        assert_eq!(plan.left.len(), 2, "a push leaves them alone");
    }

    #[test]
    fn a_pull_refuses_a_server_name_with_a_backslash_instead_of_nesting_it() {
        let (_dir, dir) = tree(&[]);
        let live = Live::with(&[("/s\\t.bin", b"remote"), ("/ok.bin", b"ok")], &[]);
        for apply in [false, true] {
            let error = sync(
                &live,
                "R",
                &dir,
                Direction::Pull,
                false,
                apply,
                Some(&lock(&dir)),
            )
            .unwrap_err();
            assert!(error.to_string().contains("backslash"), "{error}");
        }
        assert!(!dir.join("s").exists());
        assert!(!dir.join("ok.bin").exists(), "nothing was copied");
    }

    #[test]
    fn a_change_guards_its_paths_for_every_caller() {
        let live = Live::with(&[("/a.bin", b"a")], &["/F"]);
        let removal = |path: &str| Change::Remove {
            path: path.into(),
            recursive: true,
        };
        for root in ["/", "", "\\", "//"] {
            let error = change(&live, "R", &removal(root), true).unwrap_err();
            assert!(error.to_string().contains("repository root"), "{root:?}");
        }
        assert!(live.files.lock().unwrap().contains_key("/a.bin"));
        let climbing = change(&live, "R", &removal("/F/../.."), false).unwrap_err();
        assert!(climbing.to_string().contains("leaves the repository"));
        let planned = change(&live, "R", &removal("a.bin"), false).unwrap();
        assert!(planned.plan.contains("/a.bin"), "{}", planned.plan);
        let moved = Change::Move {
            from: "\\a.bin".into(),
            to: "F\\b.bin".into(),
            overwrite: false,
        };
        change(&live, "R", &moved, true).unwrap();
        assert!(live.files.lock().unwrap().contains_key("/F/b.bin"));
    }

    #[test]
    fn an_upload_from_an_agent_must_be_inside_the_solution_but_a_users_may_not_be() {
        let (_outer, outer) = tree(&[("/secret.txt", b"s")]);
        let solution = outer.join("solution");
        std::fs::create_dir_all(&solution).unwrap();
        std::fs::write(solution.join("in.txt"), b"in").unwrap();
        assert_eq!(read_solution_file(&solution, "in.txt").unwrap(), b"in");
        for outside in [
            "../secret.txt".to_string(),
            outer.join("secret.txt").to_string_lossy().into_owned(),
        ] {
            let error = read_solution_file(&solution, &outside).unwrap_err();
            assert!(
                error.to_string().contains("outside the solution"),
                "{outside}"
            );
        }
    }

    #[test]
    fn a_pull_of_paths_that_differ_only_in_case_is_refused_before_anything_is_written() {
        let (_dir, dir) = tree(&[]);
        let live = Live::with(&[("/A.txt", b"upper"), ("/a.txt", b"lower")], &[]);
        for apply in [false, true] {
            let error = sync(
                &live,
                "R",
                &dir,
                Direction::Pull,
                false,
                apply,
                apply.then(|| lock(&dir)).as_ref(),
            )
            .unwrap_err();
            assert!(error.to_string().contains("differ only in case"), "{error}");
        }
        assert!(!dir.join("A.txt").exists() && !dir.join("a.txt").exists());

        // A server file and a local-only one, or a file and a folder, equal apart from case.
        let (_dir, dir) = tree(&[("/notes.txt", b"mine")]);
        let live = Live::with(&[("/Notes.txt", b"theirs")], &[]);
        let error = sync(&live, "R", &dir, Direction::Pull, false, false, None).unwrap_err();
        assert!(
            error.to_string().contains("/Notes.txt and /notes.txt"),
            "{error}"
        );
        let (_dir, dir) = tree(&[]);
        let live = Live::with(&[("/A", b"file"), ("/a/x.txt", b"in a folder")], &["/a"]);
        let error = sync(&live, "R", &dir, Direction::Pull, false, false, None).unwrap_err();
        assert!(error.to_string().contains("differ only in case"), "{error}");

        // A folder and the files in it are no clash.
        let (_dir, dir) = tree(&[]);
        let live = Live::with(&[("/a/x.txt", b"x"), ("/a/y.txt", b"y")], &["/a"]);
        assert!(sync(&live, "R", &dir, Direction::Pull, false, false, None).is_ok());
    }

    #[test]
    fn a_file_that_differs_refuses_the_whole_sync_unless_overwriting() {
        let (_dir, dir) = tree(&[("/both.bin", b"mine"), ("/new.bin", b"n")]);
        let live = Live::with(&[("/both.bin", b"them")], &[]);
        let error = sync(&live, "R", &dir, Direction::Push, false, true, None).unwrap_err();
        assert!(error.to_string().contains("/both.bin"), "{error}");
        assert!(
            live.writes.lock().unwrap().is_empty(),
            "nothing copied, not even the new file"
        );
        sync(
            &live,
            "R",
            &dir,
            Direction::Pull,
            true,
            true,
            Some(&lock(&dir)),
        )
        .unwrap();
        assert_eq!(std::fs::read(dir.join("both.bin")).unwrap(), b"them");
    }

    /// A server whose listing names a path outside the folder it lists.
    struct Escaping;

    impl Remote for Escaping {
        fn service(&self, _: &str, service: &str, _: &Value) -> Result<Option<Value>, ServerError> {
            Ok(Some(match service {
                "ListDirectories" => json!({ "rows": [] }),
                _ => json!({ "rows": [{ "path": "/../outside.bin", "size": 1.0 }] }),
            }))
        }
        fn download(&self, _: &str, _: &str) -> Result<Vec<u8>, ServerError> {
            Ok(b"x".to_vec())
        }
        fn repositories(&self) -> Result<Vec<String>, ServerError> {
            Ok(Vec::new())
        }
    }

    #[test]
    fn a_listed_path_that_leaves_the_repository_is_refused_before_anything_is_written() {
        let (_dir, dir) = tree(&[]);
        let error = sync(
            &Escaping,
            "R",
            &dir.join("repo"),
            Direction::Pull,
            false,
            true,
            Some(&lock(&dir)),
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("leaves the repository"),
            "{error}"
        );
        assert!(!dir.join("outside.bin").exists());
    }

    #[test]
    fn a_pull_whose_download_fails_midway_copies_nothing() {
        /// Serves every file but one.
        struct Failing(Live);
        impl Remote for Failing {
            fn service(
                &self,
                repository: &str,
                service: &str,
                body: &Value,
            ) -> Result<Option<Value>, ServerError> {
                self.0.service(repository, service, body)
            }
            fn download(&self, repository: &str, path: &str) -> Result<Vec<u8>, ServerError> {
                if path == "/z.bin" {
                    return Err(ServerError::Transport {
                        method: crate::core::server::Method::Get,
                        url: "http://server/z.bin".to_string(),
                        why: "connection reset".to_string(),
                    });
                }
                self.0.download(repository, path)
            }
            fn repositories(&self) -> Result<Vec<String>, ServerError> {
                self.0.repositories()
            }
        }
        let (_dir, dir) = tree(&[("/both.bin", b"mine")]);
        let remote = Failing(Live::with(
            &[("/a.bin", b"a"), ("/both.bin", b"them"), ("/z.bin", b"z")],
            &[],
        ));
        let error = sync(
            &remote,
            "R",
            &dir,
            Direction::Pull,
            true,
            true,
            Some(&lock(&dir)),
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("downloading /z.bin failed"),
            "{error}"
        );
        assert!(error.to_string().contains("nothing was copied"), "{error}");
        assert!(
            !dir.join("a.bin").exists(),
            "downloaded first, never written"
        );
        assert_eq!(std::fs::read(dir.join("both.bin")).unwrap(), b"mine");
    }

    #[test]
    fn a_pull_does_not_replace_a_file_that_appeared_or_changed_after_the_plan() {
        /// Someone writes the local files while the downloads run.
        struct Racing<'a>(Live, &'a Path);
        impl Remote for Racing<'_> {
            fn service(
                &self,
                repository: &str,
                service: &str,
                body: &Value,
            ) -> Result<Option<Value>, ServerError> {
                self.0.service(repository, service, body)
            }
            fn download(&self, repository: &str, path: &str) -> Result<Vec<u8>, ServerError> {
                std::fs::write(self.1.join("new.bin"), b"someone's").unwrap();
                self.0.download(repository, path)
            }
            fn repositories(&self) -> Result<Vec<String>, ServerError> {
                self.0.repositories()
            }
        }
        let (_dir, dir) = tree(&[]);
        let remote = Racing(Live::with(&[("/new.bin", b"them")], &[]), &dir);
        let error = sync(
            &remote,
            "R",
            &dir,
            Direction::Pull,
            false,
            true,
            Some(&lock(&dir)),
        )
        .unwrap_err();
        assert!(error.to_string().contains("nothing was copied"), "{error}");
        assert_eq!(std::fs::read(dir.join("new.bin")).unwrap(), b"someone's");
    }

    #[test]
    fn a_pull_does_not_replace_a_differing_file_edited_while_it_downloads() {
        /// Someone saves the local copy, at the same size, while the downloads run.
        struct Editing<'a>(Live, &'a Path, AtomicUsize);
        impl Remote for Editing<'_> {
            fn service(
                &self,
                repository: &str,
                service: &str,
                body: &Value,
            ) -> Result<Option<Value>, ServerError> {
                self.0.service(repository, service, body)
            }
            fn download(&self, repository: &str, path: &str) -> Result<Vec<u8>, ServerError> {
                // /both.bin is downloaded once to compare it and again to pull it: the edit
                // lands during the second, after the comparison and before the write.
                if path == "/both.bin" && self.2.fetch_add(1, Ordering::SeqCst) == 1 {
                    std::fs::write(self.1.join("both.bin"), b"edit").unwrap();
                }
                self.0.download(repository, path)
            }
            fn repositories(&self) -> Result<Vec<String>, ServerError> {
                self.0.repositories()
            }
        }
        let (_dir, dir) = tree(&[("/both.bin", b"mine")]);
        let remote = Editing(
            Live::with(&[("/both.bin", b"them"), ("/new.bin", b"n")], &[]),
            &dir,
            AtomicUsize::new(0),
        );
        let error = sync(
            &remote,
            "R",
            &dir,
            Direction::Pull,
            true,
            true,
            Some(&lock(&dir)),
        )
        .unwrap_err();
        assert!(error.to_string().contains("nothing was copied"), "{error}");
        assert_eq!(std::fs::read(dir.join("both.bin")).unwrap(), b"edit");
        assert!(!dir.join("new.bin").exists());
    }

    #[test]
    fn a_pull_into_a_folder_outside_the_workspace_is_refused_before_anything_is_read() {
        let (_dir, dir) = tree(&[]);
        let workspace = dir.join("solution");
        std::fs::create_dir_all(&workspace).unwrap();
        let live = Live::with(&[("/a.bin", b"a")], &[]);
        for outside in [workspace.join("../elsewhere"), dir.join("elsewhere")] {
            let error = sync(
                &live,
                "R",
                &outside,
                Direction::Pull,
                false,
                true,
                Some(&lock(&workspace)),
            )
            .unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("must be a folder inside the solution"),
                "{error}"
            );
        }
        assert!(!dir.join("elsewhere").exists());
        // A plan reads the folder wherever it is.
        assert!(sync(
            &live,
            "R",
            &dir.join("elsewhere"),
            Direction::Pull,
            false,
            false,
            None
        )
        .is_ok());
    }

    #[test]
    fn a_push_does_not_replace_a_file_that_appeared_after_the_plan() {
        // Planned as local-only; by the time it is sent, the server has one.
        struct Appearing(Live);
        impl Remote for Appearing {
            fn service(
                &self,
                repository: &str,
                service: &str,
                body: &Value,
            ) -> Result<Option<Value>, ServerError> {
                if service == "GetFileInfo"
                    && body["path"] == "/new.bin"
                    && !self.0.files.lock().unwrap().contains_key("/new.bin")
                {
                    // Listing done: someone else uploads now.
                    self.0
                        .files
                        .lock()
                        .unwrap()
                        .insert("/new.bin".into(), b"theirs".to_vec());
                }
                self.0.service(repository, service, body)
            }
            fn download(&self, repository: &str, path: &str) -> Result<Vec<u8>, ServerError> {
                self.0.download(repository, path)
            }
            fn repositories(&self) -> Result<Vec<String>, ServerError> {
                Ok(Vec::new())
            }
        }
        let (_dir, dir) = tree(&[("/new.bin", b"mine")]);
        let remote = Appearing(Live::with(&[], &[]));
        let error = sync(&remote, "R", &dir, Direction::Push, false, true, None).unwrap_err();
        assert!(
            error.to_string().contains("0 of 1 file(s) were copied"),
            "{error}"
        );
        assert_eq!(
            remote.0.files.lock().unwrap()["/new.bin"],
            b"theirs",
            "not overwritten"
        );
    }

    #[test]
    fn an_existing_folder_is_not_created_again() {
        let live = Live::with(&[], &["/F"]);
        let planned = change(&live, "R", &Change::Mkdir { path: "/F".into() }, true).unwrap();
        assert!(planned.nothing && !planned.applied);
        assert!(
            live.writes.lock().unwrap().is_empty(),
            "CreateFolder on an existing folder is a server error"
        );
    }

    #[test]
    fn a_path_stays_inside_the_repository() {
        assert_eq!(
            remote_path("Thumbnails/a.png").unwrap(),
            "/Thumbnails/a.png"
        );
        assert_eq!(
            remote_path("/Thumbnails//a.png").unwrap(),
            "/Thumbnails/a.png"
        );
        assert_eq!(remote_path("\\A\\b").unwrap(), "/A/b");
        assert_eq!(remote_path("").unwrap(), "/");
        assert!(remote_path("/A/../../etc").is_err());
        assert!(remote_path("./x").is_err());
    }

    #[test]
    fn windows_paths_are_refused_with_a_git_bash_hint() {
        for path in ["C:/Program Files/Git/a/b", r"c:\x", "D:"] {
            let error = remote_path(path).unwrap_err();
            assert!(matches!(error, RepoError::Invalid(_)));
            let message = error.to_string();
            assert!(message.contains(&format!("{path:?}")), "{message}");
            assert!(message.contains("MSYS_NO_PATHCONV=1"), "{message}");
        }
        assert_eq!(remote_path("//a/b.md").unwrap(), "/a/b.md");
        // A folder named like a drive, rooted explicitly, as a server listing returns it.
        assert_eq!(remote_path("/C:/archive").unwrap(), "/C:/archive");
        assert_eq!(remote_path("//C:/archive").unwrap(), "/C:/archive");
        assert_eq!(remote_path("Ca:/x").unwrap(), "/Ca:/x");
    }

    #[test]
    fn a_listing_is_one_folder_or_everything_under_it() {
        let fake = Fake::with(&[
            ("/top.txt", b"t"),
            ("/A/a.bin", b"aa"),
            ("/A/B/b.bin", b"bbb"),
        ]);
        let one = list(&fake, "R", "/", false).unwrap();
        assert_eq!(one.folders, ["/A"]);
        assert_eq!(
            one.files
                .iter()
                .map(|f| f.path.as_str())
                .collect::<Vec<_>>(),
            ["/top.txt"]
        );
        let all = list(&fake, "R", "/", true).unwrap();
        assert_eq!(all.folders, ["/A", "/A/B"]);
        assert_eq!(
            all.files
                .iter()
                .map(|f| (f.path.as_str(), f.size))
                .collect::<Vec<_>>(),
            [("/A/B/b.bin", 3), ("/A/a.bin", 2), ("/top.txt", 1)]
        );
    }

    #[test]
    fn status_compares_by_size_then_by_hash_and_names_one_sided_files() {
        let dir_guard = tempfile::Builder::new()
            .prefix("twaco-repo-")
            .tempdir()
            .unwrap();
        let dir = dir_guard.path().to_path_buf();
        std::fs::create_dir_all(dir.join("A")).unwrap();
        std::fs::write(dir.join("A/same.bin"), b"same").unwrap();
        std::fs::write(dir.join("A/edit.bin"), b"mine").unwrap(); // same size as the server's
        std::fs::write(dir.join("A/grown.bin"), b"longer").unwrap();
        std::fs::write(dir.join("local.bin"), b"l").unwrap();
        std::fs::write(dir.join(".hidden"), b"h").unwrap();
        let fake = Fake::with(&[
            ("/A/same.bin", b"same"),
            ("/A/edit.bin", b"them"),
            ("/A/grown.bin", b"short"),
            ("/remote.bin", b"r"),
        ]);
        let states: Vec<(String, State)> = status(&fake, "R", &dir)
            .unwrap()
            .into_iter()
            .map(|c| (c.path, c.state))
            .collect();
        assert_eq!(
            states,
            [
                ("/A/edit.bin".to_string(), State::Differs),
                ("/A/grown.bin".to_string(), State::Differs),
                ("/A/same.bin".to_string(), State::Same),
                ("/local.bin".to_string(), State::LocalOnly),
                ("/remote.bin".to_string(), State::RemoteOnly),
            ]
        );
        assert_eq!(
            fake.downloads.load(Ordering::SeqCst),
            2,
            "only equal sizes are downloaded to compare"
        );
    }

    #[test]
    fn status_reports_each_folder_listed_and_each_file_compared() {
        use crate::core::progress::{Event, Recorder};
        let (_dir, dir) = tree(&[("/A/same.bin", b"same"), ("/A/edit.bin", b"mine")]);
        let fake = Fake::with(&[("/A/same.bin", b"same"), ("/A/edit.bin", b"them")]);
        let recorder = Recorder::default();
        status_with_progress(&fake, "R", &dir, &recorder).unwrap();
        assert_eq!(
            recorder.phases(),
            [
                ("listing folders".to_string(), None),
                ("comparing files".to_string(), Some(2))
            ]
        );
        // Two folders are listed, then two files are compared.
        assert_eq!(recorder.advanced(), 4);
        // A repository path is not an entity name, so it never enters a progress message.
        assert!(!recorder
            .events()
            .iter()
            .any(|event| matches!(event, Event::Message(_))));
    }

    #[test]
    fn an_applied_sync_reports_one_step_per_file_copied() {
        use crate::core::progress::Recorder;
        let (_dir, dir) = tree(&[("/one.bin", b"1"), ("/two.bin", b"2")]);
        let live = Live::with(&[], &[]);
        let recorder = Recorder::default();
        let synced = sync_with_progress(
            &live,
            "R",
            &dir,
            Direction::Push,
            false,
            true,
            None,
            &recorder,
        )
        .unwrap();
        assert_eq!(synced.copied.len(), 2);
        assert!(recorder
            .phases()
            .contains(&("copying files".to_string(), Some(2))));
        let copying = recorder
            .events()
            .into_iter()
            .skip_while(|event| !matches!(event, crate::core::progress::Event::Start(name, _) if name == "copying files"))
            .filter(|event| matches!(event, crate::core::progress::Event::Advance(_)))
            .count();
        assert_eq!(copying, 2);
        assert!(!recorder
            .events()
            .iter()
            .any(|event| matches!(event, crate::core::progress::Event::Message(_))));
    }

    #[test]
    fn a_missing_local_tree_is_a_listing_of_the_server() {
        let fake = Fake::with(&[("/r.bin", b"r")]);
        let states = status(&fake, "R", Path::new("Z:/no/such/tree")).unwrap();
        assert_eq!(states[0].state, State::RemoteOnly);
    }
}
