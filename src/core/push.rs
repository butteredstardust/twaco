//! Pushing one entity to a server, refusing when that would overwrite someone else's work.
//!
//! The question a push has to answer is not "does the server differ from my file" (it always
//! will, or there would be nothing to push) but "has the server changed since I last saw it".
//! That needs a two-sided baseline: the normalised hashes last seen for the working copy and
//! server. W and S are compared to their respective recorded sides.
//!
//! **This is detection, not prevention.** Someone can save in Composer between the check and
//! the import, and nothing here can stop that. What the push *can* do is look afterwards: it
//! reads the entity back and compares, so it never records a baseline for a state it did not
//! observe on the server.

use super::baseline::{Baseline, BaselineError};
use super::codes::{Coded, ErrorCode};
use super::entity::key::{EntityKey, ServiceTarget};
use super::normalise::{self, NormaliseError};
use super::server::{Client, ServerError};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

/// What a push would do, decided before anything is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// The server already holds the working copy, or both sides match their recorded states.
    AlreadyThere,
    /// The entity is not on the server and never was, as far as the baseline knows.
    Create,
    /// The server is unchanged since the last sync, so the push overwrites nothing unseen.
    Update,
    /// A refusal, which `--force` overrides.
    Refuse(Refusal),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The server baseline says the entity was present; now it is not.
    DeletedOnServer,
    /// The server has the entity but there is no baseline, so who changed what is unknowable.
    /// `policy_changed`: a baseline exists, but under a different server-owned policy, which
    /// cannot be restated for the current one.
    UnknownAncestor {
        server: String,
        policy_changed: bool,
    },
    /// The server changed since its recorded baseline.
    Conflict { server: String, baseline: String },
    /// Server-owned parts hold an encrypted value, which an import cannot carry: the push would
    /// clear it on the server.
    EncryptedServerOwned { parts: Vec<String> },
}

/// One step that can settle a refusal. Each adapter words the steps with its own commands or
/// tool names, so core never names a CLI flag or an MCP argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushStep {
    /// Look at the server's copy of the entity.
    InspectServerCopy,
    /// Take the server's copy into the repository.
    PullServerCopy,
    /// Push anyway and overwrite the server's copy.
    ForceOverwrite,
    /// Record a baseline for the entity. Valid only when both sides agree.
    RecordBaseline,
    /// A deploy sets the encrypted value again through its deploy hook.
    DeploySetsEncryptedValue,
}

impl Refusal {
    /// State why the push is refused, without advice. Every adapter words its own next steps.
    pub fn reason_text(&self) -> String {
        match self {
            Refusal::DeletedOnServer => "the entity was deleted on the server since the last sync; pushing would recreate it".to_string(),
            Refusal::UnknownAncestor {
                server,
                policy_changed: true,
            } => format!(
                "the server has a different version ({server}) and the baseline was recorded under \
                 a different server-owned policy, so it cannot say which side changed"
            ),
            Refusal::UnknownAncestor { server, .. } => format!(
                "the server has a different version ({server}) and there is no baseline to say \
                 which side changed"
            ),
            Refusal::Conflict { server, baseline } => format!(
                "the server changed since the last sync (server baseline {baseline}, server now {server}); \
                 pushing would overwrite that change"
            ),
            Refusal::EncryptedServerOwned { parts } => format!(
                "the server's {} holds an encrypted value, which an import cannot carry, so pushing \
                 would clear it",
                parts.join(", ")
            ),
        }
    }

    /// The steps that settle this refusal, in the order to take them.
    pub fn next_steps(&self) -> Vec<PushStep> {
        use PushStep::*;
        match self {
            Refusal::DeletedOnServer => Vec::new(),
            Refusal::UnknownAncestor {
                policy_changed: true,
                ..
            } => vec![
                RecordBaseline,
                InspectServerCopy,
                PullServerCopy,
                ForceOverwrite,
            ],
            Refusal::UnknownAncestor { .. } => {
                vec![
                    InspectServerCopy,
                    PullServerCopy,
                    ForceOverwrite,
                    RecordBaseline,
                ]
            }
            Refusal::Conflict { .. } => vec![InspectServerCopy, PullServerCopy, ForceOverwrite],
            Refusal::EncryptedServerOwned { .. } => vec![DeploySetsEncryptedValue, ForceOverwrite],
        }
    }
}

impl Decision {
    /// Name one decision in kebab-case, for JSON output.
    pub fn name(&self) -> &'static str {
        match self {
            Self::AlreadyThere => "already-there",
            Self::Create => "create",
            Self::Update => "update",
            Self::Refuse(_) => "refuse",
        }
    }

    /// The JSON fields that describe this decision: `decision`, and the refusal fields when refused.
    pub fn json_fields(&self) -> serde_json::Map<String, Value> {
        let mut fields = serde_json::Map::new();
        fields.insert("decision".into(), json!(self.name()));
        if let Self::Refuse(refusal) = self {
            fields.extend(refusal.json_fields());
        }
        fields
    }
}

impl Outcome {
    /// The JSON fields that describe this outcome: `result`, and the details of that result.
    pub fn json_fields(&self) -> serde_json::Map<String, Value> {
        let mut fields = serde_json::Map::new();
        match self {
            Self::WouldDo(decision) => {
                fields.insert("result".into(), json!("would-do"));
                fields.extend(decision.json_fields());
            }
            Self::AlreadyThere => {
                fields.insert("result".into(), json!("already-there"));
            }
            Self::Pushed { created } => {
                fields.insert("result".into(), json!("pushed"));
                fields.insert("created".into(), json!(created));
            }
            Self::Refused(refusal) => {
                fields.insert("result".into(), json!("refused"));
                fields.extend(refusal.json_fields());
            }
        }
        fields
    }
}

impl Refusal {
    /// Name one refusal in kebab-case. Every adapter writes this word as `reason`.
    pub fn reason(&self) -> &'static str {
        match self {
            Self::Conflict { .. } => "server-changed",
            Self::UnknownAncestor { .. } => "no-baseline",
            Self::DeletedOnServer => "deleted-on-server",
            Self::EncryptedServerOwned { .. } => "encrypted-server-owned",
        }
    }

    /// The JSON fields of a refusal: `reason`, and the hashes or parts the variant holds.
    pub fn json_fields(&self) -> serde_json::Map<String, Value> {
        let mut fields = serde_json::Map::new();
        fields.insert("reason".into(), json!(self.reason()));
        match self {
            Self::Conflict { server, baseline } => {
                fields.insert("server".into(), json!(server));
                fields.insert("baseline".into(), json!(baseline));
            }
            Self::UnknownAncestor {
                server,
                policy_changed,
            } => {
                fields.insert("server".into(), json!(server));
                fields.insert("policy_changed".into(), json!(policy_changed));
            }
            Self::EncryptedServerOwned { parts } => {
                fields.insert("parts".into(), json!(parts));
            }
            Self::DeletedOnServer => {}
        }
        fields
    }

    /// The reason shown beside an already-selected `--force`, without repeating its advice.
    pub fn short_reason(&self) -> String {
        match self {
            Self::UnknownAncestor {
                server,
                policy_changed: true,
            } => format!(
                "the server has a different version ({server}) and the baseline was recorded under a different server-owned policy"
            ),
            Self::UnknownAncestor { server, .. } => format!(
                "the server has a different version ({server}) and there is no baseline to say which side changed"
            ),
            Self::Conflict {server, baseline} => format!(
                "the server changed since the last sync (server baseline {baseline}, server now {server})"
            ),
            _ => self.reason_text(),
        }
    }
}

/// The decision table. Pure, so every row is testable.
#[cfg(test)]
pub(crate) fn decide(
    working: &str,
    server: Option<&str>,
    baseline: Option<(&str, &str)>,
) -> Decision {
    decide_with(working, server, baseline, false)
}

/// [`decide`], told whether the missing baseline is one recorded under another policy.
pub(crate) fn decide_with(
    working: &str,
    server: Option<&str>,
    baseline: Option<(&str, &str)>,
    policy_changed: bool,
) -> Decision {
    match (server, baseline) {
        (Some(server), _) if server == working => Decision::AlreadyThere,
        (None, None) => Decision::Create,
        (None, Some(_)) => Decision::Refuse(Refusal::DeletedOnServer),
        (Some(server), None) => Decision::Refuse(Refusal::UnknownAncestor {
            server: server.to_string(),
            policy_changed,
        }),
        (Some(server), Some((local, server_baseline)))
            if working == local && server == server_baseline =>
        {
            Decision::AlreadyThere
        }
        (Some(server), Some((_, server_baseline))) if server == server_baseline => Decision::Update,
        (Some(server), Some((_, server_baseline))) => Decision::Refuse(Refusal::Conflict {
            server: server.to_string(),
            baseline: server_baseline.to_string(),
        }),
    }
}

/// The two server operations a push needs. A trait so the orchestration can be tested without
/// a server; [`Client`] is the real one.
pub trait Remote {
    fn fetch(&self, key: &EntityKey) -> Result<Option<Vec<u8>>, ServerError>;
    /// Import-compatible Exporter XML. Refuse unsupported remotes rather than copying GET bytes.
    fn export_owned(&self, key: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
        Err(ServerError::InvalidResponse {
            method: crate::core::server::Method::Get,
            url: "Exporter".into(),
            why: format!("{key}: server-owned parts require the Exporter"),
        })
    }
    fn project_exists(&self, project: &str) -> Result<bool, ServerError> {
        self.fetch(&EntityKey::new("Projects", project).map_err(ServerError::from)?)
            .map(|entity| entity.is_some())
    }
    fn import(&self, file_name: &str, xml: &[u8]) -> Result<(), ServerError>;
    /// REST inventory for collections unsupported by GetEntityList. Rows include projectName.
    fn collection_entities(&self, _: &str) -> Result<Vec<Value>, ServerError> {
        Ok(Vec::new())
    }
    /// The members of one Project, used by status to notice server-only entities. Test remotes
    /// without an inventory deliberately behave as an empty project.
    fn project_entities(&self, _: &str) -> Result<Value, ServerError> {
        Ok(json!({ "rows": [] }))
    }
}

impl Remote for Client {
    fn project_exists(&self, project: &str) -> Result<bool, ServerError> {
        self.entity_exists(&EntityKey::new("Projects", project).map_err(ServerError::from)?)
    }

    fn export_owned(&self, key: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
        super::backup::Remote::export(self, key)
    }
    fn fetch(&self, key: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
        match self.fetch_entity(key) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.is_not_found() => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn import(&self, file_name: &str, xml: &[u8]) -> Result<(), ServerError> {
        self.import_entity(file_name, xml)
    }

    fn collection_entities(&self, collection: &str) -> Result<Vec<Value>, ServerError> {
        let mut rows = self.list_entity_rows(collection)?;
        for row in &mut rows {
            if !row.is_object()
                || row
                    .get("name")
                    .and_then(Value::as_str)
                    .is_none_or(str::is_empty)
            {
                return Err(ServerError::InvalidResponse {
                    method: crate::core::server::Method::Get,
                    url: collection.into(),
                    why: "collection listing returned a row without a name".into(),
                });
            }
            if row.get("projectName").and_then(Value::as_str).is_none() {
                if let Some(name) = row.get("name").and_then(Value::as_str) {
                    // One unreadable entity (deleted meanwhile, no permission) must not hide
                    // the rest of the collection: leave its project unknown so it matches none.
                    let project = EntityKey::new(collection, name)
                        .ok()
                        .and_then(|key| self.fetch_entity_json(&key).ok())
                        .and_then(|entity| entity.get("projectName").cloned());
                    row["projectName"] = project.unwrap_or(Value::Null);
                }
            }
        }
        Ok(rows)
    }

    fn project_entities(&self, project: &str) -> Result<Value, ServerError> {
        self.call_service(
            &ServiceTarget::entity("Projects", project).map_err(ServerError::from)?,
            "GetEntities",
            &json!({}),
            Duration::from_secs(20),
        )
        .map(|reply| reply.unwrap_or(Value::Null))
    }
}

/// The entity being pushed.
pub(crate) struct Target<'a> {
    pub(crate) derived: super::permissions::Sets,
    pub(crate) key: EntityKey,
    pub(crate) document: EntityDocument<'a>,
}

/// The bytes and importer file name for an entity being pushed.
pub(crate) struct EntityDocument<'a> {
    pub(crate) file_name: &'a str,
    pub(crate) bytes: &'a [u8],
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A dry run: this is what `--apply` would do.
    WouldDo(Decision),
    /// Nothing needed importing; an equal pair is recorded and a differing pair is preserved.
    AlreadyThere,
    /// Imported, read back, and matching.
    Pushed { created: bool },
    /// Refused, and nothing was sent.
    Refused(Refusal),
}

/// One step that recovers from a failed push or a failed dependency check. Each adapter words
/// the steps with its own commands or tool names, so core never names a CLI flag or an MCP
/// argument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecoveryStep {
    /// Push one entity to the server. `entity` is `Collection/Name`.
    PushEntity { entity: String },
    /// Deploy the solution.
    Deploy,
    /// Read the sync status of one entity.
    CheckStatus { entity: String },
    /// Read the sync status and the diff of one entity.
    CheckStatusAndDiff { entity: String },
    /// Show where the server's copy differs from the repository's copy.
    InspectDiff { entity: String },
    /// Show what the server kept after an import that read back differently.
    ShowKeptCopy { entity: String },
    /// Take the server's export of the entity into the repository.
    AdoptServerExport,
    /// Push the repository copy and overwrite the server's copy.
    ForcePush { entity: String },
}

/// Words one recovery step for an adapter.
pub type WordStep<'a> = &'a dyn Fn(&RecoveryStep) -> String;

#[derive(Debug)]
pub enum PushError {
    MissingProject(String),
    /// The working copy cannot be hashed, including a file that holds more than one entity.
    Working(NormaliseError),
    /// The server's copy cannot be hashed.
    Server(NormaliseError),
    Remote(ServerError),
    /// The import succeeded and the entity was read back, but the copy cannot be parsed. The
    /// server holds something not yet observed, and the baseline was left alone.
    ReadBackUnreadable {
        entity: Box<EntityKey>,
        source: NormaliseError,
    },
    /// The import succeeded but the entity could not be read back. The server has changed to
    /// something not yet observed, and the baseline was left alone.
    Unverified {
        entity: Box<EntityKey>,
        source: ServerError,
    },
    Baseline(BaselineError),
    /// The import said success, but the entity read back is not what was sent. The baseline
    /// was left alone, so `entity status` still shows the difference.
    NotKept {
        entity: Box<EntityKey>,
        sent: Box<str>,
        read_back: Option<String>,
        /// Where the read-back differs, names only: [`normalise::read_back_differences`].
        differences: Vec<String>,
    },
}

impl PushError {
    /// State the failure. With `word`, add the recovery steps it words; without it, state the
    /// failure only. `Display` is the form without steps.
    pub fn describe(&self, word: Option<WordStep<'_>>) -> String {
        let step = |step: RecoveryStep| word.map(|word| word(&step));
        match self {
            Self::MissingProject(project) => {
                let mut text = format!("project {project} is not on the server");
                if let Some(push) = step(RecoveryStep::PushEntity {
                    entity: format!("Projects/{project}"),
                }) {
                    text.push_str(&format!("; push it first ({push})"));
                }
                text
            }
            Self::Working(why) => format!("the working copy cannot be pushed: {why}"),
            Self::Server(why) => format!("the server's copy cannot be read: {why}"),
            Self::Remote(why) => why.to_string(),
            Self::ReadBackUnreadable { entity, source } => {
                let mut text = "the import succeeded, but the entity read back cannot be parsed, \
                                so what the server now holds is unknown; the baseline was not updated"
                    .to_string();
                if let Some(check) = step(RecoveryStep::CheckStatusAndDiff {
                    entity: entity.to_string(),
                }) {
                    text.push_str(&format!(". Run {check} to inspect it"));
                }
                format!("{text} ({source})")
            }
            Self::Unverified { entity, source } => {
                let mut text = "the import succeeded, but reading the entity back failed, so what \
                                the server now holds is unknown; the baseline was not updated"
                    .to_string();
                if let Some(check) = step(RecoveryStep::CheckStatus {
                    entity: entity.to_string(),
                }) {
                    text.push_str(&format!(". Run {check} once the server answers"));
                }
                format!("{text} ({source})")
            }
            Self::Baseline(why) => why.to_string(),
            Self::NotKept {
                entity,
                sent,
                read_back,
                differences,
            } => {
                let mut text = format!(
                    "the import reported success, but the server did not keep what was sent \
                     (sent {sent}, read back {}); the baseline was not updated",
                    read_back
                        .as_deref()
                        .unwrap_or("nothing: the entity is missing")
                );
                if let Some(diff) = step(RecoveryStep::ShowKeptCopy {
                    entity: entity.to_string(),
                }) {
                    text.push_str(&format!(". {diff} shows what the server kept"));
                }
                text.push_str(&where_it_differs(differences));
                text
            }
        }
    }
}

impl std::fmt::Display for PushError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.describe(None))
    }
}

impl std::error::Error for PushError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::ReadBackUnreadable { source, .. } => Some(source),
            Self::Unverified { source, .. } => Some(source),
            _ => None,
        }
    }
}

fn where_it_differs(differences: &[String]) -> String {
    if differences.is_empty() {
        String::new()
    } else {
        format!("; it differs at {}", differences.join("; "))
    }
}

/// Decide, and with `apply`, act. `force` overrides a refusal and nothing else.
///
/// The baseline is loaded and written as late as possible, and only through
/// [`Baseline::write`], which replaces the file atomically. Only this entity's key changes.
#[cfg(test)]
pub(crate) fn push(
    remote: &dyn Remote,
    root: &Path,
    target: &Target,
    apply: bool,
    force: bool,
) -> Result<Outcome, PushError> {
    push_with_parts(remote, root, "default", target, apply, force, &[])
}

pub(crate) fn push_with_parts(
    remote: &dyn Remote,
    root: &Path,
    profile: &str,
    target: &Target,
    apply: bool,
    force: bool,
    parts: &[super::server_owned::Part],
) -> Result<Outcome, PushError> {
    let grants = &target.derived;
    let working = normalise::hash_with_grants(target.document.bytes, parts, grants)
        .map_err(PushError::Working)?;
    let fetched = remote.fetch(&target.key).map_err(PushError::Remote)?;
    let server = fetched
        .as_deref()
        .map(|bytes| normalise::hash_with_grants(bytes, parts, grants))
        .transpose()
        .map_err(PushError::Server)?;
    let baseline = Baseline::load(root, profile).map_err(PushError::Baseline)?;
    let ancestor = baseline.ancestor(
        target.key.collection(),
        target.key.name(),
        &working,
        fetched.as_deref().zip(server.as_deref()),
        grants,
    );
    let decision = decide_with(
        &working,
        server.as_deref(),
        ancestor.sides(),
        ancestor.policy_changed,
    );

    // An import creates the entity when the server has none: a plain create, or a forced push
    // past `DeletedOnServer`. Either needs its project first.
    let creates = match &decision {
        Decision::Create => true,
        Decision::Refuse(Refusal::DeletedOnServer) => force,
        _ => false,
    };
    if creates {
        let entity = normalise::entity_of(target.document.bytes).map_err(PushError::Working)?;
        if let Some(project) = entity
            .attributes
            .iter()
            .find(|(key, _)| key == b"projectName")
            .and_then(|(_, value)| std::str::from_utf8(value).ok())
            .filter(|project| !project.is_empty())
        {
            if !remote.project_exists(project).map_err(PushError::Remote)? {
                return Err(PushError::MissingProject(project.into()));
            }
        }
    }

    if !apply {
        // The live copy carries the table and property definitions too, so a plan can already
        // say that an import would clear an encrypted owned value; the apply checks the export.
        let encrypted = match &fetched {
            Some(bytes) if !force && !matches!(decision, Decision::AlreadyThere) => {
                super::server_owned::encrypted(bytes, parts).map_err(PushError::Server)?
            }
            _ => Vec::new(),
        };
        if !encrypted.is_empty() {
            return Ok(Outcome::WouldDo(Decision::Refuse(
                Refusal::EncryptedServerOwned {
                    parts: super::server_owned::labels(&encrypted),
                },
            )));
        }
        return Ok(Outcome::WouldDo(decision));
    }
    let created = match &decision {
        Decision::AlreadyThere => {
            if server.as_deref() == Some(working.as_str()) {
                record(root, profile, target, working.clone(), working)?;
            }
            return Ok(Outcome::AlreadyThere);
        }
        Decision::Refuse(refusal) if !force => return Ok(Outcome::Refused(refusal.clone())),
        Decision::Refuse(refusal) => matches!(refusal, Refusal::DeletedOnServer),
        Decision::Create => true,
        Decision::Update => false,
    };

    let outgoing = if !created && !parts.is_empty() {
        let exported = remote.export_owned(&target.key).map_err(PushError::Remote)?
            .ok_or_else(|| PushError::Remote(ServerError::InvalidResponse {
                method: crate::core::server::Method::Get,
                url: "Exporter".into(),
                why: format!("{} disappeared before its server-owned parts could be preserved; retry the push", target.key),
            }))?;
        let encrypted =
            super::server_owned::encrypted(&exported, parts).map_err(PushError::Server)?;
        if !encrypted.is_empty() && !force {
            return Ok(Outcome::Refused(Refusal::EncryptedServerOwned {
                parts: super::server_owned::labels(&encrypted),
            }));
        }
        let carried = super::server_owned::carried(parts, &encrypted);
        super::server_owned::preserve_for_import(target.document.bytes, &exported, &carried)
            .map_err(PushError::Server)?
    } else {
        target.document.bytes.to_vec()
    };
    remote
        .import(target.document.file_name, &outgoing)
        .map_err(PushError::Remote)?;
    // From here on the server has changed, so a failure must say so rather than read like the
    // fetch before the import did.
    let fetched = remote
        .fetch(&target.key)
        .map_err(|source| PushError::Unverified {
            entity: Box::new(target.key.clone()),
            source,
        })?;
    let read_back = fetched
        .as_deref()
        .map(|bytes| normalise::hash_with_grants(bytes, parts, grants))
        .transpose()
        .map_err(|source| PushError::ReadBackUnreadable {
            entity: Box::new(target.key.clone()),
            source,
        })?;
    if !fetched.as_deref().is_some_and(|back| {
        normalise::read_back_matches(target.document.bytes, back, parts, grants)
    }) {
        return Err(PushError::NotKept {
            entity: Box::new(target.key.clone()),
            sent: working.into(),
            read_back,
            differences: fetched
                .map(|bytes| {
                    normalise::read_back_with_grants(target.document.bytes, &bytes, parts, grants)
                })
                .unwrap_or_default(),
        });
    }
    record(
        root,
        profile,
        target,
        working,
        read_back.expect("verified read-back"),
    )?;
    Ok(Outcome::Pushed { created })
}

fn record(
    root: &Path,
    profile: &str,
    target: &Target,
    local: String,
    server: String,
) -> Result<(), PushError> {
    let mut baseline = Baseline::load(root, profile).map_err(PushError::Baseline)?;
    baseline.set(target.key.collection(), target.key.name(), local, server);
    baseline.write(root, profile).map_err(PushError::Baseline)
}

impl Coded for Refusal {
    fn code(&self) -> ErrorCode {
        match self {
            Self::DeletedOnServer { .. } | Self::UnknownAncestor { .. } | Self::Conflict { .. } => {
                ErrorCode::ServerConflict
            }
            Self::EncryptedServerOwned { .. } => ErrorCode::GuardRefused,
        }
    }
}

impl Coded for PushError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::MissingProject(_) | Self::Working(_) | Self::Server(_) => ErrorCode::InvalidData,
            Self::Remote(e) => e.code(),
            Self::Unverified { .. } | Self::ReadBackUnreadable { .. } | Self::NotKept { .. } => {
                ErrorCode::NotVerified
            }
            Self::Baseline(e) => e.code(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn every_refusal() -> Vec<Refusal> {
        vec![
            Refusal::DeletedOnServer,
            Refusal::UnknownAncestor {
                server: "s".into(),
                policy_changed: false,
            },
            Refusal::Conflict {
                server: "s".into(),
                baseline: "b".into(),
            },
            Refusal::EncryptedServerOwned {
                parts: vec!["members".into()],
            },
        ]
    }

    #[test]
    fn every_refusal_has_its_own_kebab_case_reason() {
        let reasons: Vec<_> = every_refusal().iter().map(Refusal::reason).collect();
        let mut distinct = reasons.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), reasons.len(), "{reasons:?}");
        assert_eq!(
            reasons,
            [
                "deleted-on-server",
                "no-baseline",
                "server-changed",
                "encrypted-server-owned"
            ]
        );
        assert!(reasons
            .iter()
            .all(|r| r.chars().all(|c| c.is_ascii_lowercase() || c == '-')));
    }

    #[test]
    fn refusal_json_carries_plain_fields_and_no_debug_text() {
        for refusal in every_refusal() {
            let fields = Decision::Refuse(refusal.clone()).json_fields();
            assert_eq!(fields["decision"], "refuse");
            assert_eq!(fields["reason"], refusal.reason());
            let text = serde_json::to_string(&fields).unwrap();
            assert!(
                !text.contains("Refuse(") && !text.contains("Conflict {"),
                "{text}"
            );
            let outcome = Outcome::Refused(refusal.clone()).json_fields();
            assert_eq!(outcome["result"], "refused");
            assert_eq!(outcome["reason"], refusal.reason());
        }
        let conflict = Decision::Refuse(Refusal::Conflict {
            server: "s".into(),
            baseline: "b".into(),
        })
        .json_fields();
        assert_eq!(
            (conflict["server"].as_str(), conflict["baseline"].as_str()),
            (Some("s"), Some("b"))
        );
        assert_eq!(
            Outcome::Pushed { created: true }.json_fields()["created"],
            true
        );
    }

    #[test]
    fn decisions_name_themselves_in_kebab_case() {
        let names: Vec<_> = [Decision::AlreadyThere, Decision::Create, Decision::Update]
            .iter()
            .map(|d| d.json_fields()["decision"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(names, ["already-there", "create", "update"]);
    }

    fn entity(script: &str) -> Vec<u8> {
        format!(
            "<Entities><Things><Thing name=\"T\" projectName=\"P\"><code><![CDATA[{script}]]></code>\
             </Thing></Things></Entities>"
        )
        .into_bytes()
    }

    /// A server that holds at most one entity, keeps what it is sent unless told to drop it,
    /// and records every import.
    struct Fake {
        held: RefCell<Option<Vec<u8>>>,
        keep: bool,
        imports: RefCell<usize>,
    }

    impl Fake {
        fn holding(held: Option<Vec<u8>>) -> Self {
            Fake {
                held: RefCell::new(held),
                keep: true,
                imports: RefCell::new(0),
            }
        }
    }

    impl Remote for Fake {
        fn project_exists(&self, _: &str) -> Result<bool, ServerError> {
            Ok(true)
        }
        fn fetch(&self, _: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
            Ok(self.held.borrow().clone())
        }
        fn export_owned(&self, _: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
            Ok(self.held.borrow().clone())
        }
        fn import(&self, _: &str, xml: &[u8]) -> Result<(), ServerError> {
            *self.imports.borrow_mut() += 1;
            if self.keep {
                *self.held.borrow_mut() = Some(xml.to_vec());
            } else {
                // What the Importer does to an undefined configuration table: says success,
                // keeps something else.
                *self.held.borrow_mut() = Some(entity("dropped();"));
            }
            Ok(())
        }
    }

    fn temp() -> (tempfile::TempDir, std::path::PathBuf) {
        let path_guard = tempfile::Builder::new()
            .prefix("twaco-push-")
            .tempdir()
            .unwrap();
        let path = path_guard.path().to_path_buf();
        std::fs::create_dir_all(&path).unwrap();
        (path_guard, path)
    }

    fn target(bytes: &[u8]) -> Target<'_> {
        Target {
            derived: Default::default(),
            key: EntityKey::new("Things", "T").unwrap(),
            document: EntityDocument {
                file_name: "T.xml",
                bytes,
            },
        }
    }

    #[test]
    fn a_new_entity_requires_its_project_before_import_even_when_forced() {
        struct ProjectRemote {
            present: bool,
            imports: RefCell<usize>,
        }
        impl Remote for ProjectRemote {
            fn fetch(&self, key: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
                if key.collection() == "Projects" {
                    return Ok(self.present.then(|| b"<Project name=\"Acme\"/>".to_vec()));
                }
                Ok((*self.imports.borrow() > 0)
                    .then(|| b"<Thing name=\"Acme.New\" projectName=\"Acme\"/>".to_vec()))
            }
            fn import(&self, _: &str, _: &[u8]) -> Result<(), ServerError> {
                *self.imports.borrow_mut() += 1;
                Ok(())
            }
        }
        let bytes = b"<Thing name=\"Acme.New\" projectName=\"Acme\"/>";
        let target = Target {
            key: EntityKey::new("Things", "Acme.New").unwrap(),
            derived: Default::default(),
            document: EntityDocument {
                file_name: "Acme.New.xml",
                bytes,
            },
        };
        for apply in [false, true] {
            let (_dir, root) = temp();
            let remote = ProjectRemote {
                present: false,
                imports: RefCell::new(0),
            };
            let error = push(&remote, &root, &target, apply, true).unwrap_err();
            assert_eq!(error.to_string(), "project Acme is not on the server");
            assert_eq!(*remote.imports.borrow(), 0);
            assert!(Baseline::load(&root, "default")
                .unwrap()
                .get("Things", "Acme.New")
                .is_none());
        }
        let (_dir, root) = temp();
        let remote = ProjectRemote {
            present: true,
            imports: RefCell::new(0),
        };
        assert_eq!(
            push(&remote, &root, &target, true, false).unwrap(),
            Outcome::Pushed { created: true }
        );
        assert_eq!(
            push(&remote, &root, &target, true, false).unwrap(),
            Outcome::AlreadyThere
        );
    }

    fn every_refusal_variant() -> Vec<Refusal> {
        vec![
            Refusal::DeletedOnServer,
            Refusal::UnknownAncestor {
                server: "s".into(),
                policy_changed: false,
            },
            Refusal::UnknownAncestor {
                server: "s".into(),
                policy_changed: true,
            },
            Refusal::Conflict {
                server: "s".into(),
                baseline: "b".into(),
            },
            Refusal::EncryptedServerOwned {
                parts: vec!["p".into()],
            },
        ]
    }

    #[test]
    fn a_refusal_states_its_reason_without_naming_any_adapter() {
        for refusal in every_refusal_variant() {
            let text = refusal.reason_text();
            for adapter_word in ["twaco ", "--", "<entity>", "force", "tool"] {
                assert!(!text.contains(adapter_word), "{adapter_word}: {text}");
            }
            assert!(!text.contains("  "), "{text}");
        }
    }

    #[test]
    fn a_refusal_lists_the_steps_that_settle_it() {
        use PushStep::*;
        let steps: Vec<Vec<PushStep>> = every_refusal_variant()
            .iter()
            .map(Refusal::next_steps)
            .collect();
        assert_eq!(
            steps,
            vec![
                vec![],
                vec![
                    InspectServerCopy,
                    PullServerCopy,
                    ForceOverwrite,
                    RecordBaseline
                ],
                vec![
                    RecordBaseline,
                    InspectServerCopy,
                    PullServerCopy,
                    ForceOverwrite
                ],
                vec![InspectServerCopy, PullServerCopy, ForceOverwrite],
                vec![DeploySetsEncryptedValue, ForceOverwrite],
            ]
        );
    }

    #[test]
    fn a_target_keeps_its_key_and_document_separate() {
        let bytes = entity("a();");
        let target = target(&bytes);
        assert_eq!(target.key.to_string(), "Things/T");
        assert_eq!(target.document.file_name, "T.xml");
        assert_eq!(target.document.bytes, bytes);

        let (_dir, root) = temp();
        let fake = Fake::holding(None);
        push(&fake, &root, &target, true, false).unwrap();
        let baseline = Baseline::load(&root, "default").unwrap();
        assert!(baseline
            .get(target.key.collection(), target.key.name())
            .is_some());
    }

    #[test]
    fn every_row_of_the_decision_table() {
        assert_eq!(decide("w", Some("w"), None), Decision::AlreadyThere);
        assert_eq!(
            decide("w", Some("w"), Some(("l", "b"))),
            Decision::AlreadyThere
        );
        assert_eq!(
            decide("l", Some("s"), Some(("l", "s"))),
            Decision::AlreadyThere
        );
        assert_eq!(decide("w", None, None), Decision::Create);
        assert_eq!(
            decide("w", None, Some(("l", "b"))),
            Decision::Refuse(Refusal::DeletedOnServer)
        );
        assert_eq!(
            decide("w", Some("s"), None),
            Decision::Refuse(Refusal::UnknownAncestor {
                server: "s".into(),
                policy_changed: false
            })
        );
        assert_eq!(decide("w", Some("b"), Some(("l", "b"))), Decision::Update);
        assert_eq!(
            decide("w", Some("s"), Some(("l", "b"))),
            Decision::Refuse(Refusal::Conflict {
                server: "s".into(),
                baseline: "b".into()
            })
        );
    }

    /// A server whose Importer never removes a grant: it takes the file, then puts back the
    /// instance permission block it held.
    struct KeepsGrants {
        held: RefCell<Vec<u8>>,
        grants: String,
    }
    impl Remote for KeepsGrants {
        fn project_exists(&self, _: &str) -> Result<bool, ServerError> {
            Ok(true)
        }
        fn fetch(&self, _: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
            Ok(Some(self.held.borrow().clone()))
        }
        fn import(&self, _: &str, xml: &[u8]) -> Result<(), ServerError> {
            let text = String::from_utf8_lossy(xml).into_owned();
            let kept = text
                .replace(
                    "<Create/><Read/>",
                    &format!("<Create>{}</Create><Read/>", self.grants),
                )
                .into_bytes();
            *self.held.borrow_mut() = kept;
            Ok(())
        }
    }

    #[test]
    fn pushing_a_file_with_empty_instance_permission_kinds_never_wipes_the_grants() {
        let (_dir, root) = temp();
        let grants = "<Principal name=\"Acme.Users\" type=\"Group\" isPermitted=\"true\"/>";
        let file = |create: &str, script: &str| {
            format!(
                "<Entities><Things><Thing name=\"T\" projectName=\"P\"><code><![CDATA[{script}]]></code><InstanceDesignTimePermissions><Create{create}<Read/><Update/><Delete/><Metadata/></InstanceDesignTimePermissions></Thing></Things></Entities>"
            )
            .into_bytes()
        };
        let server = file(&format!(">{grants}</Create>"), "a();");
        let fake = KeepsGrants {
            held: RefCell::new(server),
            grants: grants.to_string(),
        };
        let local = file("/>", "b();");
        // A plan sends nothing.
        let before = fake.held.borrow().clone();
        let _ = push(&fake, &root, &target(&local), false, false);
        assert_eq!(*fake.held.borrow(), before);
        // An apply sends the file, and the grants are still on the server afterwards.
        let _ = push(&fake, &root, &target(&local), true, true);
        let held = String::from_utf8(fake.held.borrow().clone()).unwrap();
        assert!(held.contains("Acme.Users"), "{held}");
        assert!(held.contains("<Metadata/>"), "{held}");
    }

    #[test]
    fn a_dry_run_imports_nothing_and_writes_no_baseline() {
        let (_dir, root) = temp();
        let fake = Fake::holding(None);
        let bytes = entity("a();");
        let outcome = push(&fake, &root, &target(&bytes), false, false).unwrap();
        assert_eq!(outcome, Outcome::WouldDo(Decision::Create));
        assert_eq!(*fake.imports.borrow(), 0);
        assert!(!Baseline::path(&root, "default").exists());
    }

    #[test]
    fn create_then_update_then_nothing_to_do() {
        let (_dir, root) = temp();
        let fake = Fake::holding(None);
        let first = entity("a();");
        assert_eq!(
            push(&fake, &root, &target(&first), true, false).unwrap(),
            Outcome::Pushed { created: true }
        );
        let second = entity("b();");
        assert_eq!(
            push(&fake, &root, &target(&second), true, false).unwrap(),
            Outcome::Pushed { created: false }
        );
        assert_eq!(
            push(&fake, &root, &target(&second), true, false).unwrap(),
            Outcome::AlreadyThere
        );
        assert_eq!(*fake.imports.borrow(), 2);
    }

    #[test]
    fn differing_sides_at_their_own_baselines_need_no_import_or_recording() {
        let (_dir, root) = temp();
        let working = entity("local();");
        let server = entity("server();");
        let mut baseline = Baseline::default();
        baseline.set(
            "Things",
            "T",
            normalise::hash(&working).unwrap(),
            normalise::hash(&server).unwrap(),
        );
        baseline.write(&root, "default").unwrap();
        let before = std::fs::read(Baseline::path(&root, "default")).unwrap();
        let fake = Fake::holding(Some(server));

        assert_eq!(
            push(&fake, &root, &target(&working), true, false).unwrap(),
            Outcome::AlreadyThere
        );
        assert_eq!(*fake.imports.borrow(), 0);
        assert_eq!(
            std::fs::read(Baseline::path(&root, "default")).unwrap(),
            before
        );
    }

    #[test]
    fn a_server_side_change_is_refused_unless_forced() {
        let (_dir, root) = temp();
        let fake = Fake::holding(None);
        let mine = entity("mine();");
        push(&fake, &root, &target(&mine), true, false).unwrap();
        // Someone else saves in Composer.
        *fake.held.borrow_mut() = Some(entity("theirs();"));

        let edited = entity("mine2();");
        let outcome = push(&fake, &root, &target(&edited), true, false).unwrap();
        assert!(matches!(
            outcome,
            Outcome::Refused(Refusal::Conflict { .. })
        ));
        assert_eq!(*fake.imports.borrow(), 1, "a refusal sends nothing");

        let forced = push(&fake, &root, &target(&edited), true, true).unwrap();
        assert_eq!(forced, Outcome::Pushed { created: false });
    }

    #[test]
    fn a_read_back_mismatch_leaves_the_baseline_untouched() {
        let (_dir, root) = temp();
        let mut fake = Fake::holding(None);
        let first = entity("a();");
        push(&fake, &root, &target(&first), true, false).unwrap();
        let before = std::fs::read(Baseline::path(&root, "default")).unwrap();

        fake.keep = false;
        let second = entity("b();");
        let error = push(&fake, &root, &target(&second), true, false).unwrap_err();
        assert!(matches!(error, PushError::NotKept { .. }), "{error}");
        assert!(error.to_string().contains("; it differs at "), "{error}");
        assert_eq!(
            std::fs::read(Baseline::path(&root, "default")).unwrap(),
            before
        );
    }

    /// A server whose read-back after an import fails, as a dropped connection would.
    struct FailsAfterImport {
        imported: RefCell<bool>,
    }

    impl Remote for FailsAfterImport {
        fn project_exists(&self, _: &str) -> Result<bool, ServerError> {
            Ok(true)
        }
        fn fetch(&self, _: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
            if *self.imported.borrow() {
                Err(ServerError::Transport {
                    method: crate::core::server::Method::Get,
                    url: "http://server/Things/T".to_string(),
                    why: "connection reset".to_string(),
                })
            } else {
                Ok(None)
            }
        }
        fn import(&self, _: &str, _: &[u8]) -> Result<(), ServerError> {
            *self.imported.borrow_mut() = true;
            Ok(())
        }
    }

    #[test]
    fn a_failed_read_back_says_the_server_changed_and_records_nothing() {
        let (_dir, root) = temp();
        let remote = FailsAfterImport {
            imported: RefCell::new(false),
        };
        let bytes = entity("a();");
        let error = push(&remote, &root, &target(&bytes), true, false).unwrap_err();
        assert!(matches!(error, PushError::Unverified { .. }), "{error}");
        assert!(error.to_string().contains("the import succeeded"));
        assert!(!Baseline::path(&root, "default").exists());
    }

    /// Every decision, with and without `--apply` and `--force`: what is imported, and whether
    /// the baseline file changes. The invariant is that nothing is sent or recorded unless the
    /// decision allows it and `--apply` asks for it.
    #[test]
    fn nothing_is_sent_or_recorded_unless_the_decision_and_the_flags_allow_it() {
        let working = entity("mine();");
        let other = entity("theirs();");
        let hash_of = |bytes: &[u8]| normalise::hash(bytes).unwrap();
        let ancestor = entity("ancestor();");
        // (label, server holds, baseline local/server, pushes when applied, only when forced,
        // records when applied without importing)
        type Row<'a> = (
            &'a str,
            Option<&'a [u8]>,
            Option<(&'a [u8], &'a [u8])>,
            bool,
            bool,
            bool,
        );
        let rows: [Row; 7] = [
            ("already there", Some(&working), None, false, false, true),
            (
                "in sync with differing sides",
                Some(&other),
                Some((&working, &other)),
                false,
                false,
                false,
            ),
            ("create", None, None, true, false, false),
            (
                "update",
                Some(&other),
                Some((&other, &other)),
                true,
                false,
                false,
            ),
            (
                "deleted on server",
                None,
                Some((&other, &other)),
                false,
                true,
                false,
            ),
            ("unknown ancestor", Some(&other), None, false, true, false),
            (
                "conflict",
                Some(&other),
                Some((&ancestor, &ancestor)),
                false,
                true,
                false,
            ),
        ];
        for (label, server, ancestor, pushes, forced, records_without_import) in rows {
            for (apply, force) in [(false, false), (false, true), (true, false), (true, true)] {
                let (_dir, root) = temp();
                if let Some((local, server)) = ancestor {
                    let mut baseline = Baseline::default();
                    baseline.set("Things", "T", hash_of(local), hash_of(server));
                    baseline.write(&root, "default").unwrap();
                }
                let path = Baseline::path(&root, "default");
                let before = std::fs::read(&path).ok();
                let fake = Fake::holding(server.map(<[u8]>::to_vec));

                push(&fake, &root, &target(&working), apply, force).unwrap();

                let sent = *fake.imports.borrow();
                let expected_sends = apply && (pushes || (forced && force));
                assert_eq!(
                    sent,
                    usize::from(expected_sends),
                    "{label} apply={apply} force={force}"
                );
                let after = std::fs::read(&path).ok();
                let records = apply && (expected_sends || records_without_import);
                if records {
                    assert_ne!(
                        after, before,
                        "{label} apply={apply} force={force}: baseline must record"
                    );
                } else {
                    assert_eq!(
                        after, before,
                        "{label} apply={apply} force={force}: baseline must not move"
                    );
                }
            }
        }
    }

    #[test]
    fn a_file_holding_two_entities_is_not_pushed() {
        let (_dir, root) = temp();
        let fake = Fake::holding(None);
        let two = b"<Entities><Things><Thing name=\"A\"></Thing><Thing name=\"B\"></Thing></Things></Entities>";
        let error = push(&fake, &root, &target(two), true, false).unwrap_err();
        assert!(matches!(error, PushError::Working(_)), "{error}");
        assert_eq!(*fake.imports.borrow(), 0);
    }

    fn with_speed(script: &str, speed: u32) -> Vec<u8> {
        format!(
            "<Entities><Things><Thing name=\"T\" projectName=\"P\"><ThingProperties>             <speed><Value>{speed}</Value></speed></ThingProperties>             <code><![CDATA[{script}]]></code></Thing></Things></Entities>"
        )
        .into_bytes()
    }

    fn property_values() -> Vec<super::super::server_owned::Part> {
        vec![super::super::server_owned::Part::Properties(
            Default::default(),
        )]
    }

    /// A baseline recorded before any ownership rule: plain `v14:<sha>` on both sides.
    fn plain_baseline(root: &Path, recorded: &[u8]) {
        let hash = normalise::hash(recorded).unwrap();
        let mut baseline = Baseline::default();
        baseline.set("Things", "T", hash.clone(), hash);
        baseline.write(root, "default").unwrap();
    }

    #[test]
    fn a_new_ownership_rule_does_not_hide_that_only_the_repository_changed() {
        let (_dir, root) = temp();
        let recorded = with_speed("old();", 1);
        plain_baseline(&root, &recorded);
        let fake = Fake::holding(Some(recorded));
        let edited = with_speed("new();", 1);
        let parts = property_values();
        let outcome = push_with_parts(
            &fake,
            &root,
            "default",
            &target(&edited),
            true,
            false,
            &parts,
        )
        .unwrap();
        assert_eq!(outcome, Outcome::Pushed { created: false });
        // The baseline is now recorded under the current policy.
        let after = Baseline::load(&root, "default").unwrap();
        let entry = after.get("Things", "T").unwrap();
        assert!(entry.local.starts_with("v14:so1:"), "{}", entry.local);
        assert_eq!(entry.local, entry.server);
    }

    #[test]
    fn a_new_ownership_rule_still_refuses_when_the_server_changed_too() {
        let (_dir, root) = temp();
        plain_baseline(&root, &with_speed("old();", 1));
        let fake = Fake::holding(Some(with_speed("theirs();", 1)));
        let edited = with_speed("new();", 1);
        let parts = property_values();
        let outcome = push_with_parts(
            &fake,
            &root,
            "default",
            &target(&edited),
            true,
            false,
            &parts,
        )
        .unwrap();
        let Outcome::Refused(refusal) = outcome else {
            panic!("{outcome:?}");
        };
        assert!(matches!(
            refusal,
            Refusal::UnknownAncestor {
                policy_changed: true,
                ..
            }
        ));
        assert_eq!(
            refusal.next_steps().first(),
            Some(&PushStep::RecordBaseline)
        );
        assert_eq!(*fake.imports.borrow(), 0);
    }

    #[test]
    fn a_baseline_under_another_ownership_policy_cannot_be_restated() {
        let (_dir, root) = temp();
        let recorded = with_speed("old();", 1);
        let other = vec![super::super::server_owned::Part::Members];
        let hash = normalise::hash_with_parts(&recorded, &other).unwrap();
        let mut baseline = Baseline::default();
        baseline.set("Things", "T", hash.clone(), hash);
        baseline.write(&root, "default").unwrap();
        let fake = Fake::holding(Some(recorded));
        let edited = with_speed("new();", 1);
        let parts = property_values();
        let outcome = push_with_parts(
            &fake,
            &root,
            "default",
            &target(&edited),
            true,
            false,
            &parts,
        )
        .unwrap();
        assert!(matches!(
            outcome,
            Outcome::Refused(Refusal::UnknownAncestor {
                policy_changed: true,
                ..
            })
        ));
    }
    #[test]
    fn template_filled_values_are_kept_and_record_the_actual_server_baseline() {
        struct TemplateRemote {
            back: Vec<u8>,
            imported: RefCell<bool>,
        }
        impl Remote for TemplateRemote {
            fn project_exists(&self, _: &str) -> Result<bool, ServerError> {
                Ok(true)
            }
            fn fetch(&self, _: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
                Ok(self.imported.borrow().then(|| self.back.clone()))
            }
            fn export_owned(&self, key: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
                self.fetch(key)
            }
            fn import(&self, _: &str, _: &[u8]) -> Result<(), ServerError> {
                *self.imported.borrow_mut() = true;
                Ok(())
            }
        }
        for (template, back) in [
            (
                "RemoteThing",
                include_bytes!("../../tests/fixtures/read_back/RemoteThing.xml").as_slice(),
            ),
            (
                "IndustrialGateway",
                include_bytes!("../../tests/fixtures/read_back/IndustrialGateway.xml").as_slice(),
            ),
        ] {
            let (_guard, root) = temp();
            let sent = format!(r#"<Entities><Things><Thing name="Acme.TemplateThing" thingTemplate="{template}" inheritedValueStream="" valueStream=""><ConfigurationTables/><ThingShape><PropertyDefinitions/></ThingShape><ThingProperties/></Thing></Things></Entities>"#).into_bytes();
            let remote = TemplateRemote {
                back: back.to_vec(),
                imported: RefCell::new(false),
            };
            let mut target = target(&sent);
            target.key = EntityKey::new("Things", "Acme.TemplateThing").unwrap();
            assert_eq!(
                push(&remote, &root, &target, true, false).unwrap(),
                Outcome::Pushed { created: true }
            );
            let baseline = Baseline::load(&root, "default").unwrap();
            let ancestor = baseline.get("Things", "Acme.TemplateThing").unwrap();
            assert_eq!(ancestor.local, normalise::hash(&sent).unwrap());
            assert_eq!(ancestor.server, normalise::hash(back).unwrap());
            assert_eq!(
                push(&remote, &root, &target, true, false).unwrap(),
                Outcome::AlreadyThere
            );
            let changed = String::from_utf8(back.to_vec())
                .unwrap()
                .replace("<Value>0</Value>", "<Value>1</Value>");
            assert!(
                !normalise::read_back_matches(back, changed.as_bytes(), &[], &Default::default()),
                "authored values stay significant"
            );
        }
    }

    /// A forced push past `DeletedOnServer` creates the entity, so it needs its project as a
    /// plain create does.
    #[test]
    fn a_forced_push_past_a_deleted_entity_still_requires_its_project() {
        struct Gone {
            held: RefCell<Option<Vec<u8>>>,
            project: RefCell<bool>,
            imports: RefCell<usize>,
        }
        impl Remote for Gone {
            fn project_exists(&self, _: &str) -> Result<bool, ServerError> {
                Ok(*self.project.borrow())
            }
            fn fetch(&self, _: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
                Ok(self.held.borrow().clone())
            }
            fn import(&self, _: &str, xml: &[u8]) -> Result<(), ServerError> {
                *self.imports.borrow_mut() += 1;
                *self.held.borrow_mut() = Some(xml.to_vec());
                Ok(())
            }
        }
        let (_dir, root) = temp();
        let bytes = entity("a();");
        let remote = Gone {
            held: RefCell::new(None),
            project: RefCell::new(true),
            imports: RefCell::new(0),
        };
        assert_eq!(
            push(&remote, &root, &target(&bytes), true, false).unwrap(),
            Outcome::Pushed { created: true }
        );
        // The entity and its project vanish from the server; the baseline still knows the entity.
        *remote.held.borrow_mut() = None;
        *remote.project.borrow_mut() = false;
        for apply in [false, true] {
            let error = push(&remote, &root, &target(&bytes), apply, true).unwrap_err();
            assert!(matches!(error, PushError::MissingProject(_)), "{error}");
        }
        assert_eq!(*remote.imports.borrow(), 1, "nothing is imported");
        // Without force the refusal stands and the project is not asked about.
        assert!(matches!(
            push(&remote, &root, &target(&bytes), true, false).unwrap(),
            Outcome::Refused(Refusal::DeletedOnServer)
        ));
    }

    /// The import went through and only the read-back is bad: the error says so, and says the
    /// baseline was not updated.
    #[test]
    fn an_unparsable_read_back_after_an_import_is_not_a_server_read_failure() {
        struct Garbles {
            imported: RefCell<bool>,
        }
        impl Remote for Garbles {
            fn project_exists(&self, _: &str) -> Result<bool, ServerError> {
                Ok(true)
            }
            fn fetch(&self, _: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
                Ok(self
                    .imported
                    .borrow()
                    .then(|| b"<Entities><Things><Thing".to_vec()))
            }
            fn import(&self, _: &str, _: &[u8]) -> Result<(), ServerError> {
                *self.imported.borrow_mut() = true;
                Ok(())
            }
        }
        let (_dir, root) = temp();
        let remote = Garbles {
            imported: RefCell::new(false),
        };
        let bytes = entity("a();");
        let error = push(&remote, &root, &target(&bytes), true, false).unwrap_err();
        assert!(
            matches!(error, PushError::ReadBackUnreadable { .. }),
            "{error}"
        );
        let text = error.to_string();
        assert!(text.contains("the import succeeded"), "{text}");
        assert!(text.contains("baseline was not updated"), "{text}");
        assert_eq!(error.code(), ErrorCode::NotVerified);
        assert!(!Baseline::path(&root, "default").exists());
    }

    /// The sentence shape of every push failure, with each step worded as `[Step]`.
    #[test]
    fn a_push_failure_places_each_step_in_its_sentence() {
        let key = || Box::new(EntityKey::new("Things", "A.T").unwrap());
        let word = |step: &RecoveryStep| format!("[{step:?}]");
        let described = |error: PushError| error.describe(Some(&word));
        assert_eq!(
            described(PushError::MissingProject("P".into())),
            "project P is not on the server; push it first ([PushEntity { entity: \"Projects/P\" }])"
        );
        assert_eq!(
            described(PushError::NotKept {
                entity: key(),
                sent: "s".into(),
                read_back: None,
                differences: vec!["x".into()],
            }),
            "the import reported success, but the server did not keep what was sent (sent s, read back nothing: the entity is missing); the baseline was not updated. [ShowKeptCopy { entity: \"Things/A.T\" }] shows what the server kept; it differs at x"
        );
        let unverified = described(PushError::Unverified {
            entity: key(),
            source: ServerError::InvalidUrl("u".into()),
        });
        assert!(
            unverified.contains("was not updated. Run [CheckStatus { entity: \"Things/A.T\" }] once the server answers (")
                && unverified.ends_with(')'),
            "{unverified}"
        );
        let unreadable = described(PushError::ReadBackUnreadable {
            entity: key(),
            source: NormaliseError::Malformed("m".into()),
        });
        assert!(
            unreadable.contains("was not updated. Run [CheckStatusAndDiff { entity: \"Things/A.T\" }] to inspect it (")
                && unreadable.ends_with(')'),
            "{unreadable}"
        );
        for error in [
            PushError::MissingProject("P".into()),
            PushError::NotKept {
                entity: key(),
                sent: "s".into(),
                read_back: None,
                differences: Vec::new(),
            },
        ] {
            let text = error.to_string();
            assert!(!text.contains("twaco ") && !text.contains(" --"), "{text}");
            assert!(!text.contains('['), "{text}");
        }
    }
}
