//! Deploy orchestration through import and read-back.
//!
//! Bundling and workspace selection live elsewhere. This module owns the server-facing state
//! machine: live-parse every script, reuse push's two-sided decision table, import projects in
//! dependency order, then verify every entity and persist all matching baselines in one write.

use super::codes::{Coded, ErrorCode};
use super::{bundle, config, sidecar, workspace};

mod ai_order;
mod calls;
mod error;
mod excluded;
pub(crate) use excluded::mentions as import_prerequisites;
mod framework;
mod model;
mod plan;
mod remote;
mod run;

pub use ai_order::{AgentNarrowing, DroppedItems};
pub use error::{DeployError, DeployStep, WordDeployStep};
pub use framework::BlockStep;
pub(crate) use model::{
    Entity, NotKept, ParseFailure, PlanOptions, PlannedCall, ProjectBundle, Script, ServiceCall,
};
pub use model::{EntityPlan, NetworkChange, Report};

/// The plans a deploy refused, out of all it made.
pub fn refused(plans: &[EntityPlan]) -> impl Iterator<Item = &EntityPlan> {
    plans
        .iter()
        .filter(|plan| matches!(plan.decision, super::push::Decision::Refuse(_)))
}
pub(crate) use plan::{decide_all, decide_all_with_progress, plan_bundles};
pub(crate) use remote::{BaselineStore, DiskBaseline, Remote};
#[cfg(test)]
pub(crate) use run::run;
pub(crate) use run::{record_permission_group_targets, run_with_progress, RunOptions};

impl Coded for DeployError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Baseline(error) => error.code(),
            Self::Working { .. }
            | Self::Server { .. }
            | Self::UnknownPlaceholder { .. }
            | Self::PlaceholderNotText { .. } => ErrorCode::InvalidData,
            Self::ParseUnavailable { source, .. } | Self::Narrowing { source, .. } => source.code(),
            Self::Import { source, .. } => source.code(),
            Self::ParseFailed(_) => ErrorCode::GateFailed,
            Self::Conflicts(_) | Self::AgentsOutside(_) => ErrorCode::ServerConflict,
            Self::Call { .. } => ErrorCode::ServerError,
            Self::NotKept(_) => ErrorCode::NotVerified,
            Self::AfterImport { source, .. } => source.code(),
            Self::Unrecorded { failure, .. } => failure.code(),
        }
    }
}

#[cfg(test)]
mod tests;
