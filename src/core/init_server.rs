//! Start an empty source repository from Exporter project documents.

use super::permissions::derived::{without_explained, Derived};
use super::{
    adopt, commands, config, entity, export, gitignore, init, layout, localization, lock,
    normalise, parallel, progress, push, status, transaction, workflow, workspace,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const REFUSAL: &str = "this folder has entity files but no twaco.toml; run `twaco init --write` first, or start in an empty folder";

#[derive(Debug)]
pub struct Request {
    pub root: PathBuf,
    pub projects: Vec<String>,
    pub apply: bool,
    /// Fill gaps in declared projects without changing their configuration.
    pub missing: bool,
    /// The profile the baseline is recorded against: the server the exports came from.
    pub profile: String,
}

#[derive(Debug)]
pub struct Outcome {
    pub projects: Vec<String>,
    pub files: usize,
    /// Entity files planned from server entities the workspace did not already hold.
    pub created: Vec<String>,
    pub entities: BTreeMap<String, usize>,
    pub toml: String,
    pub notes: Vec<String>,
    pub applied: bool,
    pub added: bool,
    pub recorded: usize,
    pub not_in_sync: Vec<String>,
    pub localization_files: usize,
    pub localization_tokens: usize,
    pub localization_failure: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Refused(&'static str),
    #[error("twaco.toml does not load: {0}")]
    Config(#[from] config::ConfigError),
    #[error("project {0} is already in this solution")]
    AlreadyPresent(String),
    #[error("project {0} is not declared in twaco.toml; drop --missing to add it")]
    MissingProject(String),
    #[error("planned files already exist: {0}")]
    ExistingFiles(String),
    #[error("project {0} is named twice")]
    Duplicate(String),
    #[error("{0}; fix it before adding projects, whose sidecars and baseline would stop on it")]
    Unreadable(String),
    #[error("init --from-server needs at least one project name")]
    Projects,
    #[error("project {project}: {why}")]
    Export { project: String, why: String },
    #[error("{entity}: the name {name:?} cannot be a file name; nothing was written")]
    UnsafeName { entity: String, name: String },
    #[error("{0}")]
    Write(#[from] transaction::TransactionError),
    #[error("{0}")]
    Lock(#[from] lock::LockError),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    /// Everything after the repository's files were written: they stay, and a rerun refuses.
    #[error("the repository was written, but {why}; finish it with `twaco extract --all` and `twaco entity status --all --record`")]
    Unfinished { why: String },
}

impl super::codes::Coded for Error {
    fn code(&self) -> super::codes::ErrorCode {
        match self {
            Self::Refused(_) | Self::Projects | Self::Duplicate(_) => {
                super::codes::ErrorCode::InvalidArguments
            }
            Self::Unreadable(_) => super::codes::ErrorCode::InvalidData,
            Self::Config(error) => error.code(),
            Self::AlreadyPresent(_) | Self::ExistingFiles(_) => {
                super::codes::ErrorCode::AlreadyExists
            }
            Self::MissingProject(_) => super::codes::ErrorCode::InvalidArguments,
            Self::Export { .. } | Self::UnsafeName { .. } => super::codes::ErrorCode::InvalidData,
            Self::Write(error) => error.code(),
            Self::Lock(error) => error.code(),
            Self::Io(_) => super::codes::ErrorCode::IoError,
            Self::Unfinished { .. } => super::codes::ErrorCode::Unclassified,
        }
    }
}

struct File {
    path: PathBuf,
    bytes: Vec<u8>,
}

/// Everything that can be refused without the server, so a front end can say it before it needs a
/// profile: the existing solution when there is one.
pub fn preflight(
    root: &Path,
    projects: &[String],
    missing: bool,
) -> Result<Option<config::Solution>, Error> {
    if projects.is_empty() {
        return Err(Error::Projects);
    }
    let mut seen = BTreeSet::new();
    if let Some(twice) = projects.iter().find(|project| !seen.insert(*project)) {
        return Err(Error::Duplicate(twice.clone()));
    }
    let config_path = root.join(super::config::CONFIG_FILE);
    if !config_path.exists() {
        if missing {
            return Err(Error::MissingProject(projects[0].clone()));
        }
        if init::has_entity_files(root) {
            return Err(Error::Refused(REFUSAL));
        }
        return Ok(None);
    }
    let solution = config::Solution::load(&config_path)?;
    if missing {
        if let Some(project) = projects.iter().find(|p| solution.project(p).is_none()) {
            return Err(Error::MissingProject(project.clone()));
        }
    } else if let Some(project) = projects.iter().find(|p| solution.project(p).is_some()) {
        return Err(Error::AlreadyPresent(project.clone()));
    }
    // Sidecars and the baseline of the added projects are made after the files are written; an
    // unreadable entity file would stop them then.
    let found = workspace::discover(&solution);
    if let Some(unreadable) = found.unreadable.first() {
        return Err(Error::Unreadable(unreadable.to_string()));
    }
    Ok(Some(solution))
}

/// Read each project through the same Exporter endpoint as `export project`, plan every local
/// file first, and only then write all of them as one transaction.
pub fn execute<R>(remote: &R, request: Request) -> Result<Outcome, Error>
where
    R: export::Remote + push::Remote + localization::Remote + Sync,
{
    let existing = preflight(&request.root, &request.projects, request.missing)?;
    let config_path = request.root.join(super::config::CONFIG_FILE);
    let config_before = match &existing {
        Some(_) => Some(std::fs::read(&config_path)?),
        None => None,
    };
    let added = existing.is_some() && !request.missing;
    let named: BTreeSet<String> = request.projects.iter().cloned().collect();
    let multiple = named.len() > 1;
    let mut files = Vec::new();
    let mut notes = Vec::new();
    let mut counts = BTreeMap::new();
    let mut per_project = BTreeMap::<String, usize>::new();
    let mut dependencies = BTreeMap::<String, Vec<String>>::new();
    let mut members_owned = Vec::new();
    let mut values_owned: Vec<String> = Vec::new();
    let mut names = Vec::new();
    let already_here: BTreeSet<(String, String)> = existing
        .as_ref()
        .map(|solution| {
            workspace::discover(solution)
                .entities
                .into_iter()
                .map(|entity| (entity.info.collection, entity.info.name))
                .collect()
        })
        .unwrap_or_default();
    let mut exports = Vec::new();
    for project in &request.projects {
        exports.push(
            export::export(
                remote,
                &export::What::Project {
                    project: project.clone(),
                },
            )
            .map_err(|e| Error::Export {
                project: project.clone(),
                why: e.to_string(),
            })?,
        );
    }
    // Grants a PermissionGroup puts on its targets are the group's to write, not the target's file.
    let mut derived = existing
        .as_ref()
        .and_then(|solution| Derived::load(solution).ok())
        .unwrap_or_default();
    for (project, exported) in request.projects.iter().zip(&exports) {
        for key in adopt::export_entities_bytes(&exported.xml, Path::new(project))
            .map(|entities| entities.into_keys())
            .into_iter()
            .flatten()
            .filter(|key| key.collection == "PermissionGroups")
        {
            if let Ok(raw) = adopt::raw_entity_bytes(&exported.xml, &key) {
                derived.add(&raw);
            }
        }
    }
    notes.extend(derived.notes.iter().cloned());
    // How many of each project's entities the others name, to break a dependency cycle at its
    // weakest edge rather than by guessing.
    let references = cross_references(&request.projects, &exports);
    for (project, exported) in request.projects.iter().zip(exports) {
        let entities =
            adopt::export_entities_bytes(&exported.xml, Path::new(project)).map_err(|e| {
                Error::Export {
                    project: project.clone(),
                    why: e.to_string(),
                }
            })?;
        // Keep preparation failures in order so an earlier comparison failure still wins.
        let mut prepared = Vec::new();
        for (key, element) in entities {
            let result = (|| -> Result<_, Error> {
                let raw =
                    adopt::raw_entity_bytes(&exported.xml, &key).map_err(|e| Error::Export {
                        project: project.clone(),
                        why: format!("{e:?}"),
                    })?;
                let raw =
                    without_explained(&raw, &derived, &key.collection, &key.name).map_err(|e| {
                        Error::Export {
                            project: project.clone(),
                            why: e.to_string(),
                        }
                    })?;
                let info = entity::parse(
                    &[
                        b"<Entities><".as_slice(),
                        key.collection.as_bytes(),
                        b">",
                        &raw,
                        b"</",
                        key.collection.as_bytes(),
                        b"></Entities>",
                    ]
                    .concat(),
                )
                .map_err(|e| Error::Export {
                    project: project.clone(),
                    why: format!("{e:?}"),
                })?;
                if info.project != *project
                    || (request.missing
                        && already_here.contains(&(key.collection.clone(), info.name.clone())))
                {
                    return Ok((info, None));
                }
                if !adopt::is_file_name(&info.name) {
                    return Err(Error::UnsafeName {
                        entity: key.path(),
                        name: info.name,
                    });
                }
                let laid_out = layout::entity(&raw, None, false).map_err(|e| Error::Export {
                    project: project.clone(),
                    why: e.to_string(),
                })?;
                // As adopt writes a new entity that has no peer file to copy.
                let document = entity::new::document(&key.collection, &laid_out);
                Ok((info, Some(document)))
            })();
            let failed = result.is_err();
            prepared.push((key, element, result));
            if failed {
                break;
            }
        }
        let comparisons = parallel::map(&prepared, |(key, _, result)| {
            let (info, document) = result.as_ref().ok()?;
            let document = document.as_ref()?;
            let members_covered = existing.as_ref().is_some_and(|solution| {
                super::server_owned::parts(
                    &solution.server_owned_for(&request.profile),
                    &key.collection,
                    &info.name,
                )
                .iter()
                .any(|part| matches!(part, super::server_owned::Part::Members))
            });
            (!members_covered && matches!(key.collection.as_str(), "Groups" | "Organizations"))
                .then(|| differs_only_in_members(remote, &key.collection, &info.name, document))
        });
        // A timer or logger can write a Thing's property values after the export was read, so
        // the baseline would read as server-changed minutes later. Read those Things once more
        // after a short pause: where only the values moved, the values are the server's.
        let mut rereads = Vec::new();
        for (key, _, result) in &prepared {
            let Ok((info, Some(document))) = result else {
                continue;
            };
            let covered = existing.as_ref().is_some_and(|solution| {
                super::server_owned::parts(
                    &solution.server_owned_for(&request.profile),
                    &key.collection,
                    &info.name,
                )
                .iter()
                .any(|part| matches!(part, super::server_owned::Part::Properties(_)))
            });
            if key.collection == "Things" && !covered && holds_property_values(document) {
                rereads.push((info.name.clone(), document.clone()));
            }
        }
        let skipped_rereads = rereads.len().saturating_sub(VALUE_REREAD_LIMIT);
        rereads.truncate(VALUE_REREAD_LIMIT);
        if !rereads.is_empty() {
            std::thread::sleep(value_reread_pause());
        }
        let moving = parallel::map(&rereads, |(name, document)| {
            differs_only_in(
                remote,
                "Things",
                name,
                document,
                super::server_owned::Part::Properties(BTreeSet::new()),
            )
        });
        for ((name, _), moved) in rereads.iter().zip(moving) {
            match moved {
                Ok(true) => values_owned.push(format!("Things/{name}")),
                Ok(false) => {}
                Err(why) => notes.push(format!(
                    "could not read the property values of Things/{name} a second time ({why}); if a timer changes them, add a [[server_owned]] rule with parts = [\"property-values\"] for it"
                )),
            }
        }
        if skipped_rereads > 0 {
            notes.push(format!(
                "{skipped_rereads} more Things with property values were not read a second time (the limit is {VALUE_REREAD_LIMIT}); if a timer changes their values, add a [[server_owned]] rule with parts = [\"property-values\"]"
            ));
        }
        for ((key, element, result), comparison) in prepared.into_iter().zip(comparisons) {
            let (info, document) = result?;
            // A project's export carries entities of others it needs; each named project's own
            // export brings its own, so an entity is written once, from its project's export.
            if info.project != *project {
                if !named.contains(&info.project) {
                    notes.push(format!(
                        "skipped {}: it declares projectName {:?}",
                        key.path(),
                        info.project
                    ));
                }
                continue;
            }
            if request.missing
                && already_here.contains(&(key.collection.clone(), info.name.clone()))
            {
                continue;
            }
            let document = document.expect("an entity selected for writing has a document");
            if !request.missing && key.collection == "Projects" {
                let needs: Vec<String> = normalise::project_dependencies(&element)
                    .into_iter()
                    .filter(|name| {
                        *name != info.project
                            && (named.contains(name)
                                || existing.as_ref().is_some_and(|s| s.project(name).is_some()))
                    })
                    .collect();
                dependencies.insert(info.project.clone(), needs);
            }
            if let Some(comparison) = comparison {
                match comparison {
                    Ok(true) => members_owned.push(key.path()),
                    Ok(false) => {}
                    // The comparison only advises a rule the user pastes; it does not stop the
                    // gap-fill.
                    Err(why) if request.missing => notes.push(format!(
                        "could not compare the members of {} with the server ({why}); if they differ only in members, add a [[server_owned]] members rule for it",
                        key.path()
                    )),
                    Err(why) => {
                        return Err(Error::Export {
                            project: project.clone(),
                            why,
                        })
                    }
                }
            }
            let base = if request.missing {
                let declared = existing
                    .as_ref()
                    .and_then(|solution| solution.project(&info.project).map(|p| (solution, p)))
                    .expect("preflight checked every missing project is declared");
                declared.0.project_root(declared.1)
            } else if added || multiple {
                request.root.join(&info.project)
            } else {
                request.root.clone()
            };
            let path = base
                .join(&key.collection)
                .join(format!("{}.xml", info.name));
            *counts.entry(key.collection.clone()).or_insert(0usize) += 1;
            *per_project.entry(info.project).or_insert(0usize) += 1;
            names.push(info.name.clone());
            files.push(File {
                path,
                bytes: document,
            });
        }
    }
    if files.is_empty() {
        notes.push(if request.missing {
            "nothing missing: the repository already has every server entity".to_string()
        } else {
            "the server exports contained no entities for the named projects".to_string()
        });
    }
    let mut cut = BTreeMap::<String, Vec<String>>::new();
    if !request.missing {
        let fixed: BTreeMap<String, Vec<String>> = existing
            .iter()
            .flat_map(|solution| solution.projects.iter())
            .map(|project| (project.name.clone(), project.depends_on.clone()))
            .collect();
        for (from, to, path) in break_cycles(&mut dependencies, &fixed, &references) {
            let count = |a: &str, b: &str| match references.get(&(a.to_string(), b.to_string())) {
                Some(n) => format!("{n} reference{}", if *n == 1 { "" } else { "s" }),
                None => "already configured".to_string(),
            };
            let kept = path
                .windows(2)
                .skip(1)
                .map(|step| format!("{} -> {} ({})", step[0], step[1], count(&step[0], &step[1])))
                .collect::<Vec<_>>()
                .join(", ");
            notes.push(format!(
                "the server's project dependencies form a cycle ({}), which twaco cannot order a deploy by: twaco.toml leaves {to} out of the depends_on of {from} ({}), with a comment, and keeps {kept}, the edges whose entities name more of the other project's; if this is backwards, add {to:?} back to the depends_on of {from:?} and remove the depends_on entry of another edge of the cycle",
                path.join(" -> "),
                count(&from, &to)
            ));
            cut.entry(from).or_default().push(to);
        }
    }
    let mut toml = if request.missing {
        String::from_utf8(config_before.clone().unwrap_or_default())
            .expect("a loaded twaco.toml is UTF-8")
    } else if existing.is_some() {
        let before = String::from_utf8_lossy(config_before.as_deref().unwrap_or_default());
        append_projects(&before, &request.projects, &dependencies, &cut)
    } else {
        let proposal_files = files
            .iter()
            .map(|file| (file.path.clone(), file.bytes.clone()))
            .collect();
        let mut proposal = init::propose_files(&request.root, proposal_files);
        add_project_dependencies(&mut proposal.toml, &dependencies, &cut);
        proposal.notes.extend(notes);
        notes = proposal.notes;
        proposal.toml
    };
    if !members_owned.is_empty() {
        if request.missing {
            let mut rule = String::new();
            let widened = add_members_owned(&mut rule, &members_owned);
            notes.push(format!(
                "{} differ from the server only in members (the Exporter leaves out user members); add this to twaco.toml so status and deploy leave membership to the server{}:{}",
                members_owned.join(", "),
                if widened {
                    " (a pattern cannot hold spaces or brackets, so * stands for them)"
                } else {
                    ""
                },
                rule.trim_end()
            ));
        } else {
            add_members_owned(&mut toml, &members_owned);
            notes.push(format!(
                "{} keep their members on the server: the Exporter leaves out user members, so membership is [[server_owned]]",
                members_owned.join(", ")
            ));
        }
    }
    if !values_owned.is_empty() {
        let mut rule = String::new();
        add_owned(
            &mut rule,
            &values_owned,
            "# A timer or logger writes these Things' property values, so their values change after\n# the export is read. They are then the server's: a change to them is not deployed.",
            "property-values",
        );
        if request.missing {
            notes.push(format!(
                "{} changed property values between two reads a moment apart (something simulates them); add this to twaco.toml so status and deploy leave the values to the server:{}",
                values_owned.join(", "),
                rule.trim_end()
            ));
        } else {
            toml.push_str(&rule);
            notes.push(format!(
                "{} changed property values between two reads a moment apart (something simulates them), so their values are [[server_owned]] (property-values)",
                values_owned.join(", ")
            ));
        }
    }
    for (project, count) in per_project {
        notes.push(format!("{project}: {count} entities"));
    }
    let entity_files = files.len();
    let created: Vec<String> = files
        .iter()
        .map(|file| {
            file.path
                .strip_prefix(&request.root)
                .unwrap_or(&file.path)
                .display()
                .to_string()
        })
        .collect();
    let created_paths: BTreeSet<PathBuf> = files.iter().map(|file| file.path.clone()).collect();
    let mut all = files;
    // A fresh repository gets its agent files and .gitignore lines; --missing only adds entities.
    if !added && !request.missing {
        let project_names: Vec<String> = request.projects.clone();
        for (name, text) in init::agent_files(&request.projects[0], &project_names) {
            let path = request.root.join(name);
            if !path.exists() {
                all.push(File {
                    path,
                    bytes: text.into_bytes(),
                });
            }
        }
        if gitignore::in_git_work_tree(&request.root) {
            if let Some(bytes) = gitignore::planned_append(&request.root)? {
                all.push(File {
                    path: request.root.join(".gitignore"),
                    bytes,
                });
            }
        }
    }
    if !request.missing {
        all.push(File {
            path: request.root.join(super::config::CONFIG_FILE),
            bytes: toml.clone().into_bytes(),
        });
    }
    if let Some(solution) = &existing {
        // Extraction writes each added entity's sidecar folder after the transaction.
        let src = solution.src_root();
        let existing: Vec<_> = all
            .iter()
            .map(|file| file.path.clone())
            .filter(|path| *path != config_path)
            .chain(names.iter().map(|name| src.join(name)))
            .filter(|path| path.exists())
            .take(5)
            .map(|path| path.display().to_string())
            .collect();
        if !existing.is_empty() {
            return Err(Error::ExistingFiles(existing.join(", ")));
        }
    }
    let files_count = all.len();
    let mut recorded = 0;
    let mut not_in_sync = Vec::new();
    let mut localization_files = 0;
    let mut localization_tokens = 0;
    let mut localization_failure = None;
    if request.apply {
        let held = lock::acquire(&request.root, "init --from-server", &[])?;
        let mut write = transaction::Transaction::new(&request.root, "init --from-server");
        for file in all {
            // The configuration replaces exactly what was planned on, so an edit made meanwhile is
            // refused rather than lost.
            match &config_before {
                Some(before) if file.path == config_path => {
                    write.replace_file(&file.path, before, file.bytes)?
                }
                _ => write.write_file(&file.path, file.bytes)?,
            }
        }
        write.apply(&held)?;
        // The sidecars are what `twaco extract --all` makes of the files just written, made by
        // the same code; each entity's are one transaction of their own. Then the baseline,
        // under the same lock, so it describes exactly these files.
        let unfinished = |why: String| Error::Unfinished { why };
        let solution = config::Solution::load(&request.root.join(config::CONFIG_FILE))
            .map_err(|error| unfinished(format!("its twaco.toml does not load: {error}")))?;
        let found = workspace::discover(&solution);
        let chosen: Vec<_> = if request.missing {
            found
                .entities
                .iter()
                .filter(|entity| created_paths.contains(&entity.path))
                .cloned()
                .collect()
        } else if added {
            found
                .entities
                .iter()
                .filter(|entity| named.contains(&entity.found_under))
                .cloned()
                .collect()
        } else {
            found.entities.clone()
        };
        let extracted = workflow::extract(&solution, &chosen, &found.unreadable, false, &held);
        if extracted.failed > 0 {
            return Err(unfinished(format!(
                "{} entities' sidecars could not be extracted",
                extracted.failed
            )));
        }
        let status_projects: Vec<Option<String>> = if request.missing {
            Vec::new()
        } else if added {
            request.projects.iter().cloned().map(Some).collect()
        } else {
            vec![None]
        };
        if request.missing && !chosen.is_empty() {
            let keys = chosen
                .iter()
                .map(|entity| {
                    super::entity::key::EntityKey::new(&entity.info.collection, &entity.info.name)
                        .expect("a discovered entity has a valid address")
                })
                .collect();
            let status = commands::status::execute_holding(
                &solution,
                &commands::status::StatusRequest {
                    target: commands::status::StatusTarget::Keys(keys),
                    project: None,
                    record: true,
                    profile: request.profile.clone(),
                    lock_label: "init --from-server",
                    refuse_unreadable: true,
                    refuse_record_failures: false,
                    ancestor: None,
                },
                |_| Borrowed(remote),
                &held,
                &progress::NONE,
            )
            .map_err(|error| unfinished(format!("the baseline was not recorded: {error}")))?;
            recorded += status.recorded.unwrap_or(0);
            not_in_sync.extend(
                status
                    .statuses
                    .iter()
                    .filter(|entity| entity.verdict != status::Verdict::InSync)
                    .map(|entity| format!("{}/{}", entity.collection, entity.name))
                    .chain(status.failures),
            );
        }
        for project in status_projects {
            let status = commands::status::execute_holding(
                &solution,
                &commands::status::StatusRequest {
                    target: commands::status::StatusTarget::All,
                    project,
                    record: true,
                    profile: request.profile.clone(),
                    lock_label: "init --from-server",
                    refuse_unreadable: true,
                    refuse_record_failures: false,
                    ancestor: None,
                },
                |_| Borrowed(remote),
                &held,
                &progress::NONE,
            )
            .map_err(|error| unfinished(format!("the baseline was not recorded: {error}")))?;
            recorded += status.recorded.unwrap_or(0);
            not_in_sync.extend(
                status
                    .statuses
                    .iter()
                    .filter(|entity| entity.verdict != status::Verdict::InSync)
                    .map(|entity| format!("{}/{}", entity.collection, entity.name))
                    .chain(status.failures),
            );
        }
        if !request.missing {
            match localization::ops::pull_projects(
                &solution,
                remote,
                None,
                false,
                Some(&held),
                Some(&request.projects),
            ) {
                Ok(pulled) => {
                    localization_files = pulled.files.len();
                    localization_tokens = pulled.files.iter().map(|file| file.set.len()).sum();
                }
                Err(error) => {
                    let note = format!(
                        "localization was not pulled: {error}; run `twaco localization pull`"
                    );
                    notes.push(note.clone());
                    localization_failure = Some(note);
                }
            }
        }
    } else {
        notes.push(format!(
            "{entity_files} entity files; their sidecars are extracted once they are written"
        ));
    }
    Ok(Outcome {
        projects: request.projects,
        files: files_count,
        created,
        entities: counts,
        toml,
        notes,
        applied: request.apply,
        added,
        recorded,
        not_in_sync,
        localization_files,
        localization_tokens,
        localization_failure,
    })
}

/// Exporter stores project dependencies in a Project's `dependsOn` JSON attribute.  Its exact
/// extension-version syntax is server-owned, but project names are stable; only names that were
/// requested become local deploy dependencies.
fn add_project_dependencies(
    toml: &mut String,
    dependencies: &BTreeMap<String, Vec<String>>,
    cut: &BTreeMap<String, Vec<String>>,
) {
    for (project, needed) in dependencies {
        if needed.is_empty() && !cut.contains_key(project) {
            continue;
        }
        let quoted = format!("\"{}\"", project.replace('"', "\\\""));
        let marker = format!("[[project]]\nname = {quoted}\n");
        let Some(start) = toml.find(&marker) else {
            continue;
        };
        let root_end = toml[start + marker.len()..]
            .find('\n')
            .map(|at| start + marker.len() + at + 1)
            .unwrap_or(toml.len());
        let names = needed
            .iter()
            .map(|name| format!("\"{}\"", name.replace('"', "\\\"")))
            .collect::<Vec<_>>()
            .join(", ");
        let mut lines = String::new();
        if !needed.is_empty() {
            lines.push_str(&format!("depends_on = [{names}]\n"));
        }
        lines.push_str(&cut_comment(cut.get(project)));
        toml.insert_str(root_end, &lines);
    }
    // The server said the deploy order, so the files' hint that they cannot is not needed.
    if dependencies.values().any(|needed| !needed.is_empty()) {
        *toml = toml.replace("\n# Deploy order is not something the files can say. If a project imports after another,\n# give it depends_on = [\"<that project>\"].\n", "");
    }
}

/// Keep a configured solution's text intact and put each newly discovered project after it.
fn append_projects(
    before: &str,
    projects: &[String],
    dependencies: &BTreeMap<String, Vec<String>>,
    cut: &BTreeMap<String, Vec<String>>,
) -> String {
    let mut toml = before.to_string();
    if !toml.ends_with('\n') {
        toml.push('\n');
    }
    for project in projects {
        toml.push_str("\n[[project]]\n");
        toml.push_str(&format!("name = \"{}\"\n", project.replace('"', "\\\"")));
        toml.push_str(&format!("root = \"{}\"\n", project.replace('"', "\\\"")));
        if let Some(needs) = dependencies.get(project).filter(|needs| !needs.is_empty()) {
            let names = needs
                .iter()
                .map(|name| format!("\"{}\"", name.replace('"', "\\\"")))
                .collect::<Vec<_>>()
                .join(", ");
            toml.push_str(&format!("depends_on = [{names}]\n"));
        }
        toml.push_str(&cut_comment(cut.get(project)));
    }
    toml
}

/// The comment that names a dependency the server has but twaco.toml leaves out to stay acyclic.
fn cut_comment(cut: Option<&Vec<String>>) -> String {
    cut.map(|names| {
        format!(
            "# The server also lists {} here; it is left out because it would close a dependency cycle.\n",
            names.join(", ")
        )
    })
    .unwrap_or_default()
}

/// For each pair of requested projects, how many entities of the second the first one's export
/// names (in entity attributes, mashup content or scripts). The Project entities themselves are left
/// out: a dependsOn list names projects whether or not anything uses them.
fn cross_references(
    projects: &[String],
    exports: &[export::Exported],
) -> BTreeMap<(String, String), usize> {
    let names: Vec<Vec<String>> = projects
        .iter()
        .zip(exports)
        .map(|(project, exported)| {
            let mut names: Vec<String> =
                adopt::export_entities_bytes(&exported.xml, Path::new(project))
                    .map(|entities| {
                        entities
                            .into_keys()
                            .filter(|key| key.collection != "Projects")
                            .map(|key| key.name)
                            .collect()
                    })
                    .unwrap_or_default();
            // Longest first, so a name that extends another is matched whole.
            names.sort_by(|a, b| b.len().cmp(&a.len()).then(a.cmp(b)));
            names.dedup();
            names
        })
        .collect();
    let mut counts = BTreeMap::new();
    for (b, theirs) in projects.iter().zip(&names) {
        if theirs.is_empty() {
            continue;
        }
        let alternation = theirs
            .iter()
            .map(|name| regex::escape(name))
            .collect::<Vec<_>>()
            .join("|");
        let Ok(pattern) = regex::bytes::Regex::new(&alternation) else {
            continue;
        };
        for (a, exported) in projects.iter().zip(exports) {
            if a == b {
                continue;
            }
            let xml = &exported.xml;
            let part =
                |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-');
            let found: BTreeSet<&[u8]> = pattern
                .find_iter(xml)
                .filter(|m| {
                    !(m.start() > 0 && part(xml[m.start() - 1]))
                        && !xml.get(m.end()).is_some_and(|byte| part(*byte))
                })
                .map(|m| m.as_bytes())
                .collect();
            counts.insert((a.clone(), b.clone()), found.len());
        }
    }
    counts
}

/// Drop each dependency that would close a cycle, so the written depends_on has a deploy order.
/// Edges are kept strongest first: the one whose project names the most of its dependency's
/// entities (`references`), then, on a tie, the one from the project with fewer dependencies.
/// An edge is dropped when its target already reaches its source through the edges kept so far
/// (`fixed` ones are the configured solution's, which stay). Returns what was dropped as
/// (project, dependency, the cycle it would have closed, starting and ending at the project).
fn break_cycles(
    dependencies: &mut BTreeMap<String, Vec<String>>,
    fixed: &BTreeMap<String, Vec<String>>,
    references: &BTreeMap<(String, String), usize>,
) -> Vec<(String, String, Vec<String>)> {
    let mut edges: Vec<(String, String)> = dependencies
        .iter()
        .flat_map(|(from, needs)| needs.iter().map(move |to| (from.clone(), to.clone())))
        .collect();
    let strength = |edge: &(String, String)| references.get(edge).copied().unwrap_or(0);
    edges.sort_by(|x, y| {
        strength(y)
            .cmp(&strength(x))
            .then(dependencies[&x.0].len().cmp(&dependencies[&y.0].len()))
            .then(x.cmp(y))
    });
    let mut kept = fixed.clone();
    let mut dropped = Vec::new();
    for (project, need) in edges {
        match super::config::dependency_path(&kept, &need, &project) {
            Some(mut path) => {
                path.insert(0, project.clone());
                dropped.push((project, need, path));
            }
            None => kept.entry(project).or_default().push(need),
        }
    }
    for (project, needs) in dependencies.iter_mut() {
        needs.retain(|need| !dropped.iter().any(|(p, n, _)| p == project && n == need));
    }
    dropped
}

/// Whether the server's own copy of a Group or Organization differs from its exported file only
/// in members: the Exporter leaves out user members (observed 2026-10-22), which the read
/// `entity status` compares holds, so such an entity could never be in sync.
fn differs_only_in_members<R: push::Remote>(
    remote: &R,
    collection: &str,
    name: &str,
    document: &[u8],
) -> Result<bool, String> {
    differs_only_in(
        remote,
        collection,
        name,
        document,
        super::server_owned::Part::Members,
    )
}

/// Whether the server's copy differs from `document`, and only in `part`.
fn differs_only_in<R: push::Remote>(
    remote: &R,
    collection: &str,
    name: &str,
    document: &[u8],
    part: super::server_owned::Part,
) -> Result<bool, String> {
    let key =
        super::entity::key::EntityKey::address(collection, name).map_err(|e| e.to_string())?;
    let Some(server) = remote.fetch(&key).map_err(|e| e.to_string())? else {
        return Ok(false);
    };
    let hash = |bytes: &[u8], parts: &[super::server_owned::Part]| {
        normalise::hash_with_parts(bytes, parts).map_err(|e| e.to_string())
    };
    let owned = [part];
    Ok(hash(document, &[])? != hash(&server, &[])?
        && hash(document, &owned)? == hash(&server, &owned)?)
}

/// How many Things get a second read, and how long to wait before it: a few seconds in all.
const VALUE_REREAD_LIMIT: usize = 100;

fn value_reread_pause() -> std::time::Duration {
    if cfg!(test) {
        std::time::Duration::ZERO
    } else {
        std::time::Duration::from_secs(2)
    }
}

/// Whether a Thing document sets any property value: a non-empty `<ThingProperties>`.
fn holds_property_values(document: &[u8]) -> bool {
    let text = String::from_utf8_lossy(document);
    text.find("<ThingProperties>").is_some_and(|start| {
        let rest = &text[start + "<ThingProperties>".len()..];
        !rest.trim_start().starts_with("</ThingProperties>")
    })
}

/// Membership is assigned per server; the rule keeps it out of comparison and as the server has it.
/// A character a `[[server_owned]]` pattern refuses becomes `*`, which still matches the name;
/// returns whether any did.
fn add_members_owned(toml: &mut String, entities: &[String]) -> bool {
    add_owned(
        toml,
        entities,
        "# Membership is assigned per server; the export leaves out user members. All members are\n# then the server's, group members in these files included: a change to them is not deployed.",
        "members",
    )
}

fn add_owned(toml: &mut String, entities: &[String], comment: &str, part: &str) -> bool {
    let mut widened = false;
    let names = entities
        .iter()
        .map(|path| {
            let pattern: String = path
                .chars()
                .map(|c| {
                    if c.is_control() || c.is_whitespace() || "\\?[]\"".contains(c) {
                        widened = true;
                        '*'
                    } else {
                        c
                    }
                })
                .collect();
            format!("\"{pattern}\"")
        })
        .collect::<Vec<_>>()
        .join(", ");
    toml.push_str(&format!(
        "\n{comment}\n[[server_owned]]\nentities = [{names}]\nparts = [\"{part}\"]\n"
    ));
    widened
}

/// The remote the exports came from, lent to the baseline step.
struct Borrowed<'a, R>(&'a R);

impl<R: push::Remote> push::Remote for Borrowed<'_, R> {
    fn fetch(
        &self,
        key: &super::entity::key::EntityKey,
    ) -> Result<Option<Vec<u8>>, super::server::ServerError> {
        self.0.fetch(key)
    }
    fn export_owned(
        &self,
        key: &super::entity::key::EntityKey,
    ) -> Result<Option<Vec<u8>>, super::server::ServerError> {
        self.0.export_owned(key)
    }
    fn import(&self, file_name: &str, xml: &[u8]) -> Result<(), super::server::ServerError> {
        self.0.import(file_name, xml)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    struct Fake(BTreeMap<String, Vec<u8>>);
    impl export::Remote for Fake {
        fn export_xml(
            &self,
            _: Option<&str>,
            _: Option<&str>,
            project: Option<&str>,
        ) -> Result<Vec<u8>, super::super::server::ServerError> {
            Ok(self.0.get(project.unwrap()).cloned().unwrap())
        }
        fn source_control(
            &self,
            _: &str,
            _: &Value,
        ) -> Result<Option<Value>, super::super::server::ServerError> {
            unreachable!("init --from-server only reads Exporter")
        }
    }

    impl push::Remote for Fake {
        fn fetch(
            &self,
            _: &super::super::entity::key::EntityKey,
        ) -> Result<Option<Vec<u8>>, super::super::server::ServerError> {
            Ok(None)
        }
        fn import(&self, _: &str, _: &[u8]) -> Result<(), super::super::server::ServerError> {
            unreachable!("init --from-server never imports")
        }
    }
    impl super::super::imports::Remote for Fake {
        fn exists(
            &self,
            _: &super::super::entity::key::EntityKey,
        ) -> Result<bool, super::super::server::ServerError> {
            Ok(false)
        }
        fn import_file(
            &self,
            _: &str,
            _: &[u8],
            _: bool,
            _: bool,
        ) -> Result<(), super::super::server::ServerError> {
            unreachable!("init --from-server never imports")
        }
        fn source_control(
            &self,
            _: &str,
            _: &Value,
        ) -> Result<Option<Value>, super::super::server::ServerError> {
            unreachable!("init --from-server does not use source control")
        }
    }
    impl localization::Remote for Fake {
        fn tables(&self) -> Result<Vec<String>, super::super::server::ServerError> {
            Ok(Vec::new())
        }
        fn tokens(
            &self,
            _: &str,
        ) -> Result<Vec<localization::Token>, super::super::server::ServerError> {
            Ok(Vec::new())
        }
        fn header(
            &self,
            _: &str,
        ) -> Result<localization::Header, super::super::server::ServerError> {
            Ok(localization::Header::default())
        }
        fn delete_token(&self, _: &str, _: &str) -> Result<(), super::super::server::ServerError> {
            unreachable!("init --from-server never deletes tokens")
        }
    }

    /// A profile in `root`, as one in the user's home would serve, for the baseline step.
    pub(super) fn profile(root: &Path) {
        std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
        std::fs::write(
            root.join(".twaco/profiles/default.toml"),
            "url = \"http://127.0.0.1:1\"\nusername = \"u\"\npassword = \"p\"\n",
        )
        .unwrap();
    }

    fn export(project: &str, name: &str) -> Vec<u8> {
        format!("<Entities><Things><Thing name=\"{name}\" projectName=\"{project}\"><ThingShape><ServiceDefinitions><ServiceDefinition name=\"S\"/></ServiceDefinitions><ServiceImplementations><ServiceImplementation name=\"S\" handlerName=\"Script\"><ConfigurationTables><ConfigurationTable name=\"Script\"><Rows><Row><code><![CDATA[me();]]></code></Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations></ThingShape></Thing></Things></Entities>").into_bytes()
    }

    fn exports(project: &str, names: &[&str]) -> Vec<u8> {
        let entities = names
            .iter()
            .map(|name| String::from_utf8(export(project, name)).unwrap())
            .map(|document| {
                document["<Entities><Things>".len()..document.len() - "</Things></Entities>".len()]
                    .to_string()
            })
            .collect::<String>();
        format!("<Entities><Things>{entities}</Things></Entities>").into_bytes()
    }

    #[test]
    fn refuses_an_invalid_config_before_asking_the_remote() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("twaco.toml"), "").unwrap();
        let remote = Fake(BTreeMap::new());
        let error = execute(
            &remote,
            Request {
                root: temp.path().to_path_buf(),
                projects: vec!["P".into()],
                apply: false,
                missing: false,
                profile: "default".into(),
            },
        )
        .unwrap_err();
        assert!(matches!(error, Error::Config(_)));
    }

    #[test]
    fn adds_to_a_solution_without_rewriting_its_configuration_or_existing_project() {
        let temp = tempfile::tempdir().unwrap();
        profile(temp.path());
        let before = "# keep this comment\n[[project]]\nname = \"A\"\nroot = \".\"\n";
        std::fs::write(temp.path().join("twaco.toml"), before).unwrap();
        std::fs::create_dir_all(temp.path().join("Things")).unwrap();
        let existing = temp.path().join("Things/A.T.xml");
        std::fs::write(
            &existing,
            "<Entities><Things><Thing name=\"A.T\" projectName=\"A\"/></Things></Entities>",
        )
        .unwrap();
        std::fs::create_dir_all(temp.path().join(".twaco/baselines")).unwrap();
        std::fs::write(
            temp.path().join(".twaco/baselines/default.json"),
            r#"{"entities":{"Things":{"A.T":{"local":"v7:old","server":"v7:old"}}}}"#,
        )
        .unwrap();
        let remote = Fake(BTreeMap::from([("B".to_string(), export("B", "B.T"))]));
        let outcome = execute(
            &remote,
            Request {
                root: temp.path().to_path_buf(),
                projects: vec!["B".into()],
                apply: true,
                missing: false,
                profile: "default".into(),
            },
        )
        .unwrap();
        assert!(outcome.added);
        assert_eq!(
            std::fs::read_to_string(&existing).unwrap(),
            "<Entities><Things><Thing name=\"A.T\" projectName=\"A\"/></Things></Entities>"
        );
        assert!(temp.path().join("B/Things/B.T.xml").is_file());
        let toml = std::fs::read_to_string(temp.path().join("twaco.toml")).unwrap();
        assert!(toml.starts_with(before));
        assert!(toml.ends_with("[[project]]\nname = \"B\"\nroot = \"B\"\n"));
        assert!(
            std::fs::read_to_string(temp.path().join(".twaco/baselines/default.json"))
                .unwrap()
                .contains("\"A.T\"")
        );
        let found =
            workspace::discover(&config::Solution::load(&temp.path().join("twaco.toml")).unwrap());
        assert_eq!(found.entities.len(), 2);
        assert_eq!(
            found
                .entities
                .iter()
                .filter(|entity| entity.found_under == "B")
                .count(),
            1
        );
    }

    #[test]
    fn refuses_before_writing_what_would_stop_it_later() {
        let solution = || {
            let temp = tempfile::tempdir().unwrap();
            profile(temp.path());
            std::fs::write(
                temp.path().join("twaco.toml"),
                "[[project]]\nname = \"A\"\nroot = \".\"\n",
            )
            .unwrap();
            temp
        };
        let remote = Fake(BTreeMap::from([("B".to_string(), export("B", "B.T"))]));
        let run = |root: &Path, projects: &[&str]| {
            execute(
                &remote,
                Request {
                    root: root.to_path_buf(),
                    projects: projects.iter().map(|p| p.to_string()).collect(),
                    apply: true,
                    missing: false,
                    profile: "default".into(),
                },
            )
            .unwrap_err()
        };
        let named_twice = solution();
        assert!(matches!(
            run(named_twice.path(), &["B", "B"]),
            Error::Duplicate(_)
        ));
        // An orphaned sidecar folder of an entity to be added.
        let orphan = solution();
        std::fs::create_dir_all(orphan.path().join("src/B.T/services/S")).unwrap();
        assert!(matches!(
            run(orphan.path(), &["B"]),
            Error::ExistingFiles(files) if files.contains("B.T")
        ));
        // An entity file of the existing project that discovery cannot read as one entity.
        let unreadable = solution();
        std::fs::create_dir_all(unreadable.path().join("Things")).unwrap();
        std::fs::write(
            unreadable.path().join("Things/A.T.xml"),
            "<Entities><Groups></Groups><Things><Thing name=\"A.T\" projectName=\"A\"/></Things></Entities>",
        )
        .unwrap();
        assert!(matches!(
            run(unreadable.path(), &["B"]),
            Error::Unreadable(_)
        ));
        for temp in [&named_twice, &orphan, &unreadable] {
            assert!(!temp.path().join("B").exists());
            assert_eq!(
                std::fs::read_to_string(temp.path().join("twaco.toml")).unwrap(),
                "[[project]]\nname = \"A\"\nroot = \".\"\n"
            );
        }
    }

    #[test]
    fn refuses_an_existing_project_and_an_entity_folder_without_config() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(
            temp.path().join("twaco.toml"),
            "[[project]]\nname = \"P\"\n",
        )
        .unwrap();
        let remote = Fake(BTreeMap::new());
        let error = execute(
            &remote,
            Request {
                root: temp.path().to_path_buf(),
                projects: vec!["P".into()],
                apply: false,
                missing: false,
                profile: "default".into(),
            },
        )
        .unwrap_err();
        assert!(matches!(error, Error::AlreadyPresent(_)));

        let empty = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(empty.path().join("Things")).unwrap();
        std::fs::write(empty.path().join("Things/P.T.xml"), export("P", "P.T")).unwrap();
        let error = execute(
            &remote,
            Request {
                root: empty.path().to_path_buf(),
                projects: vec!["P".into()],
                apply: false,
                missing: false,
                profile: "default".into(),
            },
        )
        .unwrap_err();
        assert!(matches!(error, Error::Refused(_)));
        assert!(error.to_string().contains("twaco init --write"));
    }

    #[test]
    fn missing_writes_only_absent_entities_under_the_declared_root() {
        let temp = tempfile::tempdir().unwrap();
        profile(temp.path());
        let before = "# preserved exactly\n[[project]]\nname = \"Acme.Cell\"\nroot = \"cell\"\n";
        std::fs::write(temp.path().join("twaco.toml"), before).unwrap();
        std::fs::create_dir_all(temp.path().join("cell/Things")).unwrap();
        std::fs::write(
            temp.path().join("cell/Things/Acme.Cell.Old.xml"),
            export("Acme.Cell", "Acme.Cell.Old"),
        )
        .unwrap();
        let remote = Fake(BTreeMap::from([(
            "Acme.Cell".to_string(),
            exports(
                "Acme.Cell",
                &["Acme.Cell.Old", "Acme.Cell.One", "Acme.Cell.Two"],
            ),
        )]));
        let request = |apply| Request {
            root: temp.path().to_path_buf(),
            projects: vec!["Acme.Cell".into()],
            apply,
            missing: true,
            profile: "default".into(),
        };
        let plan = execute(&remote, request(false)).unwrap();
        assert_eq!(plan.entities.get("Things"), Some(&2));
        assert_eq!(plan.toml, before);
        assert!(plan.created.iter().all(|path| path.contains("cell")));
        assert_eq!(
            std::fs::read(temp.path().join("twaco.toml")).unwrap(),
            before.as_bytes()
        );

        let applied = execute(&remote, request(true)).unwrap();
        assert_eq!(applied.created.len(), 2);
        assert!(temp.path().join("cell/Things/Acme.Cell.One.xml").is_file());
        assert!(temp.path().join("cell/Things/Acme.Cell.Two.xml").is_file());
        assert!(!temp.path().join("Things/Acme.Cell.One.xml").exists());
        assert_eq!(
            std::fs::read(temp.path().join("twaco.toml")).unwrap(),
            before.as_bytes()
        );
        assert!(temp
            .path()
            .join("src/Acme.Cell.One/services/S/script.js")
            .is_file());
        assert!(!temp.path().join("src/Acme.Cell.Old").exists());
        // Only entities: no agent files, as a fresh init would write.
        assert!(!temp.path().join("AGENTS.md").exists());
        assert!(!temp.path().join("CLAUDE.md").exists());
    }

    #[test]
    fn missing_refuses_a_project_not_declared_in_the_solution() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(
            temp.path().join("twaco.toml"),
            "[[project]]\nname = \"Acme.Cell\"\n",
        )
        .unwrap();
        let error = preflight(temp.path(), &["Acme.Other".into()], true).unwrap_err();
        assert!(matches!(error, Error::MissingProject(_)));
        assert!(error.to_string().contains("drop --missing"));
    }

    #[test]
    fn grants_a_permission_group_explains_are_not_written_into_the_target_file() {
        let temp = tempfile::tempdir().unwrap();
        profile(temp.path());
        let xml = "<Entities><Things><Thing name=\"A.T\" projectName=\"A\"><VisibilityPermissions><Visibility><Principal isPermitted=\"true\" name=\"A.G\" type=\"PermissionGroup\"/><Principal isPermitted=\"true\" name=\"A.Other\" type=\"PermissionGroup\"/></Visibility></VisibilityPermissions></Thing></Things><PermissionGroups><PermissionGroup name=\"A.G\" projectName=\"A\"><EntityPermissions><EntityPermission entityType=\"Thing\" entityName=\"A.T\" permissionCategory=\"Visibility\" permissionName=\"Visibility\" resourceName=\"\" isPermitted=\"true\" onInstances=\"false\"/></EntityPermissions></PermissionGroup></PermissionGroups></Entities>";
        let remote = Fake(BTreeMap::from([("A".to_string(), xml.as_bytes().to_vec())]));
        execute(
            &remote,
            Request {
                root: temp.path().to_path_buf(),
                projects: vec!["A".into()],
                apply: true,
                missing: false,
                profile: "default".into(),
            },
        )
        .unwrap();
        let written = std::fs::read_to_string(temp.path().join("Things/A.T.xml")).unwrap();
        assert!(!written.contains("name=\"A.G\""), "{written}");
        assert!(written.contains("A.Other"));
    }

    #[test]
    fn an_entity_another_named_project_owns_comes_from_its_own_export_once() {
        let temp = tempfile::tempdir().unwrap();
        profile(temp.path());
        // A's export carries B.T, which A needs; B's export carries it too.
        let mut a = String::from_utf8(export("A", "A.T")).unwrap();
        let b_thing = String::from_utf8(export("B", "B.T")).unwrap();
        let inner =
            &b_thing["<Entities><Things>".len()..b_thing.len() - "</Things></Entities>".len()];
        a = a.replace(
            "</Things></Entities>",
            &format!("{inner}</Things></Entities>"),
        );
        let remote = Fake(BTreeMap::from([
            ("A".to_string(), a.into_bytes()),
            ("B".to_string(), export("B", "B.T")),
        ]));
        let outcome = execute(
            &remote,
            Request {
                root: temp.path().to_path_buf(),
                projects: vec!["A".into(), "B".into()],
                apply: true,
                missing: false,
                profile: "default".into(),
            },
        )
        .unwrap();
        assert_eq!(outcome.entities.get("Things"), Some(&2));
        assert!(temp.path().join("B/Things/B.T.xml").exists());
        assert!(!temp.path().join("A/Things/B.T.xml").exists());
    }

    #[test]
    fn a_failure_after_the_files_are_written_says_how_to_finish() {
        let temp = tempfile::tempdir().unwrap();
        // No profile: the baseline step cannot run once the files are there.
        let remote = Fake(BTreeMap::from([("P".to_string(), export("P", "P.T"))]));
        let error = execute(
            &remote,
            Request {
                root: temp.path().to_path_buf(),
                projects: vec!["P".into()],
                apply: true,
                missing: false,
                profile: "missing".into(),
            },
        )
        .unwrap_err();
        assert!(matches!(error, Error::Unfinished { .. }), "{error}");
        let message = error.to_string();
        assert!(
            message.contains("the repository was written")
                && message.contains("twaco extract --all")
                && message.contains("twaco entity status --all --record"),
            "{message}"
        );
        assert!(temp.path().join("Things/P.T.xml").exists());
    }

    /// The project export, and the server's own copy of each entity by `Collection/Name`.
    struct Members(
        Vec<u8>,
        BTreeMap<String, Vec<u8>>,
        std::sync::atomic::AtomicUsize,
        bool,
        BTreeSet<String>,
        Option<MemberReplies>,
    );

    struct MemberReplies {
        keys: Vec<String>,
        completed: std::sync::Mutex<Vec<String>>,
        ready: std::sync::Condvar,
    }

    impl MemberReplies {
        fn complete(&self, key: &str) {
            let index = self
                .keys
                .iter()
                .position(|k| k == key)
                .expect("unexpected read");
            let completed = self.completed.lock().unwrap();
            let (mut completed, timeout) = self
                .ready
                .wait_timeout_while(completed, std::time::Duration::from_secs(5), |done| {
                    done.len() < self.keys.len() - index - 1
                })
                .unwrap();
            assert!(!timeout.timed_out(), "member comparisons must overlap");
            completed.push(key.to_string());
            self.ready.notify_all();
        }
    }

    impl Members {
        fn new(export: Vec<u8>, entities: BTreeMap<String, Vec<u8>>) -> Self {
            Self(
                export,
                entities,
                std::sync::atomic::AtomicUsize::new(0),
                false,
                BTreeSet::new(),
                None,
            )
        }
        fn reads(&self) -> usize {
            self.2.load(std::sync::atomic::Ordering::SeqCst)
        }
    }
    impl export::Remote for Members {
        fn export_xml(
            &self,
            _: Option<&str>,
            _: Option<&str>,
            _: Option<&str>,
        ) -> Result<Vec<u8>, super::super::server::ServerError> {
            Ok(self.0.clone())
        }
        fn source_control(
            &self,
            _: &str,
            _: &Value,
        ) -> Result<Option<Value>, super::super::server::ServerError> {
            unreachable!("init --from-server only reads Exporter")
        }
    }
    impl push::Remote for Members {
        fn fetch(
            &self,
            key: &super::super::entity::key::EntityKey,
        ) -> Result<Option<Vec<u8>>, super::super::server::ServerError> {
            self.2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if let Some(replies) = &self.5 {
                replies.complete(&key.to_string());
            }
            if self.3 || self.4.contains(&key.to_string()) {
                return Err(super::super::server::ServerError::Http {
                    method: super::super::server::Method::Get,
                    status: 403,
                    url: key.to_string(),
                    body: String::new(),
                });
            }
            Ok(self.1.get(&key.to_string()).cloned())
        }
        fn import(&self, _: &str, _: &[u8]) -> Result<(), super::super::server::ServerError> {
            unreachable!("init --from-server never imports")
        }
    }
    impl super::super::imports::Remote for Members {
        fn exists(
            &self,
            _: &super::super::entity::key::EntityKey,
        ) -> Result<bool, super::super::server::ServerError> {
            Ok(false)
        }
        fn import_file(
            &self,
            _: &str,
            _: &[u8],
            _: bool,
            _: bool,
        ) -> Result<(), super::super::server::ServerError> {
            unreachable!()
        }
        fn source_control(
            &self,
            _: &str,
            _: &Value,
        ) -> Result<Option<Value>, super::super::server::ServerError> {
            unreachable!()
        }
    }
    impl localization::Remote for Members {
        fn tables(&self) -> Result<Vec<String>, super::super::server::ServerError> {
            Ok(Vec::new())
        }
        fn tokens(
            &self,
            _: &str,
        ) -> Result<Vec<localization::Token>, super::super::server::ServerError> {
            Ok(Vec::new())
        }
        fn header(
            &self,
            _: &str,
        ) -> Result<localization::Header, super::super::server::ServerError> {
            Ok(localization::Header::default())
        }
        fn delete_token(&self, _: &str, _: &str) -> Result<(), super::super::server::ServerError> {
            unreachable!()
        }
    }

    fn concurrent_members(failures: &[&str]) -> Members {
        let mut xml = String::from("<Entities>");
        let mut each = BTreeMap::new();
        for (collection, tag) in [("Groups", "Group"), ("Organizations", "Organization")] {
            xml.push_str(&format!("<{collection}>"));
            let (start, end) = if tag == "Organization" {
                (
                    "<OrganizationalUnits><OrganizationalUnit name=\"Unit\">",
                    "</OrganizationalUnit></OrganizationalUnits>",
                )
            } else {
                ("", "")
            };
            for name in ["P.A", "P.B"] {
                xml.push_str(&format!(
                    "<{tag} name=\"{name}\" projectName=\"P\">{start}<Members/>{end}</{tag}>"
                ));
                each.insert(
                    format!("{collection}/{name}"),
                    format!("<Entities><{collection}><{tag} name=\"{name}\" projectName=\"P\">{start}<Members><Member name=\"user\" type=\"User\"/></Members>{end}</{tag}></{collection}></Entities>").into_bytes(),
                );
            }
            xml.push_str(&format!(
                "<{tag} name=\"P.Covered\" projectName=\"P\"/><{tag} name=\"P.Foreign\" projectName=\"Q\"/></{collection}>"
            ));
        }
        xml.push_str("<Things><Thing name=\"P.T\" projectName=\"P\"/></Things></Entities>");
        let keys = each.keys().cloned().collect();
        let mut remote = Members::new(xml.into_bytes(), each);
        remote.4 = failures.iter().map(|key| key.to_string()).collect();
        remote.5 = Some(MemberReplies {
            keys,
            completed: std::sync::Mutex::new(Vec::new()),
            ready: std::sync::Condvar::new(),
        });
        remote
    }

    fn member_request(root: &Path, missing: bool) -> Request {
        profile(root);
        std::fs::write(
            root.join("twaco.toml"),
            format!(
                "[[project]]\nname = \"{}\"\n\n[[profiles.default.server_owned]]\nentities = [\"Groups/P.Covered\", \"Organizations/P.Covered\"]\nparts = [\"members\"]\n",
                if missing { "P" } else { "Existing" }
            ),
        )
        .unwrap();
        Request {
            root: root.to_path_buf(),
            projects: vec!["P".into()],
            apply: false,
            missing,
            profile: "default".into(),
        }
    }

    fn assert_reverse_replies(remote: &Members) {
        let replies = remote.5.as_ref().unwrap();
        assert_eq!(
            *replies.completed.lock().unwrap(),
            replies.keys.iter().rev().cloned().collect::<Vec<_>>()
        );
        assert_eq!(remote.reads(), 4);
    }

    #[test]
    fn concurrent_member_comparisons_keep_rule_and_note_order() {
        let temp = tempfile::tempdir().unwrap();
        let remote = concurrent_members(&[]);
        let plan = execute(&remote, member_request(temp.path(), false)).unwrap();
        assert_reverse_replies(&remote);
        let ordered = "Groups/P.A, Groups/P.B, Organizations/P.A, Organizations/P.B";
        assert!(plan.notes.iter().any(|note| note.starts_with(ordered)));
        assert!(plan.toml.contains(
            "entities = [\"Groups/P.A\", \"Groups/P.B\", \"Organizations/P.A\", \"Organizations/P.B\"]"
        ));
        let mut immediate = concurrent_members(&[]);
        immediate.5 = None;
        let expected = execute(&immediate, member_request(temp.path(), false)).unwrap();
        assert_eq!(plan.notes, expected.notes);
        assert_eq!(plan.toml, expected.toml);
    }

    #[test]
    fn concurrent_member_comparisons_return_the_first_error_without_writing() {
        let temp = tempfile::tempdir().unwrap();
        let mut remote = concurrent_members(&["Groups/P.A", "Organizations/P.B"]);
        remote.0 = String::from_utf8(remote.0)
            .unwrap()
            .replace(
                "</Things>",
                "<Thing name=\"P:Invalid\" projectName=\"P\"/></Things>",
            )
            .into_bytes();
        let mut request = member_request(temp.path(), false);
        let before = std::fs::read(temp.path().join("twaco.toml")).unwrap();
        request.apply = true;
        let error = execute(&remote, request).unwrap_err();
        assert_reverse_replies(&remote);
        let Error::Export { project, why } = error else {
            panic!("expected an export error");
        };
        assert_eq!(project, "P");
        assert_eq!(
            why,
            super::super::server::ServerError::Http {
                method: super::super::server::Method::Get,
                status: 403,
                url: "Groups/P.A".into(),
                body: String::new(),
            }
            .to_string()
        );
        assert_eq!(
            std::fs::read(temp.path().join("twaco.toml")).unwrap(),
            before
        );
        assert!(!temp.path().join("P").exists());
        assert!(!temp.path().join("src").exists());
        assert!(!temp.path().join(".twaco/baseline").exists());
    }

    #[test]
    fn concurrent_member_comparisons_with_missing_note_failures_and_continue() {
        let temp = tempfile::tempdir().unwrap();
        let failures = ["Groups/P.A", "Organizations/P.A"];
        let mut remote = concurrent_members(&failures);
        let request = member_request(temp.path(), true);
        let existing = "<Group name=\"P.Existing\" projectName=\"P\"/>";
        remote.0 = String::from_utf8(remote.0)
            .unwrap()
            .replace("</Groups>", &format!("{existing}</Groups>"))
            .into_bytes();
        std::fs::create_dir_all(temp.path().join("Groups")).unwrap();
        std::fs::write(
            temp.path().join("Groups/P.Existing.xml"),
            format!("<Entities><Groups>{existing}</Groups></Entities>"),
        )
        .unwrap();
        let before = std::fs::read_to_string(temp.path().join("twaco.toml")).unwrap();
        let plan = execute(&remote, request).unwrap();
        assert_reverse_replies(&remote);
        assert_eq!(plan.toml, before);
        assert_eq!(plan.entities.get("Groups"), Some(&3));
        assert_eq!(plan.entities.get("Organizations"), Some(&3));
        let notes: Vec<_> = plan.notes.iter().map(String::as_str).collect();
        assert!(notes[0].starts_with("could not compare the members of Groups/P.A "));
        assert_eq!(
            notes[1],
            "skipped Groups/P.Foreign: it declares projectName \"Q\""
        );
        assert!(notes[2].starts_with("could not compare the members of Organizations/P.A "));
        assert_eq!(
            notes[3],
            "skipped Organizations/P.Foreign: it declares projectName \"Q\""
        );
        assert!(notes[4].starts_with("Groups/P.B, Organizations/P.B differ"));
        let mut immediate = concurrent_members(&failures);
        immediate.0 = remote.0.clone();
        immediate.5 = None;
        let expected = execute(&immediate, member_request(temp.path(), true)).unwrap();
        assert_eq!(plan.notes, expected.notes);
    }

    #[test]
    fn a_group_whose_user_members_the_export_leaves_out_keeps_them_on_the_server() {
        let temp = tempfile::tempdir().unwrap();
        profile(temp.path());
        let group = |name: &str, members: &str| {
            format!("<Group name=\"{name}\" projectName=\"P\"><Members><Members>{members}</Members></Members></Group>")
        };
        let wrap = |inner: String| format!("<Entities><Groups>{inner}</Groups></Entities>");
        let in_group = "<Member name=\"P.Other_UG\" type=\"Group\"/>";
        let user = "<Member name=\"someone\" type=\"User\"/>";
        let remote = Members::new(
            wrap(group("P.Editors_UG", "") + group("P.Admin_UG", in_group).as_str()).into_bytes(),
            BTreeMap::from([
                (
                    "Groups/P.Editors_UG".to_string(),
                    wrap(group("P.Editors_UG", user)).into_bytes(),
                ),
                (
                    "Groups/P.Admin_UG".to_string(),
                    wrap(group("P.Admin_UG", in_group)).into_bytes(),
                ),
            ]),
        );
        let outcome = execute(
            &remote,
            Request {
                root: temp.path().to_path_buf(),
                projects: vec!["P".into()],
                apply: true,
                missing: false,
                profile: "default".into(),
            },
        )
        .unwrap();
        assert!(outcome.not_in_sync.is_empty(), "{:?}", outcome.not_in_sync);
        assert_eq!(outcome.recorded, 2);
        assert!(
            outcome.toml.contains(
                "[[server_owned]]\nentities = [\"Groups/P.Editors_UG\"]\nparts = [\"members\"]\n"
            ),
            "{}",
            outcome.toml
        );
    }

    fn thing_with_value(name: &str, value: &str) -> String {
        format!("<Thing name=\"{name}\" projectName=\"P\"><ThingProperties><Temp>{value}</Temp></ThingProperties></Thing>")
    }

    #[test]
    fn things_whose_values_move_between_two_reads_are_proposed_as_server_owned() {
        let temp = tempfile::tempdir().unwrap();
        profile(temp.path());
        let wrap = |inner: String| format!("<Entities><Things>{inner}</Things></Entities>");
        let remote = Members::new(
            wrap(thing_with_value("P.Sim", "1") + thing_with_value("P.Still", "1").as_str())
                .into_bytes(),
            BTreeMap::from([
                (
                    "Things/P.Sim".to_string(),
                    wrap(thing_with_value("P.Sim", "2")).into_bytes(),
                ),
                (
                    "Things/P.Still".to_string(),
                    wrap(thing_with_value("P.Still", "1")).into_bytes(),
                ),
            ]),
        );
        let request = |missing| Request {
            root: temp.path().to_path_buf(),
            projects: vec!["P".into()],
            apply: false,
            missing,
            profile: "default".into(),
        };
        let plan = execute(&remote, request(false)).unwrap();
        assert!(
            plan.toml.contains(
                "[[server_owned]]\nentities = [\"Things/P.Sim\"]\nparts = [\"property-values\"]"
            ),
            "{}",
            plan.toml
        );
        assert!(!plan.toml.contains("P.Still\"]"), "{}", plan.toml);
        assert!(
            plan.notes
                .iter()
                .any(|note| note.starts_with("Things/P.Sim changed property values")),
            "{:?}",
            plan.notes
        );
    }

    #[test]
    fn a_tag_vocabulary_is_adopted_from_the_export() {
        let temp = tempfile::tempdir().unwrap();
        profile(temp.path());
        let remote = Members::new(
            b"<Entities><DataTags><DataTagVocabulary name=\"P.Data\" projectName=\"P\" isDynamic=\"true\"/></DataTags><ModelTags><ModelTagVocabulary name=\"P.Model\" projectName=\"P\" isDynamic=\"true\"/></ModelTags></Entities>".to_vec(),
            BTreeMap::new(),
        );
        let plan = execute(
            &remote,
            Request {
                root: temp.path().to_path_buf(),
                projects: vec!["P".into()],
                apply: true,
                missing: false,
                profile: "default".into(),
            },
        )
        .unwrap();
        assert_eq!(
            plan.entities.get("DataTags"),
            Some(&1),
            "{:?}",
            plan.entities
        );
        assert!(temp.path().join("DataTags/P.Data.xml").exists());
        assert!(temp.path().join("ModelTags/P.Model.xml").exists());
    }

    #[test]
    fn missing_names_the_members_rule_a_new_group_needs_and_leaves_twaco_toml_alone() {
        let temp = tempfile::tempdir().unwrap();
        profile(temp.path());
        let before = "[[project]]\nname = \"P\"\n";
        std::fs::write(temp.path().join("twaco.toml"), before).unwrap();
        let group = |name: &str, members: &str| {
            format!("<Group name=\"{name}\" projectName=\"P\"><Members><Members>{members}</Members></Members></Group>")
        };
        let wrap = |inner: String| format!("<Entities><Groups>{inner}</Groups></Entities>");
        let user = "<Member name=\"someone\" type=\"User\"/>";
        let remote = Members::new(
            wrap(group("P.Editors_UG", "") + group("P.Night Shift_UG", "").as_str()).into_bytes(),
            BTreeMap::from([
                (
                    "Groups/P.Editors_UG".to_string(),
                    wrap(group("P.Editors_UG", user)).into_bytes(),
                ),
                (
                    "Groups/P.Night Shift_UG".to_string(),
                    wrap(group("P.Night Shift_UG", user)).into_bytes(),
                ),
            ]),
        );
        let request = |profile: &str| Request {
            root: temp.path().to_path_buf(),
            projects: vec!["P".into()],
            apply: false,
            missing: true,
            profile: profile.into(),
        };
        let plan = execute(&remote, request("default")).unwrap();
        assert_eq!(plan.toml, before);
        let note = plan
            .notes
            .iter()
            .find(|note| note.contains("[[server_owned]]"))
            .unwrap_or_else(|| panic!("{:?}", plan.notes));
        // A name with a space becomes a pattern twaco.toml accepts, and the note says why.
        let block = &note[note.find("\n# Membership").expect("the rule block")..];
        assert!(
            block.contains(
                "entities = [\"Groups/P.Editors_UG\", \"Groups/P.Night*Shift_UG\"]\nparts = [\"members\"]"
            ),
            "{note}"
        );
        assert!(note.contains("* stands for them"), "{note}");
        std::fs::write(temp.path().join("twaco.toml"), format!("{before}{block}\n")).unwrap();
        let pasted = crate::core::config::Solution::load(&temp.path().join("twaco.toml")).unwrap();
        assert!(pasted.server_owned[0].matches("Groups", "P.Night Shift_UG"));

        // Once a rule of the profile covers both groups, they are neither read nor named.
        let covered = format!(
            "{before}\n[[profiles.qa.server_owned]]\nentities = [\"Groups/P.*\"]\nparts = [\"members\"]\n"
        );
        std::fs::write(temp.path().join("twaco.toml"), &covered).unwrap();
        std::fs::copy(
            temp.path().join(".twaco/profiles/default.toml"),
            temp.path().join(".twaco/profiles/qa.toml"),
        )
        .unwrap();
        let reads = remote.reads();
        let plan = execute(&remote, request("qa")).unwrap();
        assert_eq!(remote.reads(), reads, "a covered group is not read");
        assert!(
            !plan.notes.iter().any(|note| note.contains("server_owned")),
            "{:?}",
            plan.notes
        );
        // Another profile has no such rule.
        let plan = execute(&remote, request("default")).unwrap();
        assert!(
            plan.notes
                .iter()
                .any(|note| note.contains("[[server_owned]]")),
            "{:?}",
            plan.notes
        );
    }

    #[test]
    fn missing_notes_a_member_comparison_it_could_not_make_and_carries_on() {
        let temp = tempfile::tempdir().unwrap();
        profile(temp.path());
        std::fs::write(
            temp.path().join("twaco.toml"),
            "[[project]]\nname = \"P\"\n",
        )
        .unwrap();
        let mut remote = Members::new(
            b"<Entities><Groups><Group name=\"P.Editors_UG\" projectName=\"P\"></Group></Groups></Entities>".to_vec(),
            BTreeMap::new(),
        );
        remote.3 = true;
        let plan = execute(
            &remote,
            Request {
                root: temp.path().to_path_buf(),
                projects: vec!["P".into()],
                apply: false,
                missing: true,
                profile: "default".into(),
            },
        )
        .unwrap();
        assert_eq!(plan.entities.get("Groups"), Some(&1));
        assert!(
            plan.notes
                .iter()
                .any(|note| note.contains("could not compare the members of Groups/P.Editors_UG")),
            "{:?}",
            plan.notes
        );
    }

    #[test]
    fn several_projects_get_separate_entity_roots() {
        let temp = tempfile::tempdir().unwrap();
        profile(temp.path());
        let remote = Fake(BTreeMap::from([
            ("A".to_string(), export("A", "A.T")),
            ("B".to_string(), export("B", "B.T")),
        ]));
        execute(
            &remote,
            Request {
                root: temp.path().to_path_buf(),
                projects: vec!["A".into(), "B".into()],
                apply: true,
                missing: false,
                profile: "default".into(),
            },
        )
        .unwrap();
        let toml = std::fs::read_to_string(temp.path().join("twaco.toml")).unwrap();
        assert!(
            toml.contains("[lint]\nextends = [\"platform-v1\"]"),
            "{toml}"
        );
        assert!(temp.path().join("A/Things/A.T.xml").exists());
        assert!(temp.path().join("B/Things/B.T.xml").exists());
        assert!(temp.path().join("src/A.T/services/S/script.js").exists());
    }

    #[test]
    fn instance_permission_children_survive_init() {
        let temp = tempfile::tempdir().unwrap();
        profile(temp.path());
        let entity = "<Entities><ThingTemplates><ThingTemplate name=\"A.TT\" projectName=\"A\" baseThingTemplate=\"GenericThing\"><DesignTimePermissions><Create/><Read/><Update/><Delete/><Metadata/></DesignTimePermissions><InstanceDesignTimePermissions><Create/><Delete/><Update/><Read/><Metadata/></InstanceDesignTimePermissions><InstanceRunTimePermissions/></ThingTemplate></ThingTemplates></Entities>";
        let remote = Fake(BTreeMap::from([(
            "A".to_string(),
            entity.as_bytes().to_vec(),
        )]));
        execute(
            &remote,
            Request {
                root: temp.path().to_path_buf(),
                projects: vec!["A".into()],
                apply: true,
                missing: false,
                profile: "default".into(),
            },
        )
        .unwrap();
        let written = std::fs::read_to_string(temp.path().join("ThingTemplates/A.TT.xml")).unwrap();
        let block = written
            .split("<InstanceDesignTimePermissions>")
            .nth(1)
            .and_then(|rest| rest.split("</InstanceDesignTimePermissions>").next())
            .unwrap_or_else(|| panic!("{written}"));
        for child in ["Create", "Delete", "Update", "Read", "Metadata"] {
            assert!(
                block.contains(&format!("<{child}")),
                "{child} lost: {written}"
            );
        }
    }

    fn project_export(project: &str, needs: &[&str]) -> Vec<u8> {
        let list = needs
            .iter()
            .map(|name| format!("{name}:1.0.0"))
            .collect::<Vec<_>>()
            .join(",");
        format!("<Entities><Projects><Project name=\"{project}\" projectName=\"{project}\" dependsOn='{{\"projects\":\"{list}\"}}'/></Projects></Entities>").into_bytes()
    }

    #[test]
    fn a_dependency_cycle_on_the_server_is_written_without_the_edges_that_close_it() {
        let temp = tempfile::tempdir().unwrap();
        profile(temp.path());
        // Three projects: Acme.App and Acme.Docs need Acme.Core, which needs both back.
        let remote = Fake(BTreeMap::from([
            (
                "Acme.App".to_string(),
                project_export("Acme.App", &["Acme.Core"]),
            ),
            (
                "Acme.Docs".to_string(),
                project_export("Acme.Docs", &["Acme.Core"]),
            ),
            (
                "Acme.Core".to_string(),
                project_export("Acme.Core", &["Acme.App", "Acme.Docs"]),
            ),
        ]));
        let outcome = execute(
            &remote,
            Request {
                root: temp.path().to_path_buf(),
                projects: vec!["Acme.App".into(), "Acme.Docs".into(), "Acme.Core".into()],
                apply: true,
                missing: false,
                profile: "default".into(),
            },
        )
        .unwrap();
        let toml = std::fs::read_to_string(temp.path().join("twaco.toml")).unwrap();
        let config = toml::from_str::<toml::Value>(&toml).unwrap();
        let depends = |name: &str| -> Vec<String> {
            config["project"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["name"].as_str() == Some(name))
                .and_then(|p| p.get("depends_on"))
                .map(|d| {
                    d.as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_str().unwrap().to_string())
                        .collect()
                })
                .unwrap_or_default()
        };
        assert_eq!(depends("Acme.App"), ["Acme.Core"]);
        assert_eq!(depends("Acme.Docs"), ["Acme.Core"]);
        assert!(depends("Acme.Core").is_empty(), "{toml}");
        assert!(
            toml.contains("# The server also lists Acme.App, Acme.Docs here"),
            "{toml}"
        );
        // The written solution has a deploy order, and the note names a real cycle.
        let solution =
            crate::core::config::Solution::load(&temp.path().join("twaco.toml")).unwrap();
        solution.deploy_order().unwrap();
        let notes = outcome.notes.join(
            "
",
        );
        assert!(
            notes.contains("Acme.Core -> Acme.App -> Acme.Core"),
            "{notes}"
        );
    }

    fn template(project: &str, name: &str, base: &str) -> String {
        format!("<ThingTemplate name=\"{name}\" projectName=\"{project}\" baseThingTemplate=\"{base}\"/>")
    }

    fn project_with(project: &str, needs: &[&str], templates: &[String]) -> Vec<u8> {
        let head = String::from_utf8(project_export(project, needs)).unwrap();
        head.replace(
            "</Entities>",
            &format!(
                "<ThingTemplates>{}</ThingTemplates></Entities>",
                templates.concat()
            ),
        )
        .into_bytes()
    }

    #[test]
    fn a_cycle_is_broken_at_the_edge_whose_entities_name_the_least() {
        // An umbrella app built on two kits, which the server also lists as depending back on it.
        // The app has more dependencies, but its entities are the ones that use the others'.
        let temp = tempfile::tempdir().unwrap();
        profile(temp.path());
        let remote = Fake(BTreeMap::from([
            (
                "Acme.Suite".to_string(),
                project_with(
                    "Acme.Suite",
                    &["Acme.Mu", "Acme.Ui"],
                    &[
                        template("Acme.Suite", "Acme.Suite.A", "Acme.Mu.TT"),
                        template("Acme.Suite", "Acme.Suite.B", "Acme.Ui.TT"),
                        template("Acme.Suite", "Acme.Suite.C", "Acme.Ui.Other"),
                    ],
                ),
            ),
            (
                "Acme.Mu".to_string(),
                project_with(
                    "Acme.Mu",
                    &["Acme.Suite"],
                    &[template("Acme.Mu", "Acme.Mu.TT", "GenericThing")],
                ),
            ),
            (
                "Acme.Ui".to_string(),
                project_with(
                    "Acme.Ui",
                    &["Acme.Suite"],
                    &[
                        template("Acme.Ui", "Acme.Ui.TT", "GenericThing"),
                        template("Acme.Ui", "Acme.Ui.Other", "GenericThing"),
                    ],
                ),
            ),
        ]));
        let outcome = execute(
            &remote,
            Request {
                root: temp.path().to_path_buf(),
                projects: vec!["Acme.Suite".into(), "Acme.Mu".into(), "Acme.Ui".into()],
                apply: true,
                missing: false,
                profile: "default".into(),
            },
        )
        .unwrap();
        let solution =
            crate::core::config::Solution::load(&temp.path().join("twaco.toml")).unwrap();
        let depends = |name: &str| solution.project(name).unwrap().depends_on.clone();
        assert_eq!(depends("Acme.Suite"), ["Acme.Mu", "Acme.Ui"]);
        assert!(depends("Acme.Mu").is_empty());
        assert!(depends("Acme.Ui").is_empty());
        solution.deploy_order().unwrap();
        let notes = outcome.notes.join(
            "
",
        );
        assert!(
            notes.contains("leaves Acme.Suite out of the depends_on of Acme.Ui (0 references)")
                && notes.contains("keeps Acme.Suite -> Acme.Ui (2 references)")
                && notes.contains("if this is backwards"),
            "{notes}"
        );
    }

    #[test]
    fn the_cycle_error_names_a_real_path_and_the_edge_to_remove() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(
            temp.path().join("twaco.toml"),
            "[solution]
name = \"S\"

[[project]]
name = \"A\"
root = \"A\"
depends_on = [\"C\"]

[[project]]
name = \"B\"
root = \"B\"
depends_on = [\"C\"]

[[project]]
name = \"C\"
root = \"C\"
depends_on = [\"A\", \"B\"]
",
        )
        .unwrap();
        let solution =
            crate::core::config::Solution::load(&temp.path().join("twaco.toml")).unwrap();
        let text = solution.deploy_order().unwrap_err().to_string();
        assert!(text.contains("cycle: A -> C -> A."), "{text}");
        assert!(
            text.contains("\"A\" from the depends_on of \"C\""),
            "{text}"
        );
    }
}

/// The exit criterion: the bundled corpus, as the server's Exporter presents it, comes back as the
/// corpus itself.
#[cfg(test)]
mod corpus_tests {
    use super::*;
    use crate::core::scan::{self, Kind};
    use serde_json::Value;

    /// The project export, and each entity's own export by `Collection/Name`.
    struct Server(Vec<u8>, BTreeMap<String, Vec<u8>>);
    impl push::Remote for Server {
        fn fetch(
            &self,
            key: &super::super::entity::key::EntityKey,
        ) -> Result<Option<Vec<u8>>, super::super::server::ServerError> {
            Ok(self.1.get(&key.to_string()).cloned())
        }
        fn import(&self, _: &str, _: &[u8]) -> Result<(), super::super::server::ServerError> {
            unreachable!("init --from-server never imports")
        }
    }
    impl export::Remote for Server {
        fn export_xml(
            &self,
            _: Option<&str>,
            _: Option<&str>,
            _: Option<&str>,
        ) -> Result<Vec<u8>, super::super::server::ServerError> {
            Ok(self.0.clone())
        }
        fn source_control(
            &self,
            _: &str,
            _: &Value,
        ) -> Result<Option<Value>, super::super::server::ServerError> {
            unreachable!("init --from-server only reads Exporter")
        }
    }
    impl super::super::imports::Remote for Server {
        fn exists(
            &self,
            _: &super::super::entity::key::EntityKey,
        ) -> Result<bool, super::super::server::ServerError> {
            Ok(false)
        }
        fn import_file(
            &self,
            _: &str,
            _: &[u8],
            _: bool,
            _: bool,
        ) -> Result<(), super::super::server::ServerError> {
            unreachable!()
        }
        fn source_control(
            &self,
            _: &str,
            _: &Value,
        ) -> Result<Option<Value>, super::super::server::ServerError> {
            unreachable!()
        }
    }
    impl localization::Remote for Server {
        fn tables(&self) -> Result<Vec<String>, super::super::server::ServerError> {
            Ok(Vec::new())
        }
        fn tokens(
            &self,
            _: &str,
        ) -> Result<Vec<localization::Token>, super::super::server::ServerError> {
            Ok(Vec::new())
        }
        fn header(
            &self,
            _: &str,
        ) -> Result<localization::Header, super::super::server::ServerError> {
            Ok(localization::Header::default())
        }
        fn delete_token(&self, _: &str, _: &str) -> Result<(), super::super::server::ServerError> {
            unreachable!()
        }
    }

    fn corpus() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/corpus/acme-orders")
    }

    fn files(root: &Path, skip: &[&str]) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut pending = vec![root.to_path_buf()];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if skip.contains(&name.as_str()) || name.starts_with('.') {
                    continue;
                }
                if path.is_dir() {
                    pending.push(path);
                } else {
                    out.push(path.strip_prefix(root).unwrap().to_path_buf());
                }
            }
        }
        out.sort();
        out
    }

    /// One entity element as the Exporter writes it: no whitespace between tags, attributes on
    /// one line, CDATA as it is, and the metadata a live export carries.
    fn exporter(entity: &[u8]) -> Vec<u8> {
        let tokens = scan::tokenize(entity).unwrap();
        let mut out = Vec::new();
        let mut at = 0;
        while at < tokens.len() {
            let t = &tokens[at];
            match t.kind {
                Kind::Text if t.span.of(entity).iter().all(u8::is_ascii_whitespace) => {}
                Kind::Start | Kind::Empty => {
                    out.push(b'<');
                    out.extend_from_slice(t.name.of(entity));
                    for a in scan::attributes(entity, t).unwrap() {
                        out.push(b' ');
                        out.extend_from_slice(&entity[a.name.start..a.value.end + 1]);
                    }
                    if at == 0 {
                        out.extend_from_slice(b" lastModifiedDate=\"0\"");
                    }
                    if t.kind == Kind::Empty {
                        out.extend_from_slice(b"/>");
                    } else {
                        out.push(b'>');
                    }
                }
                Kind::End if at == tokens.len() - 1 => {
                    out.extend_from_slice(b"<Owner>Acme.Exporter</Owner>");
                    out.extend_from_slice(t.span.of(entity));
                }
                _ => out.extend_from_slice(t.span.of(entity)),
            }
            at += 1;
        }
        out
    }

    /// The corpus's entities as one project export, grouped by collection, and each alone.
    fn project_export() -> Server {
        let mut by_collection: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut each = BTreeMap::new();
        for relative in files(&corpus(), &["src", "dist"]) {
            let bytes = std::fs::read(corpus().join(&relative)).unwrap();
            let Ok(info) = entity::parse(&bytes) else {
                continue;
            };
            let tokens = scan::tokenize(&bytes).unwrap();
            let at = tokens
                .iter()
                .position(|t| {
                    matches!(t.kind, Kind::Start | Kind::Empty)
                        && scan::attribute(&bytes, t, "name")
                            .ok()
                            .flatten()
                            .is_some_and(|v| {
                                scan::decode_entities(std::str::from_utf8(v.of(&bytes)).unwrap())
                                    == info.name
                            })
                })
                .unwrap();
            let end = scan::element_end_in(&tokens, &bytes, at).unwrap();
            let span = scan::Span::new(tokens[at].span.start, tokens[end].span.end);
            let flat = exporter(span.of(&bytes));
            each.insert(
                format!("{}/{}", info.collection, info.name),
                [
                    format!("<Entities><{}>", info.collection).into_bytes(),
                    flat.clone(),
                    format!("</{}></Entities>", info.collection).into_bytes(),
                ]
                .concat(),
            );
            by_collection
                .entry(info.collection)
                .or_default()
                .extend(flat);
        }
        let mut out =
            b"<Entities majorVersion=\"10\" minorVersion=\"1\" universal=\"password\">".to_vec();
        for (collection, entities) in by_collection {
            out.extend_from_slice(format!("<{collection}>").as_bytes());
            out.extend(entities);
            out.extend_from_slice(format!("</{collection}>").as_bytes());
        }
        out.extend_from_slice(b"</Entities>");
        Server(out, each)
    }

    /// What the server exports of the corpus comes back as the same files: every entity holds
    /// what the corpus file holds (so its baseline records), in the layout adopt gives a new
    /// entity, stable under another layout pass; every sidecar is the corpus's, byte for byte; and
    /// twaco.toml is what `twaco init` proposes for the files.
    #[test]
    fn the_corpus_exported_by_a_server_comes_back_as_the_corpus() {
        let temp = tempfile::tempdir().unwrap();
        super::tests::profile(temp.path());
        let outcome = execute(
            &project_export(),
            Request {
                root: temp.path().to_path_buf(),
                projects: vec!["Acme.Orders".into()],
                apply: true,
                missing: false,
                profile: "default".into(),
            },
        )
        .unwrap();
        // The baseline step itself finds every entity in sync with what the server holds.
        assert!(outcome.not_in_sync.is_empty(), "{:?}", outcome.not_in_sync);
        assert_eq!(outcome.recorded, outcome.entities.values().sum::<usize>());
        let source = files(&corpus(), &["twaco.toml", "network-assets.csv"]);
        let written = files(
            temp.path(),
            &["twaco.toml", "AGENTS.md", "CLAUDE.md", ".gitignore"],
        );
        assert_eq!(written, source, "the same files");
        let mut differ = Vec::new();
        for relative in &source {
            let ours = std::fs::read(corpus().join(relative)).unwrap();
            let theirs = std::fs::read(temp.path().join(relative)).unwrap();
            if relative.starts_with("src") {
                if theirs != ours {
                    differ.push(format!("sidecar differs: {}", relative.display()));
                }
                continue;
            }
            // In sync with what the server exported, so its baseline records.
            let info = entity::parse(&ours).unwrap();
            let key = adopt::EntityRef {
                collection: info.collection.clone(),
                name: info.name.clone(),
            };
            let exported = [
                format!("<Entities><{}>", info.collection).into_bytes(),
                exporter(&adopt::raw_entity_bytes(&ours, &key).unwrap()),
                format!("</{}></Entities>", info.collection).into_bytes(),
            ]
            .concat();
            if normalise::hash(&theirs).unwrap() != normalise::hash(&exported).unwrap() {
                differ.push(format!(
                    "not in sync with the export: {}",
                    relative.display()
                ));
            }
            let info = entity::parse(&theirs).unwrap();
            let raw = adopt::raw_entity_bytes(
                &theirs,
                &adopt::EntityRef {
                    collection: info.collection.clone(),
                    name: info.name.clone(),
                },
            )
            .unwrap();
            if layout::entity(&raw, Some(&raw), false).unwrap() != raw {
                differ.push(format!("layout not stable: {}", relative.display()));
            }
        }
        assert!(differ.is_empty(), "{differ:#?}");
        assert_eq!(
            std::fs::read_to_string(temp.path().join("twaco.toml")).unwrap(),
            init::propose(temp.path()).toml
        );
    }
}
