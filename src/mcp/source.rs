use super::entity::{refusal_code, tool_targets};
use super::requests::source::{
    CheckRequest, DeployRequest, ExtractRequest, FmtRequest, LintFixHeadersRequest, LintRequest,
    SyncRequest, TypesAction, TypesRequest,
};
use super::{
    add_notices, check, client, commands, deploy, json, push, relative, server, types, Coded, Mode,
    Progress, Solution, ToolError, Value,
};

pub(crate) fn types_tool(
    solution: &Solution,
    request: TypesRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    types_tool_with_compiler(solution, request, None, progress)
}

pub(crate) fn types_tool_with_compiler(
    solution: &Solution,
    arguments: TypesRequest,
    compiler: Option<&dyn types::CompilerRunner>,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    let action = match arguments.action {
        TypesAction::Generate => commands::types::TypesAction::Generate,
        TypesAction::Check => commands::types::TypesAction::Check,
        TypesAction::Platform => commands::types::TypesAction::Platform,
    };
    let request = commands::types::TypesRequest {
        action,
        profile: arguments.profile.clone(),
        lock_label: "mcp types",
    };
    let mut notices = commands::Notices::default();
    let result = commands::types::execute(
        solution,
        &request,
        server::Client::new,
        compiler,
        &mut notices,
        progress,
    );
    match result.map_err(ToolError::coded)? {
        commands::types::TypesOutcome::Generated(outcome) => {
            let mut result = json!({
                "ok": true,
                "entities": outcome.entities,
                "data_shapes": outcome.data_shapes,
                "services": outcome.services,
                "files_written": outcome.files_written,
                "skipped": outcome.skipped,
            });
            if !outcome.gitignore_covers_types {
                result["gitignore_note"] = json!("add `.twaco/types/`, `**/services/*/jsconfig.json`, and `**/services/*/twaco-globals.d.ts` to the solution root's .gitignore");
            }
            add_notices(&mut result, &notices);
            Ok(result)
        }
        commands::types::TypesOutcome::Checked(outcome) => {
            let mut by_code = std::collections::BTreeMap::new();
            for finding in &outcome.findings {
                *by_code
                    .entry(format!("TS{}", finding.code))
                    .or_insert(0usize) += 1;
            }
            let findings = outcome.findings.iter().map(|finding| {
                json!({
                    "file": finding.file,
                    "line": finding.line,
                    "column": finding.column,
                    "code": format!("TS{}", finding.code),
                    "message": finding.message,
                })
            });
            let mut result = json!({
                "ok": outcome.findings.is_empty(),
                "findings": outcome.findings.len(),
                "services_with_findings": outcome.affected_services,
                "services": outcome.services,
                "compiler_version": outcome.compiler_version,
                "seconds": outcome.elapsed.as_secs_f64(),
                "by_code": by_code,
            });
            if arguments.detail {
                result["findings_list"] = Value::Array(findings.collect());
            } else {
                result["first"] = Value::Array(findings.take(20).collect());
            }
            add_notices(&mut result, &notices);
            Ok(result)
        }
        commands::types::TypesOutcome::Platform(outcome) => {
            let mut result = json!({
                "ok": true,
                "templates": outcome.templates,
                "shapes": outcome.shapes,
                "resources": outcome.resources,
                "skipped": outcome.skipped.into_iter().chain(outcome.types.skipped).collect::<Vec<_>>(),
            });
            add_notices(&mut result, &notices);
            Ok(result)
        }
    }
}

/// Every gate, and the live script parse when `live`: what `check` reports and `deploy` obeys.
fn run_gates(
    solution: &Solution,
    profile: &str,
    live: bool,
    progress: &dyn Progress,
) -> check::CheckReport {
    let mut report = check::run(solution);
    if live {
        let built = client(solution, profile).map_err(|error| error.message);
        let checker = built
            .as_ref()
            .map(|c| c as &dyn check::ScriptChecker)
            .map_err(Clone::clone);
        report
            .gates
            .push(check::live_parse_with_progress(solution, checker, progress));
    }
    report
}

pub(crate) fn check_tool(
    solution: &Solution,
    request: CheckRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    let report = run_gates(
        solution,
        &request.profile,
        request.live.unwrap_or(solution.gates.live),
        progress,
    );
    let detail = request.detail;
    let gates: Vec<Value> = report
        .gates
        .iter()
        .map(|gate| {
            let mut entry = json!({ "gate": gate.name, "examined": gate.examined, "findings": gate.findings.len() });
            if let Some(why) = &gate.broken {
                entry["broken"] = json!(why);
            }
            if let Some(why) = &gate.skipped {
                entry["skipped"] = json!(why);
            }
            if !gate.gates_the_run {
                entry["advisory"] = json!(true);
            }
            if !gate.warnings.is_empty() {
                entry["warnings"] = json!(gate.warnings.len());
            }
            // What the gate said beside its findings: hook summaries, and notes such as the
            // untranslated and unreferenced localization tokens.
            if detail && !gate.prose.is_empty() {
                entry["notes"] = json!(gate.prose);
            }
            entry
        })
        .collect();
    let mut result = json!({
        "ok": !report.blocks(),
        "gates": gates,
        "findings": report.findings(),
        "broken": report.broken(),
    });
    if detail {
        let findings: Vec<Value> = report
            .gates
            .iter()
            .flat_map(|gate| &gate.findings)
            .map(|f| json!({ "gate": f.gate, "file": f.file, "line": f.line, "rule": f.rule, "message": f.message }))
            .collect();
        result["failures"] = json!(findings);
        let warnings: Vec<Value> = report
            .gates
            .iter()
            .flat_map(|gate| &gate.warnings)
            .map(|f| json!({ "gate": f.gate, "file": f.file, "line": f.line, "rule": f.rule, "message": f.message }))
            .collect();
        if !warnings.is_empty() {
            result["warnings"] = json!(warnings);
        }
    }
    Ok(result)
}

pub(crate) fn lint_fix_headers_tool(
    solution: &Solution,
    request: LintFixHeadersRequest,
) -> Result<Value, ToolError> {
    let apply = !request.dry_run;
    let fix = commands::lint_fix::FixHeadersRequest {
        mode: if apply { Mode::Apply } else { Mode::Plan },
        entity: request.entity.as_ref().cloned(),
        service: request.service.as_ref().cloned(),
        lock_label: "mcp lint_fix_headers",
    };
    let mut notices = commands::Notices::default();
    let outcome =
        commands::lint_fix::execute(solution, &fix, &mut notices).map_err(ToolError::coded)?;
    let changed = outcome.changed();
    let summary = match (changed, apply) {
        (0, _) => format!("{} header(s) match their definitions", outcome.examined),
        (_, false) => format!(
            "{changed} of {} header(s) to fix; dry_run: false writes them",
            outcome.examined
        ),
        (_, true) => format!(
            "fixed {changed} of {} header(s); synced {} entity file(s)",
            outcome.examined,
            outcome.synced.len()
        ),
    };
    let mut result = json!({
        "summary": summary,
        "ok": outcome.failed.is_empty(),
        "dry_run": !apply,
        "examined": outcome.examined,
        "changed": changed,
        "scripts": outcome.scripts,
        "failed": outcome.failed,
    });
    add_notices(&mut result, &notices);
    Ok(result)
}

pub(crate) fn lint_tool(solution: &Solution, request: LintRequest) -> Result<Value, ToolError> {
    let explain = request.explain.as_ref();
    if (explain.is_some() && (request.print_config || !request.rules.is_empty()))
        || (request.print_config && !request.rules.is_empty())
    {
        return Err(ToolError::invalid(
            "explain and print_config are mutually exclusive and neither may be combined with rules",
        ));
    }
    if let Some(id) = explain {
        let rules = crate::core::lint_report::explain(solution, id).map_err(ToolError::invalid)?;
        return Ok(json!({
            "summary": format!("{} rule(s) explained", rules.len()),
            "explain": rules,
        }));
    }
    if request.print_config {
        let config = crate::core::lint_report::effective_config(
            solution,
            request.entity.as_ref().map(String::as_str),
            request.service.as_ref().map(String::as_str),
        );
        return Ok(json!({
            "summary": format!("{} rule(s) configured", config.len()),
            "config": config,
        }));
    }
    let report = crate::core::lint_report::run(
        solution,
        &crate::core::lint_report::LintRequest {
            entity: request.entity.as_ref().cloned(),
            service: request.service.as_ref().cloned(),
            rules: request.rules,
        },
    )
    .map_err(ToolError::invalid)?;
    let errors = report
        .findings
        .iter()
        .filter(|finding| finding.severity == "error")
        .count();
    let warnings = report.findings.len() - errors;
    Ok(json!({
        "summary": format!("{errors} error(s), {warnings} warning(s) in {} script(s)", report.examined),
        "examined": report.examined,
        "errors": errors,
        "warnings": warnings,
        "findings": report.findings,
        "broken": report.broken,
    }))
}

pub(crate) fn sync_tool(solution: &Solution, arguments: SyncRequest) -> Result<Value, ToolError> {
    let check = arguments.check;
    let target = tool_targets(&arguments.entity, &arguments.entities);
    let request = commands::sync::SyncRequest {
        target: commands::sync::SyncTarget {
            project: arguments.project.as_ref().cloned(),
            entities: target,
            all: arguments.all,
            reject_entities_with_all: true,
            missing_target: "name an entity (entity or entities), or pass all: true",
        },
        mode: if check { Mode::Plan } else { Mode::Apply },
        allow_structural: arguments.allow_add_remove,
        relayout: arguments.relayout,
        lock_label: "mcp sync",
    };
    let mut notices = commands::Notices::default();
    let outcome = commands::sync::execute(solution, &request, &mut notices)
        .map_err(ToolError::coded)?
        .report;
    Ok(sync_json(&outcome, check, &notices))
}

/// A sync as `--json` and MCP report it.
pub fn sync_json(
    outcome: &crate::core::workflow::SyncOutcome,
    check: bool,
    notices: &commands::Notices,
) -> Value {
    let mut result = json!({
        "ok": outcome.failed == 0,
        "check": check,
        "checked": outcome.checked,
        "changed": outcome.changed,
        "failed": outcome.failed,
        "changes": outcome.log.changes().collect::<Vec<_>>(),
        "errors": outcome.log.errors().collect::<Vec<_>>(),
    });
    add_types_refresh(&mut result, &outcome.types);
    add_notices(&mut result, notices);
    result
}

pub(crate) fn extract_tool(
    solution: &Solution,
    arguments: ExtractRequest,
) -> Result<Value, ToolError> {
    let target = tool_targets(&arguments.entity, &arguments.entities);
    let request = commands::extract::ExtractRequest {
        target: commands::extract::ExtractTarget {
            project: arguments.project.as_ref().cloned(),
            entities: target,
            all: arguments.all,
            reject_entities_with_all: true,
            missing_target: "name an entity (entity or entities), or pass all: true",
        },
        lock_label: "mcp extract",
    };
    let mut notices = commands::Notices::default();
    let outcome = commands::extract::execute(solution, &request, &mut notices)
        .map_err(ToolError::coded)?
        .report;
    let mut result = json!({
        "ok": outcome.failed == 0,
        "parts": outcome.written,
        "entities": outcome.entities,
        "failed": outcome.failed,
        "written": outcome.log.changes().collect::<Vec<_>>(),
        "errors": outcome.log.errors().collect::<Vec<_>>(),
    });
    add_types_refresh(&mut result, &outcome.types);
    add_notices(&mut result, &notices);
    Ok(result)
}

pub(crate) fn add_types_refresh(result: &mut Value, refresh: &types::Refresh) {
    if let Some(files) = refresh.files_written {
        result["types_refreshed"] = json!(files);
    }
    if let Some(warning) = &refresh.warning {
        result["types_warning"] = json!(warning);
    }
}

pub(crate) fn fmt_tool(solution: &Solution, arguments: FmtRequest) -> Result<Value, ToolError> {
    let check = arguments.check;
    let request = commands::fmt::FmtRequest {
        mode: if check { Mode::Plan } else { Mode::Apply },
        entities: arguments.entities.items().to_vec(),
        changed_since: arguments.changed_since.as_ref().cloned(),
        changed_default: false,
        lock_label: "mcp fmt",
    };
    let mut notices = commands::Notices::default();
    let outcome = commands::fmt::execute(solution, &request, &mut notices)
        .map_err(ToolError::coded)?
        .report;
    let mut result = json!({
        "ok": outcome.failed == 0 && (!check || outcome.changed.is_empty()),
        "check": check,
        "scripts": outcome.files,
        "synced": outcome.synced,
        "changed": outcome.changed.iter().map(|p| relative(solution, p)).collect::<Vec<_>>(),
        "failed": outcome.failed,
        "errors": outcome.log.errors().collect::<Vec<_>>(),
    });
    add_notices(&mut result, &notices);
    Ok(result)
}

/// A deploy the localization tables stopped, as a result rather than an error: whether the
/// entities were imported first is what an agent needs to decide its next step.
pub(crate) fn localization_failure(error: &commands::deploy::DeployCommandError) -> Value {
    let deployed = matches!(
        error,
        commands::deploy::DeployCommandError::Localization { deployed: true, .. }
    );
    let mut value = json!({
        "ok": false,
        "stage": "localization",
        "entities_deployed": deployed,
        "note": error.to_string(),
    });
    if let Some(dir) = error.backup() {
        value["backup"] = json!(dir);
    }
    value
}

pub(crate) fn deploy_tool(
    solution: &Solution,
    arguments: DeployRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    let dry_run = arguments.dry_run;
    let force = arguments.force;
    let detail = arguments.detail;
    let only = arguments.only.items().to_vec();
    let only_projects = arguments.only_projects.items().to_vec();
    let changed_since = arguments.changed_since.as_ref().cloned();
    let exclude = arguments.exclude.items().to_vec();
    let request = commands::deploy::DeployRequest {
        mode: if dry_run { Mode::Plan } else { Mode::Apply },
        force,
        backup: arguments.backup,
        skip_checks: arguments.skip_checks,
        only_projects,
        only,
        backend_only: arguments.backend_only,
        changed_since,
        exclude,
        with_dependents: arguments.with_dependents,
        profile: arguments.profile,
        lock_label: "mcp deploy",
        redeploy_blocks: arguments.redeploy_blocks,
    };
    let mut notices = commands::Notices::default();
    let outcome = commands::deploy::execute(
        solution,
        &request,
        server::Client::new,
        &mut notices,
        progress,
    );
    deploy_result(outcome, &notices, dry_run, detail)
}

/// The MCP result of one deploy: a value for every outcome a caller can act on, and an error for
/// the rest. Every result names the backup folder when one was written.
pub(crate) fn deploy_result(
    outcome: Result<commands::deploy::DeployOutcome, commands::deploy::DeployCommandError>,
    notices: &commands::Notices,
    dry_run: bool,
    detail: bool,
) -> Result<Value, ToolError> {
    let gates = match &outcome {
        Ok(commands::deploy::DeployOutcome::Complete { gates, .. }) => gates.as_ref(),
        Ok(commands::deploy::DeployOutcome::GatesBlocked { report, .. }) => Some(report),
        Err(error) => error.gates(),
    };
    let findings = gates.map_or_else(Vec::new, |gates| gates.structure_findings());
    let add_structure = |value: &mut Value| {
        if !findings.is_empty() {
            value["structure_findings"] = json!(findings);
        }
    };
    // Every result names the backup folder, so a failed forced deploy still says where the
    // server's copies are.
    let backup_dir: Option<String> = match &outcome {
        Ok(commands::deploy::DeployOutcome::Complete { backup, .. }) => backup.clone(),
        Ok(_) => None,
        Err(error) => error.backup().map(str::to_string),
    };
    let add_backup = |value: &mut Value| {
        if let Some(dir) = &backup_dir {
            value["backup"] = json!(dir);
        }
    };
    let coded = |code, message: String| {
        let message = match &backup_dir {
            Some(dir) => {
                format!("{message}; the server's copy was saved to {dir} before the deploy")
            }
            None => message,
        };
        if findings.is_empty() {
            ToolError::with(code, message)
        } else {
            ToolError::with(code, format!("{message}\n{}", findings.join("\n")))
        }
    };
    let (result, notes) = match outcome {
        Ok(commands::deploy::DeployOutcome::GatesBlocked { report, .. }) => {
            let failing = report.blocking(if detail { usize::MAX } else { 8 });
            let mut value = json!({
                "ok": false,
                "stage": "gates",
                "deployed": false,
                "blocking_gates": failing,
                "note": "nothing was sent; fix these, or pass skip_checks: true",
            });
            add_structure(&mut value);
            add_notices(&mut value, notices);
            return Ok(value);
        }
        Ok(commands::deploy::DeployOutcome::Complete {
            report,
            notes,
            localization,
            ..
        }) => (Ok((report, localization)), notes),
        Err(commands::deploy::DeployCommandError::Deploy {
            why,
            network_changes,
            ..
        }) => (Err((*why, network_changes)), Vec::new()),
        Err(error @ commands::deploy::DeployCommandError::Localization { .. }) => {
            let mut value = localization_failure(&error);
            add_structure(&mut value);
            add_notices(&mut value, notices);
            return Ok(value);
        }
        Err(error) => return Err(coded(error.code(), error.to_string())),
    };
    let plans = |report: &deploy::Report| -> Value {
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
        json!(counts)
    };
    let calls = |report: &deploy::Report| -> Vec<Value> {
        report
            .calls
            .iter()
            .map(|c| json!({ "project": c.project, "call": c.call.to_string(), "post_import": c.post_import, "skipped": c.skipped }))
            .collect()
    };
    let mut value = match result {
        Ok((report, localization)) => {
            let mut value = json!({
                "ok": true,
                "dry_run": dry_run,
                "projects": notes,
                "scripts_parsed": report.scripts_checked,
                "entities": plans(&report),
                "warnings": report.plans.iter().flat_map(|p| p.warnings.clone()).collect::<Vec<_>>(),
                "unchanged_projects": report.unchanged,
                "calls": calls(&report),
                "network_connections": network_changes(&report.network_changes),
                "agents_narrowed_first": report.agents_narrowed.iter().map(agent_narrowing).collect::<Vec<_>>(),
                "building_blocks": report.blocks.iter().map(|step| json!({"project": step.project, "entry_point": step.entry_point, "state": step.state, "runs": step.runs, "configured": step.done})).collect::<Vec<_>>(),
                "server_owned": report.plans.iter().filter(|p| !p.server_owned.is_empty() || !p.cleared.is_empty() || !p.repository_values.is_empty()).map(|p| json!({"entity": format!("{}/{}", p.collection, p.name), "parts": p.server_owned, "clears": p.cleared, "repository_values": p.repository_values})).collect::<Vec<_>>(),
            });
            for (key, values) in crate::core::bundle::notes_by_kind(&notes) {
                if !values.is_empty() {
                    value[key] = json!(values);
                }
            }
            if let Some(pushed) = &localization {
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
            if !dry_run {
                value["imported"] = json!(report.imported);
                value["kept"] = json!(report.kept.len());
                value["changed_by_deploy_step"] = json!(report
                    .changed_by_deploy
                    .iter()
                    .map(|(c, n)| format!("{c}/{n}"))
                    .collect::<Vec<_>>());
            }
            if detail || report.plans.iter().any(|p| !p.removed_members.is_empty()) {
                value["plans"] = json!(report
                    .plans
                    .iter()
                    .map(|p| json!({ "entity": format!("{}/{}", p.collection, p.name), "decision": format!("{:?}", p.decision), "warnings": p.warnings, "removed_members": p.removed_members, "server_owned": p.server_owned, "cleared": p.cleared, "repository_values": p.repository_values }))
                    .collect::<Vec<_>>());
            }
            value
        }
        Err((deploy::DeployError::ParseFailed(failures), _)) => json!({
            "ok": false,
            "stage": "server script parse",
            "failures": failures
                .iter()
                .map(|f| json!({ "entity": f.entity, "service": f.service, "line": f.line, "column": f.column, "message": f.message }))
                .collect::<Vec<_>>(),
            "note": "nothing was imported",
        }),
        Err((deploy::DeployError::Conflicts(conflicts), networks)) => json!({
            "ok": false,
            "stage": "conflict check",
            "network_connections": network_changes(&networks),
            "warnings": conflicts.iter().flat_map(|p| p.warnings.clone()).collect::<Vec<_>>(),
            // A short reason per entity; the full sentence, with hashes, is detail.
            "refused": deploy::refused(&conflicts)
                .map(|c| {
                    let (code, full) = match &c.decision {
                        push::Decision::Refuse(reason) => (refusal_code(reason), reason.for_entity(&format!("{}/{}", c.collection, c.name))),
                        other => ("unexpected", format!("{other:?}")),
                    };
                    let mut entry = json!({ "entity": format!("{}/{}", c.collection, c.name), "reason": code, "warnings": c.warnings, "server_owned": c.server_owned, "cleared": c.cleared, "repository_values": c.repository_values });
                    if let Some(hint) = &c.hint {
                        entry["hint"] = json!(format!("{hint}; {full}"));
                    } else {
                        entry["hint"] = json!(full);
                    }
                    if detail {
                        entry["explanation"] = json!(full);
                    }
                    entry
                })
                .collect::<Vec<_>>(),
            "note": "nothing was imported. server-changed: the server moved since the last sync. \
                     no-baseline: the sides differ and nothing records which changed (see status). \
                     deleted-on-server: it was removed there. force: true overwrites all of these.",
        }),
        Err((deploy::DeployError::NotKept(report), _)) => json!({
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
        Err((error @ deploy::DeployError::Import { .. }, _)) => {
            let deploy::DeployError::Import { imported, .. } = &error else {
                unreachable!()
            };
            json!({"ok": false, "stage": "import", "note": error.to_string(), "imported": imported, "warnings": error.warnings()})
        }
        Err((error, _)) if !error.warnings().is_empty() => json!({
            "ok": false,
            "note": error.to_string(),
            "warnings": error.warnings(),
        }),
        Err((error, _)) => return Err(coded(error.code(), error.to_string())),
    };
    add_structure(&mut value);
    add_backup(&mut value);
    add_notices(&mut value, notices);
    Ok(value)
}

/// An agent imported before the bundles without what the deploy's namespaces drop.
fn agent_narrowing(narrowing: &deploy::AgentNarrowing) -> Value {
    json!({
        "agent": format!("AIAgents/{}", narrowing.name),
        "project": narrowing.project,
        "dropped": narrowing.dropped.iter().map(|d| json!({"namespace": d.namespace, "tools": d.tools, "resources": d.resources, "prompts": d.prompts})).collect::<Vec<_>>(),
    })
}

fn network_changes(changes: &[deploy::NetworkChange]) -> Vec<Value> {
    changes
        .iter()
        .map(|change| json!({"network": change.name, "adds": change.adds, "moves": change.moves, "removes": change.removes, "data_loss": change.removes != 0}))
        .collect()
}
