use super::super::entity::key::{EntityKey, ServiceTarget};
use super::super::normalise;
use super::super::parallel;
use super::super::profile::Profile;
use super::super::progress::{self, Progress};
use super::super::push::Decision;
use super::super::server::ServerError;
use super::calls::{redact_placeholder_values, resolve_call};
use super::{
    decide_all_with_progress, BaselineStore, DeployError, DeployStep, Entity, NotKept,
    ParseFailure, PlannedCall, ProjectBundle, Remote, Report, Script, ServiceCall,
};
use std::collections::BTreeMap;
use std::time::Duration;

/// [`run_with_progress`] without a progress reporter.
#[cfg(test)]
pub(crate) fn run(
    remote: &dyn Remote,
    baselines: &dyn BaselineStore,
    profile: &Profile,
    projects: &[ProjectBundle],
    apply: bool,
    force: bool,
    only: bool,
) -> Result<Report, DeployError> {
    run_with_progress(
        remote,
        baselines,
        profile,
        projects,
        RunOptions {
            apply,
            force,
            only,
            redeploy_blocks: false,
        },
        &progress::NONE,
    )
}

/// Mark a building block's deploy call skipped when its step does not run, so the planned calls
/// agree with the block's step.
fn skip_block_call(report: &mut Report, project: &str, skipped: bool) {
    if let Some(call) = report
        .calls
        .iter_mut()
        .find(|call| call.project == project && !call.post_import)
    {
        call.skipped = skipped;
    }
}

/// What a deploy run does: send changes, override conflicts, skip post-import services, run a
/// configured building block's deploy step again.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RunOptions {
    pub(crate) apply: bool,
    pub(crate) force: bool,
    pub(crate) only: bool,
    pub(crate) redeploy_blocks: bool,
}

/// Plan or apply all project bundles. Projects must already be in dependency order.
///
/// It reports progress. Messages hold project and entity names only.
pub(crate) fn run_with_progress(
    remote: &dyn Remote,
    baselines: &dyn BaselineStore,
    profile: &Profile,
    projects: &[ProjectBundle],
    options: RunOptions,
    progress: &dyn Progress,
) -> Result<Report, DeployError> {
    let RunOptions {
        apply,
        force,
        only,
        redeploy_blocks,
    } = options;
    let mut report = Report {
        projects: projects
            .iter()
            .map(|project| project.project.clone())
            .collect(),
        ..Report::default()
    };

    // Resolve every placeholder before the first server operation (including live parse). The
    // resolved copies are deliberately kept out of Report and every error type, so a plan and
    // diagnostics can show `${profile:key}` but can never print the substituted secret.
    let mut resolved_calls: BTreeMap<String, (Option<ServiceCall>, Vec<ServiceCall>)> =
        BTreeMap::new();
    for project in projects {
        let deploy = project
            .deploy
            .as_ref()
            .map(|call| resolve_call(call, profile, &project.project))
            .transpose()?;
        let post_import = project
            .post_import
            .iter()
            .map(|call| resolve_call(call, profile, &project.project))
            .collect::<Result<Vec<_>, _>>()?;
        resolved_calls.insert(project.project.clone(), (deploy, post_import));
        if let Some(call) = &project.deploy {
            report.calls.push(PlannedCall {
                project: project.project.clone(),
                call: call.clone(),
                post_import: false,
                skipped: false,
            });
        }
        report
            .calls
            .extend(project.post_import.iter().cloned().map(|call| PlannedCall {
                project: project.project.clone(),
                call,
                post_import: true,
                skipped: only,
            }));
    }

    let scripts: Vec<&Script> = projects
        .iter()
        .flat_map(|project| &project.scripts)
        .collect();
    let checks = {
        let _phase = progress::phase(progress, "checking scripts", Some(scripts.len() as u64));
        parallel::map_progress(&scripts, progress, |script| {
            let script = *script;
            progress.message(&script.entity);
            remote
                .check_script(&script.source)
                .map(|checked| (script, checked))
                .map_err(|source| DeployError::ParseUnavailable {
                    entity: script.entity.clone(),
                    service: script.service.clone(),
                    source,
                })
        })
    };
    let mut parse_failures = Vec::new();
    for result in checks {
        let (script, checked) = result?;
        report.scripts_checked += 1;
        if !checked.status {
            parse_failures.push(ParseFailure {
                entity: script.entity.clone(),
                service: script.service.clone(),
                line: checked.line_number,
                column: checked.column_number,
                message: checked.message,
            });
        }
    }
    if !parse_failures.is_empty() {
        return Err(DeployError::ParseFailed(parse_failures));
    }

    tracing::info!(scripts = report.scripts_checked, "deploy: scripts checked");
    let mut baseline = baselines.load().map_err(DeployError::Baseline)?;
    report.plans = {
        let entity_count = projects.iter().map(|p| p.entities.len() as u64).sum();
        let _phase = progress::phase(progress, "comparing entities", Some(entity_count));
        decide_all_with_progress(remote, &baseline, projects, progress)?
    };

    let conflicts = report
        .plans
        .iter()
        .filter(|plan| matches!(plan.decision, Decision::Refuse(_)))
        .count();
    tracing::info!(
        entities = report.plans.len(),
        conflicts,
        apply,
        force,
        "deploy: planned"
    );
    if conflicts > 0 && !force {
        return Err(DeployError::Conflicts(report.plans));
    }
    for project in projects.iter().filter(|project| project.framework) {
        let Some(call) = &project.deploy else {
            continue;
        };
        let entry_point = call.target.trim_start_matches("Things/").to_string();
        let state =
            super::framework::state(remote, &entry_point).map_err(|error| DeployError::Server {
                collection: "Things".to_string(),
                name: entry_point.clone(),
                why: error.to_string(),
            })?;
        let runs = super::framework::runs(state.as_deref(), redeploy_blocks);
        skip_block_call(&mut report, &project.project, !runs);
        report.blocks.push(super::BlockStep {
            project: project.project.clone(),
            runs,
            entry_point,
            state,
            done: false,
        });
    }
    let interim = super::ai_order::plan(remote, projects)?;
    report.agents_narrowed = interim
        .iter()
        .map(|interim| interim.narrowing.clone())
        .collect();
    // Re-importing a bundle the server already holds is not free (the server rewrites what it
    // imports), so a project with nothing to push and no calls to run is only read back.
    if interim.is_empty() {
        report.unchanged = projects
            .iter()
            .filter(|project| {
                project.deploy.is_none()
                    && project.post_import.is_empty()
                    && report
                        .plans
                        .iter()
                        .filter(|plan| plan.project == project.project)
                        .all(|plan| plan.decision == Decision::AlreadyThere)
            })
            .map(|project| project.project.clone())
            .collect();
    }
    if !apply {
        return Ok(report);
    }

    // Fetch every owned value before the first import. Keep these copies in memory only.
    let mut outgoing = Vec::new();
    for project in projects {
        let entities = project
            .entities
            .iter()
            .filter(|entity| {
                !entity.server_owned.is_empty()
                    && !report.plans.iter().any(|plan| {
                        plan.collection == entity.collection
                            && plan.name == entity.name
                            && plan.server_owned.is_empty()
                    })
            })
            .map(|entity| {
                let key =
                    EntityKey::address(&entity.collection, &entity.name).map_err(|error| {
                        DeployError::Server {
                            collection: entity.collection.clone(),
                            name: entity.name.clone(),
                            why: error.to_string(),
                        }
                    })?;
                Ok(super::super::server_owned::DocumentEntity {
                    key,
                    parts: entity.server_owned.clone(),
                })
            })
            .collect::<Result<Vec<_>, DeployError>>()?;
        let (bytes, _) =
            super::super::server_owned::preserve_document(remote, &project.bytes, &entities)
                .map_err(|error| DeployError::Server {
                    collection: error.key.collection().to_string(),
                    name: error.key.name().to_string(),
                    why: if error.disappeared {
                        format!(
                            "GET Exporter returned an invalid response: {} disappeared before its server-owned parts could be preserved; retry deploy",
                            error.key
                        )
                    } else {
                        error.why
                    },
                })?;
        outgoing.push(bytes);
    }

    // A failed import stops the projects after it, but the ones before it are on the server by
    // then. They are still read back and recorded, so a partial deploy does not later look like
    // someone else's change to entities this deploy wrote.
    for warning in report.plans.iter().flat_map(|plan| &plan.warnings) {
        progress.warning(warning);
    }
    let mut narrowed = Vec::new();
    for interim in &interim {
        if let Err(source) = remote.import(&interim.file_name(), &interim.narrowed) {
            return Err(DeployError::Narrowing {
                agent: interim.narrowing.name.clone(),
                source,
                put_back: super::ai_order::put_back(remote, &narrowed),
            });
        }
        tracing::info!(agent = %interim.narrowing.name, "deploy: agent narrowed");
        narrowed.push(interim);
    }

    let mut import_failure = None;
    let import_phase = progress::phase(progress, "importing", Some(projects.len() as u64));
    for (project, bytes) in projects.iter().zip(&outgoing) {
        if report.unchanged.contains(&project.project) {
            progress.advance(1);
            continue;
        }
        progress.message(&project.project);
        let started = super::super::logs::now_ms();
        let imported = remote.import(&project.file_name, bytes);
        progress.advance(1);
        match imported {
            Ok(()) => {
                tracing::info!(project = %project.project, "deploy: project imported");
                report.imported.push(project.project.clone());
            }
            Err(source) => {
                tracing::info!(project = %project.project, "deploy: project import failed");
                // A narrowed agent whose bundle did not import goes back as it was, unless a
                // namespace it was narrowed for imported.
                // A second's slack for the server's clock.
                let mut leave_out = None;
                let mut steps_at = 0;
                let mut notes: Vec<String> = match remote.import_failures(started - 1_000) {
                    Ok(reasons) => reasons
                        .into_iter()
                        .map(|reason| format!("the server says: {reason}"))
                        .collect(),
                    Err(why) => vec![format!(
                        "the server log could not be read for the cause: {why}"
                    )],
                };
                if let ServerError::Http {
                    status: 406, body, ..
                }
                | ServerError::Rejected { body, .. } = &source
                {
                    let mut reasons = notes.clone();
                    reasons.push(body.clone());
                    leave_out = refused_entity_step(project, &reasons);
                    steps_at = notes.len();
                }
                notes.extend(super::ai_order::after_failed_import(
                    remote,
                    &narrowed,
                    &report.imported,
                    &mut baseline,
                ));
                import_failure = Some(DeployError::Import {
                    project: project.project.clone(),
                    source: Box::new(source),
                    imported: report.imported.clone(),
                    notes: notes.into(),
                    steps: leave_out.map(|step| (steps_at, step)).into_iter().collect(),
                    plans: report.plans.clone(),
                });
                break;
            }
        }
    }

    drop(import_phase);

    let imported_entities: Vec<&Entity> = projects
        .iter()
        .filter(|project| {
            report.imported.contains(&project.project)
                || report.unchanged.contains(&project.project)
        })
        .flat_map(|project| &project.entities)
        .collect();
    let read_back_phase = progress::phase(
        progress,
        "reading back",
        Some(imported_entities.len() as u64),
    );
    let read_backs = parallel::map_progress(&imported_entities, progress, |entity| {
        let entity = *entity;
        progress.message(&entity.name);
        let sent =
            normalise::hash_with_grants(&entity.bytes, &entity.server_owned, &entity.derived)
                .map_err(|error| DeployError::Working {
                    collection: entity.collection.clone(),
                    name: entity.name.clone(),
                    why: error.to_string(),
                })?;
        let fetched =
            EntityKey::address(&entity.collection, &entity.name).and_then(|key| remote.fetch(&key));
        let mut matches = false;
        let mut only_permissions = false;
        let mut added_dependencies = Vec::new();
        let mut differences = Vec::new();
        let (read_back, error) = match fetched {
            Ok(Some(bytes)) => {
                match normalise::hash_with_grants(&bytes, &entity.server_owned, &entity.derived) {
                    Ok(hash) => {
                        matches = normalise::read_back_matches(
                            &entity.bytes,
                            &bytes,
                            &entity.server_owned,
                            &entity.derived,
                        );
                        if !matches {
                            only_permissions =
                                normalise::differ_only_in_permissions(&entity.bytes, &bytes);
                            added_dependencies =
                                normalise::added_project_dependencies(&entity.bytes, &bytes);
                            differences = normalise::read_back_with_grants(
                                &entity.bytes,
                                &bytes,
                                &entity.server_owned,
                                &entity.derived,
                            );
                        }
                        (Some(hash), None)
                    }
                    Err(why) => (None, Some(why.to_string())),
                }
            }
            Ok(None) => (None, None),
            Err(why) => (None, Some(why.to_string())),
        };
        Ok((
            entity,
            sent,
            read_back,
            error,
            only_permissions,
            matches,
            added_dependencies,
            differences,
        ))
    });
    drop(read_back_phase);
    let mut first_read_back = BTreeMap::<(String, String), String>::new();
    for result in read_backs {
        let (
            entity,
            sent,
            read_back,
            error,
            only_permissions,
            matches,
            added_dependencies,
            differences,
        ) = result?;
        if matches {
            let read_back = read_back.expect("matching read-back is present");
            baseline.set(
                &entity.collection,
                &entity.name,
                sent.clone(),
                read_back.clone(),
            );
            first_read_back.insert((entity.collection.clone(), entity.name.clone()), read_back);
            report
                .kept
                .push((entity.collection.clone(), entity.name.clone()));
        } else {
            report.not_kept.push(NotKept {
                collection: entity.collection.clone(),
                name: entity.name.clone(),
                sent,
                read_back,
                error,
                only_permissions,
                added_dependencies,
                differences,
            });
        }
    }

    tracing::info!(
        kept = report.kept.len(),
        not_kept = report.not_kept.len(),
        "deploy: read back"
    );
    // Import and read-back failures stop before service calls. What did import is nevertheless
    // persisted below, preserving the partial-import rule with the same single baseline write.
    if let Some(failure) = import_failure {
        // The import's failure is the news; a baseline write failing after it is added to it,
        // never put in its place.
        if let Err(why) = baselines.write(&baseline) {
            return Err(DeployError::Unrecorded {
                failure: Box::new(failure),
                why,
                imported: report.imported.clone(),
            });
        }
        return Err(failure);
    }
    if !report.not_kept.is_empty() {
        baselines.write(&baseline).map_err(DeployError::Baseline)?;
        return Err(DeployError::NotKept(Box::new(report)));
    }

    let mut call_failure = None;
    let call_total = projects
        .iter()
        .map(|project| {
            let (deploy, post_import) = &resolved_calls[&project.project];
            deploy.iter().count() + if only { 0 } else { post_import.len() }
        })
        .sum::<usize>();
    let call_phase = progress::phase(progress, "calling services", Some(call_total as u64));
    'projects: for project in projects {
        let (deploy, post_import) = resolved_calls
            .get(&project.project)
            .expect("every project was resolved before server traffic");
        // A building block's deploy step is the framework's, not one call.
        let block_step = deploy.as_ref().filter(|_| project.framework);
        if let Some(call) = block_step {
            progress.message(&project.project);
            let entry_point = call.target.trim_start_matches("Things/");
            let config = call
                .parameters
                .get("deploymentConfig")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            let outcome = super::framework::run(remote, entry_point, &config, redeploy_blocks);
            tracing::info!(project = %project.project, ok = outcome.is_ok(), "deploy: block step");
            progress.advance(1);
            match outcome {
                Ok(ran) => {
                    skip_block_call(&mut report, &project.project, !ran);
                    if let Some(step) = report
                        .blocks
                        .iter_mut()
                        .find(|step| step.project == project.project)
                    {
                        step.runs = ran;
                        step.done = ran;
                    }
                }
                Err(why) => {
                    call_failure = Some(DeployError::Call {
                        project: project.project.clone(),
                        target: call.target.clone(),
                        service: call.service.clone(),
                        why: redact_placeholder_values(&why, profile, projects),
                        imported: report.imported.clone(),
                    });
                    break 'projects;
                }
            }
        }
        let calls = deploy
            .iter()
            .filter(|_| block_step.is_none())
            .chain((!only).then_some(post_import).into_iter().flatten());
        for call in calls {
            progress.message(&project.project);
            let outcome = ServiceTarget::parse(&call.target)
                .map_err(ServerError::from)
                .and_then(|target| {
                    remote.call_service(
                        &target,
                        &call.service,
                        &call.parameters,
                        Duration::from_secs(300),
                    )
                });
            tracing::info!(
                project = %project.project,
                ok = outcome.is_ok(),
                "deploy: service called"
            );
            progress.advance(1);
            if let Err(source) = outcome {
                call_failure = Some(DeployError::Call {
                    project: project.project.clone(),
                    target: call.target.clone(),
                    service: call.service.clone(),
                    why: redact_placeholder_values(&source.to_string(), profile, projects),
                    imported: report.imported.clone(),
                });
                break 'projects;
            }
        }
    }

    drop(call_phase);
    if call_failure.is_none() {
        let re_read_phase = progress::phase(
            progress,
            "reading back again",
            Some(imported_entities.len() as u64),
        );
        let re_reads = parallel::map_progress(&imported_entities, progress, |entity| {
            let entity = *entity;
            progress.message(&entity.name);
            let bytes = EntityKey::address(&entity.collection, &entity.name)
                .and_then(|key| remote.fetch(&key))
                .map_err(|why| DeployError::Server {
                    collection: entity.collection.clone(),
                    name: entity.name.clone(),
                    why: why.to_string(),
                })?
                .ok_or_else(|| DeployError::Server {
                    collection: entity.collection.clone(),
                    name: entity.name.clone(),
                    why: "the entity disappeared after its deploy calls".to_string(),
                })?;
            let hash = normalise::hash_with_grants(&bytes, &entity.server_owned, &entity.derived)
                .map_err(|why| DeployError::Server {
                collection: entity.collection.clone(),
                name: entity.name.clone(),
                why: why.to_string(),
            })?;
            Ok((entity, hash))
        });
        drop(re_read_phase);
        for result in re_reads {
            match result {
                Ok((entity, hash)) => {
                    let key = (entity.collection.clone(), entity.name.clone());
                    if first_read_back
                        .get(&key)
                        .is_some_and(|before| before != &hash)
                    {
                        // Deploy-service mutations (for example restoring an imported Database
                        // password) are part of this deploy. The working file correctly omits
                        // them; advancing only the server side keeps both sides in sync.
                        baseline
                            .set_server(&entity.collection, &entity.name, hash)
                            .map_err(DeployError::Baseline)?;
                        report.changed_by_deploy.push(key);
                    }
                }
                Err(error) => {
                    // Every project had imported by now; say so with the failure.
                    call_failure = Some(DeployError::AfterImport {
                        imported: report.imported.clone(),
                        source: Box::new(error),
                    });
                    break;
                }
            }
        }
    }

    if let Err(why) = baselines.write(&baseline) {
        return Err(match call_failure {
            Some(failure) => DeployError::Unrecorded {
                failure: Box::new(failure),
                why,
                imported: report.imported.clone(),
            },
            None => DeployError::Baseline(why),
        });
    }
    tracing::info!("deploy: baseline written");
    if let Some(failure) = call_failure {
        Err(failure)
    } else {
        Ok(report)
    }
}

/// A PermissionGroup import also changes repository targets outside the deploy selection.
pub(crate) fn record_permission_group_targets(
    remote: &(dyn super::super::push::Remote + Sync),
    solution: &super::super::config::Solution,
    profile: &str,
    projects: &[ProjectBundle],
    imported: &[String],
    progress: &dyn Progress,
) -> Result<(usize, Vec<String>), DeployError> {
    use super::super::{baseline::Baseline, permissions::derived::Derived, status, workspace};
    let failure = |why: String| DeployError::Server {
        collection: "PermissionGroups".into(),
        name: "target baselines".into(),
        why,
    };
    let mut affected = Derived::default();
    for project in projects
        .iter()
        .filter(|project| imported.contains(&project.project))
    {
        for group in project
            .entities
            .iter()
            .filter(|entity| entity.collection == "PermissionGroups")
        {
            affected.add(&group.bytes);
        }
    }
    if affected.targets.is_empty() {
        return Ok((0, vec![]));
    }
    let found = workspace::discover(solution);
    let derived = Derived::read(&found.entities).map_err(|e| failure(e.to_string()))?;
    let targets: Vec<_> = found
        .entities
        .into_iter()
        .filter(|file| {
            affected
                .targets
                .contains_key(&(file.info.collection.clone(), file.info.name.clone()))
        })
        .collect();
    if targets.is_empty() {
        return Ok((0, vec![]));
    }
    let mut baseline = Baseline::load(&solution.root, profile).map_err(DeployError::Baseline)?;
    let (mut statuses, mut notes) = status::compute_with_expected(
        remote,
        &baseline,
        &targets,
        &solution.server_owned_for(profile),
        solution.patches_for(profile),
        progress,
        &derived,
    );
    let recorded = status::record_matching(&mut baseline, &mut statuses);
    if recorded > 0 {
        baseline
            .write(&solution.root, profile)
            .map_err(DeployError::Baseline)?;
    }
    for status in statuses
        .iter()
        .filter(|status| status.working != status.server.as_deref().unwrap_or_default())
    {
        notes.push(format!(
            "PermissionGroup target {}/{} differs beyond explained grants; baseline not changed",
            status.collection, status.name
        ));
    }
    Ok((recorded, notes))
}

/// When the server's reason names an entity this project imported, the step that leaves it out.
/// A name counts only as a whole word, and the longest name wins.
fn refused_entity_step(project: &ProjectBundle, notes: &[String]) -> Option<DeployStep> {
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
    let named = |text: &str, name: &str| {
        text.match_indices(name).any(|(at, _)| {
            !text[..at].chars().next_back().is_some_and(word)
                && !text[at + name.len()..].chars().next().is_some_and(word)
        })
    };
    project
        .entities
        .iter()
        .filter(|entity| {
            !entity.name.is_empty() && notes.iter().any(|note| named(note, &entity.name))
        })
        .max_by_key(|entity| entity.name.len())
        .map(|entity| DeployStep::LeaveOut {
            entity: format!("{}/{}", entity.collection, entity.name),
        })
}
