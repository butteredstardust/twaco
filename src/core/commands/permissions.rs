//! The command policy around comparing and pushing entity permissions.

use super::status::StatusTarget;
use super::{lock_workspace, Access, Effects, Mode, Notices};
use crate::core::baseline::{self, Baseline};
use crate::core::codes::{Coded, ErrorCode};
use crate::core::config::Solution;
use crate::core::progress::Progress;
use crate::core::{entity, lock, permissions, profile, push, status, transaction, workspace};
use std::fmt;

/// The arguments that affect a permissions diff or push.
#[derive(Clone, Debug)]
pub struct PermissionsRequest {
    pub target: StatusTarget,
    pub project: Option<String>,
    pub mode: Mode,
    pub profile: String,
    pub lock_label: &'static str,
}

#[derive(Debug)]
pub struct PermissionsOutcome {
    pub report: permissions::Report,
    /// After a push, how many pushed entities now match the server and were recorded.
    pub recorded: Option<usize>,
    #[allow(
        dead_code,
        reason = "the command facade's Effects (COMMAND_FACADE.md); no adapter reads it yet"
    )]
    effects: Effects,
}

impl PermissionsOutcome {
    #[allow(
        dead_code,
        reason = "the command facade's Effects (COMMAND_FACADE.md); no adapter reads it yet"
    )]
    pub(crate) const fn effects(&self) -> Effects {
        self.effects
    }
}

/// A remote that can read and write permissions and export entities.
pub trait Remote: entity::carry::Remote + push::Remote + Sync {}

impl<T: entity::carry::Remote + push::Remote + Sync + ?Sized> Remote for T {}

#[derive(Debug)]
pub enum PermissionsCommandError {
    Lock(lock::LockError),
    Target,
    Project(String),
    Resolve(workspace::WorkspaceError),
    Unreadable(Vec<String>),
    Profile(profile::ProfileError),
    Baseline(baseline::BaselineError),
}

impl fmt::Display for PermissionsCommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lock(error) => error.fmt(f),
            Self::Target => write!(f, "name an entity, or pass --all"),
            Self::Project(name) => write!(f, "this solution has no project named {name}"),
            Self::Resolve(error) => error.fmt(f),
            Self::Unreadable(items) => write!(f, "{}", items.join("\n")),
            Self::Profile(error) => error.fmt(f),
            Self::Baseline(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for PermissionsCommandError {}

impl Coded for PermissionsCommandError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Lock(error) => error.code(),
            Self::Target | Self::Project(_) => ErrorCode::InvalidArguments,
            Self::Resolve(error) => error.code(),
            Self::Unreadable(_) => ErrorCode::InvalidData,
            Self::Profile(error) => error.code(),
            Self::Baseline(error) => error.code(),
        }
    }
}

/// [`execute_with_progress`] without a progress reporter.
#[cfg(test)]
pub(crate) fn execute<R, F>(
    solution: &Solution,
    request: &PermissionsRequest,
    open: F,
    notices: &mut Notices,
) -> Result<PermissionsOutcome, PermissionsCommandError>
where
    R: Remote,
    F: FnOnce(profile::Profile) -> R,
{
    execute_with_progress(
        solution,
        request,
        open,
        notices,
        &crate::core::progress::NONE,
    )
}

/// Compare the chosen entities' permissions with the server's, and with `Apply` make them the
/// repository's. A push takes the workspace lock before discovery, because it records the
/// baseline of every pushed entity that then matches the server.
///
/// It reports one step per entity compared or pushed.
pub fn execute_with_progress<R, F>(
    solution: &Solution,
    request: &PermissionsRequest,
    open: F,
    notices: &mut Notices,
    progress: &dyn Progress,
) -> Result<PermissionsOutcome, PermissionsCommandError>
where
    R: Remote,
    F: FnOnce(profile::Profile) -> R,
{
    let apply = matches!(request.mode, Mode::Apply);
    let _lock = if apply {
        Some(
            lock_workspace(solution, request.lock_label, notices)
                .map_err(PermissionsCommandError::Lock)?,
        )
    } else {
        None
    };
    let found = workspace::discover(solution);
    if !found.unreadable.is_empty() {
        return Err(PermissionsCommandError::Unreadable(
            crate::core::workspace::UnreadableFile::texts(&found.unreadable),
        ));
    }
    let derived = permissions::derived::Derived::read(&found.entities)
        .map_err(|e| PermissionsCommandError::Unreadable(vec![e.to_string()]))?;
    notices.extend(derived.notes.iter().cloned());
    let mut pool = found.entities;
    if let Some(project) = &request.project {
        if solution.project(project).is_none() {
            return Err(PermissionsCommandError::Project(project.clone()));
        }
        pool.retain(|entity| &entity.found_under == project);
    }
    let chosen = match &request.target {
        StatusTarget::All => pool,
        StatusTarget::Names(names) => {
            if names.is_empty() {
                return Err(PermissionsCommandError::Target);
            }
            names
                .iter()
                .map(|name| workspace::resolve(&pool, name).cloned())
                .collect::<Result<Vec<_>, _>>()
                .map_err(PermissionsCommandError::Resolve)?
        }
        StatusTarget::Keys(keys) => keys
            .iter()
            .filter_map(|key| {
                pool.iter()
                    .find(|entity| {
                        entity.info.collection == key.collection() && entity.info.name == key.name()
                    })
                    .cloned()
            })
            .collect(),
    };
    let profile = profile::load(&solution.root, &request.profile)
        .map_err(PermissionsCommandError::Profile)?;
    let rules = solution.server_owned_for(&request.profile);
    let remote = open(profile);
    let external = request.project.is_none() && matches!(request.target, StatusTarget::All);
    let report = permissions::run_expected(&remote, &chosen, apply, progress, &derived, external);
    let pushed: Vec<_> = chosen
        .iter()
        .zip(&report.entities)
        .filter(|(_, entity)| entity.status == permissions::Status::Pushed)
        .map(|(file, _)| file.clone())
        .collect();
    let recorded = if apply && !pushed.is_empty() {
        let mut baseline = Baseline::load(&solution.root, &request.profile)
            .map_err(PermissionsCommandError::Baseline)?;
        let (mut statuses, _) = status::compute_with_expected(
            &remote,
            &baseline,
            &pushed,
            &rules,
            solution.patches_for(&request.profile),
            progress,
            &derived,
        );
        let recorded = status::record_matching(&mut baseline, &mut statuses);
        if recorded > 0 {
            baseline
                .write(&solution.root, &request.profile)
                .map_err(PermissionsCommandError::Baseline)?;
        }
        Some(recorded)
    } else {
        None
    };
    let wrote = report
        .entities
        .iter()
        .any(|entity| !entity.sets.is_empty() && entity.status != permissions::Status::Differs);
    Ok(PermissionsOutcome {
        report,
        effects: Effects::new(
            if recorded.unwrap_or(0) > 0 {
                Access::Write
            } else {
                Access::Read
            },
            if apply && wrote {
                Access::Write
            } else {
                Access::Read
            },
        ),
        recorded,
    })
}

/// The arguments of `permissions audit`.
#[derive(Clone, Debug)]
pub struct AuditRequest {
    pub project: Option<String>,
    /// The profile of the server to compare too; offline when absent.
    pub server: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum AuditCommandError {
    #[error("{0}")]
    Audit(permissions::audit::AuditError),
    #[error("{0}")]
    Profile(profile::ProfileError),
}

impl Coded for AuditCommandError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Audit(error) => error.code(),
            Self::Profile(error) => error.code(),
        }
    }
}

/// Audit the policies offline, and with a profile against that server too. Read-only.
///
/// It reports one step per entity audited, then one per entity read from the server.
pub fn execute_audit_with_progress<R, F>(
    solution: &Solution,
    request: &AuditRequest,
    open: F,
    progress: &dyn Progress,
) -> Result<permissions::audit::AuditReport, AuditCommandError>
where
    R: permissions::server_audit::Remote,
    F: FnOnce(profile::Profile) -> R,
{
    match &request.server {
        None => permissions::audit::audit_with_progress(
            solution,
            request.project.as_deref(),
            None,
            progress,
        )
        .map_err(AuditCommandError::Audit),
        Some(name) => {
            let profile =
                profile::load(&solution.root, name).map_err(AuditCommandError::Profile)?;
            let remote = open(profile);
            permissions::audit::audit_with_progress(
                solution,
                request.project.as_deref(),
                Some(&remote),
                progress,
            )
            .map_err(AuditCommandError::Audit)
        }
    }
}

/// The arguments of `permissions push --platform`.
#[derive(Clone, Debug)]
pub struct PlatformRequest {
    pub project: Option<String>,
    pub mode: Mode,
    pub profile: String,
}

/// Compare the policies' platform grants and memberships with the server, and with `Apply` add
/// what is missing. Nothing local is written, so no lock is taken.
///
/// It reports one step per platform entry.
pub fn execute_platform_with_progress<R, F>(
    solution: &Solution,
    request: &PlatformRequest,
    open: F,
    progress: &dyn Progress,
) -> Result<permissions::platform::PlatformReport, AuditCommandError>
where
    R: permissions::server_audit::Remote,
    F: FnOnce(profile::Profile) -> R,
{
    let (loaded, _) = permissions::audit::load(solution, request.project.as_deref())
        .map_err(AuditCommandError::Audit)?;
    let profile =
        profile::load(&solution.root, &request.profile).map_err(AuditCommandError::Profile)?;
    let remote = open(profile);
    Ok(permissions::platform::run_with_progress(
        &remote,
        &loaded,
        matches!(request.mode, Mode::Apply),
        progress,
    ))
}

/// The arguments of `permissions init`.
#[derive(Clone, Debug)]
pub struct InitRequest {
    pub project: Option<String>,
    pub from_helper: bool,
    pub mode: Mode,
    pub lock_label: &'static str,
}

#[derive(Debug)]
pub struct InitOutcome {
    pub drafts: Vec<permissions::init::Draft>,
    pub written: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum InitCommandError {
    #[error("{0}")]
    Lock(lock::LockError),
    #[error("{0}")]
    Init(permissions::init::InitError),
    #[error("{0}")]
    Write(transaction::TransactionError),
}

impl Coded for InitCommandError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Lock(error) => error.code(),
            Self::Init(error) => error.code(),
            Self::Write(error) => error.code(),
        }
    }
}

/// Draft a permissions.toml for each project without one, and with `Apply` write the drafts:
/// new files only, in one transaction.
pub fn execute_init(
    solution: &Solution,
    request: &InitRequest,
    notices: &mut Notices,
) -> Result<InitOutcome, InitCommandError> {
    let lock = match request.mode {
        Mode::Apply => Some(
            lock_workspace(solution, request.lock_label, notices)
                .map_err(InitCommandError::Lock)?,
        ),
        Mode::Plan => None,
    };
    let drafts =
        permissions::init::draft(solution, request.project.as_deref(), request.from_helper)
            .map_err(InitCommandError::Init)?;
    let Some(lock) = lock else {
        return Ok(InitOutcome {
            drafts,
            written: false,
        });
    };
    let mut operation = transaction::Transaction::new(&solution.root, request.lock_label);
    for draft in &drafts {
        operation
            .create_file(&draft.path, draft.text.clone().into_bytes())
            .map_err(InitCommandError::Write)?;
    }
    operation.apply(&lock).map_err(InitCommandError::Write)?;
    Ok(InitOutcome {
        drafts,
        written: true,
    })
}

/// The arguments of `permissions apply`.
#[derive(Clone, Debug)]
pub struct ApplyRequest {
    pub project: Option<String>,
    pub mode: Mode,
    pub lock_label: &'static str,
}

#[derive(Debug)]
pub struct ApplyOutcome {
    pub plan: permissions::apply::ApplyPlan,
    /// Whether the files were written.
    pub applied: bool,
    #[allow(
        dead_code,
        reason = "the command facade's Effects (COMMAND_FACADE.md); no adapter reads it yet"
    )]
    effects: Effects,
}

impl ApplyOutcome {
    #[allow(
        dead_code,
        reason = "the command facade's Effects (COMMAND_FACADE.md); no adapter reads it yet"
    )]
    pub(crate) const fn effects(&self) -> Effects {
        self.effects
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ApplyCommandError {
    #[error("{0}")]
    Lock(lock::LockError),
    #[error("{0}")]
    Plan(permissions::apply::ApplyError),
    #[error("{0}")]
    Write(transaction::TransactionError),
}

impl Coded for ApplyCommandError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Lock(error) => error.code(),
            Self::Plan(error) => error.code(),
            Self::Write(error) => error.code(),
        }
    }
}

/// [`execute_apply_with_progress`] without a progress reporter.
#[cfg(test)]
pub(crate) fn execute_apply(
    solution: &Solution,
    request: &ApplyRequest,
    notices: &mut Notices,
) -> Result<ApplyOutcome, ApplyCommandError> {
    execute_apply_with_progress(solution, request, notices, &crate::core::progress::NONE)
}

/// Plan writing each project's permission policy into its entity XML, and with `Apply` write it:
/// every changed file in one transaction, under the workspace lock taken before planning.
///
/// It reports one step per entity planned.
pub fn execute_apply_with_progress(
    solution: &Solution,
    request: &ApplyRequest,
    notices: &mut Notices,
    progress: &dyn Progress,
) -> Result<ApplyOutcome, ApplyCommandError> {
    let lock = match request.mode {
        Mode::Apply => Some(
            lock_workspace(solution, request.lock_label, notices)
                .map_err(ApplyCommandError::Lock)?,
        ),
        Mode::Plan => None,
    };
    let plan =
        permissions::apply::plan_with_progress(solution, request.project.as_deref(), progress)
            .map_err(ApplyCommandError::Plan)?;
    let Some(lock) = lock else {
        return Ok(ApplyOutcome {
            plan,
            applied: false,
            effects: Effects::new(Access::Read, Access::None),
        });
    };
    let mut operation = transaction::Transaction::new(&solution.root, request.lock_label);
    for change in plan.changes() {
        operation
            .replace_file(&change.path, &change.before, change.after.clone())
            .map_err(ApplyCommandError::Write)?;
    }
    let wrote = !operation.is_empty();
    operation.apply(&lock).map_err(ApplyCommandError::Write)?;
    Ok(ApplyOutcome {
        plan,
        applied: true,
        effects: Effects::new(
            if wrote { Access::Write } else { Access::Read },
            Access::None,
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diff_needs_no_lock_but_a_push_takes_one_before_anything_else() {
        let root_guard = tempfile::Builder::new()
            .prefix("twaco-command-permissions-")
            .tempdir()
            .unwrap();
        let root = root_guard.path().to_path_buf();
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let held = lock::acquire(&root, "holder", &[]).unwrap();
        let request = PermissionsRequest {
            target: StatusTarget::All,
            project: None,
            mode: Mode::Plan,
            profile: "default".to_string(),
            lock_label: "permissions",
        };
        assert!(matches!(
            execute::<crate::core::server::Client, _>(
                &solution,
                &request,
                crate::core::server::Client::new,
                &mut Notices::default()
            ),
            Err(PermissionsCommandError::Profile(_))
        ));
        let mut push = request;
        push.mode = Mode::Apply;
        assert!(matches!(
            execute::<crate::core::server::Client, _>(
                &solution,
                &push,
                crate::core::server::Client::new,
                &mut Notices::default()
            ),
            Err(PermissionsCommandError::Lock(_))
        ));
        drop(held);
    }
}
