//! The command policy around comparing entities with the server.

use super::{lock_workspace, Access, Effects, Notices};
use crate::core::baseline::{self, Baseline};
use crate::core::codes::{Coded, ErrorCode};
use crate::core::config::Solution;
use crate::core::entity::key::EntityKey;
use crate::core::progress::Progress;
use crate::core::{lock, profile, push, status, workspace};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt;

pub mod offline;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatusTarget {
    Names(Vec<String>),
    /// Exact collection/name addresses used by `init --from-server --missing` to record only
    /// the files it created.
    Keys(Vec<EntityKey>),
    All,
}

/// The arguments that affect an entity status read and optional baseline record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusRequest {
    pub target: StatusTarget,
    pub project: Option<String>,
    pub record: bool,
    pub profile: String,
    pub lock_label: &'static str,
    /// Use the entities of this export document as the ancestor instead of the recorded baseline.
    /// Read-only: it cannot be combined with `record`.
    pub ancestor: Option<std::path::PathBuf>,
}

#[derive(Debug)]
pub struct StatusOutcome {
    pub statuses: Vec<status::EntityStatus>,
    /// The reads that failed. With `record`, any failure means nothing was recorded.
    pub failures: Vec<String>,
    /// The workspace files that could not be read. Always empty: a request with any refuses.
    pub unreadable: Vec<String>,
    pub recorded: Option<usize>,
    /// `Collection/Name` of the baseline entries a full `--record` removed: entities in neither
    /// the repository nor on the server.
    pub pruned: Vec<String>,
    /// How many entities the `ancestor` export held, when one was given.
    pub ancestor: Option<usize>,
    pub server_only: Vec<ServerOnly>,
    pub server_notes: Vec<String>,
    #[allow(
        dead_code,
        reason = "the command facade's Effects (COMMAND_FACADE.md); no adapter reads it yet"
    )]
    effects: Effects,
}

/// An entity in a declared project which has no matching repository entity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerOnly {
    pub entity: String,
    pub project: String,
    pub note: Option<String>,
}

pub const SERVER_ONLY_HINT: &str = "twaco init --from-server <project> --missing takes them";

impl StatusOutcome {
    /// Shared live-status JSON, including every pruned address even without detail.
    pub fn json(&self, detail: bool) -> Value {
        let outcome = self;
        let counts: serde_json::Map<String, Value> = status::counts(&outcome.statuses)
            .into_iter()
            .map(|(v, n)| (v.label().to_string(), serde_json::json!(n)))
            .collect();
        let listed: Vec<Value> = outcome.statuses
        .iter()
        .filter(|s| detail || s.verdict.is_drift())
        .map(|s| {
            let mut entry = serde_json::json!({ "entity": format!("{}/{}", s.collection, s.name), "verdict": s.verdict.label() });
            if detail {
                entry["working"] = serde_json::json!(s.working);
                entry["server"] = serde_json::json!(s.server);
                entry["baseline_local"] = serde_json::json!(s.local_baseline);
                entry["baseline_server"] = serde_json::json!(s.server_baseline);
                entry["server_owned"] = serde_json::json!(s.server_owned);
            }
            entry
        })
        .collect();
        let mut result = serde_json::json!({
            "ok": outcome.failures.is_empty() && outcome.statuses.iter().all(|s| !s.verdict.is_drift()),
            "recorded": outcome.recorded,
            "entities": outcome.statuses.len(),
            "counts": counts,
            "failures": outcome.failures,
            "unreadable": outcome.unreadable,
            "server_only": outcome.server_only.iter().map(|entity| serde_json::json!({
                "entity": entity.entity,
                "project": entity.project,
                "note": entity.note,
            })).collect::<Vec<_>>(),
            "server_notes": outcome.server_notes,
        });
        if !outcome.pruned.is_empty() {
            result["pruned"] = serde_json::json!(outcome.pruned.len());
            result["pruned_entries"] = serde_json::json!(outcome.pruned);
        }
        result[if detail { "statuses" } else { "attention" }] = serde_json::json!(listed);
        result
    }

    #[allow(
        dead_code,
        reason = "the command facade's Effects (COMMAND_FACADE.md); no adapter reads it yet"
    )]
    pub(crate) const fn effects(&self) -> Effects {
        self.effects
    }
}

#[derive(Debug)]
pub enum StatusCommandError {
    Lock(lock::LockError),
    Target,
    Project(String),
    Resolve(workspace::WorkspaceError),
    Unreadable(Vec<String>),
    Profile(profile::ProfileError),
    Baseline(baseline::BaselineError),
    AncestorWithRecord,
    Ancestor {
        path: std::path::PathBuf,
        why: String,
    },
}

impl fmt::Display for StatusCommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lock(error) => error.fmt(f),
            Self::Target => write!(f, "name an entity, or pass --all"),
            Self::Project(name) => write!(f, "this solution has no project named {name}"),
            Self::Resolve(error) => error.fmt(f),
            Self::Unreadable(items) => write!(f, "{}", items.join("\n")),
            Self::Profile(error) => error.fmt(f),
            Self::Baseline(error) => error.fmt(f),
            Self::AncestorWithRecord => write!(
                f,
                "--ancestor compares with an export and records nothing; drop --record"
            ),
            Self::Ancestor { path, why } => write!(f, "{}: {why}", path.display()),
        }
    }
}

impl std::error::Error for StatusCommandError {}

impl Coded for StatusCommandError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Lock(error) => error.code(),
            Self::Target => ErrorCode::InvalidArguments,
            Self::Project(_) => ErrorCode::InvalidArguments,
            Self::Resolve(error) => error.code(),
            Self::Unreadable(_) => ErrorCode::InvalidData,
            Self::Profile(error) => error.code(),
            Self::Baseline(error) => error.code(),
            Self::AncestorWithRecord => ErrorCode::InvalidArguments,
            Self::Ancestor { .. } => ErrorCode::InvalidData,
        }
    }
}

/// Compare the requested entities. Recording locks before discovery so the baseline describes
/// precisely the workspace this invocation observed.
pub fn execute<R, F>(
    solution: &Solution,
    request: &StatusRequest,
    open: F,
    notices: &mut Notices,
    progress: &dyn Progress,
) -> Result<StatusOutcome, StatusCommandError>
where
    R: push::Remote + Sync,
    F: FnOnce(profile::Profile) -> R,
{
    if request.record && request.ancestor.is_some() {
        return Err(StatusCommandError::AncestorWithRecord);
    }
    let _lock = if request.record {
        Some(
            lock_workspace(solution, request.lock_label, notices)
                .map_err(StatusCommandError::Lock)?,
        )
    } else {
        None
    };
    let outcome = compare(solution, request, open, progress)?;
    behind_sidecars(
        solution,
        &request.target,
        request.project.as_deref(),
        notices,
    );
    Ok(outcome)
}

/// Status compares entity files; a sidecar edited since the last sync is not in them yet, so
/// say so rather than let "in sync" stand for work the comparison never saw.
fn behind_sidecars(
    solution: &Solution,
    target: &StatusTarget,
    project: Option<&str>,
    notices: &mut Notices,
) {
    let mut entities = workspace::discover(solution).entities;
    if let Some(project) = project {
        entities.retain(|entity| entity.found_under == project);
    }
    // Only the entities this status compared.
    if let StatusTarget::Names(names) = target {
        let chosen: Vec<_> = names
            .iter()
            .filter_map(|name| workspace::resolve(&entities, name).ok().cloned())
            .collect();
        entities = chosen;
    }
    let report = crate::core::workflow::sync(
        solution,
        &entities,
        &[],
        crate::core::workflow::SyncOptions {
            check: true,
            allow_structural: false,
            relayout: false,
            named: false,
        },
    );
    if report.changed > 0 {
        notices.push(format!(
            "{} entity file(s) are behind their sidecars, which this status does not compare; `twaco sync --all` brings them in",
            report.changed
        ));
    }
    // A service or field added or removed in the sidecars stops a plain sync.
    if report.failed > 0 {
        notices.push(format!(
            "{} entity file(s) have sidecars a plain sync cannot bring in (a service or field added or removed, or one it cannot read); `twaco sync --all` says which, and --allow-add-remove takes an addition or removal",
            report.failed
        ));
    }
}

/// [`execute`] for a caller that already holds the workspace lock, so what it wrote and the
/// baseline recorded for it are one unit of work.
pub(crate) fn execute_holding<R, F>(
    solution: &Solution,
    request: &StatusRequest,
    open: F,
    _held: &crate::core::lock::WorkspaceLock,
    progress: &dyn Progress,
) -> Result<StatusOutcome, StatusCommandError>
where
    R: push::Remote + Sync,
    F: FnOnce(profile::Profile) -> R,
{
    compare(solution, request, open, progress)
}

fn compare<R, F>(
    solution: &Solution,
    request: &StatusRequest,
    open: F,
    progress: &dyn Progress,
) -> Result<StatusOutcome, StatusCommandError>
where
    R: push::Remote + Sync,
    F: FnOnce(profile::Profile) -> R,
{
    if request.record && request.ancestor.is_some() {
        return Err(StatusCommandError::AncestorWithRecord);
    }
    let found = workspace::discover(solution);
    if !found.unreadable.is_empty() {
        return Err(StatusCommandError::Unreadable(
            crate::core::workspace::UnreadableFile::texts(&found.unreadable),
        ));
    }
    let repository_entities = found.entities.clone();
    let mut pool = found.entities;
    if let Some(project) = &request.project {
        if solution.project(project).is_none() {
            return Err(StatusCommandError::Project(project.clone()));
        }
        pool.retain(|entity| &entity.found_under == project);
    }
    let chosen = match &request.target {
        StatusTarget::All => pool,
        StatusTarget::Names(names) => {
            if names.is_empty() {
                return Err(StatusCommandError::Target);
            }
            names
                .iter()
                .map(|name| workspace::resolve(&pool, name).cloned())
                .collect::<Result<Vec<_>, _>>()
                .map_err(StatusCommandError::Resolve)?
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
    let profile =
        profile::load(&solution.root, &request.profile).map_err(StatusCommandError::Profile)?;
    let rules = solution.server_owned_for(&request.profile);
    let patches = solution.patches_for(&request.profile);
    let (mut baseline, ancestor) = match &request.ancestor {
        Some(path) => {
            let ancestor = |why: String| StatusCommandError::Ancestor {
                path: path.clone(),
                why,
            };
            let bytes = std::fs::read(path).map_err(|error| ancestor(error.to_string()))?;
            let (ancestor, count) =
                status::ancestor_from_export(&bytes, &rules).map_err(ancestor)?;
            (ancestor, Some(count))
        }
        None => (
            Baseline::load(&solution.root, &request.profile)
                .map_err(StatusCommandError::Baseline)?,
            None,
        ),
    };
    let remote = open(profile);
    let (mut statuses, failures) = status::compute_with_expected(
        &remote,
        &baseline,
        &chosen,
        &rules,
        patches,
        progress,
        &crate::core::permissions::derived::Derived::load(solution)
            .map_err(|e| StatusCommandError::Unreadable(vec![e.to_string()]))?,
    );
    let (server_only, server_notes) = if matches!(request.target, StatusTarget::All) {
        server_only(
            &remote,
            solution,
            &repository_entities,
            request.project.as_deref(),
        )
    } else {
        (Vec::new(), Vec::new())
    };
    if request.record && !failures.is_empty() {
        return Ok(StatusOutcome {
            statuses,
            failures,
            unreadable: crate::core::workspace::UnreadableFile::texts(&found.unreadable),
            recorded: None,
            pruned: Vec::new(),
            ancestor,
            server_only,
            server_notes,
            effects: Effects::new(Access::Read, Access::Read),
        });
    }
    let mut pruned = Vec::new();
    let recorded = if request.record {
        let recorded = status::record_matching(&mut baseline, &mut statuses);
        if matches!(request.target, StatusTarget::All) && request.project.is_none() {
            pruned = prune_stale(&mut baseline, &remote, &repository_entities, &server_only);
        }
        baseline
            .write(&solution.root, &request.profile)
            .map_err(StatusCommandError::Baseline)?;
        Some(recorded)
    } else {
        None
    };
    let workspace = if request.record {
        Access::Write
    } else {
        Access::Read
    };
    Ok(StatusOutcome {
        statuses,
        failures,
        unreadable: crate::core::workspace::UnreadableFile::texts(&found.unreadable),
        recorded,
        pruned,
        ancestor,
        server_only,
        server_notes,
        effects: Effects::new(workspace, Access::Read),
    })
}

/// Drop the baseline entries of entities that are in neither the repository nor the server
/// inventory just read. A candidate is also fetched by name, so an entity outside every declared
/// project, or one whose read fails, is kept.
fn prune_stale(
    baseline: &mut Baseline,
    remote: &(dyn push::Remote + Sync),
    repository: &[workspace::EntityFile],
    server_only: &[ServerOnly],
) -> Vec<String> {
    let on_server: BTreeSet<&str> = server_only.iter().map(|o| o.entity.as_str()).collect();
    let in_repository: BTreeSet<(&str, &str)> = repository
        .iter()
        .map(|e| (e.info.collection.as_str(), e.info.name.as_str()))
        .collect();
    baseline.prune(|collection, name| {
        in_repository.contains(&(collection, name))
            || on_server.contains(format!("{collection}/{name}").as_str())
            || !matches!(
                EntityKey::address(collection, name).map(|key| remote.fetch(&key)),
                Ok(Ok(None))
            )
    })
}

// Project inventory types are independent of the verified Spotlight search filters.
const ENTITY_COLLECTIONS: &[(&str, &str)] = &[
    ("AIAgents", "AIAgent"),
    ("ApplicationKeys", "ApplicationKey"),
    ("Authenticators", "Authenticator"),
    ("Dashboards", "Dashboard"),
    ("DataShapes", "DataShape"),
    ("DataTags", "DataTagVocabulary"),
    ("DirectoryServices", "DirectoryService"),
    ("ExtensionPackages", "ExtensionPackage"),
    ("Groups", "Group"),
    ("Roles", "Role"),
    ("PermissionGroups", "PermissionGroup"),
    ("LocalizationTables", "LocalizationTable"),
    ("Logs", "Log"),
    ("Mashups", "Mashup"),
    ("MCPNamespaces", "MCPNamespace"),
    ("MediaEntities", "MediaEntity"),
    ("Menus", "Menu"),
    ("ModelTags", "ModelTagVocabulary"),
    ("Networks", "Network"),
    ("ThingGroups", "ThingGroup"),
    ("NotificationDefinitions", "NotificationDefinition"),
    ("NotificationContents", "NotificationContent"),
    ("Organizations", "Organization"),
    ("PersistenceProviders", "PersistenceProvider"),
    ("Projects", "Project"),
    ("QueueProviders", "QueueProvider"),
    ("Resources", "Resource"),
    ("StateDefinitions", "StateDefinition"),
    ("StyleDefinitions", "StyleDefinition"),
    ("StyleThemes", "StyleTheme"),
    ("Subsystems", "Subsystem"),
    ("ThingShapes", "ThingShape"),
    ("ThingTemplates", "ThingTemplate"),
    ("Things", "Thing"),
    ("Users", "User"),
];

/// Inventory every declared project (or only `narrowed_to`, when the status names one) without allowing
/// a failed inventory to obscure the normal per-entity comparison. The service returns an
/// InfoTable serialized as `{ "rows": [...] }`.
fn server_only(
    remote: &(dyn push::Remote + Sync),
    solution: &Solution,
    repository: &[workspace::EntityFile],
    narrowed_to: Option<&str>,
) -> (Vec<ServerOnly>, Vec<String>) {
    let known: BTreeSet<(&str, &str)> = repository
        .iter()
        .map(|entity| (entity.info.collection.as_str(), entity.info.name.as_str()))
        .collect();
    let mut only = Vec::new();
    let mut notes = Vec::new();
    let mut notifications = Vec::new();
    for (collection, kind) in [
        ("NotificationContents", "NotificationContent"),
        ("NotificationDefinitions", "NotificationDefinition"),
    ] {
        match remote.collection_entities(collection) {
            Ok(rows) => {
                for mut row in rows {
                    row["type"] = Value::String(kind.into());
                    notifications.push(row);
                }
            }
            Err(error) => notes.push(format!("could not list server {collection}: {error}")),
        }
    }
    for project in solution
        .projects
        .iter()
        .filter(|project| narrowed_to.is_none_or(|name| name == project.name))
    {
        let reply = match remote.project_entities(&project.name) {
            Ok(reply) => reply,
            Err(error) => {
                notes.push(format!(
                    "could not list server entities for project {}: {error}",
                    project.name
                ));
                serde_json::json!({"rows": []})
            }
        };
        let empty = Vec::new();
        let rows = reply
            .get("rows")
            .and_then(Value::as_array)
            .unwrap_or_else(|| {
                notes.push(format!(
                    "could not list server entities for project {}: GetEntities returned no rows",
                    project.name
                ));
                &empty
            });
        for row in rows.iter().chain(notifications.iter().filter(|row| {
            row.get("projectName").and_then(Value::as_str) == Some(project.name.as_str())
        })) {
            let Some(name) = row
                .get("name")
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty())
            else {
                notes.push(format!(
                    "project {} GetEntities returned a row without a name",
                    project.name
                ));
                continue;
            };
            let Some(type_name) = row
                .get("type")
                .and_then(Value::as_str)
                .filter(|kind| !kind.is_empty())
            else {
                notes.push(format!(
                    "project {} GetEntities returned {name} without a type",
                    project.name
                ));
                continue;
            };
            // The project lists itself; a repository need not keep its Project entity.
            if type_name == "Project" && name == project.name {
                continue;
            }
            let collection = ENTITY_COLLECTIONS
                .iter()
                .find(|(_, singular)| *singular == type_name)
                .map(|(collection, _)| *collection);
            let (entity, note) = match collection {
                Some(collection) => (format!("{collection}/{name}"), None),
                None => (
                    format!("{type_name}/{name}"),
                    Some(format!(
                        "twaco does not know the collection for type {type_name}"
                    )),
                ),
            };
            if collection.is_none() || !known.contains(&(collection.unwrap(), name)) {
                only.push(ServerOnly {
                    entity,
                    project: project.name.clone(),
                    note,
                });
            }
        }
    }
    let mut seen = BTreeSet::new();
    only.retain(|item| seen.insert((item.project.clone(), item.entity.clone())));
    (only, notes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::entity::key::EntityKey;
    use crate::core::lock;
    use crate::core::server::ServerError;

    /// The server's copy of every entity.
    struct Fake(Vec<u8>);

    impl push::Remote for Fake {
        fn fetch(&self, _: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
            Ok(Some(self.0.clone()))
        }
        fn export_owned(&self, _: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
            Ok(Some(self.0.clone()))
        }
        fn import(&self, _: &str, _: &[u8]) -> Result<(), ServerError> {
            unreachable!("status never imports")
        }
    }

    struct InventoryFake {
        entity: Vec<u8>,
        inventory: Value,
        fails: bool,
    }

    impl push::Remote for InventoryFake {
        fn fetch(&self, _: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
            Ok(Some(self.entity.clone()))
        }
        fn import(&self, _: &str, _: &[u8]) -> Result<(), ServerError> {
            unreachable!("status never imports")
        }
        fn project_entities(&self, _: &str) -> Result<Value, ServerError> {
            if self.fails {
                Err(ServerError::InvalidUrl("GetEntities is unavailable".into()))
            } else {
                Ok(self.inventory.clone())
            }
        }
    }

    fn thing(description: &str) -> String {
        format!(
            "<Entities><Things><Thing description=\"{description}\" name=\"P.T\" projectName=\"P\"></Thing></Things></Entities>"
        )
    }

    /// A solution whose one Thing reads `working` and which has no baseline at all.
    fn without_baseline(working: &str) -> (tempfile::TempDir, Solution) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("Things")).unwrap();
        std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
        std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
        std::fs::write(
            root.join(".twaco/profiles/default.toml"),
            "url = \"http://example.invalid/Thingworx/\"\nusername = \"u\"\npassword = \"p\"\n",
        )
        .unwrap();
        std::fs::write(root.join("Things/P.T.xml"), working).unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        (dir, solution)
    }

    fn ancestor(
        solution: &Solution,
        export: &str,
        server: &str,
        record: bool,
    ) -> Result<StatusOutcome, StatusCommandError> {
        let path = solution.root.join("export.xml");
        std::fs::write(&path, export).unwrap();
        execute(
            solution,
            &StatusRequest {
                target: StatusTarget::All,
                project: None,
                record,
                profile: "default".to_string(),
                lock_label: "status",
                ancestor: Some(path),
            },
            |_| Fake(server.as_bytes().to_vec()),
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
    }

    #[test]
    fn inventory_classifies_new_kinds_and_merges_rest_notifications() {
        struct Inventory;
        impl push::Remote for Inventory {
            fn fetch(&self, _: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
                unreachable!()
            }
            fn import(&self, _: &str, _: &[u8]) -> Result<(), ServerError> {
                unreachable!()
            }
            fn project_entities(&self, _: &str) -> Result<Value, ServerError> {
                Ok(serde_json::json!({"rows": [
                    {"name":"Acme.Directory", "type":"DirectoryService"},
                    {"name":"Acme.Site", "type":"ThingGroup"},
                    {"name":"Acme.Started", "type":"NotificationDefinition"}
                ]}))
            }
            fn collection_entities(&self, collection: &str) -> Result<Vec<Value>, ServerError> {
                Ok(vec![
                    serde_json::json!({"name": if collection == "NotificationContents" { "Acme.Email" } else { "Acme.Started" }, "projectName":"Acme"}),
                    serde_json::json!({"name":"Acme.Other", "projectName":"Other"}),
                ])
            }
        }
        let mut solution: Solution = toml::from_str("[[project]]\nname = 'Acme'\n").unwrap();
        solution.root = tempfile::tempdir().unwrap().path().to_path_buf();
        let (only, notes) = server_only(&Inventory, &solution, &[], None);
        assert!(notes.is_empty());
        assert_eq!(
            only.iter()
                .map(|row| row.entity.as_str())
                .collect::<Vec<_>>(),
            [
                "DirectoryServices/Acme.Directory",
                "ThingGroups/Acme.Site",
                "NotificationDefinitions/Acme.Started",
                "NotificationContents/Acme.Email"
            ]
        );
        assert!(only.iter().all(|row| row.note.is_none()));
        assert!(server_only(&Inventory, &solution, &[], Some("Other"))
            .0
            .is_empty());
    }

    #[test]
    fn an_export_as_the_ancestor_says_which_side_moved_without_a_baseline() {
        let (_dir, solution) = without_baseline(&thing("local"));
        let verdict = |export: &str| {
            let outcome = ancestor(&solution, export, &thing("server"), false).unwrap();
            assert_eq!(outcome.ancestor, Some(1));
            outcome.statuses[0].verdict
        };
        assert_eq!(verdict(&thing("local")), status::Verdict::ServerChanged);
        assert_eq!(verdict(&thing("server")), status::Verdict::LocalChanged);
        assert_eq!(verdict(&thing("other")), status::Verdict::BothChanged);
        let elsewhere = "<Entities><Things><Thing name=\"P.Other\"></Thing></Things></Entities>";
        assert_eq!(verdict(elsewhere), status::Verdict::NoBaselineDiffers);
        assert!(!Baseline::path(&solution.root, "default").exists());
    }

    #[test]
    fn queue_provider_inventory_is_covered_and_the_entity_can_be_pulled() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("QueueProviders")).unwrap();
        std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
        std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"Acme\"\n").unwrap();
        std::fs::write(
            root.join(".twaco/profiles/default.toml"),
            "url = \"http://example.invalid/Thingworx/\"\nusername = \"u\"\npassword = \"p\"\n",
        )
        .unwrap();
        let xml = |description| {
            format!("<Entities><QueueProviders><QueueProvider name=\"Acme.Queue\" projectName=\"Acme\" description=\"{description}\"></QueueProvider></QueueProviders></Entities>")
        };
        let path = root.join("QueueProviders/Acme.Queue.xml");
        std::fs::write(&path, xml("local")).unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let inventory =
            serde_json::json!({"rows": [{"name":"Acme.Queue", "type":"QueueProvider"}]});
        let outcome = execute(
            &solution,
            &StatusRequest {
                target: StatusTarget::All,
                project: None,
                record: false,
                profile: "default".into(),
                lock_label: "status",
                ancestor: None,
            },
            |_| InventoryFake {
                entity: xml("server").into_bytes(),
                inventory,
                fails: false,
            },
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap();
        assert!(outcome.server_only.is_empty(), "{:?}", outcome.server_only);
        assert!(outcome.server_notes.is_empty());
        assert!(outcome.failures.is_empty());
        assert_eq!(outcome.statuses.len(), 1);
        assert_eq!(outcome.statuses[0].collection, "QueueProviders");
        let pulled = super::super::pull::execute(
            &solution,
            &super::super::pull::PullRequest {
                target: super::super::pull::Target::Names(vec!["Acme.Queue".into()]),
                mode: super::super::Mode::Apply,
                profile: "default".into(),
                lock_label: "entity pull",
            },
            |_| Fake(xml("server").into_bytes()),
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap();
        assert!(pulled.applied);
        assert_eq!(pulled.entities, ["QueueProviders/Acme.Queue"]);
        assert!(std::fs::read_to_string(path)
            .unwrap()
            .contains("description=\"server\""));
        assert!(!crate::core::search::TYPES
            .iter()
            .any(|(_, kind)| *kind == "QueueProvider"));
    }

    #[test]
    fn role_inventory_and_pull_record_a_baseline() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("Roles")).unwrap();
        std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
        std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"Acme\"\n").unwrap();
        std::fs::write(
            root.join(".twaco/profiles/default.toml"),
            "url = \"http://example.invalid/Thingworx/\"\nusername = \"u\"\npassword = \"p\"\n",
        )
        .unwrap();
        let xml = |description| {
            format!("<Entities><Roles><Role name=\"Acme.Access\" projectName=\"Acme\" description=\"{description}\"></Role></Roles></Entities>")
        };
        let path = root.join("Roles/Acme.Access.xml");
        std::fs::write(&path, xml("local")).unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let inventory = serde_json::json!({"rows": [{"name":"Acme.Access", "type":"Role"}]});
        let outcome = execute(
            &solution,
            &StatusRequest {
                target: StatusTarget::All,
                project: None,
                record: false,
                profile: "default".into(),
                lock_label: "status",
                ancestor: None,
            },
            |_| InventoryFake {
                entity: xml("server").into_bytes(),
                inventory,
                fails: false,
            },
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap();
        assert!(outcome.server_only.is_empty(), "{:?}", outcome.server_only);
        assert!(outcome.server_notes.is_empty());
        assert!(outcome.failures.is_empty());
        assert_eq!(outcome.statuses.len(), 1);
        assert_eq!(outcome.statuses[0].collection, "Roles");
        let pulled = super::super::pull::execute(
            &solution,
            &super::super::pull::PullRequest {
                target: super::super::pull::Target::Names(vec!["Acme.Access".into()]),
                mode: super::super::Mode::Apply,
                profile: "default".into(),
                lock_label: "entity pull",
            },
            |_| Fake(xml("server").into_bytes()),
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap();
        assert!(pulled.applied);
        assert_eq!(pulled.entities, ["Roles/Acme.Access"]);
        assert!(std::fs::read_to_string(path)
            .unwrap()
            .contains("description=\"server\""));
        assert_eq!(pulled.recorded, 1);
        assert!(Baseline::load(root, "default")
            .unwrap()
            .get("Roles", "Acme.Access")
            .is_some());
    }

    #[test]
    fn permissiongroup_inventory_and_pull_record_a_baseline() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("PermissionGroups")).unwrap();
        std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
        std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"Acme\"\n").unwrap();
        std::fs::write(
            root.join(".twaco/profiles/default.toml"),
            "url = \"http://example.invalid/Thingworx/\"\nusername = \"u\"\npassword = \"p\"\n",
        )
        .unwrap();
        let xml = |description| {
            format!("<Entities><PermissionGroups><PermissionGroup name=\"Acme.Access\" projectName=\"Acme\" description=\"{description}\"></PermissionGroup></PermissionGroups></Entities>")
        };
        let path = root.join("PermissionGroups/Acme.Access.xml");
        std::fs::write(&path, xml("local")).unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let inventory =
            serde_json::json!({"rows": [{"name":"Acme.Access", "type":"PermissionGroup"}]});
        let outcome = execute(
            &solution,
            &StatusRequest {
                target: StatusTarget::All,
                project: None,
                record: false,
                profile: "default".into(),
                lock_label: "status",
                ancestor: None,
            },
            |_| InventoryFake {
                entity: xml("server").into_bytes(),
                inventory,
                fails: false,
            },
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap();
        assert!(outcome.server_only.is_empty(), "{:?}", outcome.server_only);
        assert!(outcome.server_notes.is_empty());
        assert!(outcome.failures.is_empty());
        assert_eq!(outcome.statuses.len(), 1);
        assert_eq!(outcome.statuses[0].collection, "PermissionGroups");
        let pulled = super::super::pull::execute(
            &solution,
            &super::super::pull::PullRequest {
                target: super::super::pull::Target::Names(vec!["Acme.Access".into()]),
                mode: super::super::Mode::Apply,
                profile: "default".into(),
                lock_label: "entity pull",
            },
            |_| Fake(xml("server").into_bytes()),
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap();
        assert!(pulled.applied);
        assert_eq!(pulled.entities, ["PermissionGroups/Acme.Access"]);
        assert!(std::fs::read_to_string(path)
            .unwrap()
            .contains("description=\"server\""));
        assert_eq!(pulled.recorded, 1);
        assert!(Baseline::load(root, "default")
            .unwrap()
            .get("PermissionGroups", "Acme.Access")
            .is_some());
    }

    #[test]
    fn all_lists_server_only_entities_and_unknown_types_without_failing_status() {
        let (_dir, solution) = without_baseline(&thing("current"));
        let remote = InventoryFake {
            entity: thing("current").into_bytes(),
            inventory: serde_json::json!({"rows": [
                {"name": "P", "type": "Project"},
                {"name": "P.Sub", "type": "Project"},
                {"name": "P.Agent", "type": "AIAgent"},
                {"name": "P.Shape", "type": "DataShape"},
                {"name": "P.Data", "type": "DataTagVocabulary"},
                {"name": "P.Model", "type": "ModelTagVocabulary"},
                {"name": "P.Custom", "type": "CustomType"}
            ]}),
            fails: false,
        };
        let outcome = execute(
            &solution,
            &StatusRequest {
                target: StatusTarget::All,
                project: None,
                record: false,
                profile: "default".into(),
                lock_label: "status",
                ancestor: None,
            },
            |_| remote,
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap();
        assert_eq!(
            outcome
                .server_only
                .iter()
                .map(|item| item.entity.as_str())
                .collect::<Vec<_>>(),
            // The project's own row is not one; another Project in it is.
            [
                "Projects/P.Sub",
                "AIAgents/P.Agent",
                "DataShapes/P.Shape",
                "DataTags/P.Data",
                "ModelTags/P.Model",
                "CustomType/P.Custom"
            ]
        );
        assert!(outcome.server_only[3].note.is_none());
        assert!(outcome.server_only[5]
            .note
            .as_deref()
            .is_some_and(|note| note.contains("does not know")));
        assert_eq!(
            SERVER_ONLY_HINT,
            "twaco init --from-server <project> --missing takes them"
        );
    }

    #[test]
    fn an_inventory_failure_is_a_note_not_a_status_failure() {
        let (_dir, solution) = without_baseline(&thing("current"));
        let remote = InventoryFake {
            entity: thing("current").into_bytes(),
            inventory: Value::Null,
            fails: true,
        };
        let outcome = execute(
            &solution,
            &StatusRequest {
                target: StatusTarget::All,
                project: None,
                record: false,
                profile: "default".into(),
                lock_label: "status",
                ancestor: None,
            },
            |_| remote,
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap();
        assert!(outcome.server_only.is_empty());
        assert_eq!(outcome.statuses.len(), 1);
        assert!(outcome.server_notes[0].contains("could not list server entities"));
    }

    /// The server holds exactly the entities named here.
    struct ByName(std::collections::BTreeMap<String, Vec<u8>>);

    impl push::Remote for ByName {
        fn fetch(&self, key: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
            Ok(self.0.get(key.name()).cloned())
        }
        fn import(&self, _: &str, _: &[u8]) -> Result<(), ServerError> {
            unreachable!("status never imports")
        }
    }

    fn full_request(record: bool, project: Option<&str>) -> StatusRequest {
        StatusRequest {
            target: StatusTarget::All,
            project: project.map(str::to_string),
            record,
            profile: "default".to_string(),
            lock_label: "status",
            ancestor: None,
        }
    }

    fn record_with(
        solution: &Solution,
        server: &[(&str, &str)],
        request: &StatusRequest,
    ) -> StatusOutcome {
        let held = server
            .iter()
            .map(|(name, xml)| (name.to_string(), xml.as_bytes().to_vec()))
            .collect();
        execute(
            solution,
            request,
            |_| ByName(held),
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap()
    }

    #[test]
    fn a_full_record_prunes_entries_for_entities_in_neither_place_and_names_them() {
        let (_dir, solution) = without_baseline(&thing("local"));
        let mut baseline = Baseline::default();
        baseline.set("Users", "Acme.Gone", "v10:a".into(), "v10:a".into());
        baseline.set(
            "QueueProviders",
            "Acme.Elsewhere",
            "v14:a".into(),
            "v14:a".into(),
        );
        baseline.write(&solution.root, "default").unwrap();
        let server = [("P.T", thing("local")), ("Acme.Elsewhere", "<x/>".into())];
        let server: Vec<(&str, &str)> = server.iter().map(|(n, x)| (*n, x.as_str())).collect();

        let narrowed = record_with(&solution, &server, &full_request(true, Some("P")));
        assert!(narrowed.pruned.is_empty(), "a narrowed record never prunes");
        assert!(Baseline::load(&solution.root, "default")
            .unwrap()
            .contains("Users", "Acme.Gone"));

        let outcome = record_with(&solution, &server, &full_request(true, None));
        assert_eq!(outcome.pruned, ["Users/Acme.Gone"]);
        for detail in [false, true] {
            let result = outcome.json(detail);
            assert_eq!(result["pruned"], 1);
            assert_eq!(
                result["pruned_entries"],
                serde_json::json!(["Users/Acme.Gone"])
            );
        }
        let after = Baseline::load(&solution.root, "default").unwrap();
        assert!(!after.contains("Users", "Acme.Gone"));
        assert!(
            after.contains("QueueProviders", "Acme.Elsewhere"),
            "on the server"
        );
        assert!(after.contains("Things", "P.T"));

        let again = record_with(&solution, &server, &full_request(true, None));
        assert!(again.pruned.is_empty());
    }

    struct PruneRemote {
        working: Vec<u8>,
        inventory: Option<Value>,
    }

    impl push::Remote for PruneRemote {
        fn fetch(&self, key: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
            match key.name() {
                "P.T" => Ok(Some(self.working.clone())),
                "Acme.Unreadable" => Err(ServerError::InvalidUrl("read unavailable".into())),
                _ => Ok(None),
            }
        }
        fn project_entities(&self, _: &str) -> Result<Value, ServerError> {
            self.inventory
                .clone()
                .ok_or_else(|| ServerError::InvalidUrl("inventory unavailable".into()))
        }
        fn import(&self, _: &str, _: &[u8]) -> Result<(), ServerError> {
            unreachable!("status never imports")
        }
    }

    #[test]
    fn a_failed_candidate_fetch_keeps_the_baseline_entry() {
        let mut baseline = Baseline::default();
        baseline.set("Things", "Acme.Unreadable", "v10:a".into(), "v10:a".into());
        let remote = PruneRemote {
            working: vec![],
            inventory: None,
        };
        assert!(prune_stale(&mut baseline, &remote, &[], &[]).is_empty());
        assert!(baseline.contains("Things", "Acme.Unreadable"));
    }

    #[test]
    fn failed_or_partial_inventory_requires_confirmed_absence_before_pruning() {
        for inventory in [
            None,
            Some(Value::Null),
            Some(serde_json::json!({"rows": [{"name":"Acme.Bad"}]})),
        ] {
            let (_dir, solution) = without_baseline(&thing("current"));
            let mut baseline = Baseline::default();
            for name in ["Acme.Gone", "Acme.Unreadable"] {
                baseline.set("Things", name, "v10:a".into(), "v10:a".into());
            }
            baseline.write(&solution.root, "default").unwrap();
            let outcome = execute(
                &solution,
                &full_request(true, None),
                |_| PruneRemote {
                    working: thing("current").into_bytes(),
                    inventory,
                },
                &mut Notices::default(),
                &crate::core::progress::NONE,
            )
            .unwrap();
            assert!(!outcome.server_notes.is_empty());
            assert_eq!(outcome.pruned, ["Things/Acme.Gone"]);
            let saved = Baseline::load(&solution.root, "default").unwrap();
            assert!(saved.contains("Things", "Acme.Unreadable"));
            assert!(saved.contains("Things", "P.T"));
        }
    }

    #[test]
    fn inventory_membership_preserves_an_entry_even_when_fetch_would_say_absent() {
        let mut baseline = Baseline::default();
        baseline.set("Things", "Acme.Listed", "v10:a".into(), "v10:a".into());
        let inventory = [ServerOnly {
            entity: "Things/Acme.Listed".into(),
            project: "Acme".into(),
            note: None,
        }];
        let remote = PruneRemote {
            working: vec![],
            inventory: None,
        };
        assert!(push::Remote::fetch(
            &remote,
            &EntityKey::address("Things", "Acme.Listed").unwrap()
        )
        .unwrap()
        .is_none());
        assert!(prune_stale(&mut baseline, &remote, &[], &inventory).is_empty());
        assert!(baseline.contains("Things", "Acme.Listed"));
    }

    #[test]
    fn doctor_agrees_with_a_full_record_for_entities_with_derived_grants() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for folder in ["Things", "PermissionGroups", ".twaco/profiles"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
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
        let target = r#"<Entities><Things><Thing name="Acme.Target" projectName="P"><VisibilityPermissions/></Thing></Things></Entities>"#;
        let group = r#"<Entities><PermissionGroups><PermissionGroup name="Acme.Access" projectName="P"><EntityPermissions><EntityPermission entityType="Thing" entityName="Acme.Target" permissionCategory="Visibility" permissionName="Visibility" resourceName="" isPermitted="true" onInstances="false"/></EntityPermissions></PermissionGroup></PermissionGroups></Entities>"#;
        let served = r#"<Entities><Things><Thing name="Acme.Target" projectName="P"><VisibilityPermissions><Visibility><Principal type="PermissionGroup" name="Acme.Access" isPermitted="true"/></Visibility></VisibilityPermissions></Thing></Things></Entities>"#;
        std::fs::write(root.join("Things/Acme.Target.xml"), target).unwrap();
        std::fs::write(root.join("PermissionGroups/Acme.Access.xml"), group).unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();

        let outcome = record_with(
            &solution,
            &[("Acme.Target", served), ("Acme.Access", group)],
            &full_request(true, None),
        );
        assert_eq!(outcome.recorded, Some(2));

        let report = crate::core::doctor::diagnose(root, "missing");
        let baseline = report
            .iter()
            .find(|item| item.subject == "baseline default")
            .unwrap();
        assert_eq!(baseline.detail, "2 of 2 entities recorded");
        assert!(baseline.entries.is_empty());
    }

    #[test]
    fn an_export_as_the_ancestor_records_nothing_and_must_hold_entities() {
        let (_dir, solution) = without_baseline(&thing("local"));
        assert!(matches!(
            ancestor(&solution, &thing("local"), &thing("local"), true),
            Err(StatusCommandError::AncestorWithRecord)
        ));
        let error = ancestor(&solution, "<Entities/>", &thing("local"), false).unwrap_err();
        assert!(
            matches!(error, StatusCommandError::Ancestor { .. }),
            "{error}"
        );
        assert_eq!(error.code(), ErrorCode::InvalidData);
        let prefixed = "<tw:Entities xmlns:tw=\"urn:x\"><tw:Things><tw:Thing name=\"P.T\"/></tw:Things></tw:Entities>";
        let error = ancestor(&solution, prefixed, &thing("local"), false).unwrap_err();
        assert!(error.to_string().contains("namespace prefix"), "{error}");
    }

    #[test]
    fn recording_one_profile_does_not_change_another_profiles_status() {
        let (_dir, solution) = without_baseline(&thing("current"));
        std::fs::write(
            solution.root.join(".twaco/profiles/development.toml"),
            "url = \"http://example.invalid/Thingworx/\"\nusername = \"u\"\npassword = \"p\"\n",
        )
        .unwrap();

        let request = |profile: &str, record| StatusRequest {
            target: StatusTarget::All,
            project: None,
            record,
            profile: profile.to_string(),
            lock_label: "status",
            ancestor: None,
        };
        let server = thing("current");
        let recorded = execute(
            &solution,
            &request("development", true),
            |_| Fake(server.as_bytes().to_vec()),
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap();
        assert_eq!(recorded.recorded, Some(1));
        let default = execute(
            &solution,
            &request("default", false),
            |_| Fake(server.as_bytes().to_vec()),
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap();
        assert_eq!(default.statuses[0].verdict, status::Verdict::NoBaselineSame);
        assert!(!Baseline::path(&solution.root, "default").exists());
    }

    #[test]
    fn a_profile_patch_is_hashed_before_status_compares_the_server() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("Mashups")).unwrap();
        std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
        std::fs::write(
            root.join("twaco.toml"),
            r#"[[project]]
name = "P"
[profiles.qa]
[[profiles.qa.patches]]
entity = "Mashups/P.Main"
path = "UI.Properties.Master"
value = "P.Qa"
"#,
        )
        .unwrap();
        let working = "<Entities><Mashups><Mashup name=\"P.Main\" projectName=\"P\"><mashupContent><![CDATA[{\"UI\":{\"Properties\":{\"Master\":\"P.Dev\"}}}]]></mashupContent></Mashup></Mashups></Entities>";
        let server = working.replace("P.Dev", "P.Qa");
        std::fs::write(root.join("Mashups/P.Main.xml"), working).unwrap();
        for profile in ["qa", "default"] {
            std::fs::write(
                root.join(format!(".twaco/profiles/{profile}.toml")),
                "url='http://example.invalid/'\nusername='u'\npassword='p'\n",
            )
            .unwrap();
        }
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let request = |profile: &str| StatusRequest {
            target: StatusTarget::All,
            project: None,
            record: false,
            profile: profile.into(),
            lock_label: "status",
            ancestor: None,
        };
        let qa = execute(
            &solution,
            &request("qa"),
            |_| Fake(server.as_bytes().to_vec()),
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap();
        let default = execute(
            &solution,
            &request("default"),
            |_| Fake(server.as_bytes().to_vec()),
            &mut Notices::default(),
            &crate::core::progress::NONE,
        )
        .unwrap();
        assert_eq!(qa.statuses[0].verdict, status::Verdict::NoBaselineSame);
        assert_eq!(
            default.statuses[0].verdict,
            status::Verdict::NoBaselineDiffers
        );
    }

    /// A remote whose every read fails.
    struct FailingFake;

    impl push::Remote for FailingFake {
        fn fetch(&self, _: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
            Err(ServerError::InvalidUrl("read unavailable".into()))
        }
        fn import(&self, _: &str, _: &[u8]) -> Result<(), ServerError> {
            unreachable!("status never imports")
        }
    }

    fn all_entities(record: bool) -> StatusRequest {
        StatusRequest {
            target: StatusTarget::All,
            project: None,
            record,
            profile: "default".to_string(),
            lock_label: "status",
            ancestor: None,
        }
    }

    /// Add a file that discovery cannot read as an entity.
    fn add_unreadable_file(solution: &Solution) {
        std::fs::write(
            solution.root.join("Things/P.Empty.xml"),
            "<Entities><Things></Things><Users><User name=\"P.U\"/></Users></Entities>",
        )
        .unwrap();
        assert!(
            !workspace::discover(solution).unreadable.is_empty(),
            "the fixture file must be unreadable"
        );
    }

    #[test]
    fn a_status_refuses_unreadable_files_with_or_without_record() {
        let (_dir, solution) = without_baseline(&thing("current"));
        add_unreadable_file(&solution);
        let server = thing("current");
        for record in [true, false] {
            let result = execute(
                &solution,
                &all_entities(record),
                |_| Fake(server.as_bytes().to_vec()),
                &mut Notices::default(),
                &crate::core::progress::NONE,
            );
            let Err(StatusCommandError::Unreadable(items)) = result else {
                panic!("record {record}: an unreadable file must be refused");
            };
            assert!(
                items.iter().any(|item| item.contains("P.Empty.xml")),
                "{items:?}"
            );
        }
        assert!(!Baseline::path(&solution.root, "default").exists());
    }

    #[test]
    fn a_record_with_failed_reads_records_nothing_and_a_read_only_status_lists_them() {
        let (_dir, solution) = without_baseline(&thing("current"));
        let run = |record| {
            execute(
                &solution,
                &all_entities(record),
                |_| FailingFake,
                &mut Notices::default(),
                &crate::core::progress::NONE,
            )
            .unwrap()
        };
        let recording = run(true);
        assert!(!recording.failures.is_empty());
        assert_eq!(recording.recorded, None);
        assert!(!Baseline::path(&solution.root, "default").exists());
        let reading = run(false);
        assert_eq!(reading.failures, recording.failures);
        assert_eq!(reading.recorded, None);
    }

    #[test]
    fn a_read_only_status_needs_no_lock_but_recording_takes_one_before_discovery() {
        let root_guard = tempfile::Builder::new()
            .prefix("twaco-command-status-")
            .tempdir()
            .unwrap();
        let root = root_guard.path().to_path_buf();
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let held = lock::acquire(&root, "holder", &[]).unwrap();
        let request = StatusRequest {
            target: StatusTarget::All,
            project: None,
            record: false,
            profile: "default".to_string(),
            lock_label: "status",
            ancestor: None,
        };
        assert!(matches!(
            execute::<crate::core::server::Client, _>(
                &solution,
                &request,
                crate::core::server::Client::new,
                &mut Notices::default(),
                &crate::core::progress::NONE
            ),
            Err(StatusCommandError::Profile(_))
        ));
        let mut recording = request;
        recording.record = true;
        assert!(matches!(
            execute::<crate::core::server::Client, _>(
                &solution,
                &recording,
                crate::core::server::Client::new,
                &mut Notices::default(),
                &crate::core::progress::NONE
            ),
            Err(StatusCommandError::Lock(_))
        ));
        drop(held);
    }
}
