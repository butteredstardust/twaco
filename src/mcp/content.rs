use super::requests::content as tool;
use super::{
    add_notices, client, commands, core_progress, export, extensions, imports, in_path, json, logs,
    nonempty, out_path, relative, repo, required_text, server, ErrorCode, Mode, Progress, Solution,
    ToolError, Value,
};

pub(crate) fn repo_tool(
    solution: &Solution,
    arguments: tool::RepoRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    use crate::core::commands::repo::{self as command, RepoAction, RepoRequest};
    use tool::RepoAction as RequestAction;
    if matches!(arguments.action, RequestAction::List) {
        let request = RepoRequest {
            action: RepoAction::List,
            profile: arguments.profile,
        };
        let mut notices = commands::Notices::default();
        let outcome = command::execute_with_progress(
            solution,
            &request,
            server::Client::new,
            &mut notices,
            progress,
        )
        .map_err(ToolError::coded)?;
        let command::RepoOutcome::Listed { repositories, .. } = outcome else {
            unreachable!()
        };
        let mut result = json!({ "ok": true, "repositories": repositories });
        add_notices(&mut result, &notices);
        return Ok(result);
    }
    let repository = arguments
        .repository
        .as_ref()
        .filter(|repository| !repository.is_empty())
        .ok_or_else(|| ToolError::invalid("`repository` is required"))?;
    match arguments.action {
        RequestAction::Ls => {
            let folder = arguments.path.as_ref().map(String::as_str).unwrap_or("/");
            let request = RepoRequest {
                action: RepoAction::Ls {
                    repository: repository.to_string(),
                    path: folder.to_string(),
                    recursive: arguments.recursive,
                },
                profile: arguments.profile,
            };
            let mut notices = commands::Notices::default();
            let outcome = command::execute_with_progress(
                solution,
                &request,
                server::Client::new,
                &mut notices,
                progress,
            )
            .map_err(ToolError::coded)?;
            let command::RepoOutcome::Ls { listing, .. } = outcome else {
                unreachable!()
            };
            let shown = if arguments.detail { usize::MAX } else { 200 };
            let mut result = json!({
                "ok": true,
                "repository": repository,
                "folders": listing.folders,
                "files": listing.files.iter().take(shown).map(|file| json!({
                    "path": file.path,
                    "size": file.size,
                    "modified": logs::iso(file.modified),
                })).collect::<Vec<_>>(),
                "file_count": listing.files.len(),
            });
            if listing.files.len() > shown {
                result["note"] = json!(format!(
                    "{} files in all; detail: true lists every one",
                    listing.files.len()
                ));
            }
            add_notices(&mut result, &notices);
            Ok(result)
        }
        RequestAction::Get => {
            let path = arguments
                .path
                .as_ref()
                .filter(|path| !path.is_empty())
                .ok_or_else(|| ToolError::invalid("`path` is required"))?;
            let request = RepoRequest {
                action: RepoAction::Get {
                    repository: repository.to_string(),
                    path: path.to_string(),
                    out: None,
                    force: false,
                },
                profile: arguments.profile,
            };
            let mut notices = commands::Notices::default();
            let outcome = command::execute_with_progress(
                solution,
                &request,
                server::Client::new,
                &mut notices,
                progress,
            )
            .map_err(ToolError::coded)?;
            let command::RepoOutcome::Got { bytes, .. } = outcome else {
                unreachable!()
            };
            let max = usize::try_from(arguments.max_chars).unwrap_or(usize::MAX);
            let digest = repo::sha256_hex(&bytes);
            match std::str::from_utf8(&bytes) {
                Ok(text) => {
                    let total = text.chars().count();
                    let mut result = json!({
                        "ok": true,
                        "repository": repository,
                        "path": repo::remote_path(path).map_err(ToolError::coded)?,
                        "size": bytes.len(),
                        "sha256": digest,
                        "text": text.chars().take(max).collect::<String>(),
                    });
                    if total > max {
                        result["truncated"] = json!(true);
                        result["note"] = json!(format!(
                            "{total} characters in all; raise max_chars, or `twaco repo get --out`"
                        ));
                    }
                    add_notices(&mut result, &notices);
                    Ok(result)
                }
                Err(_) => {
                    let mut result = json!({
                        "ok": true,
                    "repository": repository,
                    "path": repo::remote_path(path).map_err(ToolError::coded)?,
                    "size": bytes.len(),
                    "sha256": digest,
                    "binary": true,
                        "note": "not text, so its bytes are not returned here; `twaco repo get <repo> <path> --out <file>` saves it",
                    });
                    add_notices(&mut result, &notices);
                    Ok(result)
                }
            }
        }
        RequestAction::Status => {
            let request = RepoRequest {
                action: RepoAction::Status {
                    repository: repository.to_string(),
                },
                profile: arguments.profile,
            };
            let mut notices = commands::Notices::default();
            let outcome = command::execute_with_progress(
                solution,
                &request,
                server::Client::new,
                &mut notices,
                progress,
            )
            .map_err(ToolError::coded)?;
            let command::RepoOutcome::Status {
                local, compared, ..
            } = outcome
            else {
                unreachable!()
            };
            let mut counts = std::collections::BTreeMap::new();
            for item in &compared {
                *counts.entry(item.state.label()).or_insert(0usize) += 1;
            }
            let detail = arguments.detail;
            let listed: Vec<Value> = compared
                .iter()
                .filter(|item| detail || item.state != repo::State::Same)
                .map(|item| json!({ "path": item.path, "state": item.state.label(), "local_size": item.local_size, "remote_size": item.remote_size }))
                .collect();
            let mut result = json!({
                "ok": true,
                "repository": repository,
                "local": local.display().to_string(),
                "counts": counts,
                "in_sync": compared.iter().all(|item| item.state == repo::State::Same),
                (if detail { "files" } else { "attention" }): listed,
            });
            add_notices(&mut result, &notices);
            Ok(result)
        }
        RequestAction::List => unreachable!("list returns before repository is required"),
    }
}

/// The test users of `[[test.user]]` on the server.
pub(crate) fn users_tool(
    solution: &Solution,
    arguments: tool::UsersRequest,
) -> Result<Value, ToolError> {
    use crate::core::commands::users::{self as command, UsersAction, UsersOutcome, UsersRequest};
    let request = UsersRequest {
        action: UsersAction::List,
        profile: arguments.profile,
    };
    let UsersOutcome::Listed { users, .. } =
        command::execute(solution, &request, server::Client::new).map_err(ToolError::coded)?
    else {
        unreachable!()
    };
    Ok(json!({
        "ready": users.iter().all(|user| user.exists
            && user.signs_in != Some(false)
            && user.groups.iter().all(|(_, state)| *state
                == crate::core::testing::users::Membership::Member)),
        "users": crate::core::testing::users::users_json(&users),
    }))
}

/// Create or delete the test users; a plan unless `dry_run` is false.
pub(crate) fn users_write_tool(
    solution: &Solution,
    arguments: tool::UsersWriteRequest,
) -> Result<Value, ToolError> {
    use crate::core::commands::users::{self as command, UsersAction, UsersOutcome, UsersRequest};
    let mode = if arguments.dry_run {
        commands::Mode::Plan
    } else {
        commands::Mode::Apply
    };
    let action = match arguments.action {
        tool::UsersWriteAction::Seed => UsersAction::Seed { mode },
        tool::UsersWriteAction::Delete => UsersAction::Delete { mode },
    };
    let request = UsersRequest {
        action,
        profile: arguments.profile,
    };
    let UsersOutcome::Changed { changed, .. } =
        command::execute(solution, &request, server::Client::new).map_err(ToolError::coded)?
    else {
        unreachable!()
    };
    Ok(json!({
        "dry_run": !changed.applied,
        "steps": changed.steps.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "users": crate::core::testing::users::users_json(&changed.users),
    }))
}

/// Create an application key, or read an existing one; the key is returned only with `show`.
pub(crate) fn appkey_tool(
    solution: &Solution,
    arguments: tool::AppKeyRequest,
) -> Result<Value, ToolError> {
    use crate::core::appkey;
    use crate::core::commands::appkey::{
        self as command, AppKeyAction, AppKeyOutcome, AppKeyRequest,
    };
    let action = match arguments.action {
        tool::AppKeyAction::Show => AppKeyAction::Show {
            name: arguments.name.clone(),
        },
        tool::AppKeyAction::Create => {
            let expires = appkey::parse_expires(
                arguments.expires.as_ref().map_or("30d", String::as_str),
                jiff::Timestamp::now(),
            )
            .map_err(ToolError::coded)?;
            AppKeyAction::Create {
                key: appkey::NewKey {
                    name: arguments.name.clone(),
                    user: arguments.user.as_ref().cloned().unwrap_or_default(),
                    expires,
                    project: arguments.project.as_ref().cloned(),
                    description: arguments.description.as_ref().cloned().unwrap_or_default(),
                    whitelist: arguments.whitelist.clone(),
                },
                mode: if arguments.dry_run {
                    commands::Mode::Plan
                } else {
                    commands::Mode::Apply
                },
            }
        }
    };
    let request = AppKeyRequest {
        action,
        profile: arguments.profile.clone(),
        save: arguments.save.as_ref().cloned(),
    };
    match command::execute(solution, &request, server::Client::new).map_err(ToolError::coded)? {
        AppKeyOutcome::Planned { key, .. } => Ok(json!({
            "dry_run": true,
            "name": key.name,
            "user": key.user,
            "expires": key.expires.to_string(),
            "project": key.project,
            "whitelist": key.whitelist,
            "saved_to": null,
            "key": null,
        })),
        AppKeyOutcome::Done {
            created,
            key,
            saved,
            ..
        } => Ok(json!({
            "dry_run": false,
            "created": created,
            "name": key.name,
            "expires": key.expires.map(|when| when.to_string()),
            "saved_to": saved.map(|path| path.display().to_string()),
            "key": arguments.show.then(|| key.reveal().to_string()),
        })),
    }
}

/// The service cases of `tests/*.toml`, run as the test users; a check and listing unless
/// `dry_run` is false.
pub(crate) fn test_tool(
    solution: &Solution,
    arguments: tool::TestRequest,
) -> Result<Value, ToolError> {
    use crate::core::commands::service_tests::{self as command, TestOutcome, TestRequest};
    let request = TestRequest {
        filters: arguments.filters,
        mode: if arguments.dry_run {
            commands::Mode::Plan
        } else {
            commands::Mode::Apply
        },
        profile: arguments.profile,
    };
    match command::execute(solution, &request, server::Client::new).map_err(ToolError::coded)? {
        TestOutcome::Plan { cases, .. } => Ok(crate::core::testing::cases::plan_json(&cases)),
        TestOutcome::Ran {
            cases, outcomes, ..
        } => {
            let mut value = crate::core::testing::cases::outcomes_json(&cases, &outcomes);
            value["dry_run"] = json!(false);
            Ok(value)
        }
    }
}

pub(crate) fn localization_tool(
    solution: &Solution,
    arguments: tool::LocalizationRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    use crate::core::commands::localization::{
        self as command, LocalizationAction, LocalizationRequest,
    };
    let request = LocalizationRequest {
        action: LocalizationAction::Status {
            table: arguments.table.as_ref().cloned(),
        },
        profile: arguments.profile,
    };
    let mut notices = commands::Notices::default();
    let outcome = command::execute_with_progress(
        solution,
        &request,
        server::Client::new,
        &mut notices,
        progress,
    )
    .map_err(ToolError::coded)?;
    let command::LocalizationOutcome::Status { status, .. } = outcome else {
        unreachable!()
    };
    let mut result = localization_status_json(solution, &status, arguments.detail);
    add_notices(&mut result, &notices);
    Ok(result)
}

/// A localization status as JSON: per-table and problem counts always, the tokens that are not
/// the same and each problem only with `detail`. Shared by the MCP tool and `--json`.
pub fn localization_status_json(
    solution: &Solution,
    status: &crate::core::localization::Status,
    detail: bool,
) -> Value {
    use crate::core::localization::{Problem, State};
    let path = |p: &std::path::Path| solution.relative(p);
    let label = |state| match state {
        State::Same => "same",
        State::Differs => "differs",
        State::LocalOnly => "local only",
        State::ServerOnly => "server only",
    };
    let mut tables: std::collections::BTreeMap<&str, [usize; 4]> = Default::default();
    for item in &status.compared {
        tables.entry(&item.table).or_default()[item.state as usize] += 1;
    }
    let tables: Vec<Value> = tables
        .into_iter()
        .map(|(table, count)| {
            serde_json::json!({
                "table": table,
                "tokens": count.iter().sum::<usize>(),
                "same": count[State::Same as usize],
                "differs": count[State::Differs as usize],
                "local_only": count[State::LocalOnly as usize],
                "server_only": count[State::ServerOnly as usize],
                "on_server": !status.missing_tables.iter().any(|missing| missing == table),
            })
        })
        .collect();
    let mut counts = [0usize; 3];
    for problem in &status.problems {
        counts[match problem {
            Problem::Untranslated { .. } => 0,
            Problem::NotInDefault { .. } => 1,
            Problem::Duplicate { .. } => 2,
        }] += 1;
    }
    let mut result = serde_json::json!({
        "root": path(&crate::core::localization::root(solution)),
        "tables": tables,
        "problem_counts": {
            "untranslated": counts[0],
            "not_in_default": counts[1],
            "duplicate": counts[2],
        },
        "unreadable": status
            .unreadable
            .iter()
            .map(|(p, why)| serde_json::json!({"path": path(p), "why": why}))
            .collect::<Vec<_>>(),
    });
    if detail {
        result["compared"] = status
            .compared
            .iter()
            .filter(|item| item.state != State::Same)
            .map(|item| {
                let mut result = serde_json::json!({
                    "table": item.table,
                    "name": item.name,
                    "state": label(item.state),
                    "file": item.file.as_deref().map(path),
                });
                if item.state == State::Differs {
                    let token = |token: &crate::core::localization::Token| {
                        serde_json::json!({
                            "value": token.value,
                            "usage": token.usage,
                            "context": token.context,
                        })
                    };
                    result["different"] = serde_json::json!(item.different);
                    result["local"] = token(item.local.as_ref().expect("differs has local token"));
                    result["server"] =
                        token(item.server.as_ref().expect("differs has server token"));
                }
                result
            })
            .collect();
        result["problems"] = status
            .problems
            .iter()
            .map(|problem| {
                let (kind, table, name, files) = match problem {
                    Problem::Untranslated { table, name } => ("untranslated", table, name, vec![]),
                    Problem::NotInDefault { table, name, file } => {
                        ("not_in_default", table, name, vec![path(file)])
                    }
                    Problem::Duplicate { table, name, files } => (
                        "duplicate",
                        table,
                        name,
                        files.iter().map(|f| path(f)).collect(),
                    ),
                };
                serde_json::json!({"kind": kind, "table": table, "name": name, "files": files})
            })
            .collect();
    }
    result
}

pub(crate) fn localization_write_tool(
    solution: &Solution,
    arguments: tool::LocalizationWriteRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    use crate::core::commands::localization::{
        self as command, LocalizationAction, LocalizationRequest,
    };
    let mode = if arguments.dry_run {
        commands::Mode::Plan
    } else {
        commands::Mode::Apply
    };
    let table = arguments.table.as_ref().cloned();
    let action = match arguments.action {
        tool::LocalizationWriteAction::Pull => LocalizationAction::Pull {
            table,
            prune: arguments.prune,
            mode,
        },
        tool::LocalizationWriteAction::Push => LocalizationAction::Push {
            table,
            prune: arguments.prune,
            mode,
        },
        tool::LocalizationWriteAction::New => LocalizationAction::New {
            table: required_text(&arguments.table, "table")?.to_string(),
            project: arguments.project.as_ref().cloned(),
            header: crate::core::localization::Header {
                description: arguments.description.as_ref().cloned(),
                language_common: arguments.language_common.as_ref().cloned(),
                language_native: arguments.language_native.as_ref().cloned(),
            },
            mode,
        },
        tool::LocalizationWriteAction::Set => LocalizationAction::Set {
            name: required_text(&arguments.token, "token")?.to_string(),
            value: required_text(&arguments.value, "value")?.to_string(),
            table,
            usage: arguments.usage.as_ref().cloned(),
            context: arguments.context.as_ref().cloned(),
            project: arguments.project.as_ref().cloned(),
            mode,
        },
        tool::LocalizationWriteAction::Remove => LocalizationAction::Remove {
            name: required_text(&arguments.token, "token")?.to_string(),
            table,
            mode,
        },
    };
    let request = LocalizationRequest {
        action,
        profile: arguments.profile,
    };
    let mut notices = commands::Notices::default();
    let outcome = command::execute_with_progress(
        solution,
        &request,
        server::Client::new,
        &mut notices,
        progress,
    )
    .map_err(ToolError::coded)?;
    let mut result =
        localization_write_json(solution, &outcome, arguments.dry_run, arguments.detail);
    add_notices(&mut result, &notices);
    Ok(result)
}

/// A localization pull, push or edit as `--json` and MCP report it; `Null` for a status, which
/// [`localization_status_json`] reports.
pub fn localization_write_json(
    solution: &Solution,
    outcome: &crate::core::commands::localization::LocalizationOutcome,
    dry_run: bool,
    detail: bool,
) -> Value {
    use crate::core::commands::localization::LocalizationOutcome;
    match outcome {
        LocalizationOutcome::Pulled { pulled, .. } => {
            localization_files_json(solution, &pulled.files, dry_run, detail)
        }
        LocalizationOutcome::Edited { edited, .. } => {
            localization_files_json(solution, &edited.files, dry_run, detail)
        }
        LocalizationOutcome::Pushed { pushed, .. } => {
            let tables: Vec<_> = pushed.tables.iter().map(|table| {
                let mut item = serde_json::json!({"table":table.table,"files":table.files.iter().map(|p|solution.relative(p)).collect::<Vec<_>>(),"create":table.create,"set_count":table.set.len(),"delete_count":table.delete.len()});
                if detail { item["set"] = serde_json::json!(table.set); item["delete"] = serde_json::json!(table.delete); }
                item
            }).collect();
            serde_json::json!({"dry_run": dry_run, "tables": tables})
        }
        LocalizationOutcome::Status { .. } => Value::Null,
    }
}

fn localization_files_json(
    solution: &Solution,
    changes: &[crate::core::localization::FileChange],
    dry_run: bool,
    detail: bool,
) -> Value {
    let files: Vec<_> = changes.iter().map(|file| {
        let mut item = serde_json::json!({"path": solution.relative(&file.path), "created": file.created, "set_count": file.set.len(), "removed_count": file.removed.len()});
        if detail { item["set"] = serde_json::json!(file.set); item["removed"] = serde_json::json!(file.removed); }
        item
    }).collect();
    serde_json::json!({"dry_run": dry_run, "files": files})
}

/// An import into the server, a plan unless dry_run is false.
pub(crate) fn import_tool(
    solution: &Solution,
    arguments: tool::ImportRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    use crate::core::commands::imports::{self as command, ImportAction, ImportRequest};
    let dry_run = arguments.dry_run;
    let (properties, tables) = (arguments.overwrite_properties, arguments.overwrite_tables);
    let mode = if dry_run {
        commands::Mode::Plan
    } else {
        commands::Mode::Apply
    };
    let profile = arguments.profile.clone();
    let differs = |list: &[imports::Differs]| -> Vec<Value> {
        list.iter()
            .map(|d| json!({ "type": d.entity_type, "name": d.name, "what": d.what }))
            .collect()
    };
    match arguments.action {
        tool::ImportAction::File => {
            let relative = required_text(&arguments.file, "file")?;
            let real = in_path(solution, relative)?;
            let bytes = std::fs::read(&real)
                .map_err(|e| ToolError::with(ErrorCode::IoError, format!("{relative}: {e}")))?;
            let file_name = real
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "import.xml".into());
            let request = ImportRequest {
                action: ImportAction::File { file_name, bytes },
                mode,
                overwrite_properties: properties,
                overwrite_tables: tables,
                profile,
            };
            let mut notices = commands::Notices::default();
            let outcome = command::execute(
                solution,
                &request,
                server::Client::new,
                &mut notices,
                progress,
            )
            .map_err(ToolError::coded)?;
            let command::ImportOutcome::File { plan, .. } = outcome else {
                unreachable!()
            };
            let names = |list: &[crate::core::entity::key::EntityKey]| {
                list.iter().map(ToString::to_string).collect::<Vec<_>>()
            };
            let mut result = json!({
                "ok": true,
                "dry_run": dry_run,
                "adds": names(&plan.new),
                "replaces": names(&plan.replaced),
                "applied": plan.applied,
                "server_owned": plan.server_owned.iter().map(|entry| json!({
                    "entity": entry.entity.to_string(),
                    "parts": entry.parts,
                    "clears": entry.clears,
                    "repository_values": entry.repository_values,
                })).collect::<Vec<_>>(),
            });
            add_notices(&mut result, &notices);
            Ok(result)
        }
        tool::ImportAction::SourceControl => {
            let request = ImportRequest {
                action: ImportAction::SourceControl {
                    repository: required_text(&arguments.repository, "repository")?.to_string(),
                    path: required_text(&arguments.path, "path")?.to_string(),
                },
                mode,
                overwrite_properties: properties,
                overwrite_tables: tables,
                profile,
            };
            let mut notices = commands::Notices::default();
            let outcome = command::execute(
                solution,
                &request,
                server::Client::new,
                &mut notices,
                progress,
            )
            .map_err(ToolError::coded)?;
            let command::ImportOutcome::SourceControl {
                report: imported, ..
            } = outcome
            else {
                unreachable!()
            };
            let mut result = json!({ "ok": true, "dry_run": dry_run, "entities": imported.total, "differ": differs(&imported.differ) });
            if let Some(after) = &imported.still_differ {
                result["still_differ"] = json!(differs(after));
            }
            add_notices(&mut result, &notices);
            Ok(result)
        }
    }
}

/// An export from the server, to a file inside the solution or into a repository.
/// The solution's configured bundle: whether it is current, or with dry_run false rebuild it.
pub(crate) fn bundle_tool(
    solution: &Solution,
    arguments: tool::BundleRequest,
) -> Result<Value, ToolError> {
    let request = commands::bundle::BundleRequest {
        backend_only: arguments.backend_only,
        handoff: arguments.handoff.as_ref().cloned(),
        changed_since: arguments.changed_since.as_ref().cloned(),
        exclude: arguments.exclude.items().to_vec(),
        out: arguments
            .out
            .as_ref()
            .map(|out| bundle_out(solution, out, arguments.dry_run))
            .transpose()?,
        force: arguments.overwrite,
        profile: arguments.profile.as_ref().cloned(),
        mode: if arguments.dry_run {
            Mode::Plan
        } else {
            Mode::Apply
        },
        lock_label: "mcp bundle",
    };
    let mut notices = commands::Notices::default();
    let outcome = commands::bundle::execute(solution, &request, &mut notices).map_err(|error| {
        match error {
            // Core names the CLI flag. An MCP caller needs the argument.
            commands::bundle::BundleCommandError::Exists(path) => ToolError::with(
                ErrorCode::AlreadyExists,
                format!(
                    "{} exists; pass overwrite: true to replace it",
                    relative(solution, &path)
                ),
            ),
            other => ToolError::coded(other),
        }
    })?;
    Ok(bundle_json(solution, &outcome, &notices))
}

/// The `out` target of a bundle call, given relative to the solution.
///
/// A dry run reads the target. An existing target must resolve inside the solution to a regular
/// file, so a link to a FIFO or device is refused. A write keeps parent containment only: core
/// decides whether an existing file is replaced.
fn bundle_out(
    solution: &Solution,
    relative: &str,
    dry_run: bool,
) -> Result<std::path::PathBuf, ToolError> {
    let target = out_path(solution, relative, true)?;
    if dry_run && target.exists() {
        let real = in_path(solution, relative)?;
        if !real.is_file() {
            return Err(ToolError::invalid(format!(
                "{relative} is not a regular file"
            )));
        }
    }
    Ok(target)
}

/// A bundle build or check as `--json` and MCP report it.
pub fn bundle_json(
    solution: &Solution,
    outcome: &commands::bundle::BundleOutcome,
    notices: &commands::Notices,
) -> Value {
    let (state, target, built) = match outcome {
        commands::bundle::BundleOutcome::Current { target, bundle, .. } => {
            ("current", target, Some(bundle))
        }
        commands::bundle::BundleOutcome::OutOfDate { target, .. } => ("out_of_date", target, None),
        commands::bundle::BundleOutcome::Missing { target, .. } => ("missing", target, None),
        commands::bundle::BundleOutcome::Written { target, bundle, .. } => {
            ("written", target, Some(bundle))
        }
    };
    let mut result = json!({
        "ok": matches!(state, "current" | "written"),
        "state": state,
        "bundle": relative(solution, target),
    });
    if let Some(bundle) = built {
        result["entities"] = json!(bundle.entities.len());
        result["files"] = json!(bundle.files);
    }
    if matches!(state, "out_of_date" | "missing") {
        result["next"] = json!("rebuild it with dry_run: false");
    }
    let notes = outcome.notes().to_vec();
    if !notes.is_empty() {
        result["notes"] = json!(notes);
    }
    for (key, values) in crate::core::bundle::notes_by_kind(outcome.notes()) {
        if !values.is_empty() {
            result[key] = json!(values);
        }
    }
    add_notices(&mut result, notices);
    result
}

/// The server's entity search, as Composer's Spotlight box does it. Read-only.
pub(crate) fn search_tool(
    solution: &Solution,
    arguments: tool::SearchRequest,
) -> Result<Value, ToolError> {
    use crate::core::search;
    let types = arguments.types.as_ref().cloned().unwrap_or_default();
    let modified_since = arguments
        .modified_since
        .as_deref()
        .map(|text| search::parse_since(text, jiff::Timestamp::now()))
        .transpose()
        .map_err(ToolError::coded)?;
    let query = search::Query {
        text: arguments.text.as_deref(),
        types: &types,
        project: arguments.project.as_deref(),
        modified_since,
        sort: arguments.sort.as_ref().map(|sort| match sort {
            tool::SearchSort::Name => search::Sort::Name,
            tool::SearchSort::Modified => search::Sort::Modified,
        }),
        limit: usize::try_from(arguments.limit).unwrap_or(usize::MAX),
    };
    let client = client(solution, &arguments.profile)?;
    let outcome = search::search(&client, &query).map_err(ToolError::coded)?;
    let mut result = json!({
        "ok": true,
        "count": outcome.entities.len(),
        "more": outcome.more,
        "entities": outcome.entities,
    });
    if let Some(expression) = &outcome.expression {
        result["expression"] = json!(expression);
    }
    if outcome.more {
        result["note"] = json!(if query.modified_since.is_some() {
            "more entities changed since then: raise limit, or narrow with a later modified_since, types or project; the limit keeps the newest"
        } else {
            "more entities match: raise limit, or narrow with types or project"
        });
    }
    if let Some(note) = &outcome.note {
        result["note"] = json!(note);
    }
    Ok(result)
}

/// Where the repository's copy of one entity and the server's differ. Read-only.
pub(crate) fn entity_diff_tool(
    solution: &Solution,
    arguments: tool::EntityDiffRequest,
) -> Result<Value, ToolError> {
    let entity = nonempty(&arguments.entity, "entity")?;
    let client = client(solution, &arguments.profile)?;
    let outcome = crate::core::entity::diff::diff(&client, solution, entity, &arguments.profile)
        .map_err(ToolError::coded)?;
    Ok(json!({
        "ok": true,
        "entity": outcome.entity,
        "identical": outcome.identical,
        "differences": outcome.differences,
        "server_owned": outcome.server_owned,
    }))
}

/// One entity's XML as the server has it. Read-only.
pub(crate) fn entity_get_tool(
    solution: &Solution,
    arguments: tool::EntityGetRequest,
) -> Result<Value, ToolError> {
    use crate::core::entity::get;
    let entity = nonempty(&arguments.entity, "entity")?;
    let key = get::target(solution, entity).map_err(ToolError::coded)?;
    let client = client(solution, &arguments.profile)?;
    let view = if arguments.rest {
        get::View::Rest
    } else {
        get::View::Export
    };
    let bytes = get::fetch(&client, &key, view).map_err(ToolError::coded)?;
    let text = String::from_utf8_lossy(&bytes);
    let max = usize::try_from(arguments.max_chars).unwrap_or(usize::MAX);
    let total = text.chars().count();
    let mut result = json!({
        "ok": true,
        "entity": key.to_string(),
        "bytes": bytes.len(),
    });
    if total > max {
        result["xml"] = json!(text.chars().take(max).collect::<String>());
        result["truncated"] = json!(true);
        result["note"] = json!(format!(
            "cut at {max} of {total} characters; export with action entity writes it whole to a file"
        ));
    } else {
        result["xml"] = json!(text);
    }
    Ok(result)
}

pub(crate) fn export_tool(
    solution: &Solution,
    arguments: tool::ExportRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    use crate::core::commands::export::{self as command, ExportAction, ExportRequest};
    let action = arguments.action;
    let profile = arguments.profile.clone();
    if action == tool::ExportAction::SourceControl {
        let filters = export::Filters {
            project: arguments.project.as_ref().cloned(),
            collection: arguments.collection.as_ref().cloned(),
            tags: arguments.tags.as_ref().cloned(),
            include_dependents: arguments.with_dependents,
        };
        let dry_run = arguments.dry_run;
        let request = ExportRequest {
            action: ExportAction::SourceControl {
                repository: required_text(&arguments.repository, "repository")?.to_string(),
                path: required_text(&arguments.path, "path")?.to_string(),
                filters,
                zip: arguments.zip.as_ref().cloned(),
                mode: if dry_run {
                    commands::Mode::Plan
                } else {
                    commands::Mode::Apply
                },
            },
            profile,
        };
        let mut notices = commands::Notices::default();
        let outcome = command::execute(
            solution,
            &request,
            server::Client::new,
            &mut notices,
            progress,
        )
        .map_err(ToolError::coded)?;
        let command::ExportOutcome::SourceControl {
            plan,
            download: link,
            ..
        } = outcome
        else {
            unreachable!()
        };
        let mut result =
            json!({ "ok": true, "dry_run": dry_run, "change": plan, "download": link });
        add_notices(&mut result, &notices);
        return Ok(result);
    }
    let what = match action {
        tool::ExportAction::Entity => {
            export::What::entity(required_text(&arguments.entity, "entity")?)
                .map_err(ToolError::coded)?
        }
        tool::ExportAction::Collection => export::What::Collection {
            collection: required_text(&arguments.collection, "collection")?.to_string(),
            project: arguments.project.as_ref().cloned(),
        },
        tool::ExportAction::Project => export::What::Project {
            project: required_text(&arguments.project, "project")?.to_string(),
        },
        tool::ExportAction::SourceControl => unreachable!("a source-control export returned above"),
    };
    let relative = required_text(&arguments.out, "out")?;
    let out = out_path(solution, relative, arguments.overwrite)?;
    let request = ExportRequest {
        action: ExportAction::Xml {
            what,
            out,
            force: arguments.overwrite,
        },
        profile,
    };
    let mut notices = commands::Notices::default();
    let outcome = command::execute(
        solution,
        &request,
        server::Client::new,
        &mut notices,
        progress,
    )
    .map_err(ToolError::coded)?;
    let command::ExportOutcome::Xml { exported, .. } = outcome else {
        unreachable!()
    };
    let mut result = json!({
        "ok": true,
        "out": relative,
        "bytes": exported.xml.len(),
        "entities": exported.counts.iter().map(|(c, n)| json!({ "collection": c, "count": n })).collect::<Vec<_>>(),
    });
    add_notices(&mut result, &notices);
    Ok(result)
}

/// The repository packaged for release, offline, into a file inside the solution.
pub(crate) fn package_tool(
    solution: &Solution,
    arguments: tool::PackageRequest,
) -> Result<Value, ToolError> {
    use crate::core::commands::package::{self, PackageAction, PackageDetail, PackageRequest};
    let relative = nonempty(&arguments.out, "out")?;
    let out = out_path(solution, relative, arguments.overwrite)?;
    let action = match arguments.action {
        tool::PackageAction::Bundle => PackageAction::Bundle {
            part: match arguments.part {
                tool::PackagePart::All => crate::core::package::Part::All,
                tool::PackagePart::Backend => crate::core::package::Part::Backend,
                tool::PackagePart::Frontend => crate::core::package::Part::Frontend,
            },
        },
        tool::PackageAction::SourceControl => PackageAction::SourceControl,
        tool::PackageAction::Extension => PackageAction::Extension {
            editable: arguments.editable,
        },
    };
    let outcome = package::execute(
        solution,
        &PackageRequest {
            action,
            project: arguments.project.as_ref().cloned(),
            out,
            force: arguments.overwrite,
        },
    )
    .map_err(ToolError::coded)?;
    let detail = match outcome.detail {
        PackageDetail::Bundle { entities, files } => {
            json!({ "entities": entities, "files": files })
        }
        PackageDetail::SourceControl { entities } => json!({ "entities": entities }),
        PackageDetail::ProjectExtension {
            editable,
            version,
            entities,
        } => json!({ "editable": editable, "version": version, "entities": entities }),
        PackageDetail::SolutionExtension {
            editable,
            version,
            projects,
        } => {
            let projects: Vec<Value> = projects
                .iter()
                .map(|(project, entities)| json!({ "project": project, "entities": entities }))
                .collect();
            json!({ "editable": editable, "version": version, "projects": projects })
        }
    };
    Ok(json!({ "ok": true, "out": relative, "bytes": outcome.bytes, "detail": detail }))
}

/// A Java extension project's metadata against its source, offline.
pub(crate) fn ext_check_tool(
    root: &std::path::Path,
    arguments: tool::ExtCheckRequest,
) -> Result<Value, ToolError> {
    let folder = match arguments.root.as_ref() {
        Some(given) if !given.trim().is_empty() => root.join(given),
        _ => root.to_path_buf(),
    };
    let report = crate::core::ext_check::check(&folder);
    let mut value = serde_json::to_value(&report).expect("a report serialises");
    value["ok"] = json!(true);
    value["passed"] = json!(report.findings.is_empty());
    value["summary"] = json!(format!(
        "{} finding(s); {} class(es) read",
        report.findings.len(),
        report.classes
    ));
    Ok(value)
}

pub(crate) fn ext_new_tool(
    root: &std::path::Path,
    arguments: tool::ExtNewRequest,
) -> Result<Value, ToolError> {
    // Written inside the solution only: an agent's writes stay where its tools are pointed.
    let folder = match arguments.folder.as_ref() {
        Some(given) if !given.trim().is_empty() => super::out_path_in(root, given, true)?,
        _ => super::out_path_in(root, &arguments.name, true)?,
    };
    if arguments.widget && (arguments.package.is_some() || arguments.sdk.is_some()) {
        return Err(ToolError::invalid(
            "a widget project has no Java package or SDK: leave out package and sdk",
        ));
    }
    let sdk = arguments
        .sdk
        .as_ref()
        .map(|sdk| root.join(sdk))
        .or_else(|| std::env::var_os("TWACO_SDK").map(std::path::PathBuf::from));
    let options = crate::core::ext_new::NewOptions {
        name: &arguments.name,
        package: arguments.package.as_deref(),
        vendor: arguments.vendor.as_deref(),
        version: arguments.package_version.as_deref(),
        min_thingworx: arguments.min_thingworx.as_deref(),
        description: arguments.description.as_deref(),
        sdk: if arguments.widget {
            None
        } else {
            sdk.as_deref()
        },
    };
    let plan = || {
        if arguments.widget {
            crate::core::ext_widget::new_widget(&folder, &options)
        } else {
            crate::core::ext_new::new_extension(&folder, &options)
        }
    };
    scaffold_result(&folder, &plan, arguments.dry_run)
}

pub(crate) fn ext_add_tool(
    root: &std::path::Path,
    arguments: tool::ExtAddRequest,
) -> Result<Value, ToolError> {
    use crate::core::ext_new::Kind;
    let folder = match arguments.root.as_ref() {
        Some(given) if !given.trim().is_empty() => super::in_path_in(root, given)?,
        _ => root.to_path_buf(),
    };
    let kind = match arguments.kind {
        tool::ExtAddKind::ThingTemplate => Kind::ThingTemplate,
        tool::ExtAddKind::ThingShape => Kind::ThingShape,
        tool::ExtAddKind::Resource => Kind::Resource,
        tool::ExtAddKind::Widget => Kind::Widget,
        tool::ExtAddKind::Jar => Kind::Jar,
    };
    // A jar is read from inside the solution, as every other path here.
    let name = if kind == Kind::Jar {
        super::in_path_in(root, &arguments.name)?
            .to_string_lossy()
            .into_owned()
    } else {
        arguments.name.clone()
    };
    let plan = || {
        crate::core::ext_new::add(
            &folder,
            &crate::core::ext_new::AddOptions {
                kind,
                name: &name,
                package: arguments.package.as_deref(),
                base: arguments.base.as_deref(),
                description: arguments.description.as_deref(),
            },
        )
    };
    scaffold_result(&folder, &plan, arguments.dry_run)
}

fn scaffold_result(
    root: &std::path::Path,
    plan: crate::core::commands::ext::Planner<'_>,
    dry_run: bool,
) -> Result<Value, ToolError> {
    use crate::core::commands::ext as command;
    let outcome = command::scaffold(
        command::ScaffoldRequest {
            root: root.to_path_buf(),
            plan,
            apply: !dry_run,
        },
        &crate::core::ext_build::gradle_wrapper,
    )
    .map_err(ToolError::coded)?;
    let plan = &outcome.plan;
    let mut value = serde_json::to_value(plan).expect("a plan serialises");
    value["ok"] = json!(true);
    value["dry_run"] = json!(dry_run);
    value["applied"] = json!(outcome.applied);
    value["root"] = json!(plan.root.display().to_string());
    match &outcome.wrapper {
        Some(Ok(command)) => value["wrapper"] = json!(command),
        Some(Err(error)) => value["wrapper_error"] = json!(error),
        None => {}
    }
    if let Some(check) = &outcome.check {
        value["check"] = serde_json::to_value(check).expect("a report serialises");
    }
    Ok(value)
}

/// Build an extension project's package zip and read back what it holds.
pub(crate) fn ext_build_tool(
    root: &std::path::Path,
    arguments: tool::ExtBuildRequest,
) -> Result<Value, ToolError> {
    let (folder, shown) = match arguments.root.as_ref() {
        Some(given) if !given.trim().is_empty() => (super::in_path_in(root, given)?, given.clone()),
        _ => (root.to_path_buf(), ".".to_string()),
    };
    use crate::core::commands::ext as command;
    // Everything here is local: a build tool that failed, or a zip that is not a package.
    let built = command::build(&command::BuildRequest {
        root: folder,
        shown,
    })
    .map_err(|error| match error {
        command::BuildError::Check(check) => ToolError::invalid(format!(
            "ext check finds {} problem(s); fix them first:\n{}",
            check.findings.len(),
            crate::core::ext_check::render(&check).trim_end()
        )),
        error => ToolError::coded(error),
    })?;
    let mut value = serde_json::to_value(&built).expect("a build serialises");
    value["ok"] = json!(true);
    value["passed"] = json!(built.problems.is_empty());
    Ok(value)
}

/// The server's subsystem settings, read-only, secrets hidden.
pub(crate) fn extensions_tool(
    solution: &Solution,
    arguments: tool::ExtensionsRequest,
) -> Result<Value, ToolError> {
    use crate::core::commands::extensions::{self as command, ExtensionAction, ExtensionRequest};
    let package_json = |p: &extensions::Package| json!({ "name": p.name, "version": p.version, "vendor": p.vendor, "description": p.description, "minimumThingWorxVersion": p.minimum_thingworx });
    match arguments.action {
        tool::ExtensionsAction::List => {
            let request = ExtensionRequest {
                action: ExtensionAction::List,
                profile: arguments.profile.clone(),
            };
            let mut notices = commands::Notices::default();
            let outcome = command::execute(
                solution,
                &request,
                server::Client::new,
                &mut notices,
                &core_progress::NONE,
            )
            .map_err(ToolError::coded)?;
            let command::ExtensionOutcome::Listed { packages, .. } = outcome else {
                unreachable!()
            };
            let mut result = json!({ "ok": true, "packages": packages.iter().map(package_json).collect::<Vec<_>>() });
            add_notices(&mut result, &notices);
            Ok(result)
        }
        tool::ExtensionsAction::Show => {
            let request = ExtensionRequest {
                action: ExtensionAction::Show {
                    name: required_text(&arguments.package, "package")?.to_string(),
                },
                profile: arguments.profile.clone(),
            };
            let mut notices = commands::Notices::default();
            let outcome = command::execute(
                solution,
                &request,
                server::Client::new,
                &mut notices,
                &core_progress::NONE,
            )
            .map_err(ToolError::coded)?;
            let command::ExtensionOutcome::Shown { shown, .. } = outcome else {
                unreachable!()
            };
            let mut result = json!({ "ok": true, "package": package_json(&shown.package), "extensions": shown.extensions, "in_use": shown.in_use });
            add_notices(&mut result, &notices);
            Ok(result)
        }
    }
}

/// Import or remove an extension package, a plan unless dry_run is false.
pub(crate) fn ext_deploy_tool(
    solution: &Solution,
    arguments: tool::ExtDeployRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    use crate::core::ext_deploy::{self, Bump, DeployRequest};
    let request = DeployRequest {
        target: arguments.extension.as_ref().cloned(),
        profile: arguments.profile.clone(),
        build: arguments.build,
        bump: arguments.bump.as_ref().map(|bump| match bump {
            tool::ExtBump::Patch => Bump::Patch,
            tool::ExtBump::Minor => Bump::Minor,
            tool::ExtBump::Major => Bump::Major,
        }),
        apply: !arguments.dry_run,
    };
    let deployed = ext_deploy::deploy(solution, &request, server::Client::new, progress)
        .map_err(ToolError::invalid)?;
    let mut value = serde_json::to_value(&deployed).expect("a deploy report serialises");
    value["ok"] = json!(deployed.missing.is_empty());
    value["dry_run"] = json!(arguments.dry_run);
    Ok(value)
}

pub(crate) fn extension_write_tool(
    solution: &Solution,
    arguments: tool::ExtensionWriteRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    use crate::core::commands::extensions::{self as command, ExtensionAction, ExtensionRequest};
    let dry_run = arguments.dry_run;
    let mode = if dry_run {
        commands::Mode::Plan
    } else {
        commands::Mode::Apply
    };
    let profile = arguments.profile.clone();
    match arguments.action {
        tool::ExtensionWriteAction::Import => {
            let relative = required_text(&arguments.zip, "zip")?;
            // A zip of the solution, never one outside it.
            let real = std::fs::canonicalize(solution.root.join(relative))
                .map_err(|e| ToolError::with(ErrorCode::IoError, format!("{relative}: {e}")))?;
            let root = std::fs::canonicalize(&solution.root).map_err(ToolError::io)?;
            if !real.starts_with(&root) {
                return Err(ToolError::invalid(format!(
                    "{relative} is outside the solution"
                )));
            }
            let zip = std::fs::read(&real)
                .map_err(|e| ToolError::with(ErrorCode::IoError, format!("{relative}: {e}")))?;
            let file_name = real
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "package.zip".into());
            let request = ExtensionRequest {
                action: ExtensionAction::Import {
                    file_name,
                    zip,
                    mode,
                },
                profile,
            };
            let mut notices = commands::Notices::default();
            let outcome = command::execute(
                solution,
                &request,
                server::Client::new,
                &mut notices,
                progress,
            )
            .map_err(ToolError::coded)?;
            let imported = match outcome {
                command::ExtensionOutcome::Imported { imported, .. } => imported,
                command::ExtensionOutcome::Bundle { entries, .. } => {
                    let ok = !entries.iter().any(|entry| entry.failed());
                    let mut result = json!({
                        "ok": ok,
                        "dry_run": dry_run,
                        "applied": !dry_run,
                        "change": format!("a bundle of {} extension package(s)", entries.len()),
                        "packages": entries.iter().map(|entry| json!({
                            "package": entry.name,
                            "version": entry.version,
                            "file": entry.file,
                            "result": entry.line(),
                        })).collect::<Vec<_>>(),
                        "note": if ok && entries.iter().any(|entry| entry.waits_for_restart()) { "a bundle: some packages wait on a restart; restart ThingWorx, then run the same import again" } else if ok { "a bundle: packages imported in dependency order; those already installed at the same or a newer version were skipped" } else { "a package failed and the rest were not sent; run it again after fixing it, which skips what is installed" },
                    });
                    add_notices(&mut result, &notices);
                    return Ok(result);
                }
                _ => unreachable!(),
            };
            let mut result = json!({
                "ok": true,
                "dry_run": dry_run,
                "change": imported.plan,
                "applied": imported.applied,
                "retried": imported.retried,
                "note": if imported.queued { "queued: the server installs it at its next restart" } else if imported.applied { "installed; the package list shows it" } else { "the server validated it and installed nothing; pass dry_run: false" },
            });
            add_notices(&mut result, &notices);
            Ok(result)
        }
        tool::ExtensionWriteAction::Remove => {
            let request = ExtensionRequest {
                action: ExtensionAction::Remove {
                    name: required_text(&arguments.package, "package")?.to_string(),
                    mode,
                },
                profile,
            };
            let mut notices = commands::Notices::default();
            let outcome = command::execute(
                solution,
                &request,
                server::Client::new,
                &mut notices,
                progress,
            )
            .map_err(ToolError::coded)?;
            let command::ExtensionOutcome::Removed { plan, .. } = outcome else {
                unreachable!()
            };
            let mut result =
                json!({ "ok": true, "dry_run": dry_run, "change": plan, "applied": !dry_run });
            add_notices(&mut result, &notices);
            Ok(result)
        }
    }
}

/// One change to a file repository, a plan unless dry_run is false.
pub(crate) fn repo_write_tool(
    solution: &Solution,
    arguments: tool::RepoWriteRequest,
    progress: &dyn Progress,
) -> Result<Value, ToolError> {
    let repository = nonempty(&arguments.repository, "repository")?;
    let dry_run = arguments.dry_run;
    if let Some(way) = match arguments.action {
        tool::RepoWriteAction::Push => Some(repo::Direction::Push),
        tool::RepoWriteAction::Pull => Some(repo::Direction::Pull),
        _ => None,
    } {
        use crate::core::commands::repo::{self as command, RepoAction, RepoRequest};
        let request = RepoRequest {
            action: RepoAction::Sync {
                repository: repository.to_string(),
                direction: way,
                overwrite: arguments.overwrite,
                mode: if dry_run {
                    commands::Mode::Plan
                } else {
                    commands::Mode::Apply
                },
            },
            profile: arguments.profile.clone(),
        };
        let mut notices = commands::Notices::default();
        let outcome = command::execute_with_progress(
            solution,
            &request,
            server::Client::new,
            &mut notices,
            progress,
        )
        .map_err(ToolError::coded)?;
        let command::RepoOutcome::Synced { local, synced, .. } = outcome else {
            unreachable!()
        };
        let mut result = json!({
            "ok": true,
            "repository": repository,
            "local": local.display().to_string(),
            "dry_run": dry_run,
            "copied": synced.copied,
            "same": synced.same,
            "left_alone": synced.left,
        });
        if dry_run && !synced.copied.is_empty() {
            result["note"] = json!("nothing was copied; pass dry_run: false");
        }
        add_notices(&mut result, &notices);
        return Ok(result);
    }
    let path =
        repo::remote_path(required_text(&arguments.path, "path")?).map_err(ToolError::coded)?;
    let overwrite = arguments.overwrite;
    let change = match arguments.action {
        tool::RepoWriteAction::Put => {
            let bytes = match (arguments.text.as_deref(), arguments.local.as_deref()) {
                (Some(_), Some(_)) => {
                    return Err(ToolError::invalid("give text or local, not both"))
                }
                (Some(content), None) => content.as_bytes().to_vec(),
                (None, Some(local)) => {
                    // A file of the solution, never one outside it.
                    let candidate = solution.root.join(local);
                    let real = std::fs::canonicalize(&candidate).map_err(|e| {
                        ToolError::with(ErrorCode::IoError, format!("{local}: {e}"))
                    })?;
                    let root = std::fs::canonicalize(&solution.root).map_err(ToolError::io)?;
                    if !real.starts_with(&root) {
                        return Err(ToolError::invalid(format!(
                            "{local} is outside the solution"
                        )));
                    }
                    std::fs::read(&real)
                        .map_err(|e| ToolError::with(ErrorCode::IoError, format!("{local}: {e}")))?
                }
                (None, None) => return Err(ToolError::invalid("put needs text or local")),
            };
            repo::Change::Put {
                path,
                bytes,
                overwrite,
            }
        }
        tool::RepoWriteAction::Mkdir => repo::Change::Mkdir { path },
        tool::RepoWriteAction::Rm if path == "/" => {
            return Err(ToolError::invalid("the repository root cannot be deleted"))
        }
        tool::RepoWriteAction::Rm => repo::Change::Remove {
            path,
            recursive: arguments.recursive,
        },
        tool::RepoWriteAction::Mv => {
            let to =
                repo::remote_path(required_text(&arguments.to, "to")?).map_err(ToolError::coded)?;
            repo::Change::Move {
                from: path,
                to,
                overwrite,
            }
        }
        tool::RepoWriteAction::Push | tool::RepoWriteAction::Pull => {
            unreachable!("a push or pull returned above")
        }
    };
    use crate::core::commands::repo::{self as command, RepoAction, RepoRequest};
    let request = RepoRequest {
        action: RepoAction::Change {
            repository: repository.to_string(),
            change,
            mode: if dry_run {
                commands::Mode::Plan
            } else {
                commands::Mode::Apply
            },
        },
        profile: arguments.profile.clone(),
    };
    let mut notices = commands::Notices::default();
    let outcome = command::execute_with_progress(
        solution,
        &request,
        server::Client::new,
        &mut notices,
        progress,
    )
    .map_err(ToolError::coded)?;
    let command::RepoOutcome::Changed { planned, .. } = outcome else {
        unreachable!()
    };
    let mut result = json!({
        "ok": true,
        "repository": repository,
        "change": planned.plan,
        "dry_run": dry_run,
        "applied": planned.applied,
    });
    if planned.nothing {
        result["note"] = json!("nothing to do");
    } else if !planned.applied {
        result["note"] = json!("nothing was sent; pass dry_run: false");
    }
    if let Some(local) = &planned.local {
        result["local_copy"] = json!(local);
    }
    add_notices(&mut result, &notices);
    Ok(result)
}

/// `Collection/Name`, as the live tools take an entity.
fn live_address(text: &str) -> Result<(String, String), ToolError> {
    match text.split_once('/') {
        Some((collection, name)) if !collection.is_empty() && !name.is_empty() => {
            Ok((collection.to_string(), name.to_string()))
        }
        _ => Err(ToolError::invalid(format!(
            "{text:?}: name the entity as Collection/Name, such as Things/Acme.Pump"
        ))),
    }
}

fn live_failure(why: String) -> ToolError {
    ToolError::with(crate::core::codes::ErrorCode::ServerError, why)
}

/// How many Things implement a template or shape on the server. Read-only.
pub(crate) fn model_resolve_tool(
    solution: &Solution,
    arguments: tool::ModelResolveRequest,
) -> Result<Value, ToolError> {
    let (collection, name) = live_address(&arguments.entity)?;
    if !matches!(collection.as_str(), "ThingTemplates" | "ThingShapes") {
        return Err(ToolError::invalid(
            "model_resolve counts the Things of ThingTemplates/<name> or ThingShapes/<name>",
        ));
    }
    let client = client(solution, &arguments.profile)?;
    let limit = usize::try_from(arguments.limit).unwrap_or(usize::MAX);
    let found = crate::core::model_query::resolve(&client, &collection, &name, limit)
        .map_err(live_failure)?;
    Ok(serde_json::to_value(found).expect("JSON values serialise"))
}

/// An entity's members on the server, each with its source. Read-only.
pub(crate) fn entity_inspect_tool(
    solution: &Solution,
    arguments: tool::EntityInspectRequest,
) -> Result<Value, ToolError> {
    let (collection, name) = live_address(&arguments.entity)?;
    let client = client(solution, &arguments.profile)?;
    let found = crate::core::model_query::inspect(
        &client,
        &collection,
        &name,
        arguments.member.as_deref(),
        arguments.values,
    )
    .map_err(live_failure)?;
    Ok(serde_json::to_value(found).expect("JSON values serialise"))
}

/// Whether a user may invoke a service, and why. Read-only: the service is never invoked.
pub(crate) fn access_explain_tool(
    solution: &Solution,
    arguments: tool::AccessExplainRequest,
) -> Result<Value, ToolError> {
    let (collection, name) = live_address(&arguments.entity)?;
    let client = client(solution, &arguments.profile)?;
    let found = crate::core::access::explain(
        &client,
        &arguments.user,
        &collection,
        &name,
        &arguments.service,
    )
    .map_err(live_failure)?;
    Ok(serde_json::to_value(found).expect("JSON values serialise"))
}
