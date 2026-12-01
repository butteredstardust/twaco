//! The command policy around file repositories.

use super::{lock_workspace, Access, Effects, Mode, Notices};
use crate::core::codes::{Coded, ErrorCode};
use crate::core::config::Solution;
use crate::core::progress::{self, Progress};
use crate::core::{lock, profile, repo, workspace};
use std::path::PathBuf;

/// A repository operation requested by either adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepoAction {
    List,
    Ls {
        repository: String,
        path: String,
        recursive: bool,
    },
    Get {
        repository: String,
        path: String,
        out: Option<PathBuf>,
        force: bool,
    },
    Status {
        repository: String,
    },
    Change {
        repository: String,
        change: repo::Change,
        mode: Mode,
    },
    Sync {
        repository: String,
        direction: repo::Direction,
        overwrite: bool,
        mode: Mode,
    },
}

/// The profile and operation used to access a file repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoRequest {
    pub action: RepoAction,
    pub profile: String,
}

/// A completed repository operation before an adapter formats it.
#[derive(Debug)]
pub enum RepoOutcome {
    Listed {
        repositories: Vec<String>,
        effects: Effects,
    },
    Ls {
        listing: repo::Listing,
        effects: Effects,
    },
    Got {
        bytes: Vec<u8>,
        out: Option<PathBuf>,
        effects: Effects,
    },
    Status {
        local: PathBuf,
        compared: Vec<repo::Compared>,
        effects: Effects,
    },
    Changed {
        planned: repo::Planned,
        effects: Effects,
    },
    Synced {
        local: PathBuf,
        direction: repo::Direction,
        synced: repo::Synced,
        mode: Mode,
        effects: Effects,
    },
}

impl RepoOutcome {
    #[cfg(test)]
    pub(crate) const fn effects(&self) -> Effects {
        match self {
            Self::Listed { effects, .. }
            | Self::Ls { effects, .. }
            | Self::Got { effects, .. }
            | Self::Status { effects, .. }
            | Self::Changed { effects, .. }
            | Self::Synced { effects, .. } => *effects,
        }
    }
}

/// A failure before a typed repository outcome could be produced.
#[derive(Debug, thiserror::Error)]
pub enum RepoCommandError {
    #[error("{0}")]
    Lock(lock::LockError),
    #[error("{0}")]
    Profile(profile::ProfileError),
    #[error("{0}")]
    Repo(repo::RepoError),
    #[error("{} exists; pass --force to replace it", .0.display())]
    Exists(PathBuf),
    #[error("{}: {why}", .path.display())]
    Create { path: PathBuf, why: std::io::Error },
    #[error("{0}")]
    Write(workspace::WorkspaceError),
}
impl Coded for RepoCommandError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Lock(why) => why.code(),
            Self::Profile(why) => why.code(),
            Self::Repo(why) => why.code(),
            Self::Exists(_) => ErrorCode::AlreadyExists,
            Self::Create { .. } | Self::Write(_) => ErrorCode::IoError,
        }
    }
}

/// [`execute_with_progress`] without a progress reporter.
#[cfg(test)]
pub(crate) fn execute<R, F>(
    solution: &Solution,
    request: &RepoRequest,
    open: F,
    notices: &mut Notices,
) -> Result<RepoOutcome, RepoCommandError>
where
    R: repo::Remote,
    F: FnOnce(profile::Profile) -> R,
{
    execute_with_progress(solution, request, open, notices, &progress::NONE)
}

/// Execute a repository operation. An applied pull, move or remove locks before it computes the
/// local root or asks the server what it will copy, because each can change mirror files. Every
/// other operation leaves the solution tree untouched.
///
/// It reports one step per folder listed, file compared, file copied or file moved. Messages hold
/// repository paths only.
pub fn execute_with_progress<R, F>(
    solution: &Solution,
    request: &RepoRequest,
    open: F,
    notices: &mut Notices,
    progress: &dyn Progress,
) -> Result<RepoOutcome, RepoCommandError>
where
    R: repo::Remote,
    F: FnOnce(profile::Profile) -> R,
{
    let command = match &request.action {
        RepoAction::Sync {
            direction: repo::Direction::Pull,
            mode: Mode::Apply,
            ..
        } => Some("repo pull"),
        RepoAction::Change {
            change: repo::Change::Move { .. } | repo::Change::Remove { .. },
            mode: Mode::Apply,
            ..
        } => Some("repo change"),
        _ => None,
    };
    let lock = match command {
        Some(command) => {
            Some(lock_workspace(solution, command, notices).map_err(RepoCommandError::Lock)?)
        }
        None => None,
    };
    let profile =
        profile::load(&solution.root, &request.profile).map_err(RepoCommandError::Profile)?;
    let remote = open(profile);
    match &request.action {
        RepoAction::List => Ok(RepoOutcome::Listed {
            repositories: repo::Remote::repositories(&remote)
                .map_err(|why| RepoCommandError::Repo(repo::RepoError::Remote(why)))?,
            effects: Effects::new(Access::None, Access::Read),
        }),
        RepoAction::Ls {
            repository,
            path,
            recursive,
        } => Ok(RepoOutcome::Ls {
            listing: repo::list_with_progress(&remote, repository, path, *recursive, progress)
                .map_err(RepoCommandError::Repo)?,
            effects: Effects::new(Access::None, Access::Read),
        }),
        RepoAction::Get {
            repository,
            path,
            out,
            force,
        } => {
            if let Some(out) = out {
                if out.exists() && !force {
                    return Err(RepoCommandError::Exists(out.clone()));
                }
            }
            let bytes = {
                let _phase = progress::phase(progress, "downloading file", Some(1));
                let bytes = repo::get(&remote, repository, path).map_err(RepoCommandError::Repo)?;
                progress.advance(1);
                bytes
            };
            if let Some(out) = out {
                if let Some(folder) = out.parent().filter(|path| !path.as_os_str().is_empty()) {
                    std::fs::create_dir_all(folder).map_err(|why| RepoCommandError::Create {
                        path: folder.to_path_buf(),
                        why,
                    })?;
                }
                if *force {
                    workspace::write_entity(out, &bytes).map_err(RepoCommandError::Write)?;
                } else {
                    // The file may have appeared during the download: create-only never
                    // replaces it.
                    workspace::atomic_create(out, &bytes).map_err(|why| {
                        if why.kind() == std::io::ErrorKind::AlreadyExists {
                            RepoCommandError::Exists(out.clone())
                        } else {
                            RepoCommandError::Write(workspace::WorkspaceError::Io {
                                path: out.clone(),
                                why: why.to_string(),
                            })
                        }
                    })?;
                }
            }
            Ok(RepoOutcome::Got {
                bytes,
                out: out.clone(),
                effects: Effects::new(
                    if out.is_some() {
                        Access::Write
                    } else {
                        Access::None
                    },
                    Access::Read,
                ),
            })
        }
        RepoAction::Status { repository } => {
            let local = repo::local_root(
                &solution.root,
                solution.repositories.root.as_deref(),
                repository,
            );
            let compared = repo::status_with_progress(&remote, repository, &local, progress)
                .map_err(RepoCommandError::Repo)?;
            Ok(RepoOutcome::Status {
                local,
                compared,
                effects: Effects::new(Access::Read, Access::Read),
            })
        }
        RepoAction::Change {
            repository,
            change,
            mode,
        } => {
            // The paths are checked first: the mirror steps below use them too.
            let change = &repo::checked(change).map_err(RepoCommandError::Repo)?;
            let local = repo::local_root(
                &solution.root,
                solution.repositories.root.as_deref(),
                repository,
            );
            let mirrored = |path: &str| local.join(path.trim_start_matches('/'));
            // A file the mirror holds exactly as the server does goes with the server's copy;
            // a differing one is somebody's work and stays. The lock keeps twaco's own commands
            // out, not an editor, so the removal compares the local bytes with these server
            // bytes again, right before it deletes.
            let server_copy = match change {
                repo::Change::Remove { path, .. }
                    if matches!(mode, Mode::Apply) && mirrored(path).is_file() =>
                {
                    Some(repo::get(&remote, repository, path).ok())
                }
                _ => None,
            };
            let mut planned = {
                // A plan changes nothing, so its phase must not say that it changes a file.
                let phase = match mode {
                    Mode::Plan => "planning file change",
                    Mode::Apply => "changing file",
                };
                let _phase = progress::phase(progress, phase, Some(1));
                let planned =
                    repo::change(&remote, repository, change, matches!(mode, Mode::Apply))
                        .map_err(RepoCommandError::Repo)?;
                progress.advance(1);
                planned
            };
            let mut workspace_access = Access::None;
            // The server's change is done whatever happens to the local copy: a failure here is
            // reported with the change, not as the change failing.
            if planned.applied {
                match change {
                    repo::Change::Move { from, to, .. }
                        if mirrored(from).is_file() && !mirrored(to).exists() =>
                    {
                        let target = mirrored(to);
                        let safe = mirror_path_check(&solution.root, &local, from)
                            .and_then(|()| mirror_path_check(&solution.root, &local, to));
                        planned.local = Some(match safe {
                            Err(why) => format!(
                                "the local copy {} was kept: {why}",
                                mirrored(from).display()
                            ),
                            Ok(()) => {
                                let (message, wrote) = move_local(&mirrored(from), &target);
                                if wrote {
                                    workspace_access = Access::Write;
                                }
                                message
                            }
                        });
                    }
                    repo::Change::Remove { path, .. } => {
                        if let Some(server_copy) = server_copy {
                            let file = mirrored(path);
                            planned.local = Some(
                                if let Err(why) = mirror_path_check(&solution.root, &local, path) {
                                    format!("{} was kept: {why}", file.display())
                                } else if server_copy.is_none()
                                    || std::fs::read(&file).ok() != server_copy
                                {
                                    format!(
                                        "{} was kept: it differs from what the server had",
                                        file.display()
                                    )
                                } else {
                                    match std::fs::remove_file(&file) {
                                        Ok(()) => {
                                            workspace_access = Access::Write;
                                            "the identical local copy was removed too".to_string()
                                        }
                                        Err(why) => format!(
                                            "the local copy {} could not be removed: {why}",
                                            file.display()
                                        ),
                                    }
                                },
                            );
                        }
                    }
                    _ => {}
                }
            }
            let server = if planned.applied {
                Access::Write
            } else {
                Access::Read
            };
            Ok(RepoOutcome::Changed {
                planned,
                effects: Effects::new(workspace_access, server),
            })
        }
        RepoAction::Sync {
            repository,
            direction,
            overwrite,
            mode,
        } => {
            let local = repo::local_root(
                &solution.root,
                solution.repositories.root.as_deref(),
                repository,
            );
            let synced = repo::sync_with_progress(
                &remote,
                repository,
                &local,
                *direction,
                *overwrite,
                matches!(mode, Mode::Apply),
                lock.as_ref(),
                progress,
            )
            .map_err(RepoCommandError::Repo)?;
            let workspace = if *direction == repo::Direction::Pull && matches!(mode, Mode::Apply) {
                Access::Write
            } else {
                Access::Read
            };
            let server = if *direction == repo::Direction::Push && matches!(mode, Mode::Apply) {
                Access::Write
            } else {
                Access::Read
            };
            Ok(RepoOutcome::Synced {
                local,
                direction: *direction,
                synced,
                mode: *mode,
                effects: Effects::new(workspace, server),
            })
        }
    }
}

/// Move a mirrored file and say what happened; the flag tells whether the destination was
/// written. One rename moves the file itself, so an edit that replaces the source meanwhile is
/// never deleted. An existing target is kept, never replaced.
fn move_local(from: &std::path::Path, target: &std::path::Path) -> (String, bool) {
    let moved = target
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| workspace::rename_no_replace(from, target));
    match moved {
        Ok(()) => ("the local copy moved with it".to_string(), true),
        Err(why) if why.kind() == std::io::ErrorKind::AlreadyExists => (
            format!(
                "the local copy {} was kept: {} already exists",
                from.display(),
                target.display()
            ),
            false,
        ),
        Err(why) => (
            format!(
                "the local copy {} could not be moved to {}: {why}",
                from.display(),
                target.display()
            ),
            false,
        ),
    }
}

/// Refuse a mirror path that is not safe to move or remove: one that climbs out of the mirror,
/// passes through a link or a junction below the solution root, or resolves outside the mirror.
/// What lies behind a link is not the mirror's to change. The error says why.
fn mirror_path_check(
    solution_root: &std::path::Path,
    local: &std::path::Path,
    repository_path: &str,
) -> Result<(), String> {
    use std::path::Component;
    let relative = repository_path.trim_start_matches('/');
    let climbs = std::path::Path::new(relative)
        .components()
        .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir));
    if climbs || relative.split('/').any(|part| part == "..") {
        return Err(format!(
            "{repository_path} leaves the mirror folder; use a path inside the repository"
        ));
    }
    let target = local.join(relative);
    // Check every part from the solution root down, so a linked mirror folder is caught too.
    let (base, below) = match target.strip_prefix(solution_root) {
        Ok(below) => (solution_root, below),
        Err(_) => {
            // A mirror root outside the solution is the base of the check, so the mirror folder
            // itself must not be a link or a junction: what lies behind it is not the mirror's.
            if crate::core::links::is_link(local) {
                return Err(format!(
                    "the mirror folder {} is a link; point [repositories] root at a real folder",
                    local.display()
                ));
            }
            (local, std::path::Path::new(relative))
        }
    };
    let below = below
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/");
    crate::core::links::reject_links(base, &below)?;
    if let (Ok(resolved), Ok(root)) = (target.canonicalize(), local.canonicalize()) {
        if !resolved.starts_with(&root) {
            return Err(format!(
                "{} resolves outside the mirror folder {}",
                target.display(),
                local.display()
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_keeps_a_destination_that_exists_and_leaves_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let (from, target) = (dir.path().join("a.txt"), dir.path().join("b.txt"));
        std::fs::write(&from, b"source").unwrap();
        std::fs::write(&target, b"mine").unwrap();
        let (message, wrote) = move_local(&from, &target);
        assert!(!wrote && message.contains("was kept"), "{message}");
        assert_eq!(std::fs::read(&from).unwrap(), b"source");
        assert_eq!(std::fs::read(&target).unwrap(), b"mine");
        std::fs::remove_file(&target).unwrap();
        let (message, wrote) = move_local(&from, &target);
        assert!(wrote && message.contains("moved"), "{message}");
        assert!(!from.exists() && std::fs::read(&target).unwrap() == b"source");
    }

    use crate::core::server::ServerError;
    use serde_json::Value;

    struct Never;

    impl repo::Remote for Never {
        fn service(&self, _: &str, _: &str, _: &Value) -> Result<Option<Value>, ServerError> {
            unreachable!()
        }

        fn download(&self, _: &str, _: &str) -> Result<Vec<u8>, ServerError> {
            unreachable!()
        }

        fn repositories(&self) -> Result<Vec<String>, ServerError> {
            unreachable!()
        }
    }

    struct Bytes;

    impl repo::Remote for Bytes {
        fn service(&self, _: &str, _: &str, _: &Value) -> Result<Option<Value>, ServerError> {
            unreachable!()
        }

        fn download(&self, _: &str, _: &str) -> Result<Vec<u8>, ServerError> {
            Ok(b"new".to_vec())
        }

        fn repositories(&self) -> Result<Vec<String>, ServerError> {
            unreachable!()
        }
    }

    #[test]
    fn a_pull_plan_does_not_lock_and_an_apply_locks_before_loading_its_profile() {
        let root_guard = tempfile::Builder::new()
            .prefix("twaco-command-repo-")
            .tempdir()
            .unwrap();
        let root = root_guard.path().to_path_buf();
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("twaco.toml"),
            "[[project]]\nname = \"P\"\nroot = \".\"\n",
        )
        .unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let held = lock::acquire_for(&solution, "holder").unwrap();
        let request = |mode| RepoRequest {
            action: RepoAction::Sync {
                repository: "R".to_string(),
                direction: repo::Direction::Pull,
                overwrite: false,
                mode,
            },
            profile: "missing".to_string(),
        };
        let plan = execute(
            &solution,
            &request(Mode::Plan),
            |_| Never,
            &mut Notices::default(),
        )
        .unwrap_err();
        assert!(matches!(plan, RepoCommandError::Profile(_)));
        let apply = execute(
            &solution,
            &request(Mode::Apply),
            |_| Never,
            &mut Notices::default(),
        )
        .unwrap_err();
        assert!(matches!(apply, RepoCommandError::Lock(_)));
        drop(held);
    }

    /// One fake repository, lent to each command run.
    struct Lent<'a>(&'a repo::tests::Live);

    impl repo::Remote for Lent<'_> {
        fn service(&self, r: &str, s: &str, b: &Value) -> Result<Option<Value>, ServerError> {
            self.0.service(r, s, b)
        }
        fn download(&self, r: &str, p: &str) -> Result<Vec<u8>, ServerError> {
            self.0.download(r, p)
        }
        fn repositories(&self) -> Result<Vec<String>, ServerError> {
            self.0.repositories()
        }
    }

    #[test]
    fn a_move_or_delete_takes_the_local_copy_along_only_when_it_is_the_server_s() {
        let root_guard = tempfile::tempdir().unwrap();
        let root = root_guard.path().to_path_buf();
        std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
        std::fs::write(
            root.join("twaco.toml"),
            "[[project]]
name = \"P\"
",
        )
        .unwrap();
        std::fs::write(
            root.join(".twaco/profiles/default.toml"),
            "url = \"http://example.invalid/Thingworx/\"
username = \"u\"
password = \"p\"
",
        )
        .unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let mirror = root.join("filerepository/R");
        std::fs::create_dir_all(&mirror).unwrap();
        std::fs::write(mirror.join("a.txt"), b"a").unwrap();
        std::fs::write(mirror.join("b.txt"), b"mine").unwrap();
        std::fs::write(mirror.join("c.txt"), b"c").unwrap();
        let server = repo::tests::Live::with(
            &[("/a.txt", b"a"), ("/b.txt", b"theirs"), ("/c.txt", b"c")],
            &["/", "/docs"],
        );
        let run = |change| {
            let RepoOutcome::Changed { planned, .. } = execute(
                &solution,
                &RepoRequest {
                    action: RepoAction::Change {
                        repository: "R".into(),
                        change,
                        mode: Mode::Apply,
                    },
                    profile: "default".into(),
                },
                |_| Lent(&server),
                &mut Notices::default(),
            )
            .unwrap() else {
                panic!("a change")
            };
            planned.local
        };
        let moved = run(repo::Change::Move {
            from: "/a.txt".into(),
            to: "/docs/a.txt".into(),
            overwrite: false,
        });
        assert!(moved.is_some());
        assert!(mirror.join("docs/a.txt").is_file() && !mirror.join("a.txt").exists());
        let kept = run(repo::Change::Remove {
            path: "/b.txt".into(),
            recursive: false,
        });
        assert!(kept.unwrap().contains("was kept"));
        assert_eq!(std::fs::read(mirror.join("b.txt")).unwrap(), b"mine");
        run(repo::Change::Remove {
            path: "/c.txt".into(),
            recursive: false,
        });
        assert!(!mirror.join("c.txt").exists());
    }

    #[test]
    fn get_output_refuses_an_existing_file_unless_forced() {
        let root_guard = tempfile::Builder::new()
            .prefix("twaco-command-repo-get-")
            .tempdir()
            .unwrap();
        let root = root_guard.path().to_path_buf();
        std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
        std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
        std::fs::write(
            root.join(".twaco/profiles/default.toml"),
            "url = \"http://example.invalid/Thingworx/\"\nusername = \"u\"\npassword = \"p\"\n",
        )
        .unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let out = root.join("download.bin");
        std::fs::write(&out, b"old").unwrap();
        let request = |force| RepoRequest {
            action: RepoAction::Get {
                repository: "R".to_string(),
                path: "/x".to_string(),
                out: Some(out.clone()),
                force,
            },
            profile: "default".to_string(),
        };
        let error = execute(
            &solution,
            &request(false),
            |_| Never,
            &mut Notices::default(),
        )
        .unwrap_err();
        assert_eq!(error.code(), ErrorCode::AlreadyExists);
        let outcome = execute(
            &solution,
            &request(true),
            |_| Bytes,
            &mut Notices::default(),
        )
        .unwrap();
        assert_eq!(outcome.effects(), Effects::new(Access::Write, Access::Read));
        assert_eq!(std::fs::read(&out).unwrap(), b"new");
    }

    fn change_solution(root: &std::path::Path) -> Solution {
        std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
        std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
        std::fs::write(
            root.join(".twaco/profiles/default.toml"),
            "url = \"http://example.invalid/Thingworx/\"\nusername = \"u\"\npassword = \"p\"\n",
        )
        .unwrap();
        Solution::load(&root.join("twaco.toml")).unwrap()
    }

    fn change_request(change: repo::Change, mode: Mode) -> RepoRequest {
        RepoRequest {
            action: RepoAction::Change {
                repository: "R".into(),
                change,
                mode,
            },
            profile: "default".into(),
        }
    }

    #[test]
    fn an_applied_move_or_remove_takes_the_workspace_lock_and_a_plan_does_not() {
        let root_guard = tempfile::tempdir().unwrap();
        let root = root_guard.path().to_path_buf();
        let solution = change_solution(&root);
        let mirror = root.join("filerepository/R");
        std::fs::create_dir_all(&mirror).unwrap();
        std::fs::write(mirror.join("a.txt"), b"a").unwrap();
        let server = repo::tests::Live::with(&[("/a.txt", b"a")], &["/", "/docs"]);
        let held = lock::acquire_for(&solution, "holder").unwrap();
        let remove = || repo::Change::Remove {
            path: "/a.txt".into(),
            recursive: false,
        };
        let moving = || repo::Change::Move {
            from: "/a.txt".into(),
            to: "/docs/a.txt".into(),
            overwrite: false,
        };
        for change in [remove(), moving()] {
            let error = execute(
                &solution,
                &change_request(change.clone(), Mode::Apply),
                |_| Lent(&server),
                &mut Notices::default(),
            )
            .unwrap_err();
            assert!(matches!(error, RepoCommandError::Lock(_)));
            assert!(execute(
                &solution,
                &change_request(change, Mode::Plan),
                |_| Lent(&server),
                &mut Notices::default(),
            )
            .is_ok());
        }
        assert!(mirror.join("a.txt").is_file());
        drop(held);
    }

    #[cfg(unix)]
    #[test]
    fn a_mirror_folder_that_is_a_link_keeps_the_file_behind_it() {
        let root_guard = tempfile::tempdir().unwrap();
        let root = root_guard.path().to_path_buf();
        let solution = change_solution(&root);
        let mirror = root.join("filerepository/R");
        std::fs::create_dir_all(&mirror).unwrap();
        let outside = root_guard.path().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("c.txt"), b"c").unwrap();
        std::fs::write(mirror.join("a.txt"), b"a").unwrap();
        std::os::unix::fs::symlink(&outside, mirror.join("docs")).unwrap();
        let server =
            repo::tests::Live::with(&[("/docs/c.txt", b"c"), ("/a.txt", b"a")], &["/", "/docs"]);
        let run = |change| {
            let RepoOutcome::Changed { planned, .. } = execute(
                &solution,
                &change_request(change, Mode::Apply),
                |_| Lent(&server),
                &mut Notices::default(),
            )
            .unwrap() else {
                panic!("a change")
            };
            planned.local.unwrap()
        };
        let removed = run(repo::Change::Remove {
            path: "/docs/c.txt".into(),
            recursive: false,
        });
        assert!(
            removed.contains("was kept") && removed.contains("link"),
            "{removed}"
        );
        assert_eq!(std::fs::read(outside.join("c.txt")).unwrap(), b"c");
        let moved = run(repo::Change::Move {
            from: "/a.txt".into(),
            to: "/docs/a.txt".into(),
            overwrite: false,
        });
        assert!(
            moved.contains("was kept") && moved.contains("link"),
            "{moved}"
        );
        assert!(mirror.join("a.txt").is_file() && !outside.join("a.txt").exists());
    }

    #[test]
    fn the_mirror_guard_refuses_a_path_that_climbs_out_of_the_mirror() {
        let root_guard = tempfile::tempdir().unwrap();
        let root = root_guard.path();
        let local = root.join("filerepository/R");
        std::fs::create_dir_all(&local).unwrap();
        // None of these targets exists, so only the lexical guard can refuse them.
        for path in ["../keep.txt", "/../keep.txt", "a/../../keep.txt", "a/.."] {
            let error = mirror_path_check(root, &local, path).unwrap_err();
            assert!(
                error.contains("leaves the mirror folder"),
                "{path}: {error}"
            );
        }
        assert!(mirror_path_check(root, &local, "/docs/a.txt").is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn a_mirror_root_outside_the_solution_that_is_a_link_keeps_the_file_behind_it() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("solution");
        let solution = change_solution(&root);
        let real = base.path().join("real");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::write(real.join("a.txt"), b"a").unwrap();
        let mirrors = base.path().join("mirrors");
        std::fs::create_dir_all(&mirrors).unwrap();
        std::os::unix::fs::symlink(&real, mirrors.join("R")).unwrap();
        let local = mirrors.join("R");
        let error = mirror_path_check(&solution.root, &local, "/a.txt").unwrap_err();
        assert!(error.contains("is a link"), "{error}");
        // The same folder as a real directory passes.
        let plain = mirrors.join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        assert!(mirror_path_check(&solution.root, &plain, "/a.txt").is_ok());
        assert_eq!(std::fs::read(real.join("a.txt")).unwrap(), b"a");
    }

    #[test]
    fn a_remove_that_climbs_out_of_the_repository_is_refused_and_keeps_every_file() {
        let root_guard = tempfile::tempdir().unwrap();
        let root = root_guard.path().to_path_buf();
        let solution = change_solution(&root);
        std::fs::create_dir_all(root.join("filerepository/R")).unwrap();
        std::fs::write(root.join("filerepository/keep.txt"), b"k").unwrap();
        let server = repo::tests::Live::with(&[("/../keep.txt", b"k")], &["/"]);
        let error = execute(
            &solution,
            &change_request(
                repo::Change::Remove {
                    path: "/../keep.txt".into(),
                    recursive: false,
                },
                Mode::Apply,
            ),
            |_| Lent(&server),
            &mut Notices::default(),
        )
        .map(|_| ())
        .unwrap_err();
        assert!(
            error.to_string().contains("leaves the repository"),
            "{error}"
        );
        assert!(root.join("filerepository/keep.txt").is_file());
    }

    #[test]
    fn get_without_force_does_not_replace_a_file_that_appears_during_the_download() {
        struct Racing(PathBuf);
        impl repo::Remote for Racing {
            fn service(&self, _: &str, _: &str, _: &Value) -> Result<Option<Value>, ServerError> {
                unreachable!()
            }
            fn download(&self, _: &str, _: &str) -> Result<Vec<u8>, ServerError> {
                std::fs::write(&self.0, b"mine").unwrap();
                Ok(b"new".to_vec())
            }
            fn repositories(&self) -> Result<Vec<String>, ServerError> {
                unreachable!()
            }
        }
        let root_guard = tempfile::tempdir().unwrap();
        let root = root_guard.path().to_path_buf();
        let solution = change_solution(&root);
        let out = root.join("download.bin");
        let error = execute(
            &solution,
            &RepoRequest {
                action: RepoAction::Get {
                    repository: "R".to_string(),
                    path: "/x".to_string(),
                    out: Some(out.clone()),
                    force: false,
                },
                profile: "default".to_string(),
            },
            |_| Racing(out.clone()),
            &mut Notices::default(),
        )
        .unwrap_err();
        assert_eq!(error.code(), ErrorCode::AlreadyExists);
        assert_eq!(std::fs::read(&out).unwrap(), b"mine");
    }

    /// Has no files, so every path is absent and every change succeeds.
    struct Empty;

    impl repo::Remote for Empty {
        fn service(&self, _: &str, service: &str, _: &Value) -> Result<Option<Value>, ServerError> {
            if service == "GetFileInfo" {
                return Err(ServerError::Http {
                    method: crate::core::server::Method::Post,
                    status: 404,
                    url: String::new(),
                    body: String::new(),
                });
            }
            Ok(None)
        }

        fn download(&self, _: &str, _: &str) -> Result<Vec<u8>, ServerError> {
            Ok(b"new".to_vec())
        }

        fn repositories(&self) -> Result<Vec<String>, ServerError> {
            unreachable!()
        }
    }

    #[test]
    fn repository_progress_names_no_path_and_a_plan_does_not_report_a_change() {
        use crate::core::progress::{Event, Recorder};
        let root_guard = tempfile::Builder::new()
            .prefix("twaco-command-repo-progress-")
            .tempdir()
            .unwrap();
        let root = root_guard.path().to_path_buf();
        std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
        std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
        std::fs::write(
            root.join(".twaco/profiles/default.toml"),
            "url = \"http://example.invalid/Thingworx/\"\nusername = \"u\"\npassword = \"p\"\n",
        )
        .unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let run = |action| {
            let recorder = Recorder::default();
            // The fake does not keep a created folder, so an applied change fails its own
            // check afterwards. The phase is already recorded by then.
            let _ = execute_with_progress(
                &solution,
                &RepoRequest {
                    action,
                    profile: "default".to_string(),
                },
                |_| Empty,
                &mut Notices::default(),
                &recorder,
            );
            recorder
        };
        let got = run(RepoAction::Get {
            repository: "R".to_string(),
            path: "/secret-path".to_string(),
            out: None,
            force: false,
        });
        assert_eq!(got.phases(), [("downloading file".to_string(), Some(1))]);
        assert!(!got
            .events()
            .iter()
            .any(|event| matches!(event, Event::Message(_))));
        let change = |mode| RepoAction::Change {
            repository: "R".to_string(),
            change: repo::Change::Mkdir {
                path: "/new".to_string(),
            },
            mode,
        };
        assert_eq!(
            run(change(Mode::Plan)).phases(),
            [("planning file change".to_string(), Some(1))]
        );
        assert_eq!(
            run(change(Mode::Apply)).phases(),
            [("changing file".to_string(), Some(1))]
        );
    }
}
