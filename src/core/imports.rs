//! Imports, as Composer's Import/Export dialog makes them.
//!
//! A file goes through the `Importer`, which has no validate mode, so twaco's plan is its own:
//! which entities the file holds, and which the server already has, that the import would
//! replace. A source-control tree in a file repository goes through
//! `SourceControlFunctions.ImportSourceControlledEntities`, and its plan is the server's own
//! `DiffSourceControlledEntities`, which names every entity of the tree whose server copy
//! differs. Both are plans unless applied.

use super::codes::{Coded, ErrorCode};
use super::entity::key::{EntityKey, ServiceTarget};
use super::progress::{self, Progress, NONE};
use super::server::{Client, ServerError};
use super::server_owned;
use serde_json::{json, Value};
use std::io::Read;
use std::time::Duration;

/// What this module asks of a server, as a trait so it is tested offline.
pub trait Remote: Sync {
    /// Whether the server has an entity.
    fn exists(&self, key: &EntityKey) -> Result<bool, ServerError>;
    fn import_file(
        &self,
        file_name: &str,
        bytes: &[u8],
        overwrite_properties: bool,
        overwrite_tables: bool,
    ) -> Result<(), ServerError>;
    fn source_control(&self, service: &str, body: &Value) -> Result<Option<Value>, ServerError>;
    /// The installed extension packages as (name, version), or `None` where the remote cannot
    /// say, which leaves a Project's `dependsOn` extensions unchecked.
    fn installed_extensions(&self) -> Result<Option<Vec<(String, String)>>, ServerError> {
        Ok(None)
    }
    /// Import-compatible Exporter XML for preserving server-owned parts.
    fn export_owned(&self, key: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
        Err(ServerError::InvalidResponse {
            method: crate::core::server::Method::Get,
            url: "Exporter".into(),
            why: format!("{key}: server-owned parts require the Exporter"),
        })
    }
}

struct OwnedExporter<'a>(&'a dyn Remote);

impl server_owned::ExportRemote for OwnedExporter<'_> {
    fn export_owned(&self, key: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
        self.0.export_owned(key)
    }
}

impl Remote for Client {
    fn exists(&self, key: &EntityKey) -> Result<bool, ServerError> {
        // The entity's own REST address, which answers 404 for a missing one, for every
        // collection; the Exporter answers 200 with an empty export instead.
        self.entity_exists(key)
    }

    fn import_file(
        &self,
        file_name: &str,
        bytes: &[u8],
        overwrite_properties: bool,
        overwrite_tables: bool,
    ) -> Result<(), ServerError> {
        Client::import_file(
            self,
            file_name,
            bytes,
            overwrite_properties,
            overwrite_tables,
        )
    }

    fn source_control(&self, service: &str, body: &Value) -> Result<Option<Value>, ServerError> {
        self.call_service(
            &ServiceTarget::platform("Resources", "SourceControlFunctions"),
            service,
            body,
            Duration::from_secs(900),
        )
    }

    fn export_owned(&self, key: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
        super::backup::Remote::export(self, key)
    }

    fn installed_extensions(&self) -> Result<Option<Vec<(String, String)>>, ServerError> {
        match super::extensions::list(self) {
            Ok(packages) => Ok(Some(
                packages
                    .into_iter()
                    .map(|package| (package.name, package.version))
                    .collect(),
            )),
            Err(super::extensions::ExtensionError::Remote(error)) => Err(error),
            Err(other) => Err(ServerError::InvalidResponse {
                method: crate::core::server::Method::Post,
                url: "GetExtensionPackageList".into(),
                why: other.to_string(),
            }),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("{0}")]
    Remote(ServerError),
    #[error("{0}")]
    Invalid(String),
}

/// Every entity an export document holds: the named children of each collection element under
/// `<Entities>`. A name that cannot address an entity (empty, `.`, `..`, or holding a `/`) is
/// refused here, before it reaches a server URL.
pub(crate) fn entities_in_xml(xml: &[u8]) -> Result<Vec<EntityKey>, ImportError> {
    use super::scan::Kind;
    let tokens =
        super::scan::tokenize(xml).map_err(|e| ImportError::Invalid(format!("not XML: {e}")))?;
    let mut depth = 0usize;
    let mut collection = String::new();
    let mut found = Vec::new();
    for token in &tokens {
        match token.kind {
            Kind::Start | Kind::Empty => {
                if depth == 1 {
                    collection = String::from_utf8_lossy(token.name.of(xml)).into_owned();
                } else if depth == 2 {
                    if let Ok(Some(name)) = super::scan::attribute(xml, token, "name") {
                        let name =
                            super::scan::decode_entities(&String::from_utf8_lossy(name.of(xml)));
                        let key = EntityKey::new(collection.clone(), name.clone()).map_err(|e| {
                            ImportError::Invalid(format!(
                                "<{collection}> holds an entity named {name:?}, which cannot be addressed ({e})"
                            ))
                        })?;
                        found.push(key);
                    }
                }
                if token.kind == Kind::Start {
                    depth += 1;
                }
            }
            Kind::End => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    if found.is_empty() {
        return Err(ImportError::Invalid(
            "it holds no entities: an export is <Entities><Things><Thing name=...>".to_string(),
        ));
    }
    Ok(found)
}

/// The most one XML entry of an import zip may expand to: far beyond any real export.
pub(crate) const MAX_ENTRY_BYTES: u64 = 512 << 20;

/// The entities of an import file: one export XML, or a zip of them (the `.xml` entries).
pub(crate) fn entities_in_file(
    file_name: &str,
    bytes: &[u8],
) -> Result<Vec<EntityKey>, ImportError> {
    entities_within(file_name, bytes, MAX_ENTRY_BYTES)
}

fn entities_within(
    file_name: &str,
    bytes: &[u8],
    limit: u64,
) -> Result<Vec<EntityKey>, ImportError> {
    let mut found = Vec::new();
    for (entry, xml) in xml_documents(file_name, bytes, limit)? {
        found.extend(entities_in_xml(&xml).map_err(|e| match &entry {
            Some(entry) => ImportError::Invalid(format!("{file_name}/{entry}: {e}")),
            None => ImportError::Invalid(format!("{file_name}: {e}")),
        })?);
    }
    if found.is_empty() {
        return Err(ImportError::Invalid(format!(
            "{file_name}: a zip with no entity XML in it"
        )));
    }
    Ok(found)
}

/// An XML document of an import file and, for a zip, the entry it came from.
type XmlDocument = (Option<String>, Vec<u8>);

/// The XML documents of an import file: the file itself, or each `.xml` entry of a zip (named).
fn xml_documents(
    file_name: &str,
    bytes: &[u8],
    limit: u64,
) -> Result<Vec<XmlDocument>, ImportError> {
    if !bytes.starts_with(b"PK") {
        return Ok(vec![(None, bytes.to_vec())]);
    }
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| ImportError::Invalid(format!("{file_name}: not a readable zip ({e})")))?;
    let mut found = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| ImportError::Invalid(format!("{file_name}: {e}")))?;
        let name = entry
            .name()
            .map_err(|e| ImportError::Invalid(format!("{file_name}: {e}")))?
            .to_string();
        if !name.to_ascii_lowercase().ends_with(".xml") {
            continue;
        }
        let mut xml = Vec::new();
        // A zip says how big an entry is, but a crafted one can lie and expand without end:
        // read at most one byte past the limit, and refuse what reaches it.
        (&mut entry)
            .take(limit + 1)
            .read_to_end(&mut xml)
            .map_err(|e| ImportError::Invalid(format!("{file_name}/{name}: {e}")))?;
        if xml.len() as u64 > limit {
            return Err(ImportError::Invalid(format!(
                "{file_name}/{name} expands to more than {limit} bytes; nothing was imported",
            )));
        }
        found.push((Some(name), xml));
    }
    Ok(found)
}

/// What a Project of an import file says it depends on: `dependsOn` is JSON,
/// `{"extensions":"Pkg:3.0.3,...","projects":"Other:1.0.0,..."}`. A Project whose `dependsOn`
/// is empty or not JSON declares nothing here.
#[derive(Debug, Default, PartialEq, Eq)]
struct Declared {
    project: String,
    /// (package, required version)
    extensions: Vec<(String, Option<String>)>,
    projects: Vec<String>,
}

fn declared_dependencies(xml: &[u8]) -> Vec<Declared> {
    use super::scan::Kind;
    let Ok(tokens) = super::scan::tokenize(xml) else {
        return Vec::new();
    };
    let mut depth = 0usize;
    let mut collection = String::new();
    let mut found = Vec::new();
    for token in &tokens {
        match token.kind {
            Kind::Start | Kind::Empty => {
                if depth == 1 {
                    collection = String::from_utf8_lossy(token.name.of(xml)).into_owned();
                } else if depth == 2 && collection == "Projects" {
                    let text = |name: &str| {
                        super::scan::attribute(xml, token, name)
                            .ok()
                            .flatten()
                            .map(|value| {
                                super::scan::decode_entities(&String::from_utf8_lossy(
                                    value.of(xml),
                                ))
                            })
                    };
                    if let (Some(project), Some(depends)) = (text("name"), text("dependsOn")) {
                        if let Ok(json) = serde_json::from_str::<Value>(&depends) {
                            let list = |field: &str| -> Vec<String> {
                                json[field]
                                    .as_str()
                                    .unwrap_or("")
                                    .split(',')
                                    .map(|item| item.trim().to_string())
                                    .filter(|item| !item.is_empty())
                                    .collect()
                            };
                            found.push(Declared {
                                project,
                                extensions: list("extensions")
                                    .into_iter()
                                    .map(|item| match item.split_once(':') {
                                        Some((name, version)) => {
                                            (name.to_string(), Some(version.to_string()))
                                        }
                                        None => (item, None),
                                    })
                                    .collect(),
                                projects: list("projects")
                                    .into_iter()
                                    .map(|item| {
                                        item.split(':').next().unwrap_or_default().to_string()
                                    })
                                    .collect(),
                            });
                        }
                    }
                }
                if token.kind == Kind::Start {
                    depth += 1;
                }
            }
            Kind::End => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    found
}

/// Refuses an import whose Projects depend on extensions or projects the server lacks: the
/// server answers HTTP 406 for each only at the end of an apply. Names every one.
fn check_project_dependencies(
    remote: &dyn Remote,
    file_name: &str,
    bytes: &[u8],
    entities: &[EntityKey],
) -> Result<(), ImportError> {
    let mut declared = Vec::new();
    for (_, xml) in xml_documents(file_name, bytes, MAX_ENTRY_BYTES)? {
        declared.extend(declared_dependencies(&xml));
    }
    if declared.is_empty() {
        return Ok(());
    }
    let mut problems = Vec::new();
    let installed = if declared.iter().any(|d| !d.extensions.is_empty()) {
        remote.installed_extensions().map_err(ImportError::Remote)?
    } else {
        None
    };
    for dependency in &declared {
        for (name, required) in &dependency.extensions {
            let Some(installed) = &installed else { break };
            match installed.iter().find(|(have, _)| have == name) {
                None => problems.push(format!(
                    "{} depends on extension {name}, which is not installed",
                    dependency.project
                )),
                Some((_, version)) => {
                    let older = required.as_ref().is_some_and(|required| {
                        super::extensions::version_order(name, version, required)
                            .is_ok_and(std::cmp::Ordering::is_lt)
                    });
                    if older {
                        problems.push(format!(
                            "{} depends on extension {name} {}, and {version} is installed",
                            dependency.project,
                            required.as_deref().unwrap_or_default()
                        ));
                    }
                }
            }
        }
        for project in &dependency.projects {
            let in_import = entities
                .iter()
                .any(|key| key.collection() == "Projects" && key.name() == project);
            if in_import {
                continue;
            }
            let on_server = match EntityKey::new("Projects", project.clone()) {
                Ok(key) => remote.exists(&key).map_err(ImportError::Remote)?,
                Err(_) => false,
            };
            if !on_server {
                problems.push(format!(
                    "{} depends on project {project}, which is neither in this import nor on the server",
                    dependency.project
                ));
            }
        }
    }
    if problems.is_empty() {
        return Ok(());
    }
    problems.sort();
    problems.dedup();
    Err(ImportError::Invalid(format!(
        "{file_name}: nothing was sent, because the server would refuse a Project here: {}; install the extension or import the project first",
        problems.join("; ")
    )))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePlan {
    pub new: Vec<EntityKey>,
    /// Entities the server has, which the import replaces.
    pub replaced: Vec<EntityKey>,
    /// Existing entities whose server-owned parts are spliced into an XML import.
    pub server_owned: Vec<ServerOwnedEntity>,
    pub applied: bool,
}

/// The owned parts an XML import carries from the server, or clears because they are encrypted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerOwnedEntity {
    pub entity: EntityKey,
    pub parts: Vec<String>,
    pub clears: Vec<String>,
    pub repository_values: Vec<String>,
}

/// The choices shared by one file import plan and its eventual send.
pub(crate) struct FileOptions<'a> {
    pub(crate) overwrite_properties: bool,
    pub(crate) overwrite_tables: bool,
    pub(crate) apply: bool,
    pub(crate) server_owned: &'a [server_owned::Rule],
}

/// Import a file: what it holds and what it would replace, and unless `apply` stop there.
/// Applied, every entity it holds must then exist on the server.
pub(crate) fn import_file(
    remote: &dyn Remote,
    file_name: &str,
    bytes: &[u8],
    overwrite_properties: bool,
    overwrite_tables: bool,
    apply: bool,
) -> Result<FilePlan, ImportError> {
    import_file_with_progress(
        remote,
        file_name,
        bytes,
        overwrite_properties,
        overwrite_tables,
        apply,
        &NONE,
    )
}

/// Like [`import_file`], and report progress: one step per entity looked up, one for the send.
pub(crate) fn import_file_with_progress(
    remote: &dyn Remote,
    file_name: &str,
    bytes: &[u8],
    overwrite_properties: bool,
    overwrite_tables: bool,
    apply: bool,
    progress: &dyn Progress,
) -> Result<FilePlan, ImportError> {
    import_file_with_server_owned_progress(
        remote,
        file_name,
        bytes,
        FileOptions {
            overwrite_properties,
            overwrite_tables,
            apply,
            server_owned: &[],
        },
        progress,
    )
}

/// Like [`import_file_with_progress`], applying the profile's server-owned rules.
pub(crate) fn import_file_with_server_owned_progress(
    remote: &dyn Remote,
    file_name: &str,
    bytes: &[u8],
    options: FileOptions<'_>,
    progress: &dyn Progress,
) -> Result<FilePlan, ImportError> {
    let entities = entities_in_file(file_name, bytes)?;
    let present = {
        let _phase = progress::phase(progress, "looking up entities", Some(entities.len() as u64));
        super::parallel::map_progress(&entities, progress, |key| {
            progress.message(&key.to_string());
            remote.exists(key)
        })
    };
    let mut plan = FilePlan {
        new: Vec::new(),
        replaced: Vec::new(),
        server_owned: Vec::new(),
        applied: false,
    };
    for (entity, present) in entities.iter().zip(present) {
        if present.map_err(ImportError::Remote)? {
            plan.replaced.push(entity.clone());
        } else {
            plan.new.push(entity.clone());
        }
    }
    check_project_dependencies(remote, file_name, bytes, &entities)?;
    let owned: Vec<_> = plan
        .replaced
        .iter()
        .map(|key| server_owned::DocumentEntity {
            key: key.clone(),
            parts: server_owned::parts(options.server_owned, key.collection(), key.name()),
        })
        .filter(|entity| !entity.parts.is_empty())
        .collect();
    if bytes.starts_with(b"PK") {
        if !owned.is_empty() {
            return Err(ImportError::Invalid(format!(
                "{file_name}: archive import would replace entities with server-owned parts: {}; use the XML form (or deploy), which preserves them",
                owned
                    .iter()
                    .map(|entity| entity.key.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
    } else if !owned.is_empty() {
        let exporter = OwnedExporter(remote);
        let (prepared, report) = server_owned::preserve_document(&exporter, bytes, &owned)
            .map_err(|error| {
                let why = if error.disappeared {
                    format!(
                        "Exporter: {} disappeared before its server-owned parts could be preserved; retry import",
                        error.key
                    )
                } else {
                    error.why
                };
                ImportError::Invalid(format!("{}: {why}", error.key))
            })?;
        plan.server_owned = report
            .into_iter()
            .map(|entry| ServerOwnedEntity {
                entity: entry.key,
                parts: entry.parts,
                clears: entry.clears,
                repository_values: entry.repository_values,
            })
            .collect();
        if !options.apply {
            return Ok(plan);
        }
        return import_prepared(
            remote, file_name, &prepared, options, entities, plan, progress,
        );
    }
    if !options.apply {
        return Ok(plan);
    }
    import_prepared(remote, file_name, bytes, options, entities, plan, progress)
}

fn import_prepared(
    remote: &dyn Remote,
    file_name: &str,
    bytes: &[u8],
    options: FileOptions<'_>,
    entities: Vec<EntityKey>,
    mut plan: FilePlan,
    progress: &dyn Progress,
) -> Result<FilePlan, ImportError> {
    {
        let _phase = progress::phase(progress, "importing", Some(1));
        match remote.import_file(
            file_name,
            bytes,
            options.overwrite_properties,
            options.overwrite_tables,
        ) {
            Ok(()) => {}
            Err(ServerError::Rejected { body, .. })
                if body.trim().eq_ignore_ascii_case("partial-success")
                    && entities
                        .iter()
                        .all(|key| key.collection() == "LocalizationTables")
                    && entities.iter().all(|key| plan.replaced.contains(key)) => {}
            Err(error) => return Err(ImportError::Remote(error)),
        }
        progress.advance(1);
    }
    let after = {
        let _phase = progress::phase(progress, "confirming entities", Some(entities.len() as u64));
        super::parallel::map_progress(&entities, progress, |key| {
            progress.message(&key.to_string());
            remote.exists(key)
        })
    };
    let missing: Vec<String> = entities
        .iter()
        .zip(after)
        .filter(|(_, present)| !matches!(present, Ok(true)))
        .map(|(key, _)| key.to_string())
        .collect();
    if !missing.is_empty() {
        return Err(ImportError::Invalid(format!(
            "the import was sent and the server said success, but {} of its entities are not there: {}",
            missing.len(),
            missing.iter().take(5).cloned().collect::<Vec<_>>().join(", ")
        )));
    }
    plan.applied = true;
    Ok(plan)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Differs {
    pub entity_type: String,
    pub name: String,
    /// What differs, in the server's words: `diffType name` pairs.
    pub what: Vec<String>,
}

/// A source-control tree in a repository against the server: every entity whose server copy
/// differs, with what differs. Read-only. `entities` is how many the tree holds.
pub(crate) fn diff(
    remote: &dyn Remote,
    repository: &str,
    path: &str,
) -> Result<(usize, Vec<Differs>), ImportError> {
    super::repo::refuse_windows_path(path).map_err(|e| ImportError::Invalid(e.to_string()))?;
    let reply = remote
        .source_control(
            "DiffSourceControlledEntities",
            &json!({ "repositoryName": repository, "path": path, "withSubsystems": false }),
        )
        .map_err(ImportError::Remote)?;
    let rows = reply
        .as_ref()
        .and_then(|value| value.get("rows"))
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(|| {
            ImportError::Invalid(
                "the server's diff has no rows; it cannot say what differs".to_string(),
            )
        })?;
    let text = |value: &Value, key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let mut differing = Vec::new();
    for row in &rows {
        let inner = row
            .get("difference")
            .and_then(|d| d.get("rows"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if inner.is_empty() {
            continue;
        }
        let what = inner
            .iter()
            .map(|d| {
                format!("{} {}", text(d, "diffType"), text(d, "name"))
                    .trim()
                    .to_string()
            })
            .collect();
        differing.push(Differs {
            entity_type: text(row, "entityType"),
            name: text(row, "name"),
            what,
        });
    }
    Ok((rows.len(), differing))
}

/// What a source-control import found, and after applying, what still differs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeImport {
    /// Entities the tree holds.
    pub total: usize,
    pub differ: Vec<Differs>,
    /// After an applied import; `None` for a plan.
    pub still_differ: Option<Vec<Differs>>,
}

/// Import a source-control tree from a repository. The plan is the server's diff; applied,
/// the import is sent and the diff taken again, and what still differs is returned (a Database
/// Thing's encrypted password, for one, always will).
pub(crate) fn import_source_control(
    remote: &dyn Remote,
    repository: &str,
    path: &str,
    overwrite_properties: bool,
    overwrite_tables: bool,
    apply: bool,
) -> Result<TreeImport, ImportError> {
    let (total, before) = diff(remote, repository, path)?;
    if total == 0 {
        return Err(ImportError::Invalid(format!(
            "{repository}:{path} holds no source-controlled entities"
        )));
    }
    if !apply {
        return Ok(TreeImport {
            total,
            differ: before,
            still_differ: None,
        });
    }
    remote
        .source_control(
            "ImportSourceControlledEntities",
            &json!({
                "repositoryName": repository,
                "path": path,
                "useDefaultDataProvider": false,
                "withSubsystems": false,
                "overwritePropertyValues": overwrite_properties,
                "overwriteConfigurationTableValues": overwrite_tables,
            }),
        )
        .map_err(ImportError::Remote)?;
    let (_, after) = diff(remote, repository, path)?;
    Ok(TreeImport {
        total,
        differ: before,
        still_differ: Some(after),
    })
}

impl Coded for ImportError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Remote(error) => error.code(),
            Self::Invalid(_) => ErrorCode::InvalidData,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    fn key(collection: &str, name: &str) -> EntityKey {
        EntityKey::new(collection, name).unwrap()
    }

    struct Fake {
        present: Mutex<Vec<String>>,
        imported: Mutex<usize>,
        sent: Mutex<Vec<Vec<u8>>>,
        exports: Mutex<BTreeMap<String, Vec<u8>>>,
        exported: Mutex<usize>,
        export_failure: bool,
        diffs: Mutex<Vec<Value>>,
        swallow: bool,
        packages: Vec<(String, String)>,
    }

    impl Fake {
        fn with(present: &[&str]) -> Self {
            Fake {
                present: Mutex::new(present.iter().map(|s| s.to_string()).collect()),
                imported: Mutex::new(0),
                sent: Mutex::new(Vec::new()),
                exports: Mutex::new(BTreeMap::new()),
                exported: Mutex::new(0),
                export_failure: false,
                diffs: Mutex::new(Vec::new()),
                swallow: false,
                packages: Vec::new(),
            }
        }
    }

    impl Remote for Fake {
        fn exists(&self, key: &EntityKey) -> Result<bool, ServerError> {
            Ok(self.present.lock().unwrap().contains(&key.to_string()))
        }

        fn import_file(
            &self,
            file_name: &str,
            bytes: &[u8],
            _: bool,
            _: bool,
        ) -> Result<(), ServerError> {
            *self.imported.lock().unwrap() += 1;
            self.sent.lock().unwrap().push(bytes.to_vec());
            if !self.swallow {
                for key in entities_in_file(file_name, bytes).unwrap() {
                    self.present.lock().unwrap().push(key.to_string());
                }
            }
            Ok(())
        }

        fn source_control(&self, service: &str, _: &Value) -> Result<Option<Value>, ServerError> {
            match service {
                "DiffSourceControlledEntities" => {
                    Ok(Some(json!({ "rows": self.diffs.lock().unwrap().clone() })))
                }
                "ImportSourceControlledEntities" => {
                    // The import settles everything but the Database's password.
                    self.diffs.lock().unwrap().retain(|row| row["name"] == "Db");
                    Ok(None)
                }
                other => panic!("unexpected {other}"),
            }
        }

        fn installed_extensions(&self) -> Result<Option<Vec<(String, String)>>, ServerError> {
            Ok(Some(self.packages.clone()))
        }

        fn export_owned(&self, key: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
            *self.exported.lock().unwrap() += 1;
            if self.export_failure {
                return Err(ServerError::InvalidResponse {
                    method: crate::core::server::Method::Get,
                    url: "Exporter".to_string(),
                    why: "unavailable".to_string(),
                });
            }
            Ok(self.exports.lock().unwrap().get(&key.to_string()).cloned())
        }
    }

    fn rules(entity: &str, part: &str) -> Vec<server_owned::Rule> {
        vec![server_owned::Rule {
            entities: vec![entity.to_string()],
            parts: vec![server_owned::Part::try_from(part.to_string()).unwrap()],
            built_in: false,
        }]
    }

    fn xml(value: &str) -> Vec<u8> {
        format!(
            "<Entities><Things><Thing name=\"T1\"><ThingProperties><connection>{value}</connection></ThingProperties></Thing></Things></Entities>"
        )
        .into_bytes()
    }

    fn options(apply: bool, server_owned: &[server_owned::Rule]) -> FileOptions<'_> {
        FileOptions {
            overwrite_properties: false,
            overwrite_tables: false,
            apply,
            server_owned,
        }
    }

    const XML: &[u8] = br#"<Entities><Things><Thing name="T1"><x/></Thing><Thing name="T2"/></Things><DataShapes><DataShape name="D"/></DataShapes></Entities>"#;

    #[test]
    fn a_file_lists_its_entities_xml_or_zip() {
        assert_eq!(
            entities_in_xml(XML).unwrap(),
            [
                key("Things", "T1"),
                key("Things", "T2"),
                key("DataShapes", "D")
            ]
        );
        assert!(entities_in_xml(b"<Entities/>").is_err());
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            use std::io::Write;
            let mut zip = zip::ZipWriter::new(&mut buffer);
            zip.start_file("a/one.xml", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(XML).unwrap();
            zip.start_file("readme.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"x").unwrap();
            zip.finish().unwrap();
        }
        assert_eq!(
            entities_in_file("p.zip", &buffer.into_inner())
                .unwrap()
                .len(),
            3
        );
    }

    #[test]
    fn a_zip_entry_that_expands_past_the_limit_is_refused_before_it_is_all_read() {
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            use std::io::Write;
            let mut zip = zip::ZipWriter::new(&mut buffer);
            zip.start_file("big.xml", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(XML).unwrap();
            zip.write_all(&vec![b' '; 4096]).unwrap();
            zip.finish().unwrap();
        }
        let bytes = buffer.into_inner();
        assert!(entities_within("e.zip", &bytes, 1 << 20).is_ok());
        let error = entities_within("e.zip", &bytes, 1024)
            .unwrap_err()
            .to_string();
        assert!(error.contains("expands to more than 1024 bytes"), "{error}");
    }

    #[test]
    fn a_name_that_cannot_address_an_entity_is_refused_before_the_server_is_asked() {
        // An empty name would ask `/Things/` (the collection) whether it exists; a slash would
        // ask about another entity.
        for name in ["", "..", "A/B"] {
            let xml = format!(r#"<Entities><Things><Thing name="{name}"/></Things></Entities>"#);
            let fake = Fake::with(&[]);
            let error = import_file(&fake, "e.xml", xml.as_bytes(), false, false, true)
                .unwrap_err()
                .to_string();
            assert!(error.contains("cannot be addressed"), "{name:?}: {error}");
            assert_eq!(*fake.imported.lock().unwrap(), 0, "{name:?}");
        }
    }

    #[test]
    fn an_import_says_what_it_adds_and_replaces_and_sends_nothing_unless_applied() {
        let fake = Fake::with(&["Things/T1"]);
        let plan = import_file(&fake, "e.xml", XML, false, false, false).unwrap();
        assert_eq!(plan.replaced, [key("Things", "T1")]);
        assert_eq!(plan.new.len(), 2);
        assert_eq!(*fake.imported.lock().unwrap(), 0);
        assert!(
            import_file(&fake, "e.xml", XML, false, false, true)
                .unwrap()
                .applied
        );
        assert_eq!(*fake.imported.lock().unwrap(), 1);
    }

    #[test]
    fn xml_import_preserves_owned_parts_without_changing_its_source_bytes() {
        let fake = Fake::with(&["Things/T1"]);
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("x.xml");
        std::fs::write(&path, xml("local")).unwrap();
        let incoming = std::fs::read(&path).unwrap();
        fake.exports
            .lock()
            .unwrap()
            .insert("Things/T1".to_string(), xml("server"));
        let plan = import_file_with_server_owned_progress(
            &fake,
            "x.xml",
            &incoming,
            options(true, &rules("Things/T1", "property-values:connection")),
            &NONE,
        )
        .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), xml("local"));
        let sent = String::from_utf8(fake.sent.lock().unwrap()[0].clone()).unwrap();
        assert!(sent.contains("server") && !sent.contains("local"), "{sent}");
        assert_eq!(plan.server_owned[0].parts, ["property-values:connection"]);
        assert!(plan.server_owned[0].clears.is_empty());
    }

    #[test]
    fn xml_import_leaves_a_new_entity_unchanged() {
        let fake = Fake::with(&[]);
        let incoming = xml("local");
        import_file_with_server_owned_progress(
            &fake,
            "x.xml",
            &incoming,
            options(true, &rules("Things/T1", "property-values:connection")),
            &NONE,
        )
        .unwrap();
        assert_eq!(fake.sent.lock().unwrap()[0], incoming);
        assert_eq!(*fake.exported.lock().unwrap(), 0);
    }

    #[test]
    fn xml_import_plan_exports_owned_parts_but_sends_nothing_and_reports_them() {
        let fake = Fake::with(&["Things/T1"]);
        fake.exports
            .lock()
            .unwrap()
            .insert("Things/T1".to_string(), xml("server"));
        let plan = import_file_with_server_owned_progress(
            &fake,
            "x.xml",
            &xml("local"),
            options(false, &rules("Things/T1", "property-values:connection")),
            &NONE,
        )
        .unwrap();
        assert_eq!(*fake.exported.lock().unwrap(), 1);
        assert!(fake.sent.lock().unwrap().is_empty());
        assert_eq!(plan.server_owned[0].parts, ["property-values:connection"]);
    }

    #[test]
    fn owned_export_failure_refuses_before_file_import() {
        let mut fake = Fake::with(&["Things/T1"]);
        fake.export_failure = true;
        let error = import_file_with_server_owned_progress(
            &fake,
            "x.xml",
            &xml("local"),
            options(true, &rules("Things/T1", "property-values:connection")),
            &NONE,
        )
        .unwrap_err();
        assert!(error.to_string().contains("unavailable"));
        assert!(fake.sent.lock().unwrap().is_empty());
    }

    #[test]
    fn encrypted_owned_values_report_empty_and_supplied_repository_values() {
        let value = |password: &str| {
            format!(
                "<Entities><Things><Thing name=\"T1\"><ThingShape><PropertyDefinitions><PropertyDefinition name=\"password\" baseType=\"PASSWORD\"/></PropertyDefinitions></ThingShape><ThingProperties><password>{password}</password></ThingProperties></Thing></Things></Entities>"
            ).into_bytes()
        };
        for password in ["", "local"] {
            for apply in [false, true] {
                let fake = Fake::with(&["Things/T1"]);
                fake.exports
                    .lock()
                    .unwrap()
                    .insert("Things/T1".to_string(), value("ciphertext"));
                let plan = import_file_with_server_owned_progress(
                    &fake,
                    "x.xml",
                    &value(password),
                    options(apply, &rules("Things/T1", "property-values:password")),
                    &NONE,
                )
                .unwrap();
                let entry = &plan.server_owned[0];
                assert!(entry.parts.is_empty());
                assert_eq!(
                    entry.clears,
                    if password.is_empty() {
                        vec!["property-values:password"]
                    } else {
                        vec![]
                    }
                );
                assert_eq!(
                    entry.repository_values,
                    if password.is_empty() {
                        vec![]
                    } else {
                        vec!["property-values:password"]
                    }
                );
                if apply {
                    assert_eq!(fake.sent.lock().unwrap()[0], value(password));
                } else {
                    assert!(fake.sent.lock().unwrap().is_empty());
                }
            }
        }
    }

    #[test]
    fn archive_with_existing_owned_entity_is_refused() {
        use std::io::Write;
        let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        archive
            .start_file("x.xml", zip::write::SimpleFileOptions::default())
            .unwrap();
        archive.write_all(&xml("local")).unwrap();
        let bytes = archive.finish().unwrap().into_inner();
        let fake = Fake::with(&["Things/T1"]);
        let error = import_file_with_server_owned_progress(
            &fake,
            "x.zip",
            &bytes,
            options(true, &rules("Things/T1", "property-values:connection")),
            &NONE,
        )
        .unwrap_err();
        assert!(error.to_string().contains("XML form (or deploy)"));
        assert!(fake.sent.lock().unwrap().is_empty());
    }

    #[test]
    fn an_import_the_server_did_not_keep_is_an_error() {
        let mut fake = Fake::with(&[]);
        fake.swallow = true;
        let error = import_file(&fake, "e.xml", XML, false, false, true).unwrap_err();
        assert!(error.to_string().contains("are not there"), "{error}");
    }

    fn project_xml(name: &str, depends_on: &str) -> Vec<u8> {
        format!(
            "<Entities><Projects><Project name=\"{name}\" dependsOn='{depends_on}'/></Projects></Entities>"
        )
        .into_bytes()
    }

    #[test]
    fn a_project_needing_a_missing_extension_or_project_is_refused_before_sending() {
        let mut fake = Fake::with(&[]);
        fake.packages = vec![("Acme.Old".to_string(), "1.0.0".to_string())];
        let xml = project_xml(
            "Acme.App",
            r#"{"extensions":"Acme.Base:3.0.3,Acme.Old:2.0.0,Acme.Old2","projects":"Acme.Lib:1.0.0"}"#,
        );
        for apply in [false, true] {
            let error = import_file(&fake, "p.xml", &xml, false, false, apply)
                .unwrap_err()
                .to_string();
            assert!(
                error.contains("extension Acme.Base, which is not installed"),
                "{error}"
            );
            assert!(
                error.contains("extension Acme.Old 2.0.0, and 1.0.0 is installed"),
                "{error}"
            );
            assert!(
                error.contains("extension Acme.Old2, which is not installed"),
                "{error}"
            );
            assert!(
                error.contains("project Acme.Lib, which is neither"),
                "{error}"
            );
        }
        assert_eq!(*fake.imported.lock().unwrap(), 0);

        // Met: installed (newer or equal), the project is on the server.
        let mut fake = Fake::with(&["Projects/Acme.Lib"]);
        fake.packages = vec![("Acme.Base".to_string(), "3.1".to_string())];
        let xml = project_xml(
            "Acme.App",
            r#"{"extensions":"Acme.Base:3.0.3","projects":"Acme.Lib:1.0.0"}"#,
        );
        import_file(&fake, "p.xml", &xml, false, false, true).unwrap();
        assert_eq!(*fake.imported.lock().unwrap(), 1);
    }

    #[test]
    fn a_project_depending_on_a_project_of_the_same_import_is_fine() {
        let fake = Fake::with(&[]);
        let xml = b"<Entities><Projects><Project name=\"A\" dependsOn='{\"projects\":\"B:1.0.0\"}'/><Project name=\"B\" dependsOn=''/></Projects></Entities>";
        import_file(&fake, "p.xml", xml, false, false, false).unwrap();
    }

    #[test]
    fn a_source_control_import_refuses_windows_paths_before_diffing() {
        let fake = Fake::with(&[]);
        for apply in [false, true] {
            let error =
                import_source_control(&fake, "R", r"c:\x", false, false, apply).unwrap_err();
            assert!(matches!(error, ImportError::Invalid(_)));
            assert!(error.to_string().contains("MSYS_NO_PATHCONV=1"));
        }
    }

    #[test]
    fn a_source_control_import_plans_with_the_servers_diff_and_reports_what_still_differs() {
        let fake = Fake::with(&[]);
        let same = json!({ "rows": [] });
        let changed = json!({ "rows": [{ "diffType": "Modified", "name": "description" }] });
        *fake.diffs.lock().unwrap() = vec![
            json!({ "entityType": "Thing", "name": "Same", "difference": same }),
            json!({ "entityType": "DataShape", "name": "D", "difference": changed }),
            json!({ "entityType": "Thing", "name": "Db", "difference": changed }),
        ];
        let plan = import_source_control(&fake, "R", "/sc", false, false, false).unwrap();
        assert_eq!(plan.total, 3);
        assert_eq!(
            plan.differ
                .iter()
                .map(|d| d.name.as_str())
                .collect::<Vec<_>>(),
            ["D", "Db"]
        );
        assert_eq!(plan.differ[0].what, ["Modified description"]);
        assert!(plan.still_differ.is_none());
        let applied = import_source_control(&fake, "R", "/sc", false, false, true).unwrap();
        assert_eq!(
            applied
                .still_differ
                .unwrap()
                .iter()
                .map(|d| d.name.as_str())
                .collect::<Vec<_>>(),
            ["Db"]
        );
    }

    struct PartialFake {
        present: Vec<String>,
    }

    impl Remote for PartialFake {
        fn exists(&self, key: &EntityKey) -> Result<bool, ServerError> {
            Ok(self.present.contains(&key.to_string()))
        }

        fn import_file(&self, _: &str, _: &[u8], _: bool, _: bool) -> Result<(), ServerError> {
            Err(ServerError::Rejected {
                method: crate::core::server::Method::Post,
                url: "http://example.invalid".to_string(),
                body: " Partial-Success\n".to_string(),
            })
        }

        fn source_control(&self, _: &str, _: &Value) -> Result<Option<Value>, ServerError> {
            unreachable!()
        }
    }

    #[test]
    fn localization_partial_success_is_accepted_only_for_existing_localization_tables() {
        let localization = br#"<Entities><LocalizationTables><LocalizationTable name="Default"/></LocalizationTables></Entities>"#;
        let existing = PartialFake {
            present: vec!["LocalizationTables/Default".to_string()],
        };
        assert!(
            import_file(&existing, "table.xml", localization, true, true, true)
                .unwrap()
                .applied
        );

        let new = PartialFake {
            present: Vec::new(),
        };
        assert!(import_file(&new, "table.xml", localization, true, true, true).is_err());

        let thing = PartialFake {
            present: vec!["Things/T".to_string()],
        };
        assert!(import_file(
            &thing,
            "thing.xml",
            b"<Entities><Things><Thing name=\"T\"/></Things></Entities>",
            true,
            true,
            true
        )
        .is_err());

        let mixed = PartialFake {
            present: vec![
                "LocalizationTables/Default".to_string(),
                "Things/T".to_string(),
            ],
        };
        assert!(import_file(&mixed, "mixed.xml", b"<Entities><LocalizationTables><LocalizationTable name=\"Default\"/></LocalizationTables><Things><Thing name=\"T\"/></Things></Entities>", true, true, true).is_err());
    }
}
