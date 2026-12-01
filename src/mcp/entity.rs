use super::requests::common::Absent;
use super::requests::entity::{
    EntityCarryRequest, EntityDeleteRequest, EntityRestoreRequest, PermissionsApplyRequest,
    PermissionsAuditRequest, PermissionsInitRequest, PermissionsPushRequest, PermissionsRequest,
    PullRequest, PushRequest, StatusRequest,
};
use super::{
    add_notices, backup, carry, commands, delete, json, outcome_key, push, server, Coded,
    ErrorCode, Mode, Progress, Solution, ToolError, Value,
};

pub(crate) fn status_tool(
    solution: &Solution,
    request: StatusRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    let record = request.record;
    if let Some(path) = request.against.as_deref() {
        if record || request.ancestor.is_some() || request.profile.is_some() {
            return Err(ToolError::invalid(
                "against is offline; omit record, ancestor and profile",
            ));
        }
        if request.all && request.entity.is_some() {
            return Err(ToolError::invalid(
                "name an entity or pass all: true, not both",
            ));
        }
        let target = match request.entity.as_deref() {
            Some(name) => commands::status::StatusTarget::Names(vec![name.to_string()]),
            None => commands::status::StatusTarget::All,
        };
        let path = super::in_path(solution, path)?;
        let mut notices = commands::Notices::default();
        let report = commands::status::offline::execute(
            solution,
            &path,
            &target,
            request.project.as_deref(),
            &mut notices,
        )
        .map_err(ToolError::coded)?;
        let mut result = report.json(request.detail);
        add_notices(&mut result, &notices);
        return Ok(result);
    }
    let target = match (request.entity.as_deref(), request.all) {
        (Some(_), true) => {
            return Err(ToolError::invalid(
                "name an entity or pass all: true, not both",
            ))
        }
        (Some(name), false) => commands::status::StatusTarget::Names(vec![name.to_string()]),
        (None, true) => commands::status::StatusTarget::All,
        (None, false) => return Err(ToolError::invalid("name an entity, or pass all: true")),
    };
    let ancestor = request
        .ancestor
        .as_deref()
        .map(|path| super::in_path(solution, path))
        .transpose()?;
    let command = commands::status::StatusRequest {
        target,
        project: request.project.as_ref().cloned(),
        record,
        profile: request.profile.as_deref().unwrap_or("default").to_string(),
        lock_label: "mcp status --record",
        ancestor,
    };
    let mut notices = commands::Notices::default();
    let outcome = match commands::status::execute(
        solution,
        &command,
        server::Client::new,
        &mut notices,
        progress,
    ) {
        Ok(outcome) => outcome,
        Err(commands::status::StatusCommandError::Unreadable(items)) if record => {
            return Err(ToolError::with(
                ErrorCode::InvalidData,
                format!(
                    "nothing was recorded: {} entity file(s) could not be read: {}",
                    items.len(),
                    items.join("; ")
                ),
            ));
        }
        Err(error) => return Err(ToolError::coded(error)),
    };
    // Core records nothing from a partial read; MCP reports that as one error.
    if record && !outcome.failures.is_empty() {
        return Err(ToolError::with(
            ErrorCode::Unclassified,
            format!(
                "nothing was recorded: {} entity read(s) failed: {}",
                outcome.failures.len(),
                outcome.failures.join("; ")
            ),
        ));
    }
    let mut result = outcome.json(request.detail);
    if let (Some(file), Some(entities)) = (request.ancestor.as_deref(), outcome.ancestor) {
        result["ancestor"] = json!({ "file": file, "entities": entities });
    }
    add_notices(&mut result, &notices);
    Ok(result)
}

pub(crate) fn pull_tool(
    solution: &Solution,
    request: PullRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    if request.all && !request.entities.items().is_empty() {
        return Err(ToolError::invalid(
            "name entities or pass all: true, not both",
        ));
    }
    let command = commands::pull::PullRequest {
        target: if request.all {
            commands::pull::Target::All
        } else {
            commands::pull::Target::Names(request.entities.items().to_vec())
        },
        mode: if request.dry_run {
            Mode::Plan
        } else {
            Mode::Apply
        },
        profile: request.profile,
        lock_label: "mcp entity_pull",
    };
    let mut notices = commands::Notices::default();
    let outcome = commands::pull::execute(
        solution,
        &command,
        server::Client::new,
        &mut notices,
        progress,
    )
    .map_err(ToolError::coded)?;
    let mut value = json!({"dry_run": !outcome.applied, "entities": outcome.entities, "skipped_no_baseline": outcome.skipped_no_baseline, "in_sync": outcome.in_sync, "recorded": outcome.recorded});
    add_notices(&mut value, &notices);
    Ok(value)
}

/// The optional entity spelling that an executor will validate after taking a write lock.
pub(crate) fn tool_target(entity: &Absent<String>) -> Vec<String> {
    entity.as_ref().cloned().into_iter().collect()
}

/// The entities named by `entity` and `entities` together, in that order.
pub(crate) fn tool_targets(entity: &Absent<String>, entities: &Absent<Vec<String>>) -> Vec<String> {
    let mut targets = tool_target(entity);
    targets.extend(entities.items().iter().cloned());
    targets
}

pub(crate) fn push_tool(
    solution: &Solution,
    request: PushRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    let dry_run = request.dry_run;
    let force = request.force;
    let request = commands::push::PushRequest {
        entity: request.entity,
        mode: if dry_run { Mode::Plan } else { Mode::Apply },
        force,
        skip_checks: request.skip_checks,
        backup: request.backup,
        profile: request.profile,
    };
    let mut notices = commands::Notices::default();
    let outcome = commands::push::execute_with_progress(
        solution,
        &request,
        server::Client::new,
        &mut notices,
        progress,
    )
    .map_err(|error| ToolError {
        code: error.code(),
        message: push_failure_text(&error),
    })?;
    let label = match &outcome {
        commands::push::PushOutcome::Plan { entity, .. }
        | commands::push::PushOutcome::Applied { entity, .. } => entity.to_string(),
    };
    let saved = match &outcome {
        commands::push::PushOutcome::Applied { backup, .. } => backup.clone(),
        commands::push::PushOutcome::Plan { .. } => None,
    };
    let mut result = push_outcome_json(&label, dry_run, force, outcome);
    if let Some(dir) = saved {
        result["backup"] = json!(dir);
    }
    add_notices(&mut result, &notices);
    Ok(result)
}

/// Word a push refusal for MCP: the reason from core, then the tools and arguments that settle it.
pub(crate) fn refusal_text(refusal: &push::Refusal, entity: &str) -> String {
    let advice = refusal_advice(&refusal.next_steps(), entity);
    if advice.is_empty() {
        refusal.reason_text()
    } else {
        format!("{}; {advice}", refusal.reason_text())
    }
}

/// Word the next steps of a push refusal with MCP tool names and arguments. Each step has its
/// own wording; a step no sequence uses yet still appears in the text.
pub(crate) fn refusal_advice(steps: &[push::PushStep], entity: &str) -> String {
    let mut text = String::new();
    for (at, step) in steps.iter().enumerate() {
        let (glue, words) = refusal_step_text(step, &steps[..at], &steps[at + 1..], entity);
        if at > 0 {
            text.push_str(glue);
        }
        text.push_str(&words);
    }
    text
}

/// Word one step of a push refusal. `before` and `after` are the steps around it, which fix the
/// connecting words. Returns the glue that joins the step to the one before it, and the words.
fn refusal_step_text(
    step: &push::PushStep,
    before: &[push::PushStep],
    after: &[push::PushStep],
    entity: &str,
) -> (&'static str, String) {
    use push::PushStep::*;
    match step {
        InspectServerCopy if before.contains(&RecordBaseline) => {
            (" ", "look at the server's copy with the entity_diff tool,".to_string())
        }
        InspectServerCopy if after.contains(&RecordBaseline) => (
            " ",
            format!("inspect the entity_diff tool (or the entity_get tool) for \"{entity}\","),
        ),
        InspectServerCopy => (" ", format!("inspect the entity_diff tool for \"{entity}\",")),
        PullServerCopy => (
            " ",
            format!(
                "then use the entity_pull tool with entities: [\"{entity}\"] and dry_run: false,"
            ),
        ),
        ForceOverwrite if before.contains(&DeploySetsEncryptedValue) => {
            (", ", "or pass force: true and set it again yourself".to_string())
        }
        ForceOverwrite => (" ", "or overwrite it with the push tool and force: true".to_string()),
        RecordBaseline if before.is_empty() => (
            " ",
            format!(
                "if the repository and the server agree, the status tool with entity: \"{entity}\" and \
                 record: true records a baseline under the current policy; otherwise"
            ),
        ),
        RecordBaseline => (
            "; ",
            format!(
                "once both sides agree, the status tool with entity: \"{entity}\" and record: true \
                 records the baseline"
            ),
        ),
        DeploySetsEncryptedValue => (
            " ",
            "the deploy tool sets it again through its deploy hook".to_string(),
        ),
    }
}

/// Word a failed push for MCP: the failure from core, then the tools and arguments that settle it.
pub(crate) fn push_failure_text(error: &commands::push::PushCommandError) -> String {
    let text = error.describe(Some(&recovery_step_text));
    match error.backup() {
        Some(dir) => format!("{text}; the server's copy was saved to {dir} before the push"),
        None => text,
    }
}

/// Word one recovery step of a failed push with MCP tool names and arguments.
pub(crate) fn recovery_step_text(step: &push::RecoveryStep) -> String {
    use push::RecoveryStep::*;
    match step {
        PushEntity { entity } => {
            format!("the push tool with entity: \"{entity}\" and dry_run: false")
        }
        Deploy => "the deploy tool with dry_run: false".to_string(),
        CheckStatus { entity } => format!("the status tool with entity: \"{entity}\""),
        CheckStatusAndDiff { entity } => {
            format!("the status tool and the entity_diff tool with entity: \"{entity}\"")
        }
        ShowKeptCopy { entity } => format!("The entity_diff tool with entity: \"{entity}\""),
        InspectDiff { entity } => format!("the entity_diff tool with entity: \"{entity}\""),
        AdoptServerExport => "the adopt_apply tool with export set to that file".to_string(),
        ForcePush { entity } => {
            format!("the push tool with entity: \"{entity}\", force: true and dry_run: false")
        }
    }
}

/// What taking the workspace lock did (files swept, interrupted operations recovered), when it
/// did anything.
pub(crate) fn push_outcome_json(
    label: &str,
    dry_run: bool,
    force: bool,
    outcome: commands::push::PushOutcome,
) -> Value {
    let owned = match &outcome {
        commands::push::PushOutcome::Plan {
            server_owned,
            decision,
            ..
        } if !matches!(decision, push::Decision::Create) => server_owned.clone(),
        commands::push::PushOutcome::Applied {
            server_owned,
            result,
            ..
        } if !matches!(result, push::Outcome::Pushed { created: true }) => server_owned.clone(),
        _ => Vec::new(),
    };
    let mut value = match outcome {
        commands::push::PushOutcome::Plan { decision, .. } => {
            let (would, refusal) = match &decision {
                push::Decision::AlreadyThere => {
                    ("nothing: the server already has this version", None)
                }
                push::Decision::Create => ("create it on the server", None),
                push::Decision::Update => (
                    "update it; the server is unchanged since the last sync",
                    None,
                ),
                push::Decision::Refuse(refusal) => (
                    "refuse",
                    Some((
                        refusal_text(refusal, label),
                        refusal.code().as_str(),
                        refusal.reason(),
                    )),
                ),
            };
            match refusal {
                Some((refusal, code, reason)) => {
                    json!({ "entity": label, "dry_run": dry_run, "would": would, "refusal": refusal, "code": code, "reason": reason, "force": force })
                }
                None => {
                    json!({ "entity": label, "dry_run": dry_run, "would": would, "refusal": null, "force": force })
                }
            }
        }
        commands::push::PushOutcome::Applied {
            result: push::Outcome::AlreadyThere,
            ..
        } => {
            json!({ "entity": label, "dry_run": dry_run, "pushed": false, "note": "the server already has this version; baseline recorded" })
        }
        commands::push::PushOutcome::Applied {
            result: push::Outcome::Pushed { created },
            ..
        } => {
            json!({ "entity": label, "dry_run": dry_run, "pushed": true, "created": created, "note": "read back and matching; baseline recorded" })
        }
        commands::push::PushOutcome::Applied {
            result: push::Outcome::Refused(refusal),
            ..
        } => {
            json!({ "entity": label, "dry_run": dry_run, "pushed": false, "refusal": refusal_text(&refusal, label), "code": refusal.code().as_str(), "reason": refusal.reason(), "note": "nothing was sent; force: true pushes anyway" })
        }
        commands::push::PushOutcome::Applied {
            result: push::Outcome::WouldDo(_),
            ..
        } => unreachable!("an applied outcome cannot be a plan"),
    };
    value["server_owned"] = json!(owned);
    value
}

pub(crate) fn entity_delete_tool(
    solution: &Solution,
    request: EntityDeleteRequest,
) -> Result<Value, ToolError> {
    let dry_run = request.dry_run;
    let (acknowledged, force_used) = delete::Acknowledged {
        repository_defined: request.allow_repository_defined,
        outside_dependents: request.allow_outside_dependents,
        file_repository_data_loss: request.allow_file_repository_data_loss,
    }
    .with_force(request.force);
    let request = commands::delete::EntityDeleteRequest {
        entities: request.entities.items().to_vec(),
        renamed: request.renamed,
        mode: if dry_run { Mode::Plan } else { Mode::Apply },
        acknowledgements: acknowledged,
        legacy_force_used: force_used,
        backup: request.backup,
        profile: request.profile,
    };
    let mut notices = commands::Notices::default();
    let outcome = commands::delete::execute(solution, &request, server::Client::new, &mut notices)
        .map_err(|error| ToolError {
            code: error.code(),
            message: error.to_string(),
        })?;
    let (report, date, force_used) = match outcome {
        commands::delete::EntityDeleteOutcome::Plan {
            report,
            legacy_force_used,
            ..
        } => (report, None, legacy_force_used),
        commands::delete::EntityDeleteOutcome::Applied {
            report,
            date,
            legacy_force_used,
            ..
        } => (report, Some(date), legacy_force_used),
    };
    let mut result = json!({
        "ok": report.ok(),
        "entities": report.entities,
        "dependency_limit": report.dependency_limit,
    });
    if let Some(dir) = &report.backup {
        result["backup"] = json!(dir);
    }
    result[outcome_key(dry_run)] = json!(true);
    if report.ledger_changed {
        result["ledger_marked"] = json!(date.expect("an applied delete outcome has a date"));
    }
    if force_used {
        result["deprecated"] = json!(delete::FORCE_DEPRECATION);
    }
    add_notices(&mut result, &notices);
    Ok(result)
}

pub(crate) fn entity_restore_tool(
    solution: &Solution,
    request: EntityRestoreRequest,
) -> Result<Value, ToolError> {
    let dry_run = request.dry_run;
    let request = commands::restore::RestoreRequest {
        set: request
            .set
            .as_deref()
            .filter(|id| !id.is_empty())
            .map(str::to_string),
        only: request.entities.items().to_vec(),
        mode: if dry_run { Mode::Plan } else { Mode::Apply },
        profile: request.profile,
    };
    let mut notices = commands::Notices::default();
    let outcome = commands::restore::execute(solution, &request, server::Client::new, &mut notices)
        .map_err(ToolError::coded)?;
    let mut result = match outcome {
        commands::restore::RestoreOutcome::Sets { sets, .. } => {
            json!({ "ok": true, "sets": sets.iter().map(|set| json!({
                "id": set.id, "created": set.manifest.created, "reason": set.manifest.reason,
                "entities": set.manifest.entities.iter().map(|item| format!("{}/{}", item.collection, item.name)).collect::<Vec<_>>(),
            })).collect::<Vec<_>>() })
        }
        commands::restore::RestoreOutcome::Plan { set, entities, .. }
        | commands::restore::RestoreOutcome::Applied { set, entities, .. } => {
            let failed = entities
                .iter()
                .any(|entry| entry.status == backup::Status::Failed);
            let mut result = json!({ "ok": !failed, "set": set.id, "entities": entities });
            result[outcome_key(dry_run)] = json!(true);
            result
        }
    };
    add_notices(&mut result, &notices);
    Ok(result)
}

pub(crate) fn entity_carry_tool(
    solution: &Solution,
    request: EntityCarryRequest,
) -> Result<Value, ToolError> {
    let dry_run = request.dry_run;
    let pairs = carry::pairs_from_names(request.pairs.items()).map_err(ToolError::coded)?;
    let request = commands::carry::CarryRequest {
        pairs,
        renamed: request.renamed,
        mode: if dry_run { Mode::Plan } else { Mode::Apply },
        detail: request.detail,
        profile: request.profile,
        lock_label: "mcp entity_carry",
    };
    let mut notices = commands::Notices::default();
    let outcome = commands::carry::execute(solution, &request, server::Client::new, &mut notices)
        .map_err(ToolError::coded)?;
    let (report, date) = match outcome {
        commands::carry::CarryOutcome::Plan { report, .. } => (report, None),
        commands::carry::CarryOutcome::Applied { report, date, .. } => (report, Some(date)),
    };
    let mut result = json!({ "ok": report.ok(), "entities": report.entities });
    result[outcome_key(dry_run)] = json!(true);
    if report.ledger_changed {
        result["ledger_marked"] = json!(date.expect("an applied carry has a date"));
    }
    add_notices(&mut result, &notices);
    Ok(result)
}

fn permissions_target(
    entities: &Absent<Vec<String>>,
    all: bool,
) -> Result<commands::status::StatusTarget, ToolError> {
    match (entities.items(), all) {
        ([], true) => Ok(commands::status::StatusTarget::All),
        ([], false) => Err(ToolError::invalid("name entities, or pass all: true")),
        (_, true) => Err(ToolError::invalid(
            "name entities or pass all: true, not both",
        )),
        (names, false) => Ok(commands::status::StatusTarget::Names(names.to_vec())),
    }
}

/// What an applied permission push did, entity by entity: pushed, failed (and why), or not on
/// the server.
fn push_failure(report: &crate::core::permissions::Report) -> String {
    use crate::core::permissions::Status;
    let names = |status: Status| {
        report
            .entities
            .iter()
            .filter(|entity| entity.status == status)
            .map(|entity| match &entity.error {
                Some(error) => format!("{}/{} ({error})", entity.collection, entity.name),
                None => format!("{}/{}", entity.collection, entity.name),
            })
            .collect::<Vec<_>>()
    };
    let mut parts = Vec::new();
    for (label, status) in [
        ("failed", Status::Failed),
        ("not on the server", Status::NotOnServer),
        ("pushed", Status::Pushed),
    ] {
        let listed = names(status);
        if !listed.is_empty() {
            parts.push(format!("{label}: {}", listed.join(", ")));
        }
    }
    format!(
        "the permission push did not finish: {}; push again to write what is left",
        parts.join("; ")
    )
}

fn permissions_result(
    solution: &Solution,
    request: commands::permissions::PermissionsRequest,
    diff: bool,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    let mut notices = commands::Notices::default();
    let outcome = commands::permissions::execute_with_progress(
        solution,
        &request,
        server::Client::new,
        &mut notices,
        progress,
    )
    .map_err(ToolError::coded)?;
    let report = &outcome.report;
    use crate::core::permissions::Status;
    // As the command line: drift in a diff and a target missing from the server in an applied
    // push are not success.
    let push = matches!(request.mode, Mode::Apply);
    // An applied push that did not write everything is a failure, as the command line's exit
    // code says: an error, naming what was written, so an agent does not read a partial write
    // as done.
    if push && (report.count(Status::Failed) > 0 || report.count(Status::NotOnServer) > 0) {
        return Err(ToolError::with(
            crate::core::codes::ErrorCode::ServerError,
            push_failure(report),
        ));
    }
    let mut result = json!({
        "ok": report.count(Status::Failed) == 0
            && !(push && report.count(Status::NotOnServer) > 0)
            && !(diff && report.count(Status::Differs) > 0),
        "applied": report.applied,
        "differs": report.count(crate::core::permissions::Status::Differs),
        "entities": report.entities,
    });
    if let Some(recorded) = outcome.recorded {
        result["recorded"] = json!(recorded);
    }
    add_notices(&mut result, &notices);
    Ok(result)
}

pub(crate) fn permissions_tool(
    solution: &Solution,
    request: PermissionsRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    let target = permissions_target(&request.entities, request.all)?;
    permissions_result(
        solution,
        commands::permissions::PermissionsRequest {
            target,
            project: request.project.as_ref().cloned(),
            mode: Mode::Plan,
            profile: request.profile,
            lock_label: "mcp permissions",
        },
        true,
        progress,
    )
}

pub(crate) fn permissions_push_tool(
    solution: &Solution,
    request: PermissionsPushRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    if request.platform {
        if request.all || !request.entities.items().is_empty() {
            return Err(ToolError::invalid(
                "platform pushes the policy's platform entries; push entities separately",
            ));
        }
        use crate::core::permissions::platform::State;
        let report = commands::permissions::execute_platform_with_progress(
            solution,
            &commands::permissions::PlatformRequest {
                project: request.project.as_ref().cloned(),
                mode: if request.dry_run {
                    Mode::Plan
                } else {
                    Mode::Apply
                },
                profile: request.profile,
            },
            server::Client::new,
            progress,
        )
        .map_err(ToolError::coded)?;
        return Ok(json!({
            "ok": report.count(State::Failed) == 0,
            "applied": report.applied,
            "missing": report.count(State::Missing),
            "items": report.items,
        }));
    }
    let target = permissions_target(&request.entities, request.all)?;
    permissions_result(
        solution,
        commands::permissions::PermissionsRequest {
            target,
            project: request.project.as_ref().cloned(),
            mode: if request.dry_run {
                Mode::Plan
            } else {
                Mode::Apply
            },
            profile: request.profile,
            lock_label: "mcp permissions_push",
        },
        false,
        progress,
    )
}

pub(crate) fn permissions_audit_tool(
    solution: &Solution,
    request: PermissionsAuditRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    use crate::core::permissions::audit::Severity;
    let report = commands::permissions::execute_audit_with_progress(
        solution,
        &commands::permissions::AuditRequest {
            project: request.project.as_ref().cloned(),
            server: request.server.then(|| request.profile.clone()),
        },
        server::Client::new,
        progress,
    )
    .map_err(ToolError::coded)?;
    let mut projects = serde_json::to_value(&report.projects).expect("audit report serialises");
    if !request.detail {
        for project in projects.as_array_mut().into_iter().flatten() {
            for finding in project["findings"].as_array_mut().into_iter().flatten() {
                if let Some(object) = finding.as_object_mut() {
                    object.remove("details");
                }
            }
        }
    }
    Ok(json!({
        "ok": report.count(Severity::Error) == 0,
        "server": report.server,
        "errors": report.count(Severity::Error),
        "warnings": report.count(Severity::Warning),
        "projects": projects,
        "without_policy": report.without_policy,
    }))
}

pub(crate) fn permissions_apply_tool(
    solution: &Solution,
    request: PermissionsApplyRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    let mut notices = commands::Notices::default();
    let outcome = commands::permissions::execute_apply_with_progress(
        solution,
        &commands::permissions::ApplyRequest {
            project: request.project.as_ref().cloned(),
            mode: if request.dry_run {
                Mode::Plan
            } else {
                Mode::Apply
            },
            lock_label: "mcp permissions_apply",
        },
        &mut notices,
        progress,
    )
    .map_err(ToolError::coded)?;
    let mut projects = serde_json::to_value(&outcome.plan.projects).expect("apply plan serialises");
    if !request.detail {
        for project in projects.as_array_mut().into_iter().flatten() {
            for list in ["changes", "remaining"] {
                for item in project[list].as_array_mut().into_iter().flatten() {
                    if let Some(object) = item.as_object_mut() {
                        object.remove("details");
                    }
                }
            }
        }
    }
    let mut result = json!({
        "ok": outcome.plan.remaining_errors() == 0,
        "remaining_errors": outcome.plan.remaining_errors(),
        "files": outcome.plan.changes().count(),
        "projects": projects,
        "without_policy": outcome.plan.without_policy,
    });
    result[if outcome.applied { "applied" } else { "plan" }] = json!(true);
    add_notices(&mut result, &notices);
    Ok(result)
}

pub(crate) fn permissions_init_tool(
    solution: &Solution,
    request: PermissionsInitRequest,
) -> Result<Value, ToolError> {
    let mut notices = commands::Notices::default();
    let outcome = commands::permissions::execute_init(
        solution,
        &commands::permissions::InitRequest {
            project: request.project.as_ref().cloned(),
            from_helper: request.from_helper,
            mode: if request.dry_run {
                Mode::Plan
            } else {
                Mode::Apply
            },
            lock_label: "mcp permissions_init",
        },
        &mut notices,
    )
    .map_err(ToolError::coded)?;
    let drafts: Vec<Value> = outcome
        .drafts
        .iter()
        .map(|draft| {
            json!({
                "project": draft.project,
                "path": draft.path.display().to_string(),
                "source": draft.source,
                "text": draft.text,
                "notes": draft.notes,
            })
        })
        .collect();
    let mut result = json!({ "ok": true, "drafts": drafts });
    result[if outcome.written { "applied" } else { "plan" }] = json!(true);
    add_notices(&mut result, &notices);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::push_failure;
    use crate::core::permissions::{EntityReport, Report, Status};

    #[test]
    fn offline_status_summary_detail_and_invalid_server_options() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("twaco.toml"),
            "[[project]]\nname = \"Acme.Project\"\n",
        )
        .unwrap();
        std::fs::create_dir(root.join("Things")).unwrap();
        let xml = "<Entities><Things><Thing name=\"Acme.Thing\" projectName=\"Acme.Project\"/></Things></Entities>";
        std::fs::write(root.join("Things/Acme.Thing.xml"), xml).unwrap();
        std::fs::write(root.join("export.xml"), xml).unwrap();
        let solution = super::Solution::load(&root.join("twaco.toml")).unwrap();
        for detail in [false, true] {
            let request = serde_json::from_value(
                serde_json::json!({"against": "export.xml", "detail": detail}),
            )
            .unwrap();
            let result =
                super::status_tool(&solution, request, &crate::core::progress::NONE).unwrap();
            assert_eq!(result["ok"], true);
            assert_eq!(result["counts"]["same"], 1);
            assert!(result.get("recorded").is_none());
            assert!(result.get("server_only").is_none());
            if detail {
                assert_eq!(result["statuses"][0]["paths"], serde_json::json!([]));
            } else {
                assert_eq!(result["attention"], serde_json::json!([]));
            }
            let tool = crate::mcp::tool_definitions()
                .into_iter()
                .find(|tool| tool["name"] == "status")
                .unwrap();
            assert!(
                jsonschema::draft202012::is_valid(&tool["outputSchema"], &result),
                "{result}"
            );
        }
        for extra in [
            serde_json::json!({"record": true}),
            serde_json::json!({"ancestor": "export.xml"}),
            serde_json::json!({"profile": "default"}),
            serde_json::json!({"entity": "Acme.Thing", "all": true}),
        ] {
            let mut arguments = serde_json::json!({"against": "export.xml"});
            arguments
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            let request = serde_json::from_value(arguments).unwrap();
            assert!(super::status_tool(&solution, request, &crate::core::progress::NONE).is_err());
        }
        assert!(!root.join(".twaco").exists());
    }

    fn entity(name: &str, status: Status, error: Option<&str>) -> EntityReport {
        EntityReport {
            collection: "Things".into(),
            name: name.into(),
            status,
            differences: Vec::new(),
            sets: Vec::new(),
            error: error.map(Into::into),
            notes: Vec::new(),
        }
    }

    #[test]
    fn a_push_failure_names_what_was_pushed_and_what_was_not() {
        let report = Report {
            applied: true,
            entities: vec![
                entity("A", Status::Pushed, None),
                entity(
                    "B",
                    Status::Failed,
                    Some("writing run-time permissions: 500"),
                ),
                entity("C", Status::NotOnServer, None),
            ],
        };
        let message = push_failure(&report);
        assert!(
            message.contains("failed: Things/B (writing run-time permissions: 500)"),
            "{message}"
        );
        assert!(message.contains("not on the server: Things/C"), "{message}");
        assert!(message.contains("pushed: Things/A"), "{message}");
    }
}
