//! The command policy around deploy's gates, backup and workspace record.

use super::{lock_workspace, Access, Effects, Mode, Notices};
use crate::core::backup;
use crate::core::check;
use crate::core::codes::{Coded, ErrorCode};
use crate::core::config::Solution;
use crate::core::progress::Progress;
use crate::core::{
    deploy, entity::key::EntityKey, localization, lock, network, profile, push, requirements,
    workspace,
};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeployRequest {
    pub mode: Mode,
    pub force: bool,
    pub backup: bool,
    pub skip_checks: bool,
    pub only_projects: Vec<String>,
    pub only: Vec<String>,
    pub backend_only: bool,
    pub changed_since: Option<String>,
    pub exclude: Vec<String>,
    /// Also exclude the entities that reference an excluded one.
    pub with_dependents: bool,
    pub profile: String,
    pub lock_label: &'static str,
    /// Run a building block's deploy step even when the framework has it Configured.
    pub redeploy_blocks: bool,
}

#[derive(Debug)]
pub enum DeployOutcome {
    GatesBlocked {
        report: check::CheckReport,
        effects: Effects,
    },
    Complete {
        report: Box<deploy::Report>,
        gates: Option<check::CheckReport>,
        notes: Vec<String>,
        backup: Option<String>,
        /// The localization tables a whole-solution deploy carries: planned, or imported when
        /// applied. `None` when the deploy does not carry them.
        localization: Option<localization::Pushed>,
        effects: Effects,
    },
}

impl DeployOutcome {
    #[allow(
        dead_code,
        reason = "the command facade's Effects (COMMAND_FACADE.md); no adapter reads it yet"
    )]
    pub(crate) const fn effects(&self) -> Effects {
        match self {
            Self::GatesBlocked { effects, .. } | Self::Complete { effects, .. } => *effects,
        }
    }
}

/// A remote used by deploy, its pre-overwrite backup, its localization tables and the
/// requirements it checks before importing.
pub trait Remote:
    deploy::Remote + backup::Remote + localization::Remote + network::Remote + requirements::Remote
{
}

impl<
        T: deploy::Remote
            + backup::Remote
            + localization::Remote
            + network::Remote
            + requirements::Remote
            + ?Sized,
    > Remote for T
{
}

#[derive(Debug, thiserror::Error)]
pub enum DeployCommandError {
    #[error("{0}")]
    Lock(lock::LockError),
    #[error("{why}")]
    Profile {
        why: profile::ProfileError,
        gates: Option<check::CheckReport>,
    },
    #[error("{why}")]
    Plan {
        why: String,
        gates: Option<check::CheckReport>,
    },
    #[error("{why}")]
    Backup {
        why: backup::BackupError,
        gates: Option<check::CheckReport>,
    },
    #[error("{why}")]
    Deploy {
        why: Box<deploy::DeployError>,
        backup: Option<String>,
        gates: Option<check::CheckReport>,
        /// What the refused or failed imports would have done to Network connections.
        network_changes: Vec<deploy::NetworkChange>,
    },
    /// The localization tables stopped the deploy: before any import, or after the entities
    /// were imported (`deployed`).
    #[error("{}", localization_failure(why, *deployed))]
    Localization {
        why: Box<localization::LocalizationError>,
        deployed: bool,
        backup: Option<String>,
        gates: Option<check::CheckReport>,
    },
}

fn localization_failure(why: &localization::LocalizationError, deployed: bool) -> String {
    if deployed {
        format!(
            "the entities were deployed, but the localization tables were not: {why}; \
             `twaco localization push --apply` retries them"
        )
    } else {
        format!("localization tables: {why}; nothing was imported")
    }
}

impl DeployCommandError {
    /// Write the message. With `word`, each failure step stands where it belongs in the text.
    pub fn describe(&self, word: Option<deploy::WordDeployStep<'_>>) -> String {
        match self {
            Self::Deploy { why, .. } => why.describe(word),
            _ => self.to_string(),
        }
    }

    pub fn backup(&self) -> Option<&str> {
        match self {
            Self::Deploy { backup, .. } | Self::Localization { backup, .. } => backup.as_deref(),
            _ => None,
        }
    }

    pub fn gates(&self) -> Option<&check::CheckReport> {
        match self {
            Self::Plan { gates, .. }
            | Self::Backup { gates, .. }
            | Self::Deploy { gates, .. }
            | Self::Localization { gates, .. } => gates.as_ref(),
            Self::Lock(_) => None,
            Self::Profile { gates, .. } => gates.as_ref(),
        }
    }
}

impl Coded for DeployCommandError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Lock(error) => error.code(),
            Self::Profile { why, .. } => why.code(),
            Self::Plan { .. } => ErrorCode::Unclassified,
            Self::Backup { why, .. } => why.code(),
            Self::Deploy { why, .. } => why.code(),
            Self::Localization { why, .. } => why.code(),
        }
    }
}

struct DeployChecker<'a, R>(&'a R);

impl<R: deploy::Remote> check::ScriptChecker for DeployChecker<'_, R> {
    fn check_script(
        &self,
        script: &str,
    ) -> Result<crate::core::server::ScriptCheck, crate::core::server::ServerError> {
        self.0.check_script(script)
    }
}

/// What importing each bundled Network does to the server's connections. Only reported: a
/// server whose connections changed since the last deploy is already refused by the baseline
/// guard, and removals the repository made on purpose are what the deploy is for.
fn network_changes<R: network::Remote>(
    projects: &[deploy::ProjectBundle],
    remote: &R,
) -> Result<Vec<deploy::NetworkChange>, String> {
    let mut changes = Vec::new();
    for entity in projects
        .iter()
        .flat_map(|project| &project.entities)
        .filter(|entity| entity.collection == "Networks")
    {
        let repository = network::parse(&entity.bytes)
            .map_err(|error| format!("Networks/{}: {error}", entity.name))?;
        // A Network the server does not have yet has no connections to lose.
        let server = match remote.connections(&entity.name, false) {
            Ok(rows) => rows,
            Err(error) if error.is_not_found() => Vec::new(),
            Err(error) => return Err(format!("Networks/{}: {error}", entity.name)),
        };
        let diff = super::network::diff(&repository, &server);
        let change = deploy::NetworkChange {
            name: entity.name.clone(),
            adds: diff.repository_only.len(),
            moves: diff.different.len(),
            removes: diff.server_only.len(),
        };
        if change.adds + change.moves + change.removes != 0 {
            changes.push(change);
        }
    }
    Ok(changes)
}

/// A server-only project is legitimate, but silently importing its members into the platform
/// default project is not. Check this before the first import.
fn projects_exist<R: push::Remote>(
    projects: &[deploy::ProjectBundle],
    remote: &R,
) -> Result<(), String> {
    for project in projects {
        if project.project == "PTCDefaultProject"
            || project
                .entities
                .iter()
                .any(|entity| entity.collection == "Projects" && entity.name == project.project)
        {
            continue;
        }
        let key =
            EntityKey::address("Projects", &project.project).map_err(|error| error.to_string())?;
        if remote
            .fetch(&key)
            .map_err(|error| format!("Projects/{}: {error}", project.project))?
            .is_none()
        {
            return Err(format!("project {} is neither in this deploy nor on the server; run `twaco new project {}`", project.project, project.project));
        }
    }
    Ok(())
}

/// Run a deploy. Applying takes the workspace lock before gates or bundle planning, because any
/// successful import records the baseline for exactly those bytes.
pub fn execute<R, F>(
    solution: &Solution,
    request: &DeployRequest,
    open: F,
    notices: &mut Notices,
    progress: &dyn Progress,
) -> Result<DeployOutcome, DeployCommandError>
where
    R: Remote,
    F: Fn(profile::Profile) -> R,
{
    let _lock = match request.mode {
        Mode::Plan => None,
        Mode::Apply => Some(
            lock_workspace(solution, request.lock_label, notices)
                .map_err(DeployCommandError::Lock)?,
        ),
    };
    if !request.only.is_empty() && request.changed_since.is_some() {
        return Err(DeployCommandError::Plan {
            why: "--only cannot be combined with --changed-since".to_string(),
            gates: None,
        });
    }
    if let Some(revision) = request.changed_since.as_deref() {
        crate::core::bundle::validate_changed_since(solution, revision)
            .map_err(|why| DeployCommandError::Plan { why, gates: None })?;
    }
    let gate_reads_server = solution.gates.live || solution.root.join(requirements::FILE).exists();
    let mut gates = if !request.skip_checks {
        let mut report = check::run(solution);
        if gate_reads_server {
            match profile::load(&solution.root, &request.profile) {
                Ok(profile) => {
                    let remote = open(profile);
                    if solution.gates.live {
                        report.gates.push(check::live_parse_with_progress(
                            solution,
                            Ok(&DeployChecker(&remote)),
                            progress,
                        ));
                    }
                    if solution.root.join(requirements::FILE).exists() {
                        check::requirements_on_server(solution, &mut report, &remote, progress);
                    }
                }
                // The profile error stops the deploy below; the offline requirements gate stands.
                Err(error) if solution.gates.live => report.gates.push(
                    check::live_parse_with_progress(solution, Err(error.to_string()), progress),
                ),
                Err(_) => {}
            }
        }
        // A deploy of some projects is not stopped by what is wrong in the others.
        report.scope_to_projects(solution, &request.only_projects);
        Some(report)
    } else {
        None
    };
    let entity_narrowed =
        !request.only.is_empty() || request.changed_since.is_some() || !request.exclude.is_empty();
    if !entity_narrowed && gates.as_ref().is_some_and(check::CheckReport::blocks) {
        return Ok(gates_blocked(
            gates.take().expect("the report was checked"),
            gate_reads_server,
        ));
    }
    let (projects, mut notes) = match deploy::plan_bundles(
        solution,
        &request.profile,
        deploy::PlanOptions {
            only_projects: &request.only_projects,
            only: &request.only,
            backend_only: request.backend_only,
            changed_since: request.changed_since.as_deref(),
            exclude: &request.exclude,
            with_dependents: request.with_dependents,
            apply: matches!(request.mode, Mode::Apply),
        },
    ) {
        Ok(planned) => planned,
        // An unnarrowed deploy whose gates block has returned above. A narrowed one cannot scope
        // its gates without a plan, so the selector error stands alone, not beside the failures
        // of entities the deploy would never have touched.
        Err(why) => {
            let gates = if entity_narrowed { None } else { gates };
            return Err(DeployCommandError::Plan { why, gates });
        }
    };
    if entity_narrowed {
        if let Some(report) = &mut gates {
            report.scope_to_entities(solution, &planned_entity_files(solution, &projects));
        }
    }
    if gates.as_ref().is_some_and(check::CheckReport::blocks) {
        return Ok(gates_blocked(
            gates.take().expect("the report was checked"),
            gate_reads_server,
        ));
    }
    if let Err(why) = thing_property_stamps(&projects) {
        return Err(DeployCommandError::Plan { why, gates });
    }
    let profile = match profile::load(&solution.root, &request.profile) {
        Ok(profile) => profile,
        Err(why) => return Err(DeployCommandError::Profile { why, gates }),
    };
    let remote = open(profile.clone());
    if let Err(why) = projects_exist(&projects, &remote) {
        return Err(DeployCommandError::Plan { why, gates });
    }
    let network_changes = match network_changes(&projects, &remote) {
        Ok(changes) => changes,
        Err(why) => return Err(DeployCommandError::Plan { why, gates }),
    };
    // Planned before anything is imported, so a table the server would refuse stops the deploy
    // while nothing has been sent.
    let tables = if carries_localization(solution, request) {
        match localization::push(solution, &remote, None, false, false, progress) {
            Ok(planned) => Some(planned),
            Err(why) => {
                return Err(DeployCommandError::Localization {
                    why: Box::new(why),
                    deployed: false,
                    backup: None,
                    gates,
                })
            }
        }
    } else {
        None
    };
    let backup = if matches!(request.mode, Mode::Apply) && request.force && request.backup {
        match backup::before_forced_deploy(
            &remote,
            solution,
            &request.profile,
            &projects,
            &backup::new_stamp(),
        ) {
            Ok(saved) => saved,
            Err(why) => return Err(DeployCommandError::Backup { why, gates }),
        }
    } else {
        None
    };
    let mut report = match deploy::run_with_progress(
        &remote,
        &deploy::DiskBaseline::new(&solution.root, &request.profile),
        &profile,
        &projects,
        deploy::RunOptions {
            apply: matches!(request.mode, Mode::Apply),
            force: request.force,
            only: !request.only.is_empty(),
            redeploy_blocks: request.redeploy_blocks,
        },
        progress,
    ) {
        Ok(report) => report,
        Err(why) => {
            // What imported before the failure also changed the targets of its groups.
            if matches!(request.mode, Mode::Apply) && !why.imported().is_empty() {
                let _ = deploy::record_permission_group_targets(
                    &remote,
                    solution,
                    &request.profile,
                    &projects,
                    why.imported(),
                    progress,
                );
            }
            return Err(DeployCommandError::Deploy {
                why: Box::new(why),
                backup,
                gates,
                network_changes,
            });
        }
    };
    if matches!(request.mode, Mode::Apply) {
        match deploy::record_permission_group_targets(
            &remote,
            solution,
            &request.profile,
            &projects,
            &report.imported,
            progress,
        ) {
            Ok((recorded, target_notes)) => {
                if recorded > 0 {
                    notes.push(format!(
                        "PermissionGroup target baselines recorded: {recorded}"
                    ));
                }
                notes.extend(target_notes);
            }
            Err(why) => {
                return Err(DeployCommandError::Deploy {
                    why: Box::new(why),
                    backup,
                    gates,
                    network_changes,
                })
            }
        }
    }
    report.network_changes = network_changes;
    let localization = match tables {
        Some(planned) if matches!(request.mode, Mode::Apply) && !planned.tables.is_empty() => {
            match localization::push(solution, &remote, None, false, true, progress) {
                Ok(pushed) => Some(pushed),
                Err(why) => {
                    return Err(DeployCommandError::Localization {
                        why: Box::new(why),
                        deployed: true,
                        backup,
                        gates,
                    })
                }
            }
        }
        tables => tables,
    };
    let workspace = if matches!(request.mode, Mode::Apply) {
        Access::Write
    } else {
        Access::Read
    };
    let server = if matches!(request.mode, Mode::Apply) {
        Access::Write
    } else {
        Access::Read
    };
    if backup.is_some() && matches!(request.mode, Mode::Apply) {
        backup::settle(solution);
    }
    Ok(DeployOutcome::Complete {
        report: Box::new(report),
        gates,
        notes,
        backup,
        localization,
        effects: Effects::new(workspace, server),
    })
}

/// Gates that stop the deploy before anything is sent; the server was read only when a gate
/// asked it (live parse, server requirements).
fn gates_blocked(report: check::CheckReport, gate_reads_server: bool) -> DeployOutcome {
    let server = if gate_reads_server {
        Access::Read
    } else {
        Access::None
    };
    DeployOutcome::GatesBlocked {
        report,
        effects: Effects::new(Access::Read, server),
    }
}

/// The repository files of the entities the planned bundles carry, relative to the solution root
/// with `/` separators, as gate findings name files.
fn planned_entity_files(
    solution: &Solution,
    projects: &[deploy::ProjectBundle],
) -> BTreeSet<String> {
    let planned: BTreeSet<(&str, &str)> = projects
        .iter()
        .flat_map(|project| &project.entities)
        .map(|entity| (entity.collection.as_str(), entity.name.as_str()))
        .collect();
    workspace::discover(solution)
        .entities
        .into_iter()
        .filter(|file| planned.contains(&(file.info.collection.as_str(), file.info.name.as_str())))
        .map(|file| solution.relative(&file.path).replace('\\', "/"))
        .collect()
}

/// Importer requires all three stored-value children although comparison intentionally ignores
/// the two server-owned ones. Refuse before a bundle can make that malformed value server input.
fn thing_property_stamps(projects: &[deploy::ProjectBundle]) -> Result<(), String> {
    for entity in projects.iter().flat_map(|project| &project.entities) {
        if entity.collection != "Things" {
            continue;
        }
        let tree = crate::core::normalise::entity_of(&entity.bytes)
            .map_err(|error| format!("Things/{}: {error}", entity.name))?;
        for block in &tree.children {
            let crate::core::normalise::Node::Element(block) = block else {
                continue;
            };
            if block.name != b"ThingProperties" {
                continue;
            }
            for property in &block.children {
                let crate::core::normalise::Node::Element(property) = property else {
                    continue;
                };
                let tags: Vec<_> = property
                    .children
                    .iter()
                    .filter_map(|child| match child {
                        crate::core::normalise::Node::Element(child) => Some(child.name.as_slice()),
                        _ => None,
                    })
                    .collect();
                if tags.contains(&b"Value".as_slice())
                    && (!tags.contains(&b"Timestamp".as_slice())
                        || !tags.contains(&b"Quality".as_slice()))
                {
                    return Err(format!(
                        "Things/{}: ThingProperties/{} has a Value without Timestamp and Quality; restore both before deploy",
                        entity.name,
                        String::from_utf8_lossy(&property.name)
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Whether this deploy carries the localization tables: a deploy of the whole solution does,
/// when it has table files (or files that look like tables and cannot be read, which then stop
/// it). A deploy of some projects or entities, or of the backend only, leaves them to
/// `twaco localization push`: the tables are shared by every project.
fn carries_localization(solution: &Solution, request: &DeployRequest) -> bool {
    request.only.is_empty()
        && request.only_projects.is_empty()
        && !request.backend_only
        && localization::discover(&localization::root(solution)).map_or(true, |found| {
            !found.files.is_empty() || !found.unreadable.is_empty()
        })
}

/// How a deploy result ends, for the adapter that prints it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeployJsonKind {
    /// The deploy finished.
    Done,
    /// The deploy stopped and the value says why.
    Failed,
    /// Conflicts with the server stopped the deploy before any import.
    Drift,
    /// The deploy failed with a coded error that has no richer value.
    Error,
}

/// The override that lets a stopped deploy go on. Each adapter words it in its own flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeployOverride {
    /// Skip the gates that blocked the deploy.
    SkipChecks,
    /// Overwrite the entities the conflict check refused.
    Force,
}

/// One deploy result as JSON, and how it ended.
#[derive(Clone, Debug)]
pub struct DeployJson {
    pub value: serde_json::Value,
    pub kind: DeployJsonKind,
    /// The structure gate's findings, also under `structure_findings` in `value`.
    pub structure_findings: Vec<String>,
    /// The refusal behind each entry of `refused`, in the same order.
    pub refusals: Vec<push::Refusal>,
}

impl DeployJson {
    /// Append the adapter's wording of the next steps to the `hint` and `explanation` of every
    /// refused entity. Core states the reason only, so a refusal never names an adapter's flags.
    pub fn add_refusal_advice(&mut self, word: impl Fn(&[push::PushStep], &str) -> String) {
        let Some(entries) = self.value["refused"].as_array_mut() else {
            return;
        };
        for (entry, refusal) in entries.iter_mut().zip(&self.refusals) {
            let entity = entry["entity"].as_str().unwrap_or_default().to_string();
            let advice = word(&refusal.next_steps(), &entity);
            if advice.is_empty() {
                continue;
            }
            for key in ["hint", "explanation"] {
                if let Some(text) = entry[key].as_str() {
                    entry[key] = serde_json::json!(format!("{text}; {advice}"));
                }
            }
        }
    }

    /// Rewrite the `note` and `error` of a failed deploy with the adapter's wording of each step.
    /// Core words the failure alone, so a failure never names an adapter's flags.
    pub fn add_step_advice(
        &mut self,
        failure: Option<&DeployCommandError>,
        word: impl Fn(&deploy::DeployStep) -> String,
    ) {
        let Some(failure) = failure else { return };
        let neutral = failure.to_string();
        let worded = failure.describe(Some(&word));
        for key in ["note", "error"] {
            if self.value[key].as_str() == Some(neutral.as_str()) {
                self.value[key] = serde_json::json!(worded);
            }
        }
    }

    /// The override that applies to the stage this result stopped at, if any.
    pub fn override_needed(&self) -> Option<DeployOverride> {
        match self.value["stage"].as_str() {
            Some("gates") => Some(DeployOverride::SkipChecks),
            Some("conflict check") => Some(DeployOverride::Force),
            _ => None,
        }
    }

    /// Append the adapter's wording of the override to the note of a result that stopped at an
    /// overridable stage. Any other result stays as it is.
    pub fn add_override_hint(&mut self, word: impl FnOnce(DeployOverride) -> &'static str) {
        let Some(needed) = self.override_needed() else {
            return;
        };
        if let Some(note) = self.value["note"].as_str() {
            self.value["note"] = serde_json::json!(format!("{note}{}", word(needed)));
        }
    }
}

/// Project one deploy result into JSON. The CLI and the MCP server both print this value.
///
/// `detail` lists every plan and every blocking gate. Notices stay with the adapter.
pub fn deploy_json(
    outcome: &Result<DeployOutcome, DeployCommandError>,
    dry_run: bool,
    detail: bool,
) -> DeployJson {
    use serde_json::json;
    let gates = match outcome {
        Ok(DeployOutcome::Complete { gates, .. }) => gates.as_ref(),
        Ok(DeployOutcome::GatesBlocked { report, .. }) => Some(report),
        Err(error) => error.gates(),
    };
    let findings = gates.map_or_else(Vec::new, |gates| gates.structure_findings());
    let mut kind = DeployJsonKind::Failed;
    let mut value = match outcome {
        Ok(DeployOutcome::GatesBlocked { report, .. }) => json!({
            "ok": false,
            "stage": "gates",
            "deployed": false,
            "findings": report.findings(),
            "broken": report.broken(),
            "blocking_gates": report.blocking(if detail { usize::MAX } else { 8 }),
            "note": "nothing was sent; fix these findings",
        }),
        Ok(DeployOutcome::Complete {
            report,
            notes,
            localization,
            backup,
            ..
        }) => {
            kind = DeployJsonKind::Done;
            let mut value =
                deploy_success_json(report, notes, localization.as_ref(), dry_run, detail);
            if let Some(dir) = backup {
                value["backup"] = json!(dir);
            }
            value
        }
        Err(error @ DeployCommandError::Localization { deployed, .. }) => json!({
            "ok": false,
            "stage": "localization",
            "entities_deployed": deployed,
            "note": error.to_string(),
        }),
        Err(DeployCommandError::Deploy {
            why,
            network_changes,
            ..
        }) => {
            let (mut value, rich) = deploy_failure_json(why, network_changes, detail);
            if value.get("warnings").is_none() {
                value["warnings"] = json!(why.warnings());
            }
            if matches!(why.as_ref(), deploy::DeployError::Conflicts(_)) {
                kind = DeployJsonKind::Drift;
            } else if !rich {
                kind = DeployJsonKind::Error;
            }
            value
        }
        Err(_) => {
            kind = DeployJsonKind::Error;
            json!({"ok": false})
        }
    };
    if let Err(error) = outcome {
        value["error"] = json!(error.to_string());
        if kind == DeployJsonKind::Error {
            value["code"] = json!(error.code().as_str());
        }
        if let Some(dir) = error.backup() {
            value["backup"] = json!(dir);
        }
    }
    if !findings.is_empty() {
        value["structure_findings"] = json!(findings);
    }
    let refusals = match outcome {
        Err(DeployCommandError::Deploy { why, .. }) => match why.as_ref() {
            deploy::DeployError::Conflicts(plans) => deploy::refused(plans)
                .filter_map(|plan| match &plan.decision {
                    push::Decision::Refuse(reason) => Some(reason.clone()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    DeployJson {
        value,
        kind,
        structure_findings: findings,
        refusals,
    }
}

fn deploy_success_json(
    report: &deploy::Report,
    notes: &[String],
    localization: Option<&localization::Pushed>,
    dry_run: bool,
    detail: bool,
) -> serde_json::Value {
    use serde_json::json;
    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for plan in &report.plans {
        let key = match &plan.decision {
            push::Decision::AlreadyThere => "unchanged",
            push::Decision::Create => "create",
            push::Decision::Update => "update",
            push::Decision::Refuse(_) => "refuse",
        };
        *counts.entry(key).or_default() += 1;
    }
    let entity = |p: &deploy::EntityPlan| format!("{}/{}", p.collection, p.name);
    let mut value = json!({
        "ok": true,
        "dry_run": dry_run,
        "projects": notes,
        "scripts_parsed": report.scripts_checked,
        "entities": counts,
        "warnings": report.plans.iter().flat_map(|p| p.warnings.clone()).collect::<Vec<_>>(),
        "unchanged_projects": report.unchanged,
        "calls": report.calls.iter().map(|c| json!({ "project": c.project, "call": c.call.to_string(), "post_import": c.post_import, "skipped": c.skipped })).collect::<Vec<_>>(),
        "network_connections": network_changes_json(&report.network_changes),
        "agents_narrowed_first": report.agents_narrowed.iter().map(agent_narrowing_json).collect::<Vec<_>>(),
        "building_blocks": report.blocks.iter().map(block_step_json).collect::<Vec<_>>(),
        "server_owned": report.plans.iter().filter(|p| !p.server_owned.is_empty() || !p.cleared.is_empty() || !p.repository_values.is_empty()).map(|p| json!({"entity": entity(p), "parts": p.server_owned, "clears": p.cleared, "repository_values": p.repository_values})).collect::<Vec<_>>(),
    });
    for (key, values) in crate::core::bundle::notes_by_kind(notes) {
        if !values.is_empty() {
            value[key] = json!(values);
        }
    }
    if let Some(pushed) = localization {
        value["localization"] = json!(pushed
            .tables
            .iter()
            .map(|table| json!({
                "table": table.table,
                "create": table.create,
                "set": table.set.len(),
                "imported": pushed.applied,
            }))
            .collect::<Vec<_>>());
    }
    // A dry run imports nothing: the lists are empty rather than absent, so a script can read them.
    value["imported"] = json!(report.imported);
    value["kept"] = json!(report.kept.len());
    value["changed_by_deploy_step"] = json!(report
        .changed_by_deploy
        .iter()
        .map(|(c, n)| format!("{c}/{n}"))
        .collect::<Vec<_>>());
    if detail || report.plans.iter().any(|p| !p.removed_members.is_empty()) {
        value["plans"] = json!(report
            .plans
            .iter()
            .map(|p| {
                let mut plan = json!({ "entity": entity(p), "warnings": p.warnings, "removed_members": p.removed_members, "server_owned": p.server_owned, "cleared": p.cleared, "repository_values": p.repository_values });
                plan.as_object_mut()
                    .expect("plan is an object")
                    .extend(p.decision.json_fields());
                plan
            })
            .collect::<Vec<_>>());
    }
    value
}

/// The value for a deploy the import or the checks stopped, and whether it is a rich value
/// rather than a bare error.
fn deploy_failure_json(
    why: &deploy::DeployError,
    networks: &[deploy::NetworkChange],
    detail: bool,
) -> (serde_json::Value, bool) {
    use serde_json::json;
    match why {
        deploy::DeployError::ParseFailed(failures) => (
            json!({
                "ok": false,
                "stage": "server script parse",
                "failures": failures
                    .iter()
                    .map(|f| json!({ "entity": f.entity, "service": f.service, "line": f.line, "column": f.column, "message": f.message }))
                    .collect::<Vec<_>>(),
                "note": "nothing was imported",
            }),
            true,
        ),
        deploy::DeployError::Conflicts(conflicts) => (
            json!({
                "ok": false,
                "stage": "conflict check",
                "network_connections": network_changes_json(networks),
                "warnings": conflicts.iter().flat_map(|p| p.warnings.clone()).collect::<Vec<_>>(),
                // A short reason per entity; the full sentence, with hashes, is detail.
                "refused": deploy::refused(conflicts)
                    .map(|c| {
                        let entity = format!("{}/{}", c.collection, c.name);
                        let mut entry = json!({ "entity": entity, "warnings": c.warnings, "server_owned": c.server_owned, "cleared": c.cleared, "repository_values": c.repository_values });
                        let full = match &c.decision {
                            push::Decision::Refuse(reason) => {
                                entry
                                    .as_object_mut()
                                    .expect("entry is an object")
                                    .extend(reason.json_fields());
                                reason.reason_text()
                            }
                            _ => "unexpected".to_string(),
                        };
                        entry["hint"] = json!(match &c.hint {
                            Some(hint) => format!("{hint}; {full}"),
                            None => full.clone(),
                        });
                        if detail {
                            entry["explanation"] = json!(full);
                        }
                        entry
                    })
                    .collect::<Vec<_>>(),
                "note": "nothing was imported. server-changed: the server moved since the last sync. \
                         no-baseline: the sides differ and nothing records which changed (see status). \
                         deleted-on-server: it was removed there.",
            }),
            true,
        ),
        deploy::DeployError::NotKept(report) => (
            json!({
                "ok": false,
                "warnings": report.plans.iter().flat_map(|p| &p.warnings).collect::<Vec<_>>(),
                "stage": "read-back",
                "imported": report.imported,
                "not_kept": report
                    .not_kept
                    .iter()
                    .map(|n| json!({ "entity": format!("{}/{}", n.collection, n.name), "sent": n.sent, "read_back": n.read_back, "error": n.error, "only_permissions": n.only_permissions, "added_dependencies": n.added_dependencies, "differences": n.differences }))
                    .collect::<Vec<_>>(),
            }),
            true,
        ),
        deploy::DeployError::Import { imported, .. } => (
            json!({"ok": false, "stage": "import", "note": why.to_string(), "imported": imported, "warnings": why.warnings()}),
            true,
        ),
        _ if !why.warnings().is_empty() => (
            json!({"ok": false, "note": why.to_string(), "warnings": why.warnings()}),
            true,
        ),
        _ => (json!({"ok": false}), false),
    }
}

fn network_changes_json(changes: &[deploy::NetworkChange]) -> Vec<serde_json::Value> {
    changes
        .iter()
        .map(|change| serde_json::json!({"network": change.name, "adds": change.adds, "moves": change.moves, "removes": change.removes, "data_loss": change.removes != 0}))
        .collect()
}

/// An agent imported before the bundles without what the deploy's namespaces drop.
fn agent_narrowing_json(narrowing: &deploy::AgentNarrowing) -> serde_json::Value {
    serde_json::json!({
        "agent": format!("AIAgents/{}", narrowing.name),
        "project": narrowing.project,
        "dropped": narrowing.dropped.iter().map(|d| serde_json::json!({"namespace": d.namespace, "tools": d.tools, "resources": d.resources, "prompts": d.prompts})).collect::<Vec<_>>(),
    })
}

/// Each building block's deploy step, as JSON.
fn block_step_json(step: &deploy::BlockStep) -> serde_json::Value {
    serde_json::json!({
        "project": step.project, "entry_point": step.entry_point, "state": step.state,
        "runs": step.runs, "configured": step.done,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::lock;

    fn failed(
        why: deploy::DeployError,
        network_changes: Vec<deploy::NetworkChange>,
    ) -> DeployCommandError {
        DeployCommandError::Deploy {
            why: Box::new(why),
            backup: Some(".twaco/backups/x".to_string()),
            gates: None,
            network_changes,
        }
    }

    #[test]
    fn a_parse_failure_names_the_script_that_failed() {
        let error = failed(
            deploy::DeployError::ParseFailed(vec![deploy::ParseFailure {
                entity: "Things/Acme.T".into(),
                service: "Run".into(),
                line: 3,
                column: 7,
                message: "unexpected token".into(),
            }]),
            Vec::new(),
        );
        let projection = deploy_json(&Err(error), false, false);
        assert_eq!(projection.kind, DeployJsonKind::Failed);
        let value = projection.value;
        assert_eq!(value["ok"], false);
        assert_eq!(value["failures"][0]["entity"], "Things/Acme.T");
        assert_eq!(value["failures"][0]["service"], "Run");
        assert_eq!(value["failures"][0]["line"], 3);
        assert_eq!(value["failures"][0]["column"], 7);
        assert!(value["error"].as_str().is_some(), "{value}");
        assert_eq!(value["backup"], ".twaco/backups/x");
    }

    #[test]
    fn a_not_kept_entity_is_listed_with_its_differences() {
        let report = deploy::Report {
            not_kept: vec![deploy::NotKept {
                collection: "Things".into(),
                name: "Acme.T".into(),
                sent: "aa".into(),
                read_back: Some("bb".into()),
                error: None,
                only_permissions: false,
                added_dependencies: Vec::new(),
                differences: vec!["description differs".into()],
            }],
            ..Default::default()
        };
        let value = deploy_json(
            &Err(failed(
                deploy::DeployError::NotKept(Box::new(report)),
                Vec::new(),
            )),
            false,
            false,
        )
        .value;
        assert_eq!(value["stage"], "read-back");
        assert_eq!(value["not_kept"][0]["entity"], "Things/Acme.T");
        assert_eq!(
            value["not_kept"][0]["differences"][0],
            "description differs"
        );
    }

    #[test]
    fn a_network_change_is_named_network_and_flags_data_loss() {
        let changes = vec![deploy::NetworkChange {
            name: "Acme.Plant".into(),
            adds: 1,
            moves: 0,
            removes: 2,
        }];
        let report = deploy::Report {
            network_changes: changes,
            ..Default::default()
        };
        let outcome = DeployOutcome::Complete {
            report: Box::new(report),
            gates: None,
            notes: Vec::new(),
            backup: None,
            localization: None,
            effects: Effects::new(Access::Read, Access::Read),
        };
        let projection = deploy_json(&Ok(outcome), true, false);
        assert_eq!(projection.kind, DeployJsonKind::Done);
        let change = &projection.value["network_connections"][0];
        assert_eq!(change["network"], "Acme.Plant");
        assert_eq!(change["data_loss"], true);
        assert!(change.get("name").is_none(), "{change}");
    }

    #[test]
    fn a_conflict_is_drift_and_names_its_reason_and_hashes() {
        let plan = deploy::EntityPlan {
            warnings: Vec::new(),
            removed_members: Vec::new(),
            hint: None,
            server_owned: Vec::new(),
            cleared: Vec::new(),
            repository_values: Vec::new(),
            project: "Acme".into(),
            collection: "Things".into(),
            name: "Acme.T".into(),
            decision: push::Decision::Refuse(push::Refusal::Conflict {
                server: "s1".into(),
                baseline: "b1".into(),
            }),
        };
        let projection = deploy_json(
            &Err(failed(
                deploy::DeployError::Conflicts(vec![plan]),
                Vec::new(),
            )),
            false,
            false,
        );
        assert_eq!(projection.kind, DeployJsonKind::Drift);
        let refused = &projection.value["refused"][0];
        assert_eq!(refused["reason"], "server-changed");
        assert_eq!(refused["server"], "s1");
        assert_eq!(refused["baseline"], "b1");
        assert!(!projection.value.to_string().contains("Refuse("));
    }

    #[test]
    fn a_bare_coded_error_is_an_error_kind_with_its_code() {
        let error = DeployCommandError::Plan {
            why: "no projects".into(),
            gates: None,
        };
        let projection = deploy_json(&Err(error), false, false);
        assert_eq!(projection.kind, DeployJsonKind::Error);
        assert_eq!(projection.value["ok"], false);
        assert_eq!(projection.value["error"], "no projects");
        assert!(projection.value["code"].is_string());
    }

    struct NetworkFake(Vec<network::ServerConnection>);

    #[test]
    fn stored_values_without_server_stamps_are_refused_before_deploy() {
        let project = deploy::ProjectBundle {
            project: "Acme".into(),
            file_name: "Acme.xml".into(),
            bytes: Vec::new(),
            entities: vec![deploy::Entity {
                derived: Default::default(),
                server_owned: Vec::new(),
                collection: "Things".into(),
                name: "Acme.Timer".into(),
                bytes: b"<Entities><Things><Thing name=\"Acme.Timer\"><ThingProperties><big><Value>1.2345678E7</Value></big></ThingProperties></Thing></Things></Entities>".to_vec(),
            }],
            scripts: Vec::new(),
            deploy: None,
            framework: false,
            post_import: Vec::new(),
        };
        let error = thing_property_stamps(&[project]).unwrap_err();
        assert!(error.contains("Things/Acme.Timer") && error.contains("big"));
    }
    impl network::Remote for NetworkFake {
        fn connections(
            &self,
            _: &str,
            _: bool,
        ) -> Result<Vec<network::ServerConnection>, crate::core::server::ServerError> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn deploy_network_preflight_counts_replaced_connections_as_data_loss() {
        let project = deploy::ProjectBundle {
            project: "Acme".into(),
            file_name: "Acme.xml".into(),
            bytes: Vec::new(),
            entities: vec![deploy::Entity {
                derived: Default::default(),
                server_owned: Vec::new(),
                collection: "Networks".into(),
                name: "Acme.Plant".into(),
                bytes: b"<Entities><Networks><Network name=\"Acme.Plant\" projectName=\"Acme\"><Connections><Connection connectionType=\"Contains\" from=\"\" to=\"Acme.Site\"></Connection></Connections></Network></Networks></Entities>".to_vec(),
            }],
            scripts: Vec::new(),
            deploy: None,
            post_import: Vec::new(),
            framework: false,
        };
        let server = NetworkFake(vec![network::ServerConnection {
            connection_type: "Contains".into(),
            from: "".into(),
            to: "Acme.ServerSite".into(),
            template: None,
        }]);
        assert_eq!(
            network_changes(&[project], &server).unwrap(),
            vec![deploy::NetworkChange {
                name: "Acme.Plant".into(),
                adds: 1,
                moves: 0,
                removes: 1,
            }]
        );
    }

    struct NoNetwork;
    impl network::Remote for NoNetwork {
        fn connections(
            &self,
            network: &str,
            _: bool,
        ) -> Result<Vec<network::ServerConnection>, crate::core::server::ServerError> {
            Err(crate::core::server::ServerError::Http {
                method: crate::core::server::Method::Post,
                status: 404,
                url: format!("Networks/{network}"),
                body: String::new(),
            })
        }
    }

    #[test]
    fn a_network_new_to_the_server_only_adds_connections() {
        let project = deploy::ProjectBundle {
            project: "Acme".into(),
            file_name: "Acme.xml".into(),
            bytes: Vec::new(),
            entities: vec![deploy::Entity {
                derived: Default::default(),
                server_owned: Vec::new(),
                collection: "Networks".into(),
                name: "Acme.Plant".into(),
                bytes: b"<Entities><Networks><Network name=\"Acme.Plant\" projectName=\"Acme\"><Connections><Connection connectionType=\"Contains\" from=\"\" to=\"Acme.Site\"></Connection></Connections></Network></Networks></Entities>".to_vec(),
            }],
            scripts: Vec::new(),
            deploy: None,
            post_import: Vec::new(),
            framework: false,
        };
        assert_eq!(
            network_changes(&[project], &NoNetwork).unwrap(),
            vec![deploy::NetworkChange {
                name: "Acme.Plant".into(),
                adds: 1,
                moves: 0,
                removes: 0,
            }]
        );
    }

    #[test]
    fn a_deploy_plan_needs_no_lock_but_an_apply_locks_before_gates() {
        let root_guard = tempfile::Builder::new()
            .prefix("twaco-command-deploy-")
            .tempdir()
            .unwrap();
        let root = root_guard.path().to_path_buf();
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let held = lock::acquire(&root, "holder", &[]).unwrap();
        let request = DeployRequest {
            mode: Mode::Plan,
            force: false,
            backup: true,
            skip_checks: true,
            only_projects: Vec::new(),
            only: Vec::new(),
            backend_only: false,
            changed_since: None,
            exclude: Vec::new(),
            with_dependents: false,
            profile: "default".to_string(),
            lock_label: "deploy",
            redeploy_blocks: false,
        };
        assert!(matches!(
            execute::<crate::core::server::Client, _>(
                &solution,
                &request,
                crate::core::server::Client::new,
                &mut Notices::default(),
                &crate::core::progress::NONE
            ),
            Err(DeployCommandError::Plan { .. })
        ));
        let apply = DeployRequest {
            mode: Mode::Apply,
            ..request
        };
        assert!(matches!(
            execute::<crate::core::server::Client, _>(
                &solution,
                &apply,
                crate::core::server::Client::new,
                &mut Notices::default(),
                &crate::core::progress::NONE
            ),
            Err(DeployCommandError::Lock(_))
        ));
        drop(held);
    }

    #[test]
    fn a_project_neither_deployed_nor_on_the_server_is_refused_before_any_import() {
        struct Projects(Vec<&'static str>);
        impl crate::core::push::Remote for Projects {
            fn fetch(
                &self,
                key: &crate::core::entity::key::EntityKey,
            ) -> Result<Option<Vec<u8>>, crate::core::server::ServerError> {
                Ok(self.0.contains(&key.name()).then(Vec::new))
            }
            fn import(&self, _: &str, _: &[u8]) -> Result<(), crate::core::server::ServerError> {
                unreachable!("the check only reads")
            }
        }
        let bundle = |project: &str| deploy::ProjectBundle {
            project: project.to_string(),
            file_name: String::new(),
            bytes: Vec::new(),
            entities: Vec::new(),
            scripts: Vec::new(),
            deploy: None,
            post_import: Vec::new(),
            framework: false,
        };
        let why = projects_exist(&[bundle("Acme.App")], &Projects(Vec::new())).unwrap_err();
        assert!(why.contains("twaco new project Acme.App"), "{why}");
        projects_exist(&[bundle("Acme.App")], &Projects(vec!["Acme.App"])).unwrap();
        projects_exist(&[bundle("PTCDefaultProject")], &Projects(Vec::new())).unwrap();
    }

    /// A remote that rejects every script, so the live gate blocks the deploy.
    struct Rejecting;

    impl network::Remote for Rejecting {
        fn connections(
            &self,
            _: &str,
            _: bool,
        ) -> Result<Vec<network::ServerConnection>, crate::core::server::ServerError> {
            Ok(Vec::new())
        }
    }

    impl crate::core::push::Remote for Rejecting {
        fn fetch(
            &self,
            key: &crate::core::entity::key::EntityKey,
        ) -> Result<Option<Vec<u8>>, crate::core::server::ServerError> {
            Ok((key.collection() == "Projects").then(|| format!("<Entities><Projects><Project name=\"{}\" projectName=\"{}\"></Project></Projects></Entities>", key.name(), key.name()).into_bytes()))
        }

        fn import(&self, _: &str, _: &[u8]) -> Result<(), crate::core::server::ServerError> {
            Ok(())
        }
    }

    impl backup::Remote for Rejecting {
        fn export(
            &self,
            _: &crate::core::entity::key::EntityKey,
        ) -> Result<Option<Vec<u8>>, crate::core::server::ServerError> {
            Ok(None)
        }

        fn import(&self, _: &str, _: &[u8]) -> Result<(), crate::core::server::ServerError> {
            Ok(())
        }

        fn exists(
            &self,
            _: &crate::core::entity::key::EntityKey,
        ) -> Result<bool, crate::core::server::ServerError> {
            Ok(false)
        }
    }

    impl deploy::Remote for Rejecting {
        fn check_script(
            &self,
            _: &str,
        ) -> Result<crate::core::server::ScriptCheck, crate::core::server::ServerError> {
            Ok(crate::core::server::ScriptCheck {
                status: false,
                line_number: 1,
                column_number: 1,
                message: "syntax error".to_string(),
            })
        }

        fn call_service(
            &self,
            _: &crate::core::entity::key::ServiceTarget,
            _: &str,
            _: &serde_json::Value,
            _: std::time::Duration,
        ) -> Result<Option<serde_json::Value>, crate::core::server::ServerError> {
            Ok(None)
        }
    }

    impl crate::core::imports::Remote for Rejecting {
        fn exists(
            &self,
            _: &crate::core::entity::key::EntityKey,
        ) -> Result<bool, crate::core::server::ServerError> {
            Ok(false)
        }

        fn import_file(
            &self,
            _: &str,
            _: &[u8],
            _: bool,
            _: bool,
        ) -> Result<(), crate::core::server::ServerError> {
            unreachable!("no test here imports a file")
        }

        fn source_control(
            &self,
            _: &str,
            _: &serde_json::Value,
        ) -> Result<Option<serde_json::Value>, crate::core::server::ServerError> {
            unreachable!("no test here exports")
        }
    }

    /// A server with an empty Default table: every local token is one to import.
    impl localization::Remote for Rejecting {
        fn tables(&self) -> Result<Vec<String>, crate::core::server::ServerError> {
            Ok(vec![localization::DEFAULT_TABLE.to_string()])
        }

        fn tokens(
            &self,
            _: &str,
        ) -> Result<Vec<localization::Token>, crate::core::server::ServerError> {
            Ok(Vec::new())
        }

        fn header(
            &self,
            _: &str,
        ) -> Result<localization::Header, crate::core::server::ServerError> {
            Ok(localization::Header::default())
        }

        fn delete_token(&self, _: &str, _: &str) -> Result<(), crate::core::server::ServerError> {
            unreachable!("a deploy never prunes")
        }
    }

    /// No test with this server keeps a requirements.toml.
    impl requirements::Remote for Rejecting {
        fn platform_version(&self) -> Result<String, String> {
            unreachable!("no requirements to check")
        }
        fn extensions(&self) -> Result<std::collections::BTreeMap<String, String>, String> {
            unreachable!("no requirements to check")
        }
        fn entity_exists(&self, _: &str, _: &str) -> Result<bool, String> {
            unreachable!("no requirements to check")
        }
    }

    /// A solution of one Thing, a profile, and a Default table file holding `table`.
    fn with_table(table: &[u8]) -> (tempfile::TempDir, Solution) {
        let root_guard = tempfile::Builder::new()
            .prefix("twaco-deploy-localization-")
            .tempdir()
            .unwrap();
        let root = root_guard.path();
        std::fs::create_dir_all(root.join("Things")).unwrap();
        std::fs::create_dir_all(root.join("Projects")).unwrap();
        std::fs::create_dir_all(root.join("localization")).unwrap();
        std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
        std::fs::write(
            root.join(".twaco/profiles/default.toml"),
            "url = \"http://127.0.0.1:1\"
username = \"u\"
password = \"p\"
",
        )
        .unwrap();
        std::fs::write(
            root.join("twaco.toml"),
            "[[project]]
name = \"Acme.App\"
",
        )
        .unwrap();
        std::fs::write(
            root.join("Things/Acme.App.T.xml"),
            "<Entities><Things><Thing name=\"Acme.App.T\" projectName=\"Acme.App\"></Thing></Things></Entities>",
        )
        .unwrap();
        std::fs::write(
            root.join("Projects/Acme.App.xml"),
            "<Entities><Projects><Project name=\"Acme.App\" projectName=\"Acme.App\"></Project></Projects></Entities>",
        )
        .unwrap();
        std::fs::write(
            root.join("localization/Acme.App_LocalizationTable_Default.xml"),
            table,
        )
        .unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        (root_guard, solution)
    }

    fn whole(mode: Mode) -> DeployRequest {
        DeployRequest {
            mode,
            force: false,
            backup: false,
            skip_checks: true,
            only_projects: Vec::new(),
            only: Vec::new(),
            backend_only: false,
            changed_since: None,
            exclude: Vec::new(),
            with_dependents: false,
            profile: "default".to_string(),
            lock_label: "deploy",
            redeploy_blocks: false,
        }
    }

    const DEFAULT: &[u8] = include_bytes!(
        "../../../tests/fixtures/localization/flat/Acme.App_LocalizationTable_Default.xml"
    );

    #[test]
    fn a_whole_solution_deploy_plans_its_localization_tables_and_a_partial_one_leaves_them() {
        let (_root, solution) = with_table(DEFAULT);
        let outcome = execute(
            &solution,
            &whole(Mode::Plan),
            |_| Rejecting,
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap();
        let DeployOutcome::Complete { localization, .. } = outcome else {
            panic!("the plan completes");
        };
        let pushed = localization.expect("a whole-solution deploy carries the tables");
        assert!(!pushed.applied);
        assert_eq!(pushed.tables.len(), 1);
        assert_eq!(pushed.tables[0].table, localization::DEFAULT_TABLE);
        assert_eq!(pushed.tables[0].set.len(), 6);
        for partial in [
            DeployRequest {
                only_projects: vec!["Acme.App".to_string()],
                ..whole(Mode::Plan)
            },
            DeployRequest {
                only: vec!["Acme.App.T".to_string()],
                ..whole(Mode::Plan)
            },
            DeployRequest {
                backend_only: true,
                ..whole(Mode::Plan)
            },
        ] {
            assert!(!carries_localization(&solution, &partial), "{partial:?}");
        }
    }

    #[test]
    fn a_narrowed_deploy_reports_its_selector_error_before_gates_on_other_entities() {
        let (_root, solution) = with_table(DEFAULT);
        // The project gate fails on an entity of an undeclared project.
        std::fs::write(
            solution.root.join("Things/Acme.App.Stray.xml"),
            "<Entities><Things><Thing name=\"Acme.App.Stray\" projectName=\"Other\"></Thing></Things></Entities>",
        )
        .unwrap();
        let request = DeployRequest {
            skip_checks: false,
            only: vec!["Acme.App.Nope".to_string()],
            ..whole(Mode::Plan)
        };
        let outcome = execute(
            &solution,
            &request,
            |_| Rejecting,
            &mut Notices::default(),
            &crate::core::progress::NONE,
        );
        match outcome {
            Err(DeployCommandError::Plan { why, gates }) => {
                assert!(why.contains("Acme.App.Nope"), "{why}");
                assert!(gates.is_none(), "unscoped gates are not reported");
            }
            other => panic!("expected the selector error, got {other:?}"),
        }
    }

    /// A server that keeps what it imports: the entity, read back as the file holds it, and the
    /// localization tables, unless `forgets` makes it drop every token it is sent.
    #[derive(Clone)]
    struct Keeping {
        entity: Vec<u8>,
        imported: std::sync::Arc<std::sync::Mutex<bool>>,
        tables: std::sync::Arc<std::sync::Mutex<Vec<localization::Token>>>,
        events: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        forgets: bool,
    }

    impl network::Remote for Keeping {
        fn connections(
            &self,
            _: &str,
            _: bool,
        ) -> Result<Vec<network::ServerConnection>, crate::core::server::ServerError> {
            Ok(Vec::new())
        }
    }

    impl Keeping {
        fn new(solution: &Solution, forgets: bool) -> Self {
            Keeping {
                entity: std::fs::read(solution.root.join("Things/Acme.App.T.xml")).unwrap(),
                imported: std::sync::Arc::default(),
                tables: std::sync::Arc::default(),
                events: std::sync::Arc::default(),
                forgets,
            }
        }
    }

    impl crate::core::push::Remote for Keeping {
        fn fetch(
            &self,
            key: &crate::core::entity::key::EntityKey,
        ) -> Result<Option<Vec<u8>>, crate::core::server::ServerError> {
            if key.collection() == "Projects" {
                return Ok(Some(format!("<Entities><Projects><Project name=\"{}\" projectName=\"{}\"></Project></Projects></Entities>", key.name(), key.name()).into_bytes()));
            }
            Ok((*self.imported.lock().unwrap()).then(|| self.entity.clone()))
        }

        fn import(&self, _: &str, _: &[u8]) -> Result<(), crate::core::server::ServerError> {
            *self.imported.lock().unwrap() = true;
            self.events.lock().unwrap().push("entities".to_string());
            Ok(())
        }
    }

    impl backup::Remote for Keeping {
        fn export(
            &self,
            _: &crate::core::entity::key::EntityKey,
        ) -> Result<Option<Vec<u8>>, crate::core::server::ServerError> {
            Ok(None)
        }

        fn import(&self, _: &str, _: &[u8]) -> Result<(), crate::core::server::ServerError> {
            Ok(())
        }

        fn exists(
            &self,
            _: &crate::core::entity::key::EntityKey,
        ) -> Result<bool, crate::core::server::ServerError> {
            Ok(false)
        }
    }

    impl deploy::Remote for Keeping {
        fn check_script(
            &self,
            _: &str,
        ) -> Result<crate::core::server::ScriptCheck, crate::core::server::ServerError> {
            unreachable!("the solution has no scripts")
        }

        fn call_service(
            &self,
            _: &crate::core::entity::key::ServiceTarget,
            _: &str,
            _: &serde_json::Value,
            _: std::time::Duration,
        ) -> Result<Option<serde_json::Value>, crate::core::server::ServerError> {
            Ok(None)
        }
    }

    impl crate::core::imports::Remote for Keeping {
        fn exists(
            &self,
            _: &crate::core::entity::key::EntityKey,
        ) -> Result<bool, crate::core::server::ServerError> {
            Ok(true)
        }

        fn import_file(
            &self,
            _: &str,
            bytes: &[u8],
            _: bool,
            _: bool,
        ) -> Result<(), crate::core::server::ServerError> {
            let file = localization::read_all(std::path::Path::new("sent.xml"), bytes)
                .unwrap()
                .into_iter()
                .next()
                .unwrap();
            self.events
                .lock()
                .unwrap()
                .push(format!("table {}", file.table));
            if !self.forgets {
                *self.tables.lock().unwrap() = file.tokens;
            }
            Ok(())
        }

        fn source_control(
            &self,
            _: &str,
            _: &serde_json::Value,
        ) -> Result<Option<serde_json::Value>, crate::core::server::ServerError> {
            unreachable!()
        }
    }

    impl localization::Remote for Keeping {
        fn tables(&self) -> Result<Vec<String>, crate::core::server::ServerError> {
            Ok(vec![localization::DEFAULT_TABLE.to_string()])
        }

        fn tokens(
            &self,
            _: &str,
        ) -> Result<Vec<localization::Token>, crate::core::server::ServerError> {
            Ok(self.tables.lock().unwrap().clone())
        }

        fn header(
            &self,
            _: &str,
        ) -> Result<localization::Header, crate::core::server::ServerError> {
            Ok(localization::Header::default())
        }

        fn delete_token(&self, _: &str, _: &str) -> Result<(), crate::core::server::ServerError> {
            unreachable!("a deploy never prunes")
        }
    }

    /// A 10.0 server with no extensions installed.
    impl requirements::Remote for Keeping {
        fn platform_version(&self) -> Result<String, String> {
            Ok("10.0.0".into())
        }
        fn extensions(&self) -> Result<std::collections::BTreeMap<String, String>, String> {
            Ok(std::collections::BTreeMap::new())
        }
        fn entity_exists(&self, _: &str, _: &str) -> Result<bool, String> {
            Ok(true)
        }
    }

    #[test]
    fn a_deploy_stops_before_any_import_when_the_server_lacks_a_requirement() {
        let (_root, solution) = with_table(DEFAULT);
        std::fs::write(
            solution.root.join("requirements.toml"),
            "[[extension]]
name = \"Acme.Ext\"
minimum = \"1.0.0\"
",
        )
        .unwrap();
        let server = Keeping::new(&solution, false);
        let checked = DeployRequest {
            skip_checks: false,
            ..whole(Mode::Apply)
        };
        let outcome = execute(
            &solution,
            &checked,
            |_| server.clone(),
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap();
        let DeployOutcome::GatesBlocked { report, .. } = outcome else {
            panic!("the unmet requirement blocks the deploy");
        };
        let gate = report
            .gates
            .iter()
            .find(|gate| gate.name == "requirements")
            .unwrap();
        assert!(
            gate.findings
                .iter()
                .any(|f| f.rule == "unmet" && f.message.contains("extension/Acme.Ext")),
            "{gate:?}"
        );
        assert_eq!(
            report
                .gates
                .iter()
                .filter(|g| g.name == "requirements")
                .count(),
            1
        );
        assert!(
            server.events.lock().unwrap().is_empty(),
            "nothing was imported"
        );

        // Skipping the checks skips the server's requirements too.
        let outcome = execute(
            &solution,
            &whole(Mode::Plan),
            |_| server.clone(),
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap();
        assert!(matches!(outcome, DeployOutcome::Complete { .. }));
    }

    #[test]
    fn a_finding_in_an_entity_the_deploy_leaves_out_warns_instead_of_blocking() {
        let (_root, solution) = with_table(DEFAULT);
        // A second Thing whose sidecar disagrees with its entity file: the sync gate's finding.
        let code = |script: &str| {
            format!(
                "<Entities><Things><Thing name=\"Acme.App.Other\" projectName=\"Acme.App\"><ThingShape>\
                 <ServiceDefinitions><ServiceDefinition name=\"S\"/></ServiceDefinitions><ServiceImplementations>\
                 <ServiceImplementation name=\"S\" handlerName=\"Script\"><ConfigurationTables>\
                 <ConfigurationTable name=\"Script\"><Rows><Row><code><![CDATA[{script}]]></code></Row></Rows>\
                 </ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations>\
                 </ThingShape></Thing></Things></Entities>"
            )
        };
        std::fs::write(
            solution.root.join("Things/Acme.App.Other.xml"),
            code("result = 1;"),
        )
        .unwrap();
        let sidecar = solution.root.join("src/Acme.App.Other/services/S");
        std::fs::create_dir_all(&sidecar).unwrap();
        std::fs::write(sidecar.join("script.js"), "result = 2;\n").unwrap();
        let solution = Solution::load(&solution.root.join("twaco.toml")).unwrap();
        let checked = |only: Vec<String>| DeployRequest {
            skip_checks: false,
            only,
            ..whole(Mode::Plan)
        };
        let run = |request: &DeployRequest| {
            execute(
                &solution,
                request,
                |_| Rejecting,
                &mut Notices::default(),
                &crate::core::progress::NONE,
            )
            .unwrap()
        };

        // The whole solution: the outside entity's finding blocks as before.
        let DeployOutcome::GatesBlocked { report, .. } = run(&checked(Vec::new())) else {
            panic!("a finding in a deployed entity blocks");
        };
        assert!(report.gates.iter().any(|gate| !gate.findings.is_empty()));

        // Only the other Thing: its finding still blocks.
        assert!(matches!(
            run(&checked(vec!["Things/Acme.App.Other".to_string()])),
            DeployOutcome::GatesBlocked { .. }
        ));

        // Only the clean Thing: the other's findings are warnings, named. (Whether the plan then
        // completes depends on gates that need local tools, such as the structure schema.)
        let gates = match run(&checked(vec!["Things/Acme.App.T".to_string()])) {
            DeployOutcome::Complete { gates, .. } => gates.expect("the gates ran"),
            DeployOutcome::GatesBlocked { report, .. } => report,
        };
        let other = |file: &str| file.contains("Acme.App.Other");
        assert!(
            gates
                .gates
                .iter()
                .all(|gate| !gate.findings.iter().any(|f| other(&f.file))),
            "{gates:?}"
        );
        assert!(gates
            .gates
            .iter()
            .any(|gate| gate.warnings.iter().any(|f| other(&f.file))));
        assert!(
            gates.gates.iter().any(|gate| gate
                .prose
                .iter()
                .any(|line| line.contains("leaves out do not block it: Things/Acme.App.Other"))),
            "{gates:?}"
        );
    }

    #[test]
    fn an_applied_deploy_imports_the_entities_then_the_tables_that_differ() {
        let (_root, solution) = with_table(DEFAULT);
        let server = Keeping::new(&solution, false);
        let outcome = execute(
            &solution,
            &whole(Mode::Apply),
            |_| server.clone(),
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap();
        let DeployOutcome::Complete { localization, .. } = outcome else {
            panic!("the deploy completes");
        };
        let pushed = localization.unwrap();
        assert!(pushed.applied);
        assert_eq!(pushed.tables[0].table, localization::DEFAULT_TABLE);
        assert_eq!(
            *server.events.lock().unwrap(),
            ["entities", "table Default"]
        );
        assert_eq!(server.tables.lock().unwrap().len(), 6);
    }

    #[test]
    fn tables_that_fail_after_the_import_say_the_entities_were_deployed() {
        let (_root, solution) = with_table(DEFAULT);
        let server = Keeping::new(&solution, true);
        let error = execute(
            &solution,
            &whole(Mode::Apply),
            |_| server.clone(),
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap_err();
        assert!(
            matches!(
                error,
                DeployCommandError::Localization { deployed: true, .. }
            ),
            "{error:?}"
        );
        assert!(
            error.to_string().contains("the entities were deployed"),
            "{error}"
        );
        assert_eq!(
            *server.events.lock().unwrap(),
            ["entities", "table Default"]
        );
    }

    #[test]
    fn a_table_the_server_would_refuse_stops_the_deploy_before_anything_is_imported() {
        let (_root, solution) = with_table(
            b"<Entities><LocalizationTables><LocalizationTable/></LocalizationTables></Entities>",
        );
        // Rejecting answers an import as success; reaching one would not fail this test, so the
        // apply is refused by its error, which says nothing was imported.
        let error = execute(
            &solution,
            &whole(Mode::Apply),
            |_| Rejecting,
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap_err();
        assert!(
            matches!(
                error,
                DeployCommandError::Localization {
                    deployed: false,
                    ..
                }
            ),
            "{error:?}"
        );
        assert!(
            error.to_string().contains("nothing was imported"),
            "{error}"
        );
    }

    #[test]
    fn the_live_gate_of_a_deploy_reports_one_step_per_script() {
        use crate::core::progress::{Event, Recorder};
        let root_guard = tempfile::Builder::new()
            .prefix("twaco-deploy-gate-")
            .tempdir()
            .unwrap();
        let root = root_guard.path();
        std::fs::create_dir_all(root.join("Things")).unwrap();
        std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
        std::fs::write(
            root.join(".twaco/profiles/default.toml"),
            "url = \"http://127.0.0.1:1\"\nusername = \"u\"\npassword = \"p\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("twaco.toml"),
            "[gates]\nlive = true\n\n[[project]]\nname = \"P\"\n",
        )
        .unwrap();
        let service = |name: &str| {
            format!(
                "<ServiceImplementation name=\"{name}\" handlerName=\"Script\"><ConfigurationTables>\
                 <ConfigurationTable name=\"Script\"><Rows><Row><code><![CDATA[result = 1;]]></code></Row>\
                 </Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation>"
            )
        };
        let xml = format!(
            "<Entities><Things><Thing name=\"P.T\" projectName=\"P\"><ThingShape><ServiceDefinitions>\
             <ServiceDefinition name=\"A\"/><ServiceDefinition name=\"B\"/></ServiceDefinitions>\
             <ServiceImplementations>{}{}</ServiceImplementations></ThingShape></Thing></Things></Entities>",
            service("A"),
            service("B")
        );
        std::fs::write(root.join("Things/P.T.xml"), xml).unwrap();
        for name in ["A", "B"] {
            let dir = root.join(format!("src/P.T/services/{name}"));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("script.js"), "result = 1;").unwrap();
        }
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let request = DeployRequest {
            mode: Mode::Plan,
            force: false,
            backup: false,
            skip_checks: false,
            only_projects: Vec::new(),
            only: Vec::new(),
            backend_only: false,
            changed_since: None,
            exclude: Vec::new(),
            with_dependents: false,
            profile: "default".to_string(),
            lock_label: "deploy",
            redeploy_blocks: false,
        };
        let recorder = Recorder::default();
        let outcome = execute(
            &solution,
            &request,
            |_| Rejecting,
            &mut Notices::default(),
            &recorder,
        )
        .unwrap();
        assert!(matches!(outcome, DeployOutcome::GatesBlocked { .. }));
        assert_eq!(
            recorder.phases(),
            [("checking scripts".to_string(), Some(2))]
        );
        assert_eq!(recorder.advanced(), 2);
        assert_eq!(recorder.events().last(), Some(&Event::Finish));
    }

    fn run_keeping(
        request: &DeployRequest,
        forgets: bool,
    ) -> Result<DeployOutcome, DeployCommandError> {
        let (_root, solution) = with_table(DEFAULT);
        let server = Keeping::new(&solution, forgets);
        execute(
            &solution,
            request,
            |_| server.clone(),
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
    }

    #[test]
    fn a_dry_run_reports_empty_import_lists_and_an_applied_deploy_reports_what_it_imported() {
        let dry = deploy_json(&run_keeping(&whole(Mode::Plan), false), true, false);
        assert_eq!(dry.kind, DeployJsonKind::Done);
        assert_eq!(dry.value["ok"], true);
        assert_eq!(dry.value["dry_run"], true);
        assert!(dry.value["entities"].is_object(), "{}", dry.value);
        assert!(dry.value["calls"].is_array());
        assert_eq!(dry.value["imported"], serde_json::json!([]));
        assert_eq!(dry.value["kept"], 0);
        assert!(dry.value.get("backup").is_none(), "{}", dry.value);
        assert!(dry.value["localization"][0]["table"].is_string());

        let applied = deploy_json(&run_keeping(&whole(Mode::Apply), false), false, false);
        assert_eq!(applied.kind, DeployJsonKind::Done);
        assert_eq!(applied.value["dry_run"], false);
        assert!(!applied.value["imported"].as_array().unwrap().is_empty());
        assert_eq!(applied.value["localization"][0]["imported"], true);
    }

    #[test]
    fn a_failure_after_the_import_is_localization_and_says_the_entities_deployed() {
        let projection = deploy_json(&run_keeping(&whole(Mode::Apply), true), false, false);
        assert_eq!(projection.kind, DeployJsonKind::Failed);
        assert_eq!(projection.value["stage"], "localization");
        assert_eq!(projection.value["entities_deployed"], true);
        assert!(projection.value["note"]
            .as_str()
            .unwrap()
            .contains("the entities were deployed"));
        assert!(projection.value["error"].is_string());
    }

    #[test]
    fn blocked_gates_keep_their_counts_and_name_no_adapter_flag() {
        let (_root, solution) = with_table(DEFAULT);
        std::fs::write(
            solution.root.join("requirements.toml"),
            "[[extension]]\nname = \"Acme.Ext\"\nminimum = \"1.0.0\"\n",
        )
        .unwrap();
        let server = Keeping::new(&solution, false);
        let request = DeployRequest {
            skip_checks: false,
            ..whole(Mode::Apply)
        };
        let outcome = execute(
            &solution,
            &request,
            |_| server.clone(),
            &mut Notices::default(),
            &crate::core::progress::NONE,
        );
        let projection = deploy_json(&outcome, false, false);
        assert_eq!(projection.kind, DeployJsonKind::Failed);
        let value = projection.value;
        assert_eq!(value["ok"], false);
        assert_eq!(value["stage"], "gates");
        assert_eq!(value["deployed"], false);
        assert!(value["findings"].as_u64().unwrap() >= 1, "{value}");
        assert!(value["broken"].is_number());
        assert!(!value["blocking_gates"].as_array().unwrap().is_empty());
        let note = value["note"].as_str().unwrap();
        assert!(
            !note.contains("skip_checks") && !note.contains("--skip-checks"),
            "{note}"
        );
    }

    #[test]
    fn a_result_names_the_override_for_the_stage_it_stopped_at() {
        let result = |stage: &str| DeployJson {
            value: serde_json::json!({"stage": stage, "note": "stopped"}),
            kind: DeployJsonKind::Failed,
            structure_findings: Vec::new(),
            refusals: Vec::new(),
        };
        let word = |needed| match needed {
            DeployOverride::SkipChecks => "; skip",
            DeployOverride::Force => "; force",
        };
        let mut gates = result("gates");
        assert_eq!(gates.override_needed(), Some(DeployOverride::SkipChecks));
        gates.add_override_hint(word);
        assert_eq!(gates.value["note"], "stopped; skip");
        let mut conflict = result("conflict check");
        assert_eq!(conflict.override_needed(), Some(DeployOverride::Force));
        conflict.add_override_hint(word);
        assert_eq!(conflict.value["note"], "stopped; force");
        let mut other = result("import");
        assert_eq!(other.override_needed(), None);
        other.add_override_hint(word);
        assert_eq!(other.value["note"], "stopped");
    }

    #[test]
    fn an_import_failure_names_the_stage_and_the_projects_already_in() {
        let error = failed(
            deploy::DeployError::Import {
                project: "Acme".into(),
                source: Box::new(crate::core::server::ServerError::InvalidUrl("x".into())),
                imported: vec!["Base".into()],
                notes: Box::new([]),
                steps: Box::new([]),
                plans: Vec::new(),
            },
            Vec::new(),
        );
        let projection = deploy_json(&Err(error), false, false);
        assert_eq!(projection.kind, DeployJsonKind::Failed);
        assert_eq!(projection.value["stage"], "import");
        assert_eq!(projection.value["imported"][0], "Base");
        assert!(projection.value["warnings"].is_array());
        assert!(projection.value["error"].is_string());
    }

    #[test]
    fn a_conflict_note_names_no_adapter_flag() {
        let error = failed(deploy::DeployError::Conflicts(Vec::new()), Vec::new());
        let value = deploy_json(&Err(error), false, false).value;
        let note = value["note"].as_str().unwrap();
        assert!(!note.contains("force"), "{note}");
    }
}
