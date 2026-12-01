use super::super::baseline::BaselineError;
use super::super::server::ServerError;
use super::{EntityPlan, ParseFailure, Report};
use std::fmt;

/// One step that settles a failed deploy. Each adapter words it with its own flags or tool
/// arguments, so core never names either.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeployStep {
    /// Leave one entity, and what references it, out of the import. `entity` is `Collection/Name`.
    LeaveOut { entity: String },
}

#[derive(Debug)]
pub enum DeployError {
    Baseline(BaselineError),
    Working {
        collection: String,
        name: String,
        why: String,
    },
    Server {
        collection: String,
        name: String,
        why: String,
    },
    ParseUnavailable {
        entity: String,
        service: String,
        source: ServerError,
    },
    ParseFailed(Vec<ParseFailure>),
    Conflicts(Vec<EntityPlan>),
    /// Agents on the server outside the deploy allow items its namespaces drop, which the
    /// server refuses.
    AgentsOutside(Vec<super::AgentNarrowing>),
    /// `imported` are the projects that imported before this one; the baseline records them.
    Import {
        project: String,
        source: Box<ServerError>,
        imported: Vec<String>,
        /// The Importer's reason from the server log (or why it could not be read), then what
        /// happened to each agent narrowed before the imports and put back after this one.
        notes: Box<[String]>,
        /// Steps that settle the failure, which each adapter words. Each step comes with the
        /// number of `notes` entries that stand before it in the message.
        steps: Box<[(usize, DeployStep)]>,
        plans: Vec<EntityPlan>,
    },
    /// An agent's import without the allowances the deploy's namespaces drop failed, before any
    /// project imported.
    Narrowing {
        agent: String,
        source: ServerError,
        put_back: Box<[String]>,
    },
    UnknownPlaceholder {
        project: String,
        key: String,
    },
    /// A placeholder inside a longer string names an array or a table.
    PlaceholderNotText {
        project: String,
        key: String,
    },
    /// Every project had imported, and the baseline records them, when a call failed.
    Call {
        project: String,
        target: String,
        service: String,
        why: String,
        imported: Vec<String>,
    },
    NotKept(Box<Report>),
    /// A failure after projects had imported, which the server therefore already holds.
    AfterImport {
        imported: Vec<String>,
        source: Box<DeployError>,
    },
    /// A failure, and then the baseline for what did import could not be written either.
    Unrecorded {
        failure: Box<DeployError>,
        why: BaselineError,
        imported: Vec<String>,
    },
}

/// Words one deploy step for an adapter.
pub type WordDeployStep<'a> = &'a dyn Fn(&DeployStep) -> String;

impl fmt::Display for DeployError {
    /// Write the neutral message, which names no adapter's flags or tool arguments.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.describe(None))
    }
}

impl DeployError {
    /// Write the message. With `word`, each step stands where it belongs in the sentence;
    /// without it, the steps are left out.
    pub fn describe(&self, word: Option<WordDeployStep<'_>>) -> String {
        let mut out = String::new();
        self.write_message(&mut out, word)
            .expect("writing to a String cannot fail");
        out
    }

    fn write_message(&self, f: &mut String, word: Option<WordDeployStep<'_>>) -> fmt::Result {
        use fmt::Write;
        match self {
            DeployError::Baseline(error) => write!(f, "{error}"),
            DeployError::Working {
                collection,
                name,
                why,
            } => {
                write!(
                    f,
                    "{collection}/{name}: the bundled entity cannot be hashed: {why}"
                )
            }
            DeployError::Server {
                collection,
                name,
                why,
            } => {
                write!(
                    f,
                    "{collection}/{name}: the server copy cannot be checked: {why}"
                )
            }
            DeployError::ParseUnavailable {
                entity,
                service,
                source,
            } => {
                write!(f, "{entity}/{service}: live parse could not run: {source}")
            }
            DeployError::ParseFailed(failures) => {
                write!(f, "{} service script(s) failed live parse", failures.len())
            }
            DeployError::Conflicts(plans) => {
                write!(
                    f,
                    "{} entity conflict(s) refuse this deploy",
                    super::refused(plans).count()
                )
            }
            DeployError::AgentsOutside(agents) => {
                let agents: Vec<String> = agents
                    .iter()
                    .map(|agent| {
                        let dropped: Vec<String> =
                            agent.dropped.iter().map(ToString::to_string).collect();
                        format!("AIAgents/{} allows {}", agent.name, dropped.join("; "))
                    })
                    .collect();
                write!(
                    f,
                    "this deploy's namespaces drop items that agents outside it allow, which the server refuses: {}; deploy those agents too, or stop them allowing the items first",
                    agents.join(", ")
                )
            }
            DeployError::Import {
                project,
                source,
                imported,
                notes,
                steps,
                ..
            } => {
                write!(f, "project {project} import failed: {source}")?;
                if !imported.is_empty() {
                    write!(
                        f,
                        "; already imported and recorded: {}",
                        imported.join(", ")
                    )?;
                }
                let advice = |before: usize| {
                    steps
                        .iter()
                        .filter(|(at, _)| (*at).min(notes.len()) == before)
                        .filter_map(|(_, step)| word.map(|word| format!("; {}", word(step))))
                        .collect::<String>()
                };
                for (at, note) in notes.iter().enumerate() {
                    write!(f, "{}; {note}", advice(at))?;
                }
                write!(f, "{}", advice(notes.len()))
            }
            DeployError::Narrowing {
                agent,
                source,
                put_back,
            } => {
                write!(
                    f,
                    "AIAgents/{agent}: importing it without the allowances this deploy's namespaces drop failed: {source}; no project was imported"
                )?;
                for note in put_back {
                    write!(f, "; {note}")?;
                }
                Ok(())
            }
            DeployError::UnknownPlaceholder { project, key } => write!(
                f,
                "project {project} uses unknown profile key {key:?} in ${{profile:{key}}}"
            ),
            DeployError::PlaceholderNotText { project, key } => write!(
                f,
                "project {project} puts ${{profile:{key}}} inside a longer string, but {key:?} is \
                 an array or a table; only a string, number, boolean or date can be embedded"
            ),
            DeployError::Call {
                project,
                target,
                service,
                why,
                imported,
            } => {
                write!(f, "project {project} call {target}.{service} failed: {why}")?;
                if !imported.is_empty() {
                    write!(
                        f,
                        "; already imported and recorded: {}",
                        imported.join(", ")
                    )?;
                }
                Ok(())
            }
            DeployError::AfterImport { imported, source } => {
                write!(
                    f,
                    "{}; already imported and recorded: {}",
                    source.describe(word),
                    imported.join(", ")
                )
            }
            DeployError::Unrecorded {
                failure,
                why,
                imported,
            } => write!(
                f,
                "{}; and the baseline for what had imported ({}) could not be written: {why}",
                failure.describe(word),
                if imported.is_empty() {
                    "nothing".to_string()
                } else {
                    imported.join(", ")
                }
            ),
            DeployError::NotKept(report) => {
                write!(
                    f,
                    "{} imported entity/entities were not kept as sent",
                    report.not_kept.len()
                )
            }
        }
    }
}

impl std::error::Error for DeployError {}

impl DeployError {
    /// Projects the server already holds when this failure came; their baselines may be recorded.
    pub fn imported(&self) -> &[String] {
        match self {
            Self::Call { imported, .. } | Self::AfterImport { imported, .. } => imported,
            Self::NotKept(report) => &report.imported,
            _ => &[],
        }
    }

    /// The steps that settle this failure, for each adapter to word.
    pub fn steps(&self) -> Vec<&DeployStep> {
        match self {
            Self::Import { steps, .. } => steps.iter().map(|(_, step)| step).collect(),
            Self::Unrecorded { failure, .. } => failure.steps(),
            Self::AfterImport { source, .. } => source.steps(),
            _ => Vec::new(),
        }
    }

    /// Warnings survive partial imports and failures while recording their baseline.
    pub fn warnings(&self) -> Vec<&str> {
        let plans = match self {
            Self::Conflicts(plans) | Self::Import { plans, .. } => plans,
            Self::NotKept(report) => &report.plans,
            Self::Unrecorded { failure, .. } => return failure.warnings(),
            Self::AfterImport { source, .. } => return source.warnings(),
            _ => return Vec::new(),
        };
        plans
            .iter()
            .flat_map(|p| p.warnings.iter().map(String::as_str))
            .collect()
    }
}
