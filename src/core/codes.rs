//! Stable categories for errors exposed by adapters.

use serde::Serialize;

/// A machine-readable category for a failure and the caller's next action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ErrorCode {
    /// Correct the supplied arguments and try again.
    InvalidArguments,
    /// Choose an entity that exists in the solution.
    UnknownEntity,
    /// Disambiguate the requested entity.
    Ambiguous,
    /// Choose a name or destination that does not already exist.
    AlreadyExists,
    /// Ask a person to review or explicitly allow the refused operation.
    GuardRefused,
    /// Inspect and fix the failed gate before trying again.
    GateFailed,
    /// Re-plan because the repository changed since planning.
    StalePlan,
    /// Retry later, after the other workspace writer finishes.
    WorkspaceLocked,
    /// Re-plan against the server state before trying again.
    ServerConflict,
    /// Retry later or inspect the server connection.
    ServerUnreachable,
    /// Inspect the server response and configuration.
    ServerError,
    /// Inspect the server state before retrying an operation that was not verified.
    NotVerified,
    /// Ask a person to repair the incomplete rollback.
    RollbackFailed,
    /// Inspect the repository and local filesystem, then retry.
    IoError,
    /// Inspect and correct invalid repository or server data.
    InvalidData,
    /// Inspect the message; this failure has not yet been classified.
    Unclassified,
}

impl ErrorCode {
    #[cfg(test)]
    pub(crate) const ALL: [Self; 16] = [
        Self::InvalidArguments,
        Self::UnknownEntity,
        Self::Ambiguous,
        Self::AlreadyExists,
        Self::GuardRefused,
        Self::GateFailed,
        Self::StalePlan,
        Self::WorkspaceLocked,
        Self::ServerConflict,
        Self::ServerUnreachable,
        Self::ServerError,
        Self::NotVerified,
        Self::RollbackFailed,
        Self::IoError,
        Self::InvalidData,
        Self::Unclassified,
    ];

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidArguments => "invalid_arguments",
            Self::UnknownEntity => "unknown_entity",
            Self::Ambiguous => "ambiguous",
            Self::AlreadyExists => "already_exists",
            Self::GuardRefused => "guard_refused",
            Self::GateFailed => "gate_failed",
            Self::StalePlan => "stale_plan",
            Self::WorkspaceLocked => "workspace_locked",
            Self::ServerConflict => "server_conflict",
            Self::ServerUnreachable => "server_unreachable",
            Self::ServerError => "server_error",
            Self::NotVerified => "not_verified",
            Self::RollbackFailed => "rollback_failed",
            Self::IoError => "io_error",
            Self::InvalidData => "invalid_data",
            Self::Unclassified => "unclassified",
        }
    }
}

/// An error whose stable category can be returned by an adapter.
pub(crate) trait Coded {
    fn code(&self) -> ErrorCode;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn strings_are_unique_and_serialize_as_declared() {
        let strings: BTreeSet<_> = ErrorCode::ALL.iter().map(|code| code.as_str()).collect();
        assert_eq!(strings.len(), ErrorCode::ALL.len());
        for code in ErrorCode::ALL {
            assert_eq!(
                serde_json::to_string(&code).unwrap(),
                format!("\"{}\"", code.as_str())
            );
        }
    }

    #[test]
    fn foundational_codes_match_their_variants() {
        assert_eq!(
            super::super::lock::LockError::Held {
                holder: String::new()
            }
            .code(),
            ErrorCode::WorkspaceLocked
        );
        assert_eq!(
            super::super::workspace::WorkspaceError::UnknownEntity {
                name: String::new()
            }
            .code(),
            ErrorCode::UnknownEntity
        );
        assert_eq!(
            super::super::entity::key::EntityKey::parse("bad")
                .unwrap_err()
                .code(),
            ErrorCode::InvalidArguments
        );
    }

    use std::fmt::Debug;
    use std::path::PathBuf;

    use crate::core::server::{Method, ServerError};

    /// A variant's mapping, with the variant named in the failure message.
    fn is<E: Coded + Debug>(error: E, expected: ErrorCode) {
        assert_eq!(error.code(), expected, "{error:?}");
    }

    fn text() -> String {
        String::new()
    }

    fn path() -> PathBuf {
        PathBuf::new()
    }

    fn transport() -> ServerError {
        ServerError::Transport {
            method: Method::Get,
            url: text(),
            why: text(),
        }
    }

    fn http() -> ServerError {
        ServerError::Http {
            method: Method::Get,
            status: 500,
            url: text(),
            body: text(),
        }
    }

    #[test]
    fn lock_error() {
        use crate::core::lock::LockError;
        is(
            LockError::Held { holder: text() },
            ErrorCode::WorkspaceLocked,
        );
        is(LockError::Link { path: path() }, ErrorCode::GuardRefused);
        is(
            LockError::Io {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
        is(
            LockError::Recovery { message: text() },
            ErrorCode::RollbackFailed,
        );
    }

    #[test]
    fn transaction_error() {
        use crate::core::transaction::TransactionError;
        is(
            TransactionError::Invalid(text()),
            ErrorCode::InvalidArguments,
        );
        is(TransactionError::Stale(text()), ErrorCode::StalePlan);
        is(
            TransactionError::Io {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
        is(
            TransactionError::Failed {
                why: text(),
                rolled_back: true,
                journal: None,
                leftover: vec![],
            },
            ErrorCode::IoError,
        );
        is(
            TransactionError::Failed {
                why: text(),
                rolled_back: false,
                journal: Some(path()),
                leftover: vec![],
            },
            ErrorCode::RollbackFailed,
        );
        is(
            TransactionError::Unrecorded {
                why: text(),
                journal: path(),
            },
            ErrorCode::IoError,
        );
    }

    #[test]
    fn server_error() {
        is(ServerError::InvalidUrl(text()), ErrorCode::InvalidArguments);
        is(transport(), ErrorCode::ServerUnreachable);
        is(http(), ErrorCode::ServerError);
        is(
            ServerError::Rejected {
                method: crate::core::server::Method::Post,
                url: text(),
                body: text(),
            },
            ErrorCode::ServerError,
        );
        is(
            ServerError::UnsupportedCharset(text()),
            ErrorCode::ServerError,
        );
        is(ServerError::InvalidUtf8 { at: 0 }, ErrorCode::ServerError);
        is(
            ServerError::InvalidResponse {
                method: crate::core::server::Method::Post,
                url: text(),
                why: text(),
            },
            ErrorCode::ServerError,
        );
    }

    #[test]
    fn workspace_error() {
        use crate::core::workspace::WorkspaceError;
        is(
            WorkspaceError::UnknownEntity { name: text() },
            ErrorCode::UnknownEntity,
        );
        is(
            WorkspaceError::Ambiguous {
                name: text(),
                found: vec![],
            },
            ErrorCode::Ambiguous,
        );
        is(
            WorkspaceError::InvalidCallTarget { name: text() },
            ErrorCode::InvalidArguments,
        );
        is(
            WorkspaceError::Io {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
    }

    #[test]
    fn config_error() {
        use crate::core::config::ConfigError;
        is(
            ConfigError::NotFound { from: path() },
            ErrorCode::InvalidData,
        );
        is(
            ConfigError::Unreadable {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
        is(
            ConfigError::Invalid {
                path: path(),
                why: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            ConfigError::NoProjects { path: path() },
            ErrorCode::InvalidData,
        );
        is(
            ConfigError::DuplicateProject { name: text() },
            ErrorCode::InvalidData,
        );
        is(ConfigError::BlankProjectName, ErrorCode::InvalidData);
        is(ConfigError::BlankCheckName, ErrorCode::InvalidData);
        is(
            ConfigError::EmptyCheckCommand { name: text() },
            ErrorCode::InvalidData,
        );
        is(ConfigError::EmptyTypesCompiler, ErrorCode::InvalidData);
        is(
            ConfigError::EscapingPath {
                what: "path",
                value: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            ConfigError::UnknownDependency {
                project: text(),
                missing: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            ConfigError::DependencyCycle { names: vec![] },
            ErrorCode::InvalidData,
        );
    }

    #[test]
    fn profile_error() {
        use crate::core::profile::ProfileError;
        is(
            ProfileError::InvalidName(text()),
            ErrorCode::InvalidArguments,
        );
        is(
            ProfileError::Missing {
                name: text(),
                searched: vec![],
            },
            ErrorCode::InvalidData,
        );
        is(
            ProfileError::Unreadable {
                path: path(),
                why: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            ProfileError::Invalid {
                path: path(),
                why: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            ProfileError::Incomplete {
                source: text(),
                missing: vec![],
            },
            ErrorCode::InvalidData,
        );
    }

    #[test]
    fn rename_error() {
        use crate::core::rename::RenameError;
        is(
            RenameError::InvalidNew { message: text() },
            ErrorCode::InvalidArguments,
        );
        is(
            RenameError::InvalidOld { message: text() },
            ErrorCode::InvalidArguments,
        );
        is(
            RenameError::Same { name: text() },
            ErrorCode::InvalidArguments,
        );
        is(
            RenameError::Nested {
                old: text(),
                new: text(),
            },
            ErrorCode::InvalidArguments,
        );
        is(
            RenameError::Unknown { old: text() },
            ErrorCode::UnknownEntity,
        );
        is(
            RenameError::Ambiguous {
                old: text(),
                files: vec![],
            },
            ErrorCode::Ambiguous,
        );
        is(
            RenameError::Exists { conflicts: vec![] },
            ErrorCode::AlreadyExists,
        );
        is(
            RenameError::DatabaseHalf {
                shapes: vec![],
                unsure: vec![],
            },
            ErrorCode::GuardRefused,
        );
        is(
            RenameError::ServiceScope { message: text() },
            ErrorCode::GuardRefused,
        );
        is(
            RenameError::TableScope { message: text() },
            ErrorCode::GuardRefused,
        );
        is(
            RenameError::WouldDesync { entities: vec![] },
            ErrorCode::GuardRefused,
        );
        is(
            RenameError::GatesFail { gates: vec![] },
            ErrorCode::GateFailed,
        );
        is(RenameError::Stale { path: path() }, ErrorCode::StalePlan);
        is(
            RenameError::PlanChanged {
                expected: text(),
                actual: text(),
            },
            ErrorCode::StalePlan,
        );
        is(
            RenameError::RollbackFailed {
                original: Box::new(RenameError::Stale { path: path() }),
                leftover: vec![],
            },
            ErrorCode::RollbackFailed,
        );
        is(RenameError::Unrecorded { why: text() }, ErrorCode::IoError);
        is(
            RenameError::Io {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
        is(
            RenameError::Apply {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
        is(
            RenameError::Xml {
                path: path(),
                why: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            RenameError::Splice {
                path: path(),
                why: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            RenameError::InvalidLedger {
                path: path(),
                why: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            RenameError::Unreadable { files: vec![] },
            ErrorCode::InvalidData,
        );
    }

    #[test]
    fn refusal() {
        use crate::core::push::Refusal;
        is(Refusal::DeletedOnServer, ErrorCode::ServerConflict);
        is(
            Refusal::UnknownAncestor {
                server: text(),
                policy_changed: false,
            },
            ErrorCode::ServerConflict,
        );
        is(
            Refusal::Conflict {
                server: text(),
                baseline: text(),
            },
            ErrorCode::ServerConflict,
        );
    }

    #[test]
    fn push_error() {
        use crate::core::baseline::BaselineError;
        use crate::core::normalise::NormaliseError;
        use crate::core::push::PushError;
        is(
            PushError::Working(NormaliseError::Malformed(text())),
            ErrorCode::InvalidData,
        );
        is(
            PushError::Server(NormaliseError::Malformed(text())),
            ErrorCode::InvalidData,
        );
        // Delegation: the wrapped error decides.
        is(PushError::Remote(transport()), ErrorCode::ServerUnreachable);
        is(PushError::Remote(http()), ErrorCode::ServerError);
        is(
            PushError::Unverified {
                entity: Box::new(
                    crate::core::entity::key::EntityKey::new("Things", "Acme.T").unwrap(),
                ),
                source: transport(),
            },
            ErrorCode::NotVerified,
        );
        is(
            PushError::ReadBackUnreadable {
                entity: Box::new(
                    crate::core::entity::key::EntityKey::new("Things", "Acme.T").unwrap(),
                ),
                source: NormaliseError::Malformed(text()),
            },
            ErrorCode::NotVerified,
        );
        is(
            PushError::NotKept {
                entity: Box::new(
                    crate::core::entity::key::EntityKey::new("Things", "Acme.T").unwrap(),
                ),
                sent: text().into(),
                read_back: None,
                differences: Vec::new(),
            },
            ErrorCode::NotVerified,
        );
        is(
            PushError::Baseline(BaselineError::Io {
                path: path(),
                why: text(),
            }),
            ErrorCode::IoError,
        );
        is(
            PushError::Baseline(BaselineError::Invalid {
                path: path(),
                why: text(),
            }),
            ErrorCode::InvalidData,
        );
    }

    #[test]
    fn baseline_error() {
        use crate::core::baseline::BaselineError;
        is(
            BaselineError::Io {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
        is(
            BaselineError::Invalid {
                path: path(),
                why: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            BaselineError::Missing {
                collection: text(),
                name: text(),
            },
            ErrorCode::InvalidData,
        );
    }

    #[test]
    fn delete_error() {
        use crate::core::entity::delete::DeleteError;
        is(
            DeleteError::Remote {
                entity: text(),
                why: transport(),
            },
            ErrorCode::ServerUnreachable,
        );
        is(
            DeleteError::Remote {
                entity: text(),
                why: http(),
            },
            ErrorCode::ServerError,
        );
        is(DeleteError::Target(text()), ErrorCode::InvalidArguments);
        is(
            DeleteError::Ledger {
                path: path(),
                why: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            DeleteError::Write {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
        is(DeleteError::Backup(text()), ErrorCode::IoError);
    }

    #[test]
    fn carry_error() {
        use crate::core::entity::carry::CarryError;
        is(CarryError::Ledger { why: text() }, ErrorCode::InvalidData);
        is(
            CarryError::Arguments { why: text() },
            ErrorCode::InvalidArguments,
        );
    }

    #[test]
    fn export_error() {
        use crate::core::export::ExportError;
        is(
            ExportError::Remote(transport()),
            ErrorCode::ServerUnreachable,
        );
        is(ExportError::Remote(http()), ErrorCode::ServerError);
        is(ExportError::Invalid(text()), ErrorCode::InvalidArguments);
    }

    #[test]
    fn backup_error() {
        use crate::core::backup::BackupError;
        is(
            BackupError::Remote {
                entity: text(),
                why: transport(),
            },
            ErrorCode::ServerUnreachable,
        );
        is(
            BackupError::Remote {
                entity: text(),
                why: http(),
            },
            ErrorCode::ServerError,
        );
        is(
            BackupError::Io {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
        is(
            BackupError::Unreadable { entity: text() },
            ErrorCode::InvalidData,
        );
        is(
            BackupError::Invalid {
                path: path(),
                why: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            BackupError::NoSuchSet { id: text() },
            ErrorCode::UnknownEntity,
        );
        is(BackupError::Plan(text()), ErrorCode::GuardRefused);
    }

    #[test]
    fn relocate_error() {
        use crate::core::relocate::{Member, RelocateError};
        is(RelocateError::Invalid(text()), ErrorCode::InvalidArguments);
        is(
            RelocateError::Unknown { name: text() },
            ErrorCode::UnknownEntity,
        );
        is(
            RelocateError::NotDeclared {
                entity: text(),
                member: Member::Service,
                name: text(),
            },
            ErrorCode::UnknownEntity,
        );
        is(
            RelocateError::Unreadable { files: vec![] },
            ErrorCode::InvalidData,
        );
        is(
            RelocateError::Xml {
                path: path(),
                why: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            RelocateError::Inherited {
                entity: text(),
                name: text(),
                declared_on: text(),
            },
            ErrorCode::GuardRefused,
        );
        is(RelocateError::Refused(text()), ErrorCode::GuardRefused);
        is(
            RelocateError::Exists { conflicts: vec![] },
            ErrorCode::AlreadyExists,
        );
        is(
            RelocateError::Apply {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
        is(RelocateError::Verification(text()), ErrorCode::StalePlan);
        is(
            RelocateError::Write(crate::core::transaction::TransactionError::Failed {
                why: text(),
                rolled_back: false,
                journal: None,
                leftover: vec![],
            }),
            ErrorCode::RollbackFailed,
        );
    }

    #[test]
    fn new_block_error() {
        use crate::core::newblock::NewBlockError;
        is(NewBlockError::Invalid(text()), ErrorCode::InvalidArguments);
        is(NewBlockError::Exists(vec![]), ErrorCode::AlreadyExists);
        is(
            NewBlockError::Io {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
        is(
            NewBlockError::Write(crate::core::transaction::TransactionError::Failed {
                why: text(),
                rolled_back: false,
                journal: None,
                leftover: vec![],
            }),
            ErrorCode::RollbackFailed,
        );
    }

    #[test]
    fn key_error() {
        use crate::core::entity::key::EntityKey;
        is(
            EntityKey::parse("bad").unwrap_err(),
            ErrorCode::InvalidArguments,
        );
        is(
            EntityKey::new("Things", "").unwrap_err(),
            ErrorCode::InvalidArguments,
        );
    }

    #[test]
    fn types_error() {
        use crate::core::types::TypesError;
        use crate::core::workspace::WorkspaceError;
        is(
            TypesError::Lock(crate::core::lock::LockError::Link { path: path() }),
            ErrorCode::GuardRefused,
        );
        is(
            TypesError::Workspace(WorkspaceError::UnknownEntity { name: text() }),
            ErrorCode::UnknownEntity,
        );
        is(
            TypesError::Remote(transport()),
            ErrorCode::ServerUnreachable,
        );
        is(TypesError::Platform(text()), ErrorCode::InvalidData);
    }

    #[test]
    fn check_error() {
        // A string newtype: every failure is about running the compiler or its scratch files.
        use crate::core::types::CheckError;
        is(CheckError(text()), ErrorCode::IoError);
    }

    #[test]
    fn retemplate_error() {
        use crate::core::retemplate::RetemplateError;
        is(
            RetemplateError::Invalid(text()),
            ErrorCode::InvalidArguments,
        );
        is(
            RetemplateError::Unknown { name: text() },
            ErrorCode::UnknownEntity,
        );
        is(
            RetemplateError::Unreadable { files: vec![] },
            ErrorCode::InvalidData,
        );
        is(
            RetemplateError::Xml {
                path: path(),
                why: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            RetemplateError::Loss { reasons: vec![] },
            ErrorCode::GuardRefused,
        );
        is(
            RetemplateError::Apply {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
    }

    #[test]
    fn copy_error() {
        use crate::core::datatable_copy::CopyError;
        is(CopyError::Arguments(text()), ErrorCode::InvalidArguments);
        is(CopyError::Ledger(text()), ErrorCode::InvalidData);
        is(CopyError::Refused(text()), ErrorCode::GuardRefused);
        is(CopyError::Server(transport()), ErrorCode::ServerUnreachable);
        is(CopyError::Server(http()), ErrorCode::ServerError);
    }

    #[test]
    fn catalog_error() {
        use crate::core::catalog::CatalogError;
        is(CatalogError::Invalid(text()), ErrorCode::InvalidArguments);
        is(
            CatalogError::UnknownEntity(text()),
            ErrorCode::UnknownEntity,
        );
        is(CatalogError::Ambiguous(text()), ErrorCode::Ambiguous);
    }

    #[test]
    fn table_error() {
        use crate::core::config_table::TableError;
        is(
            TableError::Remote(transport()),
            ErrorCode::ServerUnreachable,
        );
        is(
            TableError::PartlyRestored {
                why: http(),
                left: vec![],
            },
            ErrorCode::ServerError,
        );
        is(TableError::Shape(text()), ErrorCode::InvalidData);
        is(
            TableError::Backup {
                path: text(),
                why: text(),
            },
            ErrorCode::InvalidData,
        );
        is(TableError::Repository(text()), ErrorCode::InvalidData);
        is(
            TableError::WrongBackup {
                expected: text(),
                found: text(),
            },
            ErrorCode::GuardRefused,
        );
        is(TableError::NoPrimaryKey, ErrorCode::GuardRefused);
        is(
            TableError::KeyMismatch {
                backup: vec![],
                server: vec![],
            },
            ErrorCode::GuardRefused,
        );
        is(TableError::BadKey(text()), ErrorCode::GuardRefused);
        is(TableError::NotRestored(vec![]), ErrorCode::NotVerified);
    }

    #[test]
    fn repo_error() {
        use crate::core::repo::RepoError;
        is(RepoError::Remote(transport()), ErrorCode::ServerUnreachable);
        is(RepoError::Shape(text()), ErrorCode::InvalidData);
        is(RepoError::Invalid(text()), ErrorCode::InvalidArguments);
        is(
            RepoError::Local {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
    }

    #[test]
    fn settings_error() {
        use crate::core::settings::SettingsError;
        is(
            SettingsError::Remote(transport()),
            ErrorCode::ServerUnreachable,
        );
        is(SettingsError::Remote(http()), ErrorCode::ServerError);
        is(SettingsError::Shape(text()), ErrorCode::InvalidData);
        is(SettingsError::Invalid(text()), ErrorCode::InvalidArguments);
    }

    #[test]
    fn extension_error() {
        use crate::core::extensions::ExtensionError;
        is(
            ExtensionError::Remote(transport()),
            ErrorCode::ServerUnreachable,
        );
        is(ExtensionError::Shape(text()), ErrorCode::InvalidData);
        is(ExtensionError::Invalid(text()), ErrorCode::InvalidArguments);
    }

    #[test]
    fn logs_error() {
        use crate::core::logs::LogsError;
        is(LogsError::Remote(transport()), ErrorCode::ServerUnreachable);
        is(LogsError::Shape(text()), ErrorCode::InvalidData);
        is(LogsError::Invalid(text()), ErrorCode::InvalidArguments);
    }

    #[test]
    fn impact_error() {
        use crate::core::impact::ImpactError;
        use crate::core::workspace::WorkspaceError;
        is(
            ImpactError::Entity(WorkspaceError::UnknownEntity { name: text() }),
            ErrorCode::UnknownEntity,
        );
        is(
            ImpactError::Entity(WorkspaceError::Ambiguous {
                name: text(),
                found: vec![text()],
            }),
            ErrorCode::Ambiguous,
        );
    }

    #[test]
    fn package_error() {
        use crate::core::package::PackageError;
        is(PackageError::Invalid(text()), ErrorCode::InvalidArguments);
        is(
            PackageError::Io {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
    }

    #[test]
    fn help_error() {
        use crate::core::help::HelpError;
        is(
            HelpError::Fetch {
                url: text(),
                why: text(),
            },
            ErrorCode::ServerUnreachable,
        );
        is(
            HelpError::Cache {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
        is(HelpError::Index(text()), ErrorCode::InvalidData);
        is(HelpError::Invalid(text()), ErrorCode::InvalidArguments);
    }

    #[test]
    fn javadoc_read_error() {
        use crate::core::javadoc::ReadError;
        is(ReadError::NotAPage(text()), ErrorCode::InvalidData);
        is(
            ReadError::UnknownMember(text()),
            ErrorCode::InvalidArguments,
        );
    }

    #[test]
    fn guide_error() {
        use crate::core::guide::GuideError;
        is(GuideError::Invalid(text()), ErrorCode::InvalidArguments);
    }

    #[test]
    fn search_and_entity_get_errors() {
        use crate::core::entity::get::GetError;
        use crate::core::search::SearchError;
        is(SearchError::Invalid(text()), ErrorCode::InvalidArguments);
        is(SearchError::Reply(text()), ErrorCode::InvalidData);
        is(GetError::Invalid(text()), ErrorCode::InvalidArguments);
        is(
            GetError::NotOnServer(crate::core::entity::key::EntityKey::new("Things", "T").unwrap()),
            ErrorCode::UnknownEntity,
        );
    }

    #[test]
    fn adopt_error() {
        use crate::core::adopt::AdoptError;
        is(
            AdoptError::Export {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
        is(
            AdoptError::Repository {
                path: path(),
                why: text(),
            },
            ErrorCode::IoError,
        );
        is(
            AdoptError::Write(crate::core::transaction::TransactionError::Stale(text())),
            ErrorCode::StalePlan,
        );
    }

    #[test]
    fn db_error() {
        // A string newtype that mixes caller, server and local failures: unclassified until it
        // gains variants.
        use crate::core::db::DbError;
        is(DbError(text()), ErrorCode::Unclassified);
    }

    #[test]
    fn deploy_error() {
        use crate::core::baseline::BaselineError;
        use crate::core::deploy::DeployError;
        let io = || BaselineError::Io {
            path: path(),
            why: text(),
        };
        is(DeployError::Baseline(io()), ErrorCode::IoError);
        is(
            DeployError::Working {
                collection: text(),
                name: text(),
                why: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            DeployError::Server {
                collection: text(),
                name: text(),
                why: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            DeployError::UnknownPlaceholder {
                project: text(),
                key: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            DeployError::PlaceholderNotText {
                project: text(),
                key: text(),
            },
            ErrorCode::InvalidData,
        );
        is(
            DeployError::ParseUnavailable {
                entity: text(),
                service: text(),
                source: transport(),
            },
            ErrorCode::ServerUnreachable,
        );
        is(DeployError::ParseFailed(vec![]), ErrorCode::GateFailed);
        is(DeployError::Conflicts(vec![]), ErrorCode::ServerConflict);
        is(
            DeployError::AgentsOutside(vec![]),
            ErrorCode::ServerConflict,
        );
        is(
            DeployError::Import {
                project: text(),
                source: Box::new(http()),
                imported: vec![],
                notes: Box::default(),
                steps: Box::new([]),
                plans: vec![],
            },
            ErrorCode::ServerError,
        );
        is(
            DeployError::Narrowing {
                agent: text(),
                source: http(),
                put_back: Box::default(),
            },
            ErrorCode::ServerError,
        );
        is(
            DeployError::Call {
                project: text(),
                target: text(),
                service: text(),
                why: text(),
                imported: vec![],
            },
            ErrorCode::ServerError,
        );
        is(DeployError::NotKept(Box::default()), ErrorCode::NotVerified);
        // Delegation through the nested errors.
        is(
            DeployError::AfterImport {
                imported: vec![],
                source: Box::new(DeployError::Conflicts(vec![])),
            },
            ErrorCode::ServerConflict,
        );
        is(
            DeployError::Unrecorded {
                failure: Box::new(DeployError::ParseFailed(vec![])),
                why: io(),
                imported: vec![],
            },
            ErrorCode::GateFailed,
        );
    }

    #[test]
    fn import_error() {
        use crate::core::imports::ImportError;
        is(
            ImportError::Remote(transport()),
            ErrorCode::ServerUnreachable,
        );
        is(ImportError::Remote(http()), ErrorCode::ServerError);
        is(ImportError::Invalid(text()), ErrorCode::InvalidData);
    }
}
