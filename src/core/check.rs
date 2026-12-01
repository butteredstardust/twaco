//! One gate, one exit code.
//!
//! A check either passes or produces findings. Findings are structured — a gate, a file, a line,
//! a rule, a message — so a person reads a list and an agent acts on it without re-reading the
//! file. Structured findings keep large check results compact and machine-readable.

use super::child::{credential_values, isolate, redact, run_to_completion, strip_credentials};
use super::config::{EffectiveLint, Severity, Solution};
use super::progress::{self, Progress};
use super::{agents_check, bindings, fmt as format_js, network, structure, sync, types, workspace};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// One thing wrong, in one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub(crate) gate: String,
    /// Relative to the solution root where possible, so findings are comparable between machines.
    pub(crate) file: String,
    /// 1-based. Zero means the finding is about the file rather than a line in it.
    pub(crate) line: usize,
    pub(crate) rule: String,
    pub(crate) message: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line > 0 {
            write!(
                f,
                "{}:{} [{}/{}] {}",
                self.file, self.line, self.gate, self.rule, self.message
            )
        } else {
            write!(
                f,
                "{} [{}/{}] {}",
                self.file, self.gate, self.rule, self.message
            )
        }
    }
}

/// What one gate did.
#[derive(Debug)]
pub struct GateResult {
    // A finding may live on a consumer while a different entity causes it.
    related_entities: Vec<(Finding, String)>,
    pub name: String,
    /// What the gate looked at, for a summary line that means something.
    pub examined: usize,
    pub findings: Vec<Finding>,
    /// Configured report-only lint findings. They are informational and never block a run.
    pub warnings: Vec<Finding>,
    /// Whatever the gate printed that was not a finding. Kept so a passing hook's own summary
    /// -- "123 scripts, 0 failing" -- stays readable rather than being silently discarded.
    pub prose: Vec<String>,
    /// The gate could not run. Distinct from finding something wrong.
    pub broken: Option<String>,
    /// Why an optional gate did not run. It neither examines inputs nor blocks the run.
    pub skipped: Option<String>,
    /// Whether this gate's findings fail the run. A `[[check]]` may report without blocking.
    pub gates_the_run: bool,
}

impl GateResult {
    fn passed(name: &str, examined: usize) -> Self {
        GateResult {
            related_entities: Vec::new(),
            name: name.to_string(),
            examined,
            findings: Vec::new(),
            warnings: Vec::new(),
            prose: Vec::new(),
            broken: None,
            skipped: None,
            gates_the_run: true,
        }
    }

    /// Whether the gate passed outright.
    pub(crate) fn ok(&self) -> bool {
        self.findings.is_empty() && self.broken.is_none()
    }

    /// Whether the gate should fail the run. A non-gating check reports and steps aside; a gate
    /// that could not run always counts, because nobody knows what it would have said.
    pub(crate) fn blocks(&self) -> bool {
        self.broken.is_some() || (self.gates_the_run && !self.findings.is_empty())
    }
}

/// Everything the gate found.
#[derive(Debug, Default)]
pub struct CheckReport {
    pub gates: Vec<GateResult>,
}

impl CheckReport {
    /// The gates that stop a run, each with what it found: its first `limit` findings, so a
    /// command the gates refused says why without a second run. A gate that read a server (live
    /// parse, requirements against the server) cannot be reproduced by `twaco check` alone.
    pub fn blocking(&self, limit: usize) -> Vec<serde_json::Value> {
        self.gates
            .iter()
            .filter(|gate| gate.blocks())
            .map(|gate| {
                serde_json::json!({
                    "gate": gate.name,
                    "findings": gate.findings.len(),
                    "broken": gate.broken,
                    "first": gate.findings.iter().take(limit).map(ToString::to_string).collect::<Vec<_>>(),
                })
            })
            .collect()
    }

    /// A summary of schema findings for deploy results, including advisory ones.
    pub fn structure_findings(&self) -> Vec<String> {
        let Some(gate) = self.gates.iter().find(|gate| gate.name == "structure") else {
            return Vec::new();
        };
        const LIMIT: usize = 8;
        let mut first: Vec<_> = gate
            .findings
            .iter()
            .take(LIMIT)
            .map(ToString::to_string)
            .collect();
        if gate.findings.len() > LIMIT {
            first.push(format!(
                "{} more structure findings; run twaco check --detail",
                gate.findings.len() - LIMIT
            ));
        }
        first
    }

    pub fn findings(&self) -> usize {
        self.gates.iter().map(|g| g.findings.len()).sum()
    }

    pub fn broken(&self) -> usize {
        self.gates.iter().filter(|g| g.broken.is_some()).count()
    }

    /// Whether every gate passed.
    pub fn ok(&self) -> bool {
        self.gates.iter().all(GateResult::ok)
    }

    /// Whether anything found should fail the run.
    pub fn blocks(&self) -> bool {
        self.gates.iter().any(GateResult::blocks)
    }

    /// Narrow the report to a deploy of `projects`: a finding in a file of another project
    /// becomes a warning, since that project is not deployed. A finding twaco cannot place in a
    /// project (the solution's configuration, a name two projects share) still blocks, and so
    /// does a gate that could not run. Returns how many findings were set aside.
    pub(crate) fn scope_to_projects(&mut self, solution: &Solution, projects: &[String]) -> usize {
        if projects.is_empty() {
            return 0;
        }
        let owners = file_owners(solution);
        let mut set_aside = 0;
        for gate in &mut self.gates {
            let (kept, other): (Vec<_>, Vec<_>) = std::mem::take(&mut gate.findings)
                .into_iter()
                .partition(|finding| {
                    owner_of(&owners, &finding.file).is_none_or(|owner| {
                        projects.iter().any(|project| project == &owner.project)
                    })
                });
            gate.findings = kept;
            if other.is_empty() {
                continue;
            }
            set_aside += other.len();
            let mut by_project: BTreeMap<&str, usize> = BTreeMap::new();
            for finding in &other {
                if let Some(owner) = owner_of(&owners, &finding.file) {
                    *by_project.entry(&owner.project).or_default() += 1;
                }
            }
            gate.prose.push(format!(
                "{} finding(s) in projects this deploy leaves out do not block it: {}",
                other.len(),
                by_project
                    .iter()
                    .map(|(project, count)| format!("{project} ({count})"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            gate.warnings.extend(other);
        }
        set_aside
    }

    /// Narrow the report to a deploy of `files`: a finding in an entity the plan leaves out
    /// becomes a warning unless it involves a selected entity. Findings twaco cannot place in
    /// one entity still block, as does a gate that could not run. Returns the count set aside.
    pub(crate) fn scope_to_entities(
        &mut self,
        solution: &Solution,
        files: &BTreeSet<String>,
    ) -> usize {
        if files.is_empty() {
            return 0;
        }
        let owners = file_owners(solution);
        let selected: BTreeSet<_> = workspace::discover(solution)
            .entities
            .iter()
            .filter(|entity| files.contains(&solution.relative(&entity.path).replace('\\', "/")))
            .map(|entity| format!("{}/{}", entity.info.collection, entity.info.name))
            .collect();
        let mut set_aside = 0;
        for gate in &mut self.gates {
            let (kept, other): (Vec<_>, Vec<_>) = std::mem::take(&mut gate.findings)
                .into_iter()
                .partition(|finding| {
                    gate.related_entities
                        .iter()
                        .any(|(related, entity)| related == finding && selected.contains(entity))
                        || owner_of(&owners, &finding.file).is_none_or(|owner| {
                            owner
                                .entity
                                .as_ref()
                                .is_none_or(|entity| files.contains(&entity.file))
                        })
                });
            gate.findings = kept;
            if other.is_empty() {
                continue;
            }
            set_aside += other.len();
            let mut by_entity: BTreeMap<&str, usize> = BTreeMap::new();
            for finding in &other {
                if let Some(entity) =
                    owner_of(&owners, &finding.file).and_then(|owner| owner.entity.as_ref())
                {
                    *by_entity.entry(&entity.name).or_default() += 1;
                }
            }
            gate.prose.push(format!(
                "{} finding(s) in entities this deploy leaves out do not block it: {}",
                other.len(),
                by_entity
                    .iter()
                    .map(|(entity, count)| format!("{entity} ({count})"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            gate.warnings.extend(other);
        }
        set_aside
    }
}

struct EntityOwner {
    file: String,
    name: String,
}

struct FileOwner {
    project: String,
    entity: Option<EntityOwner>,
}

/// Which project and entity each entity file and sidecar folder belongs to, by path relative to
/// the solution root with `/` separators. A sidecar folder two projects' entities share (one name
/// in two collections) is left out, so its findings stay unplaced.
fn file_owners(solution: &Solution) -> BTreeMap<String, Option<FileOwner>> {
    let discovered = workspace::discover(solution);
    let src = solution
        .src_root()
        .strip_prefix(&solution.root)
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| "src".to_string());
    let mut owners: BTreeMap<String, Option<FileOwner>> = BTreeMap::new();
    for file in &discovered.entities {
        // Deploy's own rule: an entity belongs to the project its projectName names, and to the
        // folder it was found under only when it names none.
        let project = if file.info.project.is_empty() {
            file.found_under.clone()
        } else {
            file.info.project.clone()
        };
        let relative = solution.relative(&file.path).replace('\\', "/");
        let entity_file = relative.clone();
        let entity = EntityOwner {
            file: entity_file.clone(),
            name: format!("{}/{}", file.info.collection, file.info.name),
        };
        owners.insert(
            relative,
            Some(FileOwner {
                project: project.clone(),
                entity: Some(entity),
            }),
        );
        let folder = format!("{src}/{}/", file.info.name);
        owners
            .entry(folder)
            // Shared by two entities: across projects it belongs to neither; within one project
            // it belongs to the project but to no single entity, so entity scoping keeps it.
            .and_modify(|slot| match slot {
                Some(owner) if owner.project != project => *slot = None,
                Some(owner) => owner.entity = None,
                None => {}
            })
            .or_insert_with(|| {
                Some(FileOwner {
                    project,
                    entity: Some(EntityOwner {
                        file: entity_file,
                        name: format!("{}/{}", file.info.collection, file.info.name),
                    }),
                })
            });
    }
    owners
}

/// The owner of a finding's file: the entity file itself, or the sidecar folder it is under.
fn owner_of<'a>(
    owners: &'a BTreeMap<String, Option<FileOwner>>,
    file: &str,
) -> Option<&'a FileOwner> {
    let file = file.replace('\\', "/");
    if let Some(owner) = owners.get(&file) {
        return owner.as_ref();
    }
    owners
        .range(..=file.clone())
        .rev()
        .find(|(path, _)| path.ends_with('/') && file.starts_with(path.as_str()))
        .and_then(|(_, owner)| owner.as_ref())
}

/// The built-in gates, by the names `[gates] advisory` uses.
pub(crate) const BUILT_IN_GATES: &[&str] = &[
    "line endings",
    "sidecars",
    "formatting",
    "script traps",
    "code order",
    "comment header",
    "comment budget",
    "comment prose",
    "project",
    "project dependencies",
    "configuration tables",
    "mashup bindings",
    "mashup content",
    "contained mashups",
    "localization tokens",
    "result shapes",
    "networks",
    "menus",
    "requirements",
    "ai references",
    "structure",
];

/// A built-in gate as the solution wants it: blocking, or advisory when `[gates] advisory`
/// names it.
fn as_configured(solution: &Solution, mut gate: GateResult) -> GateResult {
    if solution.gates.strict.contains(&gate.name) {
        gate.findings.append(&mut gate.warnings);
        gate.gates_the_run = true;
    } else if solution.gates.advisory.contains(&gate.name) {
        gate.gates_the_run = false;
    }
    gate
}

/// Run every gate the solution declares, built in and configured alike.
pub fn run(solution: &Solution) -> CheckReport {
    run_with_hooks(solution, true)
}

fn run_with_hooks(solution: &Solution, hooks: bool) -> CheckReport {
    let discovery = workspace::discover(solution);
    let (model, _) = types::load_model(solution);
    let lint = solution.effective_lint();
    let mut report = CheckReport::default();
    for gate in [
        line_endings(solution),
        sidecars_in_sync(solution, &discovery),
        formatting_with(solution, &discovery, &lint),
        script_traps_with(solution, &discovery, &lint),
        code_order_with(solution, &discovery, &lint),
        project_validation(solution, &discovery),
        project_dependencies(solution, &discovery, &model),
        configuration_tables(solution, &discovery, &model),
        mashup_bindings(solution, &discovery, &model),
        mashup_content(solution, &discovery),
        contained_mashups(solution, &discovery),
        localization_tokens(solution, &discovery),
        result_shapes(solution, &model),
        networks(solution, &discovery),
        menus(solution, &discovery),
        requirements(solution, &discovery),
        ai_references(solution, &discovery, &model),
        structure_gate(solution, &discovery),
    ] {
        report.gates.push(as_configured(solution, gate));
    }
    if lint.gate_enabled("comment budget") {
        report.gates.insert(
            5,
            as_configured(solution, comment_budget_with(solution, &discovery, &lint)),
        );
    }
    if lint.gate_enabled("comment prose") {
        let index = usize::from(lint.gate_enabled("comment budget")) + 5;
        report.gates.insert(
            index,
            as_configured(solution, comment_prose_with(solution, &discovery, &lint)),
        );
    }
    if lint.gate_enabled("comment header") {
        let index = usize::from(lint.gate_enabled("comment budget"))
            + usize::from(lint.gate_enabled("comment prose"))
            + 5;
        report.gates.insert(
            index,
            as_configured(solution, comment_header_with(solution, &discovery, &lint)),
        );
    }
    if hooks {
        for hook in &solution.checks {
            report.gates.push(run_hook(solution, hook));
        }
    }
    report
}

pub(crate) fn entity_gate_names(solution: &Solution) -> Vec<&'static str> {
    let lint = solution.effective_lint();
    BUILT_IN_GATES
        .iter()
        .copied()
        .filter(|name| {
            !matches!(*name, "requirements" | "project dependencies")
                && (!name.starts_with("comment ") || lint.gate_enabled(name))
        })
        .chain(std::iter::once("live parse"))
        .collect()
}

/// The deploy gates that apply to one entity, without solution-wide hooks or requirements.
pub(crate) fn run_entity(solution: &Solution, entity: &workspace::EntityFile) -> CheckReport {
    let mut report = run_with_hooks(solution, false);
    report
        .gates
        .retain(|gate| gate.name != "requirements" && gate.name != "project dependencies");
    report.scope_to_entities(
        solution,
        &BTreeSet::from([solution.relative(&entity.path).replace('\\', "/")]),
    );
    let owners = file_owners(solution);
    for gate in &mut report.gates {
        gate.prose.clear();
        gate.warnings.retain(|finding| {
            owner_of(&owners, &finding.file)
                .and_then(|owner| owner.entity.as_ref())
                .is_none_or(|owner| {
                    owner.file == solution.relative(&entity.path).replace('\\', "/")
                })
        });
    }
    report
}

/// Validate exports against an operator-supplied ThingWorx XSD. This is intentionally advisory:
/// exports from adjacent platform releases are useful to inspect, but must not stop deployment.
fn structure_gate(solution: &Solution, discovered: &workspace::Discovery) -> GateResult {
    let checked = structure::run(solution, discovered);
    let mut result = GateResult::passed("structure", checked.examined);
    result.gates_the_run = false;
    result.prose = checked.notes;
    result.broken = checked.broken;
    result.skipped = checked.skipped;
    result.findings = checked
        .findings
        .into_iter()
        .map(|finding| Finding {
            gate: "structure".to_string(),
            file: finding.file,
            line: finding.line,
            rule: finding.kind,
            message: finding.message,
        })
        .collect();
    result
}

/// Whether each multi-row ConfigurationTable's copy agrees with the DataShape its definition
/// names; see [`config_table_check`](super::config_table_check). A copy that only differs contributes an evidence note.
fn configuration_tables(
    solution: &Solution,
    discovered: &workspace::Discovery,
    model: &types::Model,
) -> GateResult {
    const GATE: &str = "configuration tables";
    let hosts: Vec<_> = discovered
        .entities
        .iter()
        .filter(|entry| {
            matches!(
                entry.info.collection.as_str(),
                "Things" | "ThingTemplates" | "ThingShapes"
            )
        })
        .collect();
    let mut result = GateResult::passed(GATE, hosts.len());
    for entry in hosts {
        let file = solution.relative(&entry.path);
        let bytes = match std::fs::read(&entry.path) {
            Ok(bytes) => bytes,
            Err(error) => {
                result.findings.push(Finding {
                    gate: GATE.into(),
                    file,
                    line: 0,
                    rule: "unreadable".into(),
                    message: error.to_string(),
                });
                continue;
            }
        };
        for problem in super::config_table_check::check(&bytes, &model.data_shapes) {
            let finding = Finding {
                gate: GATE.into(),
                file: file.clone(),
                line: 0,
                rule: problem.rule.into(),
                message: problem.message,
            };
            if problem.blocks {
                result.findings.push(finding);
            } else if problem.rule == "config-table-copy-differs" {
                result.prose.push(finding.to_string());
            } else {
                result.warnings.push(finding);
            }
        }
    }
    result
}

fn ai_references(
    solution: &Solution,
    discovered: &workspace::Discovery,
    model: &types::Model,
) -> GateResult {
    let checked = agents_check::run_in(solution, discovered, model);
    let mut result = GateResult::passed(agents_check::GATE, checked.examined);
    result.prose = checked.notes;
    result.findings = checked
        .problems
        .into_iter()
        .map(|problem| Finding {
            gate: agents_check::GATE.to_string(),
            file: problem.file,
            line: 0,
            rule: problem.rule,
            message: problem.message,
        })
        .collect();
    result
}

/// The server's own parser, the one gate that needs a server.
///
/// A trait so the gate is testable without one; [`Client`](super::server::Client) is the real
/// one. `Sync` because the scripts are sent in parallel.
pub trait ScriptChecker: Sync {
    fn check_script(
        &self,
        script: &str,
    ) -> Result<super::server::ScriptCheck, super::server::ServerError>;
}

impl ScriptChecker for super::server::Client {
    fn check_script(
        &self,
        script: &str,
    ) -> Result<super::server::ScriptCheck, super::server::ServerError> {
        super::server::Client::check_script(self, script)
    }
}

/// [`live_parse_with_progress`] without a progress reporter.
#[cfg(test)]
pub(crate) fn live_parse(
    solution: &Solution,
    checker: Result<&dyn ScriptChecker, String>,
) -> GateResult {
    live_parse_with_progress(solution, checker, &progress::NONE)
}

/// Every service script, parsed by ThingWorx itself (`check --live`).
///
/// Offline lint catches the traps it knows by pattern. This catches everything the platform's
/// Rhino would refuse, which an import will not: it reports success and the service fails at its
/// first call with "No service handler defined".
///
/// **Fails closed**: no profile, or a server that cannot be reached, makes the gate
/// broken, and a broken gate fails the run. An unreachable server must never quietly remove the
/// strongest check there is. `checker` is an `Err` when no client could be built.
///
/// A finding points at the service's `script.js` sidecar when it exists. The sidecar holds the
/// script exactly as extraction reads it, which is what was sent, so the server's line number
/// is that file's line number.
///
/// It reports one step per service script checked. Messages hold the entity and service names only.
pub fn live_parse_with_progress(
    solution: &Solution,
    checker: Result<&dyn ScriptChecker, String>,
    progress: &dyn Progress,
) -> GateResult {
    as_configured(solution, live_parse_gate(solution, checker, progress, None))
}

pub(crate) fn live_parse_entity(
    solution: &Solution,
    checker: &dyn ScriptChecker,
    progress: &dyn Progress,
    entity: &Path,
    bytes: &[u8],
) -> GateResult {
    as_configured(
        solution,
        live_parse_gate(solution, Ok(checker), progress, Some((entity, bytes))),
    )
}

fn live_parse_gate(
    solution: &Solution,
    checker: Result<&dyn ScriptChecker, String>,
    progress: &dyn Progress,
    only: Option<(&Path, &[u8])>,
) -> GateResult {
    const GATE: &str = "live parse";
    let mut result = GateResult::passed(GATE, 0);
    let checker = match checker {
        Ok(checker) => checker,
        Err(why) => {
            result.broken = Some(why);
            return result;
        }
    };

    struct Script {
        entity: String,
        entity_file: PathBuf,
        sidecar: PathBuf,
        service: String,
        source: String,
        xml_line: usize,
    }
    let mut scripts = Vec::new();
    for entity in workspace::discover(solution).entities {
        if only.is_some_and(|(path, _)| path != entity.path) {
            continue;
        }
        let bytes = match only {
            Some((_, bytes)) => bytes.to_vec(),
            None => match std::fs::read(&entity.path) {
                Ok(bytes) => bytes,
                Err(_) => continue,
            },
        };
        // A document that will not parse is the project gate's finding, not this one's.
        let Ok(services) = super::sidecar::script_services(&bytes) else {
            continue;
        };
        let services_dir = workspace::services_dir(solution, &entity);
        for service in services {
            scripts.push(Script {
                entity: entity.info.name.clone(),
                entity_file: entity.path.clone(),
                sidecar: services_dir.join(&service.name).join("script.js"),
                service: service.name,
                xml_line: String::from_utf8_lossy(&bytes)
                    .find(&service.script)
                    .map(|at| bytes[..at].iter().filter(|b| **b == b'\n').count())
                    .unwrap_or(0),
                source: service.script,
            });
        }
    }

    let _phase = progress::phase(progress, "checking scripts", Some(scripts.len() as u64));
    let answers = super::parallel::map_progress(&scripts, progress, |script| {
        progress.message(&format!("{}.{}", script.entity, script.service));
        checker.check_script(&script.source)
    });
    for (script, answer) in scripts.iter().zip(answers) {
        let checked = match answer {
            Ok(checked) => checked,
            Err(error) => {
                result.broken = Some(format!("the server could not parse scripts: {error}"));
                result.findings.clear();
                return result;
            }
        };
        result.examined += 1;
        if checked.status {
            continue;
        }
        let message = without_embedded_position(&checked.message);
        let finding = if script.sidecar.is_file() {
            Finding {
                gate: GATE.to_string(),
                file: relative(solution, &script.sidecar),
                line: checked.line_number,
                rule: "rhino".to_string(),
                message: format!("column {}: {message}", checked.column_number),
            }
        } else {
            Finding {
                gate: GATE.to_string(),
                file: relative(solution, &script.entity_file),
                line: script.xml_line + checked.line_number.max(1),
                rule: "rhino".to_string(),
                message: format!(
                    "service {} line {} column {}: {message}",
                    script.service, checked.line_number, checked.column_number
                ),
            }
        };
        result.findings.push(finding);
    }
    result
}

/// Drop the position the parser writes into its message. It is one line too high,
/// and printed beside the correct one it would contradict it. The error and its source excerpt
/// stay.
fn without_embedded_position(message: &str) -> String {
    let Some(at) = message.find(" at line ") else {
        return message.to_string();
    };
    match message[at..].find(" source:") {
        Some(source) => format!("{}{}", &message[..at], &message[at + source..]),
        None => message[..at].to_string(),
    }
}

/// Files whose bytes hold both CRLF and lone LF.
///
/// A file with both is a tool's half-rewrite. It stays silent until a later edit that matches on
/// a newline finds nothing.
fn line_endings(solution: &Solution) -> GateResult {
    let mut result = GateResult::passed("line endings", 0);
    let (files, missed) = text_files(solution);
    for why in missed {
        result
            .findings
            .push(unreadable("line endings", ".".to_string(), why));
    }
    for path in files {
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                let file = relative(solution, &path);
                result
                    .findings
                    .push(unreadable("line endings", file, error));
                continue;
            }
        };
        result.examined += 1;
        let crlf = bytes.windows(2).filter(|w| w == b"\r\n").count();
        let lone_lf = bytes.iter().filter(|&&b| b == b'\n').count() - crlf;
        if crlf > 0 && lone_lf > 0 {
            result.findings.push(Finding {
                gate: "line endings".to_string(),
                file: relative(solution, &path),
                line: 0,
                rule: "mixed".to_string(),
                message: format!(
                    "{crlf} CRLF and {lone_lf} LF lines; rewrite it in whichever style it mostly uses"
                ),
            });
        }
    }
    result
}

/// Text files worth checking, by extension, skipping generated and foreign trees, and whatever
/// git ignores: a file nobody commits is not the repository's to fix.
/// What the walk could not read comes second.
fn text_files(solution: &Solution) -> (Vec<PathBuf>, Vec<String>) {
    const SUFFIXES: &[&str] = &[
        "xml", "js", "json", "md", "toml", "css", "txt", "yml", "yaml",
    ];
    let tree = workspace::walk_repository(&solution.root);
    let mut out = Vec::new();
    for path in tree.files {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let generated = ["jsconfig.json", "twaco-globals.d.ts"].contains(&name.as_str())
            && path
                .parent()
                .and_then(Path::parent)
                .and_then(Path::file_name)
                .is_some_and(|parent| parent == "services");
        let suffix = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| SUFFIXES.contains(&e.to_ascii_lowercase().as_str()));
        if suffix && !generated {
            out.push(path);
        }
    }
    (out, tree.unreadable)
}

/// Every repository file considered by source checks, in stable order: see
/// [`workspace::walk_repository`].
pub(crate) fn walk_files(solution: &Solution) -> Vec<PathBuf> {
    workspace::walk_repository(&solution.root).files
}

/// Every repository directory considered by source checks, in stable order, without the root.
pub(crate) fn walk_dirs(solution: &Solution) -> Vec<PathBuf> {
    workspace::walk_repository(&solution.root).dirs
}

/// A gate cannot pass on files it could not read: each is a finding, so the gate fails closed.
fn unreadable(gate: &str, file: String, why: impl fmt::Display) -> Finding {
    Finding {
        gate: gate.to_string(),
        file,
        line: 0,
        rule: "unreadable".to_string(),
        message: format!("could not be read, so it was not checked: {why}"),
    }
}

/// Quote one qualified operand for the field workflow's POSIX shell.
fn sync_repair(entity: &workspace::EntityFile, structural: bool) -> String {
    let address = format!("{}/{}", entity.info.collection, entity.info.name);
    let address = address.replace('\'', "'\"'\"'");
    format!(
        "twaco sync '{address}'{}",
        if structural {
            " --allow-add-remove"
        } else {
            ""
        }
    )
}

/// Entity documents that disagree with their sidecars.
fn sidecars_in_sync(solution: &Solution, found: &workspace::Discovery) -> GateResult {
    let mut result = GateResult::passed("sidecars", 0);
    // Entities with a sidecar of any kind. A set, so an entity carrying both services and
    // fields is one thing examined rather than two, and a DataShape is not left out of the
    // count merely because its sidecar is not a services tree.
    let mut examined: BTreeSet<String> = BTreeSet::new();
    for problem in &found.unreadable {
        result.findings.push(Finding {
            gate: "sidecars".to_string(),
            file: relative(solution, &problem.path),
            line: 0,
            rule: "unreadable".to_string(),
            message: problem.to_string(),
        });
    }

    for entity in &found.entities {
        let dir = workspace::services_dir(solution, entity);
        // A script-only folder is an override. A definition-only folder cannot describe any
        // service implementation, so report it before the reader treats it as unmanaged.
        for service in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if service.path().is_dir()
                && service.path().join("definition.xml").is_file()
                && !service.path().join("script.js").is_file()
            {
                result.findings.push(Finding {
                    gate: "sidecars".to_string(),
                    file: relative(solution, &service.path()),
                    line: 0,
                    rule: "incomplete".to_string(),
                    message: "service sidecar without script.js".to_string(),
                });
            }
        }
        let sidecars = workspace::read_sidecars(&dir);
        // The directory itself is the opt-in for a zero-service managed entity. Without it an
        // entity remains unmanaged, which preserves the old behaviour for exports never pulled.
        if sidecars.is_empty() && !dir.is_dir() {
            continue;
        }
        let Ok(src) = std::fs::read(&entity.path) else {
            continue;
        };
        examined.insert(entity.info.name.clone());
        match sync::sync(
            &src,
            &sidecars,
            true,
            solution.format.indent_cdata_payload,
            false,
        ) {
            Ok((out, report)) if out != src => result.findings.push(Finding {
                gate: "sidecars".to_string(),
                file: relative(solution, &entity.path),
                line: 0,
                rule: "out-of-sync".to_string(),
                message: format!(
                    "{} service(s) differ: {}; run: {}",
                    report.changed.len(),
                    report.changed.join(", "),
                    sync_repair(entity, report.has_structural_change())
                ),
            }),
            Ok(_) => {}
            Err(e) => result.findings.push(Finding {
                gate: "sidecars".to_string(),
                file: relative(solution, &entity.path),
                line: 0,
                rule: "will-not-sync".to_string(),
                message: e.to_string(),
            }),
        }
    }

    // DataShape fields are a sidecar too, and for a persisted shape they are the database's
    // column list, so a drift here matters more than most.
    for entity in &found.entities {
        if entity.info.collection != "DataShapes" {
            continue;
        }
        let path = workspace::fields_path(solution, entity);
        if !path.exists() {
            // Not under management. Nothing to compare, and not a defect.
            continue;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                result.findings.push(Finding {
                    gate: "sidecars".to_string(),
                    file: relative(solution, &path),
                    line: 0,
                    rule: "unreadable".to_string(),
                    message: e.to_string(),
                });
                continue;
            }
        };
        let Ok(src) = std::fs::read(&entity.path) else {
            continue;
        };
        examined.insert(entity.info.name.clone());
        match super::datashape::from_sidecar(&workspace::lf(&text))
            .and_then(|desired| super::datashape::sync(&src, &desired, true))
        {
            Ok((out, changes)) if out != src => {
                result.findings.push(Finding {
                    gate: "sidecars".to_string(),
                    file: relative(solution, &entity.path),
                    line: 0,
                    rule: "fields-out-of-sync".to_string(),
                    message: format!(
                        "{} field change(s): {}; run: {}",
                        changes.len(),
                        changes.join(", "),
                        sync_repair(
                            entity,
                            changes.iter().any(|change| change.starts_with("added ")
                                || change.starts_with("removed "))
                        )
                    ),
                })
            }
            Ok(_) => {}
            Err(e) => result.findings.push(Finding {
                gate: "sidecars".to_string(),
                file: relative(solution, &path),
                line: 0,
                rule: "fields-will-not-sync".to_string(),
                message: e.to_string(),
            }),
        }
    }

    // A mashup's content and stylesheet, and a DataTable's configuration. Neither is a service
    // tree, so neither is reached by the loop above.
    for entity in &found.entities {
        let Ok(src) = std::fs::read(&entity.path) else {
            continue;
        };

        if entity.info.collection == "Mashups" {
            let dir = workspace::mashup_dir(solution, entity);
            // A sidecar that will not read is a finding, not an absence. Treating it as "no
            // sidecars here" would let the gate pass a mashup nobody can sync.
            let read = match workspace::read_mashup(&dir) {
                Ok(read) => read,
                Err(e) => {
                    result.findings.push(Finding {
                        gate: "sidecars".to_string(),
                        file: relative(solution, &dir),
                        line: 0,
                        rule: "unreadable".to_string(),
                        message: e.to_string(),
                    });
                    None
                }
            };
            if let Some(assets) = read {
                examined.insert(entity.info.name.clone());
                match super::mashup::sync(&src, &assets) {
                    Ok((out, changes)) if out != src => result.findings.push(Finding {
                        gate: "sidecars".to_string(),
                        file: relative(solution, &entity.path),
                        line: 0,
                        rule: "mashup-out-of-sync".to_string(),
                        message: format!(
                            "{} differ: {}; run: {}",
                            changes.len(),
                            changes.join(", "),
                            sync_repair(entity, false)
                        ),
                    }),
                    Ok(_) => {}
                    Err(e) => result.findings.push(Finding {
                        gate: "sidecars".to_string(),
                        file: relative(solution, &entity.path),
                        line: 0,
                        rule: "mashup-will-not-sync".to_string(),
                        message: e.to_string(),
                    }),
                }
            }
        }

        let path = workspace::datatable_path(solution, entity);
        if super::datatable::is_data_table(&src) {
            let text = match workspace::read_datatable(&path) {
                Ok(Some(text)) => text,
                // No sidecar: this DataTable is not under management.
                Ok(None) => continue,
                Err(e) => {
                    result.findings.push(Finding {
                        gate: "sidecars".to_string(),
                        file: relative(solution, &path),
                        line: 0,
                        rule: "unreadable".to_string(),
                        message: e.to_string(),
                    });
                    continue;
                }
            };
            examined.insert(entity.info.name.clone());
            match super::datatable::from_sidecar(&text)
                .and_then(|desired| super::datatable::sync(&src, &desired))
            {
                Ok((out, changes)) if out != src => result.findings.push(Finding {
                    gate: "sidecars".to_string(),
                    file: relative(solution, &entity.path),
                    line: 0,
                    rule: "datatable-out-of-sync".to_string(),
                    message: format!(
                        "{} configuration change(s): {}; run: {}",
                        changes.len(),
                        changes.join(", "),
                        sync_repair(entity, false)
                    ),
                }),
                Ok(_) => {}
                Err(e) => result.findings.push(Finding {
                    gate: "sidecars".to_string(),
                    file: relative(solution, &path),
                    line: 0,
                    rule: "datatable-will-not-sync".to_string(),
                    message: e.to_string(),
                }),
            }
        }
    }

    // A DataShape import rewrites accumulatedDataShape even on unmanaged tables and Streams.
    // Compare with the DataShape as a sync leaves it; one whose own sidecar will not sync is
    // already a finding above, and its tables are not judged against fields it may never take.
    let mut shapes = BTreeMap::new();
    for entity in &found.entities {
        if entity.info.collection != "DataShapes" {
            continue;
        }
        if let Some(fields) = super::workflow::shape_fields_after_sync(solution, entity, true) {
            shapes.insert(entity.info.name.clone(), fields);
        }
    }
    for entity in &found.entities {
        let Ok(src) = std::fs::read(&entity.path) else {
            continue;
        };
        let Some((shape, old)) = super::datatable::shape_and_accumulated(&src) else {
            continue;
        };
        let Some(fields) = shapes.get(&shape) else {
            continue;
        };
        if super::accumulated::merge(&old, fields).is_some() {
            result.findings.push(Finding {
                gate: "sidecars".to_string(),
                file: relative(solution, &entity.path),
                line: 0,
                rule: "accumulated-shape-stale".to_string(),
                message: format!(
                    "accumulated shape does not follow DataShape {shape} ({}); twaco sync updates it",
                    super::workflow::accumulated_changes(&old, fields)
                ),
            });
        }
    }

    result.examined = examined.len();

    // A sidecar tree for an entity that no longer exists is worth knowing about: a sync would
    // never visit it, so it would sit there being wrong indefinitely.
    let known: BTreeSet<&str> = found
        .entities
        .iter()
        .map(|e| e.info.name.as_str())
        .collect();
    if let Ok(entries) = std::fs::read_dir(solution.src_root()) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let looks_like_sidecars = entry.path().join("services").is_dir()
                || entry.path().join("mashup").is_dir()
                || entry.path().join("fields.json").is_file()
                || entry.path().join("datatable.json").is_file();
            let claimed = known.iter().any(|k| k.eq_ignore_ascii_case(&name));
            if entry.path().is_dir() && looks_like_sidecars && !claimed {
                result.findings.push(Finding {
                    gate: "sidecars".to_string(),
                    file: relative(solution, &entry.path()),
                    line: 0,
                    rule: "orphan".to_string(),
                    message: format!(
                        "sidecars for {name}, which is not an entity in this solution"
                    ),
                });
            }
        }
    }
    result
}

/// Every service script with its text, for a script gate. What cannot be read is a finding of
/// that gate, so the gate fails rather than passes on the scripts it could read.
struct ScriptSource {
    path: PathBuf,
    source: String,
    identity: Option<(String, String, String)>,
}

fn scripts(solution: &Solution, result: &mut GateResult) -> Vec<ScriptSource> {
    let tree = workspace::script_files(solution);
    let mut read = Vec::new();
    for why in tree.unreadable {
        let file = relative(solution, &solution.src_root());
        result.findings.push(unreadable(&result.name, file, why));
    }
    for path in tree.files {
        match std::fs::read_to_string(&path) {
            Ok(source) => read.push(ScriptSource {
                path,
                source: workspace::without_bom(&source).to_string(),
                identity: None,
            }),
            Err(error) => {
                let file = relative(solution, &path);
                result.findings.push(unreadable(&result.name, file, error));
            }
        }
    }
    if result.name == "script traps" {
        for entity in workspace::discover(solution).entities {
            let Ok(bytes) = std::fs::read(&entity.path) else {
                continue;
            };
            let Ok(services) = super::sidecar::script_services(&bytes) else {
                continue;
            };
            for service in services {
                let sidecar = workspace::services_dir(solution, &entity)
                    .join(&service.name)
                    .join("script.js");
                if sidecar.is_file() {
                    continue;
                }
                let source = String::from_utf8_lossy(&bytes);
                let offset = source
                    .find(&service.script)
                    .map(|at| source[..at].bytes().filter(|b| *b == b'\n').count())
                    .unwrap_or(0);
                read.push(ScriptSource {
                    path: entity.path.clone(),
                    source: format!("{}{}", "\n".repeat(offset), service.script),
                    identity: Some((
                        entity.info.collection.clone(),
                        entity.info.name.clone(),
                        service.name,
                    )),
                });
            }
        }
    }
    read
}

/// Service scripts that the formatter would change.
#[cfg(test)]
fn formatting(solution: &Solution) -> GateResult {
    let discovered = workspace::discover(solution);
    formatting_with(solution, &discovered, &solution.effective_lint())
}

pub(crate) fn formatting_with(
    solution: &Solution,
    discovered: &workspace::Discovery,
    lint: &EffectiveLint<'_>,
) -> GateResult {
    let mut result = GateResult::passed("formatting", 0);
    let style = format_js::Style::from(&solution.format.script);
    let scripts = scripts(solution, &mut result);
    let survey = format_js::survey(scripts.iter().map(|script| script.source.as_str()));
    for ScriptSource { path, source, .. } in scripts {
        result.examined += 1;
        match format_js::format(&source.replace("\r\n", "\n"), &style) {
            Ok(None) => {}
            Ok(Some(_)) => lint_finding(
                &mut result,
                lint,
                script_entity(solution, discovered, &path),
                "formatting",
                "unformatted",
                Finding {
                    gate: "formatting".to_string(),
                    file: relative(solution, &path),
                    line: 0,
                    rule: "unformatted".to_string(),
                    message: "run `twaco fmt`".to_string(),
                },
            ),
            Err(e) => lint_finding(
                &mut result,
                lint,
                script_entity(solution, discovered, &path),
                "formatting",
                "will-not-parse",
                Finding {
                    gate: "formatting".to_string(),
                    file: relative(solution, &path),
                    line: 0,
                    rule: "will-not-parse".to_string(),
                    message: e,
                },
            ),
        }
    }
    if !result.findings.is_empty() {
        result.prose.extend(format_js::style_mismatches(
            &survey,
            &solution.format.script,
        ));
    }
    result
}

/// How much of a hook's output is kept. Beyond this it is drained and discarded, so the hook
/// can still finish rather than blocking forever on a full pipe.
const OUTPUT_CAP: usize = 1024 * 1024;

/// Traps in the script engine that compile cleanly and then misbehave at runtime.
#[cfg(test)]
fn script_traps(solution: &Solution) -> GateResult {
    let discovered = workspace::discover(solution);
    script_traps_with(solution, &discovered, &solution.effective_lint())
}

pub(crate) fn script_traps_with(
    solution: &Solution,
    discovered: &workspace::Discovery,
    lint: &EffectiveLint<'_>,
) -> GateResult {
    let mut result = GateResult::passed("script traps", 0);
    for ScriptSource {
        path,
        source,
        identity,
    } in scripts(solution, &mut result)
    {
        let entity = identity
            .as_ref()
            .map(|(collection, name, _)| (collection.as_str(), name.as_str()))
            .or_else(|| script_entity(solution, discovered, &path));
        let service = identity
            .as_ref()
            .map(|(_, _, service)| service.as_str())
            .or_else(|| path.parent()?.file_name()?.to_str())
            .unwrap_or("");
        result.examined += 1;
        let mark = (result.findings.len(), result.warnings.len());
        let source = source.replace("\r\n", "\n");
        let mut directives = source
            .contains("twaco-lint-")
            .then(|| super::suppress::parse(&source));
        for trap in super::lint::lint(&source) {
            if directives.as_mut().is_some_and(|directives| {
                directives.suppresses(&format!("traps.{}", trap.rule), trap.line)
            }) {
                continue;
            }
            lint_finding_for_service(
                &mut result,
                lint,
                entity,
                service,
                "script traps",
                trap.rule,
                Finding {
                    gate: "script traps".to_string(),
                    file: relative(solution, &path),
                    line: trap.line,
                    rule: trap.rule.to_string(),
                    message: trap.message,
                },
            );
        }
        if let Some(directives) = &directives {
            for problem in directives.malformed() {
                lint_finding_for_service(
                    &mut result,
                    lint,
                    entity,
                    service,
                    "script traps",
                    "suppression",
                    Finding {
                        gate: "script traps".to_string(),
                        file: relative(solution, &path),
                        line: problem.line,
                        rule: "suppression".to_string(),
                        message: problem.message.clone(),
                    },
                );
            }
            for problem in directives.unused("traps.") {
                lint_finding_for_service(
                    &mut result,
                    lint,
                    entity,
                    service,
                    "script traps",
                    "suppression",
                    Finding {
                        gate: "script traps".to_string(),
                        file: relative(solution, &path),
                        line: problem.line,
                        rule: "suppression".to_string(),
                        message: problem.message,
                    },
                );
            }
        }
        in_line_order(&mut result, mark);
    }
    // Subscription scripts stay in the entity file, so they are read from it.
    for entity in &discovered.entities {
        if !matches!(
            entity.info.collection.as_str(),
            "Things" | "ThingTemplates" | "ThingShapes"
        ) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&entity.path) else {
            continue;
        };
        for trap in super::lint::event_data_in_subscriptions(&bytes) {
            lint_finding(
                &mut result,
                lint,
                Some((entity.info.collection.as_str(), entity.info.name.as_str())),
                "script traps",
                trap.rule,
                Finding {
                    gate: "script traps".to_string(),
                    file: relative(solution, &entity.path),
                    line: trap.line,
                    rule: trap.rule.to_string(),
                    message: trap.message,
                },
            );
        }
    }
    result
}

/// A service whose script builds its result from another DataShape than it declares.
fn result_shapes(solution: &Solution, model: &types::Model) -> GateResult {
    let mut result = GateResult::passed("result shapes", 0);
    // The fields of each DataShape the repository defines whole; a derived one inherits fields
    // this model does not hold.
    let fields_of = |shape: &str| {
        model
            .data_shapes
            .iter()
            .find(|data_shape| data_shape.name == shape && data_shape.base_data_shape.is_none())
            .map(|data_shape| {
                data_shape
                    .fields
                    .iter()
                    .map(|field| field.name.clone())
                    .collect::<BTreeSet<_>>()
            })
    };
    for ScriptSource { path, source, .. } in scripts(solution, &mut result) {
        // A script without a definition is the sidecars gate's to report.
        let Some(definition) = path
            .parent()
            .and_then(|dir| std::fs::read_to_string(dir.join("definition.xml")).ok())
            .map(|text| workspace::lf(&text))
        else {
            continue;
        };
        result.examined += 1;
        let source = source.replace("\r\n", "\n");
        for unknown in super::result_shape::unknown_fields(&definition, &source, fields_of) {
            result.findings.push(Finding {
                gate: "result shapes".to_string(),
                file: relative(solution, &path),
                line: unknown.line,
                rule: "unknown-field".to_string(),
                message: format!(
                    "a row of the result sets {}, which {} does not have; ThingWorx drops it",
                    unknown.field, unknown.shape
                ),
            });
        }
        for mismatch in super::result_shape::check(&definition, &source) {
            result.findings.push(Finding {
                gate: "result shapes".to_string(),
                file: relative(solution, &path),
                line: mismatch.line,
                rule: "result-datashape".to_string(),
                message: format!(
                    "the result is built from {} but the service declares {}; a mashup bound to \
                     the declared shape finds other fields",
                    mismatch.built, mismatch.declared
                ),
            });
        }
    }
    result
}

/// Main code above its helpers, so a service reads in the order it runs.
#[cfg(test)]
#[allow(dead_code)]
fn code_order(solution: &Solution) -> GateResult {
    let discovered = workspace::discover(solution);
    code_order_with(solution, &discovered, &solution.effective_lint())
}

pub(crate) fn code_order_with(
    solution: &Solution,
    discovered: &workspace::Discovery,
    lint: &EffectiveLint<'_>,
) -> GateResult {
    let mut result = GateResult::passed("code order", 0);
    for ScriptSource { path, source, .. } in scripts(solution, &mut result) {
        result.examined += 1;
        let mark = (result.findings.len(), result.warnings.len());
        let source = source.replace("\r\n", "\n");
        let mut directives = source
            .contains("twaco-lint-")
            .then(|| super::suppress::parse(&source));
        for misplaced in super::order::check(&source) {
            if directives.as_mut().is_some_and(|directives| {
                directives.suppresses(&format!("order.{}", misplaced.rule), misplaced.line)
            }) {
                continue;
            }
            lint_finding(
                &mut result,
                lint,
                script_entity(solution, discovered, &path),
                "code order",
                misplaced.rule,
                Finding {
                    gate: "code order".to_string(),
                    file: relative(solution, &path),
                    line: misplaced.line,
                    rule: misplaced.rule.to_string(),
                    message: misplaced.message,
                },
            );
        }
        if let Some(directives) = &directives {
            for problem in directives.unused("order.") {
                lint_finding(
                    &mut result,
                    lint,
                    script_entity(solution, discovered, &path),
                    "code order",
                    "suppression",
                    Finding {
                        gate: "code order".to_string(),
                        file: relative(solution, &path),
                        line: problem.line,
                        rule: "suppression".to_string(),
                        message: problem.message,
                    },
                );
            }
        }
        in_line_order(&mut result, mark);
    }
    result
}

/// One script's findings in line order, from where `mark` says its findings start, so a
/// directive's own finding reads where the directive is rather than after the rule findings.
fn in_line_order(result: &mut GateResult, mark: (usize, usize)) {
    result.findings[mark.0..].sort_by_key(|finding| finding.line);
    result.warnings[mark.1..].sort_by_key(|finding| finding.line);
}

pub(crate) fn comment_budget_with(
    solution: &Solution,
    discovered: &workspace::Discovery,
    lint: &EffectiveLint<'_>,
) -> GateResult {
    comment_gate(
        solution,
        discovered,
        lint,
        "comment budget",
        |measure, policy| {
            super::comments::findings(measure, policy)
                .into_iter()
                .filter(|finding| matches!(finding.rule, "jsdoc-prose" | "line-run" | "ratio"))
                .collect()
        },
    )
}

pub(crate) fn comment_header_with(
    solution: &Solution,
    discovered: &workspace::Discovery,
    lint: &EffectiveLint<'_>,
) -> GateResult {
    let mut result = GateResult::passed("comment header", 0);
    if !lint.gate_enabled("comment header") {
        return result;
    }
    let (model, _) = types::load_model(solution);
    let platform = types::cached_platform(solution);
    for ScriptSource { path, source, .. } in scripts(solution, &mut result) {
        result.examined += 1;
        let service = path
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str());
        let definition = path
            .parent()
            .map(|folder| folder.join("definition.xml"))
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|source| super::header::definition(&source))
            .or_else(|| {
                let (collection, name) = script_entity(solution, discovered, &path)?;
                let entity = model
                    .entities
                    .iter()
                    .find(|entity| entity.collection == collection && entity.name == name)?;
                match super::catalog::inherited_service(
                    entity,
                    &model.entities,
                    platform.as_ref(),
                    service?,
                ) {
                    super::catalog::InheritedService::Defined(service) => {
                        Some(super::header::Definition::from_service(&service))
                    }
                    super::catalog::InheritedService::Absent
                    | super::catalog::InheritedService::Unresolved => None,
                }
            });
        let Some(service) = service else { continue };
        for finding in
            super::header::findings(&source, service, definition.as_ref(), lint.header_policy())
        {
            lint_finding(
                &mut result,
                lint,
                script_entity(solution, discovered, &path),
                "comment header",
                finding.rule,
                Finding {
                    gate: "comment header".to_string(),
                    file: relative(solution, &path),
                    line: finding.line,
                    rule: finding.rule.to_string(),
                    message: finding.message,
                },
            );
        }
    }
    result
}

pub(crate) fn comment_prose_with(
    solution: &Solution,
    discovered: &workspace::Discovery,
    lint: &EffectiveLint<'_>,
) -> GateResult {
    comment_gate(
        solution,
        discovered,
        lint,
        "comment prose",
        |measure, policy| {
            super::comments::findings(measure, policy)
                .into_iter()
                .filter(|finding| !matches!(finding.rule, "jsdoc-prose" | "line-run" | "ratio"))
                .collect()
        },
    )
}

fn comment_gate(
    solution: &Solution,
    discovered: &workspace::Discovery,
    lint: &EffectiveLint<'_>,
    gate: &str,
    findings: impl Fn(
        &super::comments::Measure,
        &super::comments::CommentPolicy,
    ) -> Vec<super::comments::CommentFinding>,
) -> GateResult {
    let mut result = GateResult::passed(gate, 0);
    if !lint.gate_enabled(gate) {
        return result;
    }
    for ScriptSource { path, source, .. } in scripts(solution, &mut result) {
        result.examined += 1;
        let measure = super::comments::measure(&source.replace("\r\n", "\n"));
        for finding in findings(&measure, lint.comment_policy()) {
            lint_finding(
                &mut result,
                lint,
                script_entity(solution, discovered, &path),
                gate,
                finding.rule,
                Finding {
                    gate: gate.to_string(),
                    file: relative(solution, &path),
                    line: finding.line,
                    rule: finding.rule.to_string(),
                    message: finding.message,
                },
            );
        }
    }
    result
}

pub(crate) fn script_entity<'a>(
    solution: &Solution,
    discovered: &'a workspace::Discovery,
    path: &Path,
) -> Option<(&'a str, &'a str)> {
    discovered.entities.iter().find_map(|entity| {
        let services = workspace::services_dir(solution, entity);
        path.strip_prefix(services).ok().and_then(|rest| {
            (rest.file_name().is_some_and(|name| name == "script.js"))
                .then_some((entity.info.collection.as_str(), entity.info.name.as_str()))
        })
    })
}

fn lint_finding(
    result: &mut GateResult,
    lint: &EffectiveLint<'_>,
    entity: Option<(&str, &str)>,
    gate: &str,
    rule: &str,
    finding: Finding,
) {
    let service = finding.file.rsplit('/').nth(1).unwrap_or("").to_string();
    lint_finding_for_service(result, lint, entity, &service, gate, rule, finding);
}

fn lint_finding_for_service(
    result: &mut GateResult,
    lint: &EffectiveLint<'_>,
    entity: Option<(&str, &str)>,
    service: &str,
    gate: &str,
    rule: &str,
    finding: Finding,
) {
    let Some(rule) = super::rules::RULES
        .iter()
        .find(|known| known.gate == gate && known.rule == rule)
    else {
        result.findings.push(finding);
        return;
    };
    let entity = entity.map(|(collection, name)| format!("{collection}/{name}"));
    match lint.severity(rule.id, entity.as_deref(), service) {
        Severity::Error => result.findings.push(finding),
        Severity::Warn => result.warnings.push(finding),
        Severity::Off => {}
    }
}

/// Whether the entity files agree with themselves and with each other.
fn project_validation(solution: &Solution, discovered: &workspace::Discovery) -> GateResult {
    let mut result = GateResult::passed("project", 0);
    result.examined = discovered.entities.len();
    for problem in super::validate::check_in(solution, discovered) {
        result.findings.push(Finding {
            gate: "project".to_string(),
            file: problem.file,
            line: 0,
            rule: problem.rule.to_string(),
            message: problem.message,
        });
    }
    for (folder, entities) in workspace::unread_folders(solution) {
        result.findings.push(Finding {
            gate: "project".to_string(),
            file: folder,
            line: 0,
            rule: "unread-folder".to_string(),
            message: format!(
                "{entities} entity file(s) here are in no collection folder twaco reads, so deploy \
                 and bundle leave them out; move them under their collection, such as Things/"
            ),
        });
    }
    result
}

fn project_dependencies(
    solution: &Solution,
    discovered: &workspace::Discovery,
    model: &types::Model,
) -> GateResult {
    let gate = super::project_deps::GATE;
    let (examined, missing, unreadable) = super::project_deps::check(solution, discovered, model);
    let mut result = GateResult::passed(gate, examined);
    for (file, why) in unreadable {
        result.findings.push(Finding {
            gate: gate.into(),
            file,
            line: 0,
            rule: "unreadable".into(),
            message: why,
        });
    }
    for missing in missing {
        result.findings.push(Finding {
            gate: gate.into(),
            file: missing.file,
            line: 0,
            rule: "missing-dependency".into(),
            message: format!(
                "project {} needs {}: {}. The server adds it to dependsOn on import, and the Project then reads back not kept; add {} to its dependsOn projects",
                missing.project, missing.needs, missing.because, missing.entry
            ),
        });
    }
    result
}

/// The offline half of `requirements check`, when the solution keeps a requirements.toml.
fn requirements(solution: &Solution, discovered: &workspace::Discovery) -> GateResult {
    requirements_gate_in(solution, discovered, None, &progress::NONE)
}

/// The requirements gate checked against the server a deploy is about to import into as well,
/// so an extension, entity or platform the server lacks stops the deploy before any import.
/// It replaces the offline gate of the same name in `report`.
pub fn requirements_on_server(
    solution: &Solution,
    report: &mut CheckReport,
    remote: &dyn super::requirements::Remote,
    progress: &dyn Progress,
) {
    let gate = as_configured(
        solution,
        requirements_gate(solution, Some(remote), progress),
    );
    match report.gates.iter_mut().find(|g| g.name == gate.name) {
        Some(slot) => *slot = gate,
        None => report.gates.push(gate),
    }
}

fn requirements_gate(
    solution: &Solution,
    server: Option<&dyn super::requirements::Remote>,
    progress: &dyn Progress,
) -> GateResult {
    let discovered = workspace::discover(solution);
    requirements_gate_in(solution, &discovered, server, progress)
}

fn requirements_gate_in(
    solution: &Solution,
    discovered: &workspace::Discovery,
    server: Option<&dyn super::requirements::Remote>,
    progress: &dyn Progress,
) -> GateResult {
    let mut gate = GateResult::passed("requirements", 0);
    if !solution.root.join(super::requirements::FILE).exists() {
        gate.skipped =
            Some("requirements.toml is absent; run twaco requirements init to draft it".into());
        return gate;
    }
    let result = super::requirements::load(solution).and_then(|contract| {
        let collected = super::requirements::collect_in(solution, discovered)?;
        let mut report = super::requirements::offline(&contract, &collected);
        if let Some(remote) = server {
            super::requirements::server_check(&contract, &collected, remote, &mut report, progress);
        }
        Ok(report)
    });
    match result {
        Ok(report) => {
            gate.examined = report.entities
                + report.extensions
                + report.projects
                + usize::from(report.platform.is_some());
            gate.prose.push(report.summary());
            for item in report.findings {
                if item.blocking {
                    gate.findings.push(Finding {
                        gate: gate.name.clone(),
                        file: super::requirements::FILE.into(),
                        line: 0,
                        rule: item.rule,
                        message: format!("{}: {}", item.requirement, item.message),
                    });
                } else {
                    gate.prose
                        .push(format!("{} [stale]: {}", item.requirement, item.message));
                }
            }
        }
        Err(error) => gate.broken = Some(error.to_string()),
    }
    gate
}

fn menus(solution: &Solution, discovered: &workspace::Discovery) -> GateResult {
    use crate::core::scan;
    let entries: Vec<_> = discovered
        .entities
        .iter()
        .filter(|entry| entry.info.collection == "Menus")
        .collect();
    let mut result = GateResult::passed("menus", entries.len());
    let partial = workspace::collection_is_partial(solution, discovered, "Menus");
    for entry in &entries {
        let checked = (|| -> Result<Vec<(bool, usize, String)>, String> {
            let bytes = std::fs::read(&entry.path).map_err(|error| error.to_string())?;
            let tokens = scan::tokenize(&bytes).map_err(|error| error.to_string())?;
            let mut problems = Vec::new();
            for token in tokens.iter().filter(|token| {
                matches!(token.kind, scan::Kind::Start | scan::Kind::Empty)
                    && token.name.of(&bytes) == b"MenuItem"
            }) {
                let get = |name| {
                    scan::attribute(&bytes, token, name)
                        .ok()
                        .flatten()
                        .map(|span| {
                            scan::decode_entities(&String::from_utf8_lossy(span.of(&bytes)))
                        })
                        .unwrap_or_default()
                };
                if get("linkType") != "Menu" {
                    continue;
                }
                let target = get("linkTarget");
                if target == "Self" || !entries.iter().any(|entry| entry.info.name == target) {
                    let line = bytes[..token.span.start]
                        .iter()
                        .filter(|&&byte| byte == b'\n')
                        .count()
                        + 1;
                    let title = get("title");
                    let selector = if title.is_empty() { &target } else { &title };
                    problems.push((partial && target != "Self", line, format!("Menu {} submenu linkTarget={target:?} is not resolved to a Menu in the solution; set linkTarget and linkDestination to the sub-Menu name with `twaco menu item set {} {selector:?} --submenu <Menu> --apply`", entry.info.name, entry.info.name)));
                }
            }
            Ok(problems)
        })();
        match checked {
            Ok(problems) => {
                for (warning, line, message) in problems {
                    let findings = if warning {
                        &mut result.warnings
                    } else {
                        &mut result.findings
                    };
                    findings.push(Finding {
                        gate: "menus".into(),
                        file: solution.relative(&entry.path),
                        line,
                        rule: "submenu-target".into(),
                        message,
                    });
                }
            }
            Err(message) => result.findings.push(Finding {
                gate: "menus".into(),
                file: solution.relative(&entry.path),
                line: 0,
                rule: "unreadable".into(),
                message,
            }),
        }
    }
    result
}

/// Networks are forests on the server: the same Thing may have only one parent.
fn networks(solution: &Solution, discovered: &workspace::Discovery) -> GateResult {
    let entries: Vec<_> = discovered
        .entities
        .iter()
        .filter(|entry| entry.info.collection == "Networks")
        .cloned()
        .collect();
    let mut result = GateResult::passed("networks", entries.len());
    let mut outside = 0usize;
    for entry in entries {
        let bytes = match std::fs::read(&entry.path) {
            Ok(bytes) => bytes,
            Err(error) => {
                result.findings.push(Finding {
                    gate: "networks".into(),
                    file: solution.relative(&entry.path),
                    line: 0,
                    rule: "unreadable".into(),
                    message: error.to_string(),
                });
                continue;
            }
        };
        let model = match network::parse(&bytes) {
            Ok(model) => model,
            Err(error) => {
                result.findings.push(Finding {
                    gate: "networks".into(),
                    file: solution.relative(&entry.path),
                    line: 0,
                    rule: "invalid".into(),
                    message: error.to_string(),
                });
                continue;
            }
        };
        for problem in network::forest(&model).problems {
            let rule = match problem {
                network::Problem::TwoParents { .. } => "two-parents",
                network::Problem::Cycle { .. } => "cycle",
                network::Problem::DanglingParent { .. } => "dangling-parent",
                network::Problem::Duplicate { .. } => "duplicate",
                network::Problem::EmptyType { .. } => "empty-type",
            };
            result.findings.push(Finding {
                gate: "networks".into(),
                file: solution.relative(&entry.path),
                line: 0,
                rule: rule.into(),
                message: format!("{problem:?}"),
            });
        }
        outside += network::nodes_in(&model, discovered)
            .map(|nodes| {
                nodes
                    .into_iter()
                    .filter(|node| node.outside_repository)
                    .count()
            })
            .unwrap_or(0);
    }
    result.prose.push(format!(
        "{} Networks checked; {} node(s) not checked (outside the repository)",
        result.examined, outside
    ));
    result
}

/// Fields and parameters in a mashup are names rather than references in XML, so validate the
/// JSON only after the project gate has established that it is readable.
fn mashup_bindings(
    solution: &Solution,
    discovered: &workspace::Discovery,
    model: &types::Model,
) -> GateResult {
    let checked = bindings::run_in(solution, discovered, model);
    let mut result = GateResult::passed(bindings::GATE, checked.examined);
    result.findings = checked
        .problems
        .into_iter()
        .map(|problem| {
            let related = problem.related_entity;
            let finding = Finding {
                gate: bindings::GATE.to_string(),
                file: problem.file,
                line: 0,
                rule: problem.rule,
                message: problem.message,
            };
            if let Some(entity) = related {
                result.related_entities.push((finding.clone(), entity));
            }
            finding
        })
        .collect();
    let (advisories, errors) = result
        .findings
        .into_iter()
        .partition(|finding| finding.rule == bindings::SELECTED_ROWS_RULE);
    result.findings = errors;
    result.warnings = advisories;
    let checked_count = result.examined;
    let mut prose = format!("{checked_count} checked in {} mashups; {} not checked (entity, service or DataShape outside the repository)", checked.mashups, checked.not_checked);
    if checked.platform_hint {
        prose.push_str("; twaco types --platform caches the platform's services");
    }
    result.prose.push(prose);
    result
}

/// What in a mashup's content ThingWorx would load but not honour: the rules of `twaco mashup
/// validate`, such as a binding to a property its widget does not have.
fn mashup_content(solution: &Solution, discovered: &workspace::Discovery) -> GateResult {
    use super::mashup::validate;
    let (mashups, problems) = validate::content_problems_in(solution, discovered);
    let mut result = GateResult::passed(validate::GATE, mashups);
    for (file, problem) in problems {
        let advisory = problem.severity == validate::Severity::Advisory;
        let finding = Finding {
            gate: validate::GATE.to_string(),
            file,
            line: 0,
            rule: problem.rule,
            message: problem.message,
        };
        if advisory {
            result.warnings.push(finding);
        } else {
            result.findings.push(finding);
        }
    }
    result.prose.push(format!(
        "{mashups} mashups checked; widgets outside the catalogue (extensions) are not judged"
    ));
    result
}

/// Bindings to parameters a contained mashup's or navigation function's copy lacks, or the mashup
/// it shows no longer declares: both reach nothing at runtime.
fn contained_mashups(solution: &Solution, discovered: &workspace::Discovery) -> GateResult {
    let checked = super::contained_check::run_in(solution, discovered);
    let mut result = GateResult::passed(super::contained_check::GATE, checked.examined);
    result.findings = checked
        .problems
        .into_iter()
        .map(|problem| {
            let related = problem.related_entity;
            let finding = Finding {
                gate: super::contained_check::GATE.to_string(),
                file: problem.file,
                line: 0,
                rule: problem.rule,
                message: problem.message,
            };
            result.related_entities.push((finding.clone(), related));
            finding
        })
        .collect();
    let mut prose = format!(
        "{} contained mashups and navigation functions checked; {} not checked (the mashup they show is outside the repository)",
        checked.examined, checked.not_checked
    );
    if checked.unbound_drift > 0 {
        prose.push_str(&format!(
            "; {} keep a stale copy of parameters nothing binds yet (`twaco mashup describe` shows which)",
            checked.unbound_drift
        ));
    }
    result.prose.push(prose);
    result
}

/// `[[token]]` references to the solution's own tokens, and the table files that define them.
fn localization_tokens(solution: &Solution, discovered: &workspace::Discovery) -> GateResult {
    let checked = super::localization::references::run_in(solution, discovered);
    let mut result = GateResult::passed(super::localization::references::GATE, checked.checked);
    result.findings = checked
        .problems
        .into_iter()
        .map(|problem| Finding {
            gate: super::localization::references::GATE.to_string(),
            file: problem.file,
            line: problem.line,
            rule: problem.rule.to_string(),
            message: problem.message,
        })
        .collect();
    result.prose.push(format!(
        "{} references to the solution's tokens checked in {} files; {} not checked (platform or extension tokens)",
        checked.checked, checked.files, checked.not_checked
    ));
    // Notes, not findings: neither stops a deploy, and both are normal for a while.
    let first = |names: &[String]| {
        let shown: Vec<&str> = names.iter().take(5).map(String::as_str).collect();
        let more = names.len().saturating_sub(shown.len());
        if more == 0 {
            shown.join(", ")
        } else {
            format!("{}, and {more} more", shown.join(", "))
        }
    };
    for (table, names) in &checked.untranslated {
        result.prose.push(format!(
            "table {table}: {} of the solution's tokens untranslated, so they show the Default text: {}",
            names.len(),
            first(names)
        ));
    }
    if !checked.unreferenced.is_empty() {
        result.prose.push(format!(
            "{} of the solution's Default tokens named by no entity (a name built at run time is not seen): {}",
            checked.unreferenced.len(),
            first(&checked.unreferenced)
        ));
    }
    result
}

/// Run one declared external check.
fn run_hook(solution: &Solution, hook: &super::config::Check) -> GateResult {
    let mut result = GateResult::passed(&hook.name, 0);
    let Some((program, arguments)) = hook.command.split_first() else {
        result.broken = Some("declares no command".to_string());
        return result;
    };

    let mut command = Command::new(program);
    command
        .args(arguments)
        .current_dir(&solution.root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    isolate(&mut command);

    // Credentials are never handed to a declared check. A hook that genuinely needs them says
    // so, and until then the environment it sees carries none.
    if !hook.needs_credentials {
        strip_credentials(&mut command);
    }

    // Argument values and the environment are never logged: a hook with `needs_credentials` receives secrets there.
    let started = std::time::Instant::now();
    tracing::debug!(
        hook = %hook.name,
        program,
        argument_count = arguments.len(),
        needs_credentials = hook.needs_credentials,
        "hook started"
    );
    let child = match command.spawn() {
        Ok(c) => c,
        Err(e) => {
            tracing::debug!(hook = %hook.name, why = %e, "hook could not start");
            result.broken = Some(format!("cannot run {program}: {e}"));
            return result;
        }
    };

    let finished =
        match run_to_completion(child, Duration::from_secs(hook.timeout_seconds), OUTPUT_CAP) {
            Ok(f) => f,
            Err(e) => {
                result.broken = Some(e);
                return result;
            }
        };
    tracing::debug!(
        hook = %hook.name,
        exit = finished.status.and_then(|status| status.code()),
        timed_out = finished.timed_out,
        elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        "hook finished"
    );

    if finished.timed_out {
        result.broken = Some(format!(
            "did not finish within {} seconds, and was killed",
            hook.timeout_seconds
        ));
        return result;
    }
    if finished.detached {
        result.broken =
            Some("left a background process holding its output; it was stopped".to_string());
        return result;
    }
    if finished.truncated {
        result.broken = Some(format!("printed more than {OUTPUT_CAP} bytes"));
        return result;
    }

    // A hook given credentials may print them; twaco prints what a hook says, so they are taken
    // out first, whatever form the hook printed.
    let secrets = if hook.needs_credentials {
        credential_values()
    } else {
        Vec::new()
    };
    // Findings protocol: JSON Lines that parse become findings; anything else is kept as text
    // and attributed to the hook, so a check that prints its own summary is still readable.
    // Each raw line is parsed first. A short credential can match a number in a finding, and
    // redacting first would turn that finding into prose that no longer parses.
    let stdout = String::from_utf8_lossy(&finished.stdout);
    let mut prose = Vec::new();
    for line in stdout.lines() {
        result.examined += 1;
        match parse_finding(&hook.name, line) {
            // Scrubbed after decoding: JSON can spell a secret with escapes (`e` for
            // `e`) that the raw line does not show.
            Some(finding) => result.findings.push(Finding {
                gate: redact(&finding.gate, &secrets),
                file: redact(&finding.file, &secrets),
                rule: redact(&finding.rule, &secrets),
                message: redact(&finding.message, &secrets),
                ..finding
            }),
            None if !line.trim().is_empty() => prose.push(sanitise(&redact(line, &secrets))),
            None => {}
        }
    }
    result.prose = prose.clone();

    let succeeded = finished.status.map(|s| s.success()).unwrap_or(false);
    if !succeeded && result.findings.is_empty() {
        let detail = if prose.is_empty() {
            sanitise(redact(&String::from_utf8_lossy(&finished.stderr), &secrets).trim())
        } else {
            prose.join("; ")
        };
        result.findings.push(Finding {
            gate: hook.name.clone(),
            file: hook.command.join(" "),
            line: 0,
            rule: "failed".to_string(),
            message: if detail.is_empty() {
                "exited non-zero".to_string()
            } else {
                detail
            },
        });
    }

    // A check declared `gate = false` reports without blocking. Its findings are kept so they
    // are still read; they simply do not fail the run.
    result.gates_the_run = hook.gate;
    result
}

/// Strip the control characters a hook could use to forge output.
///
/// A finding's text is written by someone else's program and printed to a terminal. A carriage
/// return or an escape sequence in it can overwrite the lines around it, so a hostile or merely
/// careless check could make the gate appear to say something it did not.
fn sanitise(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c == '\t' {
                ' '
            } else if c.is_control() {
                '?'
            } else {
                c
            }
        })
        .take(2000)
        .collect()
}

/// A JSON Lines finding, parsed without pulling in a JSON dependency for five fields.
pub(crate) fn parse_finding(gate: &str, line: &str) -> Option<Finding> {
    let trimmed = line.trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(trimmed).ok()?;
    let object = value.as_object()?;
    // A finding must at least say something; anything else is just JSON the hook printed.
    let message = object.get("message")?.as_str()?.to_string();
    Some(Finding {
        gate: sanitise(object.get("gate").and_then(|v| v.as_str()).unwrap_or(gate)),
        file: sanitise(
            object
                .get("file")
                .and_then(|v| v.as_str())
                .unwrap_or_default(),
        ),
        line: object
            .get("line")
            .and_then(serde_json::Value::as_u64)
            .and_then(|line| usize::try_from(line).ok())
            .unwrap_or(0),
        rule: sanitise(
            object
                .get("rule")
                .and_then(|v| v.as_str())
                .unwrap_or("finding"),
        ),
        message: sanitise(&message),
    })
}

/// A path as the user would recognise it: relative to the solution when it is inside one.
pub(crate) fn relative(solution: &Solution, path: &Path) -> String {
    path.strip_prefix(&solution.root)
        .unwrap_or(path)
        .display()
        .to_string()
        .replace('\\', "/")
}

#[cfg(test)]
mod tests {
    #[test]
    fn retained_configuration_copy_difference_is_an_evidence_note() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("twaco.toml"), "[[project]]\nname='Acme.App'\n").unwrap();
        std::fs::create_dir(root.join("Things")).unwrap();
        std::fs::create_dir(root.join("DataShapes")).unwrap();
        std::fs::write(root.join("DataShapes/Acme.Rows.xml"), r#"<Entities><DataShapes><DataShape name="Acme.Rows" projectName="Acme.App"><FieldDefinitions><FieldDefinition name="key" baseType="STRING" ordinal="1" description="Named shape" aspect.isPrimaryKey="true"/></FieldDefinitions></DataShape></DataShapes></Entities>"#).unwrap();
        std::fs::write(root.join("Things/Acme.Settings.xml"), r#"<Entities><Things><Thing name="Acme.Settings" projectName="Acme.App"><ConfigurationTableDefinitions><ConfigurationTableDefinition name="Settings" dataShapeName="Acme.Rows" isMultiRow="true"/></ConfigurationTableDefinitions><ConfigurationTables><ConfigurationTable name="Settings"><DataShape><FieldDefinitions><FieldDefinition name="key" baseType="STRING" ordinal="0" description="Stored copy" aspect.isPrimaryKey="true"/></FieldDefinitions></DataShape><Rows><Row><key>Acme</key></Row></Rows></ConfigurationTable></ConfigurationTables></Thing></Things></Entities>"#).unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let discovery = workspace::discover(&solution);
        let (model, skipped) = types::load_model_from(&discovery);
        assert!(skipped.is_empty(), "{skipped:?}");
        let gate = configuration_tables(&solution, &discovery, &model);
        assert!(!gate.blocks());
        assert!(gate.findings.is_empty());
        assert!(gate.warnings.is_empty());
        assert_eq!(gate.prose.len(), 1);
        assert!(gate.prose[0].contains("config-table-copy-differs"));
        assert!(gate.prose[0].contains("evidence: local table copy"));
        assert!(gate.prose[0].contains("Acme.Settings"));
        // With descriptions agreeing, the remaining ordinal difference is silent at the gate.
        let file = root.join("Things/Acme.Settings.xml");
        let xml = std::fs::read_to_string(&file)
            .unwrap()
            .replace("Stored copy", "Named shape");
        std::fs::write(file, xml).unwrap();
        let discovery = workspace::discover(&solution);
        let gate = configuration_tables(&solution, &discovery, &model);
        assert!(!gate.blocks());
        assert!(gate.findings.is_empty());
        assert!(gate.warnings.is_empty());
        assert!(gate.prose.is_empty());
    }

    #[test]
    fn requirements_gate_skips_blocks_and_honors_advisory() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("twaco.toml"),
            "[[project]]\nname='Acme.App'\n",
        )
        .unwrap();
        let mut solution = super::Solution::load(&dir.path().join("twaco.toml")).unwrap();
        let discovery = workspace::discover(&solution);
        let gate = super::requirements(&solution, &discovery);
        assert!(!gate.blocks());
        assert!(gate
            .skipped
            .as_deref()
            .unwrap()
            .contains("requirements.toml is absent"));
        std::fs::create_dir_all(dir.path().join("Things")).unwrap();
        std::fs::write(dir.path().join("Things/Acme.Ref.xml"), r#"<Entities><Things><Thing name="Acme.Ref" thingTemplate="Acme.External" projectName="Acme.App"/></Things></Entities>"#).unwrap();
        std::fs::write(dir.path().join("requirements.toml"), "").unwrap();
        let gate = super::run(&solution)
            .gates
            .into_iter()
            .find(|g| g.name == "requirements")
            .unwrap();
        assert!(gate.blocks());
        assert_eq!(gate.findings[0].rule, "undeclared");
        solution.gates.advisory.push("requirements".into());
        let gate = super::run(&solution)
            .gates
            .into_iter()
            .find(|g| g.name == "requirements")
            .unwrap();
        assert!(!gate.blocks());
        assert!(!gate.findings.is_empty());
        std::fs::write(dir.path().join("requirements.toml"), "bad = true").unwrap();
        let discovery = workspace::discover(&solution);
        assert!(
            super::as_configured(&solution, super::requirements(&solution, &discovery)).blocks()
        );
    }
    use super::*;
    use crate::core::server::{Method, ScriptCheck, ServerError};
    use std::sync::Mutex;

    /// A solution on disk: one Thing with two script services, one of them with its sidecar.
    fn live_solution() -> (tempfile::TempDir, PathBuf, Solution) {
        let root_guard = tempfile::Builder::new()
            .prefix("twaco-live-")
            .tempdir()
            .unwrap();
        let root = root_guard.path().to_path_buf();
        std::fs::create_dir_all(root.join("Things")).unwrap();
        std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
        let service = |name: &str, code: &str| {
            format!(
                "<ServiceImplementation name=\"{name}\" handlerName=\"Script\"><ConfigurationTables>\
                 <ConfigurationTable name=\"Script\"><Rows><Row><code><![CDATA[{code}]]></code></Row>\
                 </Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation>"
            )
        };
        let xml = format!(
            "<Entities><Things><Thing name=\"P.T\" projectName=\"P\"><ThingShape><ServiceDefinitions>\
             <ServiceDefinition name=\"Good\"/><ServiceDefinition name=\"Bad\"/></ServiceDefinitions>\
             <ServiceImplementations>{}{}</ServiceImplementations></ThingShape></Thing></Things></Entities>",
            service("Good", "result = 1;"),
            service("Bad", "var a = 1;\nvar b = ;")
        );
        std::fs::write(root.join("Things/P.T.xml"), xml).unwrap();
        let bad = root.join("src/P.T/services/Bad");
        std::fs::create_dir_all(&bad).unwrap();
        std::fs::write(bad.join("script.js"), "var a = 1;\nvar b = ;").unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        (root_guard, root, solution)
    }

    /// A path with ": " in it must not be cut at that spot into a path and a reason.
    #[cfg(unix)]
    #[test]
    fn an_unreadable_entity_keeps_the_whole_path_when_its_name_holds_a_colon_and_space() {
        let (_dir, root, solution) = live_solution();
        std::fs::create_dir_all(root.join("Things")).unwrap();
        std::fs::write(
            root.join("Things/P.Cut: odd.xml"),
            "<Entities><Things><Thing name=\"P.T\" projectName=\"P\"><Thi",
        )
        .unwrap();
        let found = workspace::discover(&solution);
        let result = sidecars_in_sync(&solution, &found);
        let finding = result
            .findings
            .iter()
            .find(|finding| finding.rule == "unreadable")
            .unwrap_or_else(|| panic!("{:?}", result.findings));
        assert_eq!(finding.file, "Things/P.Cut: odd.xml");
    }

    #[test]
    fn a_bare_event_data_in_a_v2_subscription_warns_and_can_be_raised() {
        let (_dir, root, solution) = live_solution();
        let xml = "<Entities><Things><Thing name=\"P.S\" projectName=\"P\"><ThingShape><Subscriptions>             <Subscription name=\"On\" version=\"2\"><Events><Event alias=\"Level\"/></Events>             <ServiceImplementation handlerName=\"Script\" name=\"On\"><ConfigurationTables>             <ConfigurationTable name=\"Script\"><Rows><Row><code><![CDATA[use(eventData);]]></code></Row></Rows>             </ConfigurationTable></ConfigurationTables></ServiceImplementation></Subscription>             </Subscriptions></ThingShape></Thing></Things></Entities>";
        std::fs::write(root.join("Things/P.S.xml"), xml).unwrap();
        let gate = script_traps(&solution);
        assert!(
            gate.warnings
                .iter()
                .any(|f| f.rule == "event-data" && f.file.ends_with("Things/P.S.xml")),
            "{:?}",
            gate.warnings
        );
        assert!(!gate.findings.iter().any(|f| f.rule == "event-data"));

        let mut config = std::fs::read_to_string(root.join("twaco.toml")).unwrap();
        config.push_str(
            "
[lint]
extends = [\"checks-v1\"]

[lint.rules.\"traps.event-data\"]
severity = \"error\"
",
        );
        std::fs::write(root.join("twaco.toml"), config).unwrap();
        let raised = Solution::load(&root.join("twaco.toml")).unwrap();
        assert!(script_traps(&raised)
            .findings
            .iter()
            .any(|f| f.rule == "event-data"));
    }

    #[test]
    fn run_keeps_the_public_validation_and_content_gate_results() {
        let (_dir, root, solution) = live_solution();
        // Something for each gate to find, so equal answers mean something.
        std::fs::create_dir_all(root.join("Mashups")).unwrap();
        std::fs::write(
            root.join("Mashups/P.M.xml"),
            "<Entities><Mashups><Mashup name=\"P.M\" projectName=\"P\"><mashupContent><![CDATA[{\"UI\":{\"Type\":\"mashup\",\"Properties\":{\"Id\":\"mashup-root\"},\"Widgets\":[{\"Properties\":{\"Type\":\"label\",\"Id\":\"label-1\"},\"Widgets\":[]}]},\"Data\":{},\"Events\":[],\"DataBindings\":[{\"SourceArea\":\"UI\",\"SourceId\":\"label-1\",\"SourceDetails\":\"\",\"PropertyMaps\":[{\"SourceProperty\":\"Nope\",\"TargetProperty\":\"Text\"}],\"TargetArea\":\"UI\",\"TargetId\":\"label-1\",\"TargetSection\":\"\"}]}]]></mashupContent></Mashup></Mashups></Entities>",
        )
        .unwrap();
        std::fs::write(
            root.join("Things/P.Copy.xml"),
            std::fs::read(root.join("Things/P.T.xml")).unwrap(),
        )
        .unwrap();
        let report = run(&solution);
        let names: Vec<&str> = report.gates.iter().map(|gate| gate.name.as_str()).collect();
        // The comment gates run only when [lint] enables them.
        let default: Vec<&str> = BUILT_IN_GATES
            .iter()
            .copied()
            .filter(|gate| !gate.starts_with("comment "))
            .collect();
        assert_eq!(names, default);

        let project: Vec<(String, String, String)> = report
            .gates
            .iter()
            .find(|gate| gate.name == "project")
            .unwrap()
            .findings
            .iter()
            .map(|finding| {
                (
                    finding.file.clone(),
                    finding.rule.clone(),
                    finding.message.clone(),
                )
            })
            .collect();
        let expected_project: Vec<(String, String, String)> =
            super::super::validate::check(&solution)
                .into_iter()
                .map(|problem| (problem.file, problem.rule.to_string(), problem.message))
                .collect();
        assert!(!project.is_empty(), "the copy is a duplicate and misnamed");
        assert_eq!(project, expected_project);

        let content: Vec<(String, String, String)> = report
            .gates
            .iter()
            .find(|gate| gate.name == super::super::mashup::validate::GATE)
            .unwrap()
            .findings
            .iter()
            .map(|finding| {
                (
                    finding.file.clone(),
                    finding.rule.clone(),
                    finding.message.clone(),
                )
            })
            .collect();
        let expected_content: Vec<(String, String, String)> =
            super::super::mashup::validate::content_problems(&solution)
                .1
                .into_iter()
                .map(|(file, problem)| (file, problem.rule, problem.message))
                .collect();
        assert!(!content.is_empty(), "the label has no property Nope");
        assert_eq!(content, expected_content);
    }

    fn repair_solution() -> (tempfile::TempDir, Solution) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("twaco.toml"), "[[project]]\nname='Acme'\n").unwrap();
        for (collection, xml) in [
            (
                "Things",
                r#"<Entities><Things><Thing name="Acme.My Thing" projectName="Acme" thingTemplate="DataTable"><ThingShape><ServiceDefinitions><ServiceDefinition name="Run"/></ServiceDefinitions><ServiceImplementations><ServiceImplementation name="Run" handlerName="Script"><ConfigurationTables><ConfigurationTable name="Script"><Rows><Row><code><![CDATA[old();]]></code></Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations></ThingShape><ConfigurationTables><ConfigurationTable name="Settings"><Rows><Row><dataShape><![CDATA[Acme.Shape]]></dataShape><accumulatedDataShape><json><![CDATA[{}]]></json></accumulatedDataShape></Row></Rows></ConfigurationTable><ConfigurationTable name="Indexes"><Rows/></ConfigurationTable></ConfigurationTables></Thing></Things></Entities>"#,
            ),
            (
                "DataShapes",
                r#"<Entities><DataShapes><DataShape name="Acme.My Thing" projectName="Acme"><FieldDefinitions><FieldDefinition name="id" baseType="STRING" ordinal="1" description=""/></FieldDefinitions></DataShape></DataShapes></Entities>"#,
            ),
            (
                "Mashups",
                r#"<Entities><Mashups><Mashup name="Acme.My Thing" projectName="Acme"><mashupContent><![CDATA[{"CustomMashupCss":"","UI":{}}]]></mashupContent></Mashup></Mashups></Entities>"#,
            ),
        ] {
            std::fs::create_dir(root.join(collection)).unwrap();
            std::fs::write(root.join(format!("{collection}/Acme.My Thing.xml")), xml).unwrap();
        }
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let found = workspace::discover(&solution);
        assert!(found.unreadable.is_empty(), "{:?}", found.unreadable);
        let lock = super::super::lock::acquire(root, "test", &[]).unwrap();
        let extracted =
            super::super::workflow::extract(&solution, &found.entities, &[], false, &lock);
        assert_eq!(extracted.failed, 0, "{:?}", extracted.log);
        (dir, solution)
    }

    #[test]
    fn all_four_repair_hints_quote_collection_qualified_addresses() {
        let (dir, solution) = repair_solution();
        let root = dir.path();
        let sidecars = root.join("src/Acme.My Thing");
        std::fs::write(sidecars.join("services/Run/script.js"), "changed();").unwrap();
        let fields = sidecars.join("fields.json");
        let text = std::fs::read_to_string(&fields).unwrap();
        std::fs::write(fields, text.replace("STRING", "INTEGER")).unwrap();
        std::fs::write(sidecars.join("mashup/custom.css"), "body { color: red; }\n").unwrap();
        let table = sidecars.join("datatable.json");
        let text = std::fs::read_to_string(&table).unwrap();
        std::fs::write(table, text.replace("Acme.Shape", "Acme.OtherShape")).unwrap();
        let discovery = workspace::discover(&solution);
        assert!(workspace::resolve(&discovery.entities, "Acme.My Thing").is_err());
        let report = sidecars_in_sync(&solution, &discovery);
        for (rule, collection) in [
            ("out-of-sync", "Things"),
            ("fields-out-of-sync", "DataShapes"),
            ("mashup-out-of-sync", "Mashups"),
            ("datatable-out-of-sync", "Things"),
        ] {
            let finding = report
                .findings
                .iter()
                .find(|finding| finding.rule == rule && finding.file.starts_with(collection))
                .unwrap_or_else(|| panic!("{rule}: {:?}", report.findings));
            let expected = format!("run: twaco sync '{collection}/Acme.My Thing'");
            assert!(finding.message.ends_with(&expected), "{}", finding.message);
        }
        for collection in ["Things", "DataShapes", "Mashups"] {
            if collection == "DataShapes" {
                // Sidecars share the bare-name folder; only one colliding service tree can be managed.
                std::fs::remove_dir_all(sidecars.join("services")).unwrap();
            }
            let entity =
                workspace::resolve(&discovery.entities, &format!("{collection}/Acme.My Thing"))
                    .unwrap();
            let synced = super::super::workflow::sync(
                &solution,
                std::slice::from_ref(entity),
                &[],
                Default::default(),
            );
            assert_eq!(synced.failed, 0, "{:?}", synced.log);
            let report = sidecars_in_sync(&solution, &workspace::discover(&solution));
            let rules: &[&str] = match collection {
                "Things" => &["out-of-sync", "datatable-out-of-sync"],
                "DataShapes" => &["fields-out-of-sync"],
                _ => &["mashup-out-of-sync"],
            };
            assert!(
                !report
                    .findings
                    .iter()
                    .any(|finding| finding.file.starts_with(collection)
                        && rules.contains(&finding.rule.as_str())),
                "{:?}",
                report.findings
            );
        }
    }

    #[test]
    fn structural_repair_hints_allow_service_and_field_additions_and_removals() {
        for services in [true, false] {
            for addition in [true, false] {
                let (dir, solution) = repair_solution();
                let root = dir.path();
                let sidecars = root.join("src/Acme.My Thing");
                if services {
                    if addition {
                        let added = sidecars.join("services/Added");
                        std::fs::create_dir(&added).unwrap();
                        std::fs::write(added.join("script.js"), "added();").unwrap();
                        std::fs::write(
                            added.join("definition.xml"),
                            "<ServiceDefinition name=\"Added\"/>",
                        )
                        .unwrap();
                    } else {
                        std::fs::remove_dir_all(sidecars.join("services/Run")).unwrap();
                    }
                } else {
                    std::fs::remove_dir_all(sidecars.join("services")).unwrap();
                    let path = sidecars.join("fields.json");
                    let xml = std::fs::read(root.join("DataShapes/Acme.My Thing.xml")).unwrap();
                    let mut fields = super::super::datashape::extract(&xml).unwrap();
                    if addition {
                        let mut extra = fields[0].clone();
                        extra.name = "extra".into();
                        extra.ordinal = "2".into();
                        fields.push(extra);
                    } else {
                        fields.clear();
                    }
                    std::fs::write(path, super::super::datashape::to_sidecar(&fields)).unwrap();
                }
                let discovery = workspace::discover(&solution);
                let report = sidecars_in_sync(&solution, &discovery);
                let (rule, collection) = if services {
                    ("out-of-sync", "Things")
                } else {
                    ("fields-out-of-sync", "DataShapes")
                };
                let finding = report
                    .findings
                    .iter()
                    .find(|finding| finding.rule == rule && finding.file.starts_with(collection))
                    .unwrap_or_else(|| panic!("{rule}: {:?}", report.findings));
                assert!(
                    finding.message.ends_with(&format!(
                        "run: twaco sync '{collection}/Acme.My Thing' --allow-add-remove"
                    )),
                    "{}",
                    finding.message
                );
                let entity =
                    workspace::resolve(&discovery.entities, &format!("{collection}/Acme.My Thing"))
                        .unwrap();
                let refused = super::super::workflow::sync(
                    &solution,
                    std::slice::from_ref(entity),
                    &[],
                    Default::default(),
                );
                assert_eq!(refused.failed, 1, "{:?}", refused.log);
                let repaired = super::super::workflow::sync(
                    &solution,
                    std::slice::from_ref(entity),
                    &[],
                    super::super::workflow::SyncOptions {
                        allow_structural: true,
                        ..Default::default()
                    },
                );
                assert_eq!(repaired.failed, 0, "{:?}", repaired.log);
                let report = sidecars_in_sync(&solution, &workspace::discover(&solution));
                assert!(
                    !report.findings.iter().any(|finding| finding.rule == rule && finding.file.starts_with(collection)),
                    "{:?}",
                    report.findings
                );
            }
        }
    }

    #[test]
    fn repair_hint_escapes_apostrophes_and_shell_metacharacters() {
        let entity = workspace::EntityFile {
            path: "unused.xml".into(),
            info: super::super::entity::EntityInfo {
                collection: "Things".into(),
                name: "Acme.O'Brien $HOME; `id`".into(),
                project: "Acme".into(),
            },
            found_under: "Acme".into(),
        };
        assert_eq!(
            sync_repair(&entity, false),
            "twaco sync 'Things/Acme.O'\"'\"'Brien $HOME; `id`'"
        );
    }

    #[test]
    fn stale_accumulated_shape_is_a_sidecar_finding_and_a_settled_one_is_not() {
        let (_dir, root, solution) = live_solution();
        std::fs::create_dir_all(root.join("DataShapes")).unwrap();
        let shape = "<Entities><DataShapes><DataShape name=\"P.D\" projectName=\"P\"><FieldDefinitions><FieldDefinition name=\"id\" baseType=\"STRING\" ordinal=\"1\" description=\"\" aspect.isPrimaryKey=\"true\"/><FieldDefinition name=\"count\" baseType=\"INTEGER\" ordinal=\"2\" description=\"\" aspect.isPrimaryKey=\"false\"/></FieldDefinitions></DataShape></DataShapes></Entities>";
        std::fs::write(root.join("DataShapes/P.D.xml"), shape).unwrap();
        let old = r#"{"fieldDefinitions":{"id":{"name":"id","aspects":{"isPrimaryKey":true},"description":"","baseType":"STRING","ordinal":0}}}"#;
        let table = |accumulated: &str| {
            format!("<Entities><Things><Thing name=\"P.Rows\" projectName=\"P\" thingTemplate=\"DataTable\"><ConfigurationTables><ConfigurationTable name=\"Settings\"><Rows><Row><dataShape><![CDATA[P.D]]></dataShape><accumulatedDataShape><json><![CDATA[{accumulated}]]></json></accumulatedDataShape></Row></Rows></ConfigurationTable></ConfigurationTables></Thing></Things></Entities>")
        };
        let path = root.join("Things/P.Rows.xml");
        std::fs::write(&path, table(old)).unwrap();
        let discovery = workspace::discover(&solution);
        let stale = sidecars_in_sync(&solution, &discovery);
        assert!(stale
            .findings
            .iter()
            .any(|finding| finding.rule == "accumulated-shape-stale"));

        let fields = super::super::datashape::extract(shape.as_bytes()).unwrap();
        std::fs::write(
            &path,
            table(&super::super::accumulated::accumulated_json(&fields)),
        )
        .unwrap();
        let discovery = workspace::discover(&solution);
        let settled = sidecars_in_sync(&solution, &discovery);
        assert!(
            !settled
                .findings
                .iter()
                .any(|finding| finding.rule == "accumulated-shape-stale"),
            "{:?}",
            settled.findings
        );
    }

    #[test]
    fn a_script_gate_fails_on_a_script_it_cannot_read_and_finds_one_named_like_a_build_folder() {
        let (_dir, root, solution) = live_solution();
        // A service may be called `build`; the repository walk would skip such a folder.
        let build = root.join("src/P.T/services/build");
        std::fs::create_dir_all(&build).unwrap();
        std::fs::write(build.join("script.js"), "var  x = 1;\n").unwrap();
        let bad = root.join("src/P.T/services/Bad/script.js");
        std::fs::write(&bad, [0xff, 0xfe, b'x']).unwrap();
        let formatting = formatting(&solution);
        assert!(
            formatting
                .findings
                .iter()
                .any(|f| f.rule == "unreadable" && f.file.ends_with("Bad/script.js")),
            "{:?}",
            formatting.findings
        );
        assert!(
            formatting
                .findings
                .iter()
                .any(|f| f.rule == "unformatted" && f.file.ends_with("build/script.js")),
            "{:?}",
            formatting.findings
        );
        assert!(script_traps(&solution).blocks());
    }

    #[test]
    fn no_lint_table_resolves_exactly_as_checks_v1() {
        let (_dir, root, without) = live_solution();
        std::fs::write(
            root.join("twaco.toml"),
            "[lint]
extends = [\"checks-v1\"]

[[project]]
name = \"P\"
",
        )
        .unwrap();
        let with = Solution::load(&root.join("twaco.toml")).unwrap();
        for rule in crate::core::rules::RULES {
            assert_eq!(
                without.effective_lint().severity(rule.id, None, ""),
                with.effective_lint().severity(rule.id, None, ""),
                "{}",
                rule.id
            );
        }
    }

    #[test]
    fn comment_gates_run_only_when_lint_enables_them() {
        let (_dir, root, solution) = live_solution();
        std::fs::write(
            root.join("src/P.T/services/Bad/script.js"),
            "// one
// two
// three
// It was written by a script if needed.
result = 1;",
        )
        .unwrap();
        let names = |solution: &Solution| -> Vec<String> {
            run(solution)
                .gates
                .into_iter()
                .map(|gate| gate.name)
                .collect()
        };
        assert!(!names(&solution)
            .iter()
            .any(|name| name.starts_with("comment")));

        std::fs::write(
            root.join("twaco.toml"),
            "[lint]
extends = [\"house-v1\"]

[[project]]
name = \"P\"
",
        )
        .unwrap();
        let house = Solution::load(&root.join("twaco.toml")).unwrap();
        let report = run(&house);
        let gate = |name: &str| report.gates.iter().find(|gate| gate.name == name).unwrap();
        let budget = gate("comment budget");
        assert_eq!(
            budget
                .findings
                .iter()
                .map(|f| f.rule.as_str())
                .collect::<Vec<_>>(),
            ["line-run"]
        );
        let prose = gate("comment prose");
        assert!(prose.findings.is_empty(), "{:?}", prose.findings);
        let mut warned: Vec<&str> = prose.warnings.iter().map(|f| f.rule.as_str()).collect();
        warned.sort();
        assert_eq!(warned, ["condition", "passive"]);
        let order: Vec<String> = names(&house);
        let at = |name: &str| order.iter().position(|gate| gate == name).unwrap();
        assert!(
            at("code order") < at("comment budget") && at("comment budget") < at("comment prose")
        );

        std::fs::write(
            root.join("twaco.toml"),
            "[lint]
extends = [\"house-v1\"]
[[lint.override]]
entity = \"Things/P.T\"
[lint.override.rules.\"comments.budget.line-run\"]
severity = \"off\"

[[project]]
name = \"P\"
",
        )
        .unwrap();
        let exempt = Solution::load(&root.join("twaco.toml")).unwrap();
        let report = run(&exempt);
        let budget = report
            .gates
            .iter()
            .find(|gate| gate.name == "comment budget")
            .unwrap();
        assert!(budget.findings.is_empty(), "{:?}", budget.findings);
    }

    #[test]
    fn the_header_gate_holds_a_script_to_its_definition_under_house_v1() {
        let (_dir, root, without) = live_solution();
        let folder = root.join("src/P.T/services/Bad");
        std::fs::write(
            folder.join("definition.xml"),
            "<ServiceDefinition name=\"Bad\"><ResultType baseType=\"NOTHING\" name=\"result\" ordinal=\"0\"></ResultType><ParameterDefinitions><FieldDefinition baseType=\"STRING\" name=\"who\" ordinal=\"1\"></FieldDefinition></ParameterDefinitions></ServiceDefinition>",
        )
        .unwrap();
        std::fs::write(folder.join("script.js"), "result = who;").unwrap();
        assert!(!run(&without)
            .gates
            .iter()
            .any(|gate| gate.name == "comment header"));

        std::fs::write(
            root.join("twaco.toml"),
            "[lint]
extends = [\"house-v1\"]

[[project]]
name = \"P\"
",
        )
        .unwrap();
        let house = Solution::load(&root.join("twaco.toml")).unwrap();
        let report = run(&house);
        let names: Vec<&str> = report.gates.iter().map(|gate| gate.name.as_str()).collect();
        let at = |name: &str| names.iter().position(|gate| *gate == name).unwrap();
        assert!(at("comment prose") < at("comment header"), "{names:?}");
        let header = &report.gates[at("comment header")];
        assert_eq!(header.findings.len(), 1, "{:?}", header.findings);
        assert!(header.findings[0].message.contains("fix-headers"));

        std::fs::write(
            folder.join("script.js"),
            "/**
 * @function Bad
 * @param {string} who -
 * @returns {void}
 */
result = who;",
        )
        .unwrap();
        let report = run(&house);
        let header = report
            .gates
            .iter()
            .find(|gate| gate.name == "comment header")
            .unwrap();
        assert!(header.findings.is_empty(), "{:?}", header.findings);
    }

    #[test]
    fn the_header_gate_uses_an_inherited_override_definition() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("twaco.toml"),
            "[lint]\nextends = [\"house-v1\"]\n\n[[project]]\nname = \"P\"\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("ThingTemplates")).unwrap();
        std::fs::create_dir_all(root.join("Things")).unwrap();
        std::fs::write(
            root.join("ThingTemplates/Base.xml"),
            r#"<Entities><ThingTemplates><ThingTemplate name="Base" projectName="P"><ThingShape><ServiceDefinitions><ServiceDefinition name="Run"><ParameterDefinitions><FieldDefinition name="who" baseType="STRING"/></ParameterDefinitions><ResultType baseType="NOTHING"/></ServiceDefinition></ServiceDefinitions></ThingShape></ThingTemplate></ThingTemplates></Entities>"#,
        )
        .unwrap();
        std::fs::write(
            root.join("Things/Child.xml"),
            r#"<Entities><Things><Thing name="Child" projectName="P" thingTemplate="Base"><ThingShape><ServiceDefinitions/><ServiceImplementations><ServiceImplementation name="Run" handlerName="Script"><ConfigurationTables><ConfigurationTable name="Script"><Rows><Row><code><![CDATA[logger.info(who);]]></code></Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations></ThingShape></Thing></Things></Entities>"#,
        )
        .unwrap();
        let service = root.join("src/Child/services/Run");
        std::fs::create_dir_all(&service).unwrap();
        std::fs::write(service.join("script.js"), "logger.info(who);\n").unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();

        let header = run(&solution)
            .gates
            .into_iter()
            .find(|gate| gate.name == "comment header")
            .unwrap();
        assert!(
            header.findings.iter().any(
                |finding| finding.rule == "contract" && finding.message.contains("fix-headers")
            ),
            "{:?}",
            header.findings
        );
    }

    #[test]
    fn a_comment_budget_hook_loads_until_house_v1_runs_the_gate_itself() {
        let (_dir, root, _) = live_solution();
        let hook = "[[check]]
name = \"comment budget\"
command = [\"x\"]

[[project]]
name = \"P\"
";
        std::fs::write(root.join("twaco.toml"), hook).unwrap();
        Solution::load(&root.join("twaco.toml")).unwrap();
        std::fs::write(
            root.join("twaco.toml"),
            format!(
                "[lint]
extends = [\"checks-v1\"]

{hook}"
            ),
        )
        .unwrap();
        Solution::load(&root.join("twaco.toml")).unwrap();
        std::fs::write(
            root.join("twaco.toml"),
            format!(
                "[lint]
extends = [\"house-v1\"]

{hook}"
            ),
        )
        .unwrap();
        let error = Solution::load(&root.join("twaco.toml"))
            .unwrap_err()
            .to_string();
        assert!(error.contains("comment budget"), "{error}");
    }

    #[test]
    fn a_lint_override_applies_only_to_the_entity_it_names() {
        let (_dir, root, _) = live_solution();
        let unparsed = |entity: &str, service: &str| {
            std::fs::write(
                root.join("twaco.toml"),
                format!(
                    "[lint]
[[lint.override]]
entity = \"{entity}\"
service = \"{service}\"
[lint.override.rules.\"format.will-not-parse\"]
severity = \"off\"

[[project]]
name = \"P\"
"
                ),
            )
            .unwrap();
            let solution = Solution::load(&root.join("twaco.toml")).unwrap();
            run(&solution)
                .gates
                .into_iter()
                .find(|gate| gate.name == "formatting")
                .unwrap()
                .findings
                .len()
        };
        assert_eq!(unparsed("Things/P.*", "Bad"), 0);
        assert_eq!(unparsed("Things/P.T", "B*"), 0);
        assert_eq!(unparsed("Things/P.T", "Good"), 1, "another service");
        assert_eq!(unparsed("Things/Other", "Bad"), 1, "another entity");
        assert_eq!(
            unparsed("ThingTemplates/P.T", "Bad"),
            1,
            "another collection"
        );
    }

    #[test]
    fn lint_warning_and_off_change_only_the_configured_rule() {
        let (_dir, root, _) = live_solution();
        std::fs::write(
            root.join("twaco.toml"),
            "[lint.rules.\"format.will-not-parse\"]\nseverity = \"warn\"\n\n[[project]]\nname = \"P\"\n",
        )
        .unwrap();
        let warned = Solution::load(&root.join("twaco.toml")).unwrap();
        let report = run(&warned);
        let formatting = report
            .gates
            .iter()
            .find(|gate| gate.name == "formatting")
            .unwrap();
        assert!(formatting.findings.is_empty());
        assert_eq!(formatting.warnings.len(), 1);
        assert!(!formatting.blocks());

        std::fs::write(
            root.join("twaco.toml"),
            "[lint.rules.\"format.will-not-parse\"]\nseverity = \"off\"\n\n[[project]]\nname = \"P\"\n",
        )
        .unwrap();
        let off = Solution::load(&root.join("twaco.toml")).unwrap();
        let report = run(&off);
        let formatting = report
            .gates
            .iter()
            .find(|gate| gate.name == "formatting")
            .unwrap();
        assert!(formatting.findings.is_empty());
        assert!(formatting.warnings.is_empty());
    }

    #[test]
    fn script_lint_directives_suppress_raw_findings_before_severity() {
        let (_dir, root, solution) = live_solution();
        std::fs::write(
            root.join("src/P.T/services/Bad/script.js"),
            "// twaco-lint-disable-next-line traps.for-in: platform compatibility\nfor (var key in rows) { for (var row of rows) {} }\n",
        )
        .unwrap();
        let traps = script_traps(&solution);
        assert!(traps
            .findings
            .iter()
            .all(|finding| finding.rule != "for-in"));
        assert!(traps
            .warnings
            .iter()
            .all(|finding| finding.rule != "for-in"));
        assert_eq!(
            traps
                .findings
                .iter()
                .map(|finding| finding.rule.as_str())
                .collect::<Vec<_>>(),
            ["for-of"]
        );
    }

    #[test]
    fn a_directive_finding_reads_in_line_order_with_the_rule_findings() {
        let (_dir, root, solution) = live_solution();
        std::fs::write(
            root.join("src/P.T/services/Bad/script.js"),
            "// twaco-lint-disable-next-line traps.nan-risk: nothing to hide\nresult = 1;\nfor (var key in map) {}\n",
        )
        .unwrap();
        let traps = script_traps(&solution);
        let lines: Vec<(usize, &str)> = traps
            .findings
            .iter()
            .map(|finding| (finding.line, finding.rule.as_str()))
            .collect();
        assert_eq!(lines, [(1, "suppression"), (3, "for-in")]);
    }

    #[test]
    fn a_script_without_directives_keeps_its_existing_traps() {
        let (_dir, root, solution) = live_solution();
        std::fs::write(
            root.join("src/P.T/services/Bad/script.js"),
            "for (var key in map) {}\n",
        )
        .unwrap();
        assert_eq!(
            script_traps(&solution)
                .findings
                .iter()
                .map(|finding| finding.rule.as_str())
                .collect::<Vec<_>>(),
            ["for-in"]
        );
    }

    #[test]
    fn script_lint_directives_report_malformed_and_unused_by_their_owners() {
        let (_dir, root, solution) = live_solution();
        for source in [
            "// twaco-lint-disable missing: reason\nresult = 1;\n",
            "// twaco-lint-disable all: reason\nresult = 1;\n",
            "// twaco-lint-disable format.unformatted: reason\nresult = 1;\n",
            "// twaco-lint-disable traps.for-in\nresult = 1;\n",
            "// twaco-lint-enable traps.for-in\nresult = 1;\n",
            "// twaco-lint-unknown traps.for-in: reason\nresult = 1;\n",
            "// twaco-lint-disable : reason\nresult = 1;\n",
            "// twaco-lint-disable traps.suppression: reason\nresult = 1;\n",
        ] {
            std::fs::write(root.join("src/P.T/services/Bad/script.js"), source).unwrap();
            let traps = script_traps(&solution);
            assert_eq!(traps.findings.len(), 1, "{source}: {:?}", traps.findings);
            assert_eq!(traps.findings[0].rule, "suppression", "{source}");
            assert_eq!(traps.findings[0].line, 1, "{source}");
        }

        std::fs::write(
            root.join("src/P.T/services/Bad/script.js"),
            "// twaco-lint-disable-next-line traps.for-in: no longer needed\nresult = 1;\n",
        )
        .unwrap();
        let traps = script_traps(&solution);
        assert_eq!(traps.findings.len(), 1);
        assert_eq!(traps.findings[0].rule, "suppression");

        std::fs::write(
            root.join("src/P.T/services/Bad/script.js"),
            "// twaco-lint-disable order.main-code-below-a-helper: no longer needed\nfunction helper() {}\n// twaco-lint-enable order.main-code-below-a-helper\n",
        )
        .unwrap();
        let order = code_order(&solution);
        assert_eq!(order.findings.len(), 1, "{:?}", order.findings);
        assert_eq!(order.findings[0].rule, "suppression");
        assert_eq!(order.findings[0].line, 1);
    }

    #[test]
    fn a_suppression_counts_when_its_rule_is_off_and_can_be_warned_itself() {
        let (_dir, root, _) = live_solution();
        std::fs::write(
            root.join("twaco.toml"),
            "[lint.rules.\"traps.for-in\"]\nseverity = \"off\"\n\n[[project]]\nname = \"P\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("src/P.T/services/Bad/script.js"),
            "// twaco-lint-disable-next-line traps.for-in: platform compatibility\nfor (var key in map) {}\n",
        )
        .unwrap();
        let configured = Solution::load(&root.join("twaco.toml")).unwrap();
        let traps = script_traps(&configured);
        assert!(traps.findings.is_empty(), "{:?}", traps.findings);
        assert!(traps.warnings.is_empty(), "{:?}", traps.warnings);

        std::fs::write(
            root.join("twaco.toml"),
            "[lint.rules.\"traps.suppression\"]\nseverity = \"warn\"\n\n[[project]]\nname = \"P\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("src/P.T/services/Bad/script.js"),
            "// twaco-lint-disable unknown: reason\nresult = 1;\n",
        )
        .unwrap();
        let configured = Solution::load(&root.join("twaco.toml")).unwrap();
        let traps = script_traps(&configured);
        assert!(traps.findings.is_empty());
        assert_eq!(traps.warnings.len(), 1);
        assert_eq!(traps.warnings[0].rule, "suppression");
    }

    #[test]
    fn formatting_uses_the_configured_indent_width() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("src/P.T/services/Run/script.js");
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(&script, "if (true) {\n  result = 1;\n}").unwrap();
        std::fs::write(
            dir.path().join("twaco.toml"),
            "[format.script]\nindent_width = 2\n\n[[project]]\nname = \"P\"\n",
        )
        .unwrap();
        let configured = Solution::load(&dir.path().join("twaco.toml")).unwrap();
        let matching = formatting(&configured);
        assert!(matching.findings.is_empty());
        assert!(matching.prose.is_empty());

        std::fs::write(dir.path().join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
        let default = Solution::load(&dir.path().join("twaco.toml")).unwrap();
        let mismatched = formatting(&default);
        assert!(mismatched.findings.iter().any(
            |finding| finding.rule == "unformatted" && finding.file.ends_with("Run/script.js")
        ));
        assert!(mismatched.prose.iter().any(|message| message.contains(
            "1 of 1 indented scripts use 2 spaces but [format.script] indent_width = 4"
        )));
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_folder_of_scripts_is_not_walked_twice() {
        let (_dir, root, solution) = live_solution();
        std::os::unix::fs::symlink(root.join("src/P.T"), root.join("src/Again")).unwrap();
        let scripts = workspace::script_files(&solution);
        assert_eq!(scripts.files.len(), 1, "{:?}", scripts.files);
        assert!(scripts.unreadable.is_empty(), "{:?}", scripts.unreadable);
    }

    /// A declared check is third-party code run from the repository, so what it can read from the
    /// environment is a boundary: credentials reach it only if it says it needs them.
    #[test]
    fn a_secret_spelled_with_json_escapes_is_hidden_once_decoded() {
        let (_dir, root, solution) = live_solution();
        std::env::set_var("TWACO_ESCAPE_PROBE_PASSWORD", "probe-escape-91c2");
        // `e` is `e`: the raw line does not hold the secret, the decoded message does.
        std::fs::write(
            root.join("finding.json"),
            "{\"message\":\"leaked probe-\\u0065scape-91c2\",\"rule\":\"probe-\\u0065scape-91c2\"}\n",
        )
        .unwrap();
        let printer: Vec<String> = if cfg!(windows) {
            vec![
                "cmd".into(),
                "/C".into(),
                "type".into(),
                "finding.json".into(),
            ]
        } else {
            vec!["cat".into(), "finding.json".into()]
        };
        let result = run_hook(
            &solution,
            &super::super::config::Check {
                name: "escapes".to_string(),
                command: printer,
                gate: false,
                needs_credentials: true,
                timeout_seconds: 30,
            },
        );
        std::env::remove_var("TWACO_ESCAPE_PROBE_PASSWORD");
        assert_eq!(result.findings.len(), 1, "{result:?}");
        let finding = &result.findings[0];
        assert_eq!(finding.message, "leaked <redacted>");
        assert_eq!(finding.rule, "<redacted>");
    }

    #[test]
    fn a_short_credential_inside_a_finding_does_not_turn_it_into_prose() {
        let (_dir, root, solution) = live_solution();
        // "427" is shorter than `SHORT_SECRET`, and it equals the finding's line number. An
        // unusual number keeps it from matching text in other tests that run at the same time.
        std::env::set_var("TWACO_SHORT_FINDING_PASSWORD", "427");
        std::fs::write(
            root.join("finding.json"),
            "{\"message\":\"bad\",\"line\":427}\nnote 427 of 427\n",
        )
        .unwrap();
        let printer: Vec<String> = if cfg!(windows) {
            vec![
                "cmd".into(),
                "/C".into(),
                "type".into(),
                "finding.json".into(),
            ]
        } else {
            vec!["cat".into(), "finding.json".into()]
        };
        let result = run_hook(
            &solution,
            &super::super::config::Check {
                name: "short".to_string(),
                command: printer,
                gate: true,
                needs_credentials: true,
                timeout_seconds: 30,
            },
        );
        std::env::remove_var("TWACO_SHORT_FINDING_PASSWORD");
        assert_eq!(result.findings.len(), 1, "{result:?}");
        assert_eq!(result.findings[0].message, "bad");
        assert_eq!(result.findings[0].line, 427);
        assert_eq!(result.prose, vec!["note <redacted> of <redacted>"]);
    }

    #[test]
    fn a_hook_logs_its_program_and_exit_but_never_its_environment() {
        let (_dir, _, solution) = live_solution();
        std::env::set_var("TWACO_LOG_PROBE_PASSWORD", "probe-log-5d1e");
        let printer: Vec<String> = if cfg!(windows) {
            vec!["cmd".into(), "/C".into(), "echo".into(), "hi".into()]
        } else {
            vec!["echo".into(), "hi".into()]
        };
        let (_, logs) = crate::core::diagnostics::captured(|| {
            run_hook(
                &solution,
                &super::super::config::Check {
                    name: "log-probe".to_string(),
                    command: printer,
                    gate: false,
                    needs_credentials: true,
                    timeout_seconds: 30,
                },
            )
        });
        std::env::remove_var("TWACO_LOG_PROBE_PASSWORD");
        let mine = |message: &str| {
            logs.lines()
                .any(|line| line.contains(message) && line.contains("hook=log-probe"))
        };
        assert!(mine("hook started"), "{logs}");
        assert!(mine("hook finished"), "{logs}");
        assert!(logs.contains("exit=0"), "{logs}");
        assert!(!logs.contains("probe-log-5d1e"), "{logs}");
    }

    #[cfg(unix)]
    #[test]
    fn a_hook_that_leaves_a_background_process_holding_its_output_is_broken() {
        let (_dir, _, solution) = live_solution();
        let result = run_hook(
            &solution,
            &super::super::config::Check {
                name: "leaver".to_string(),
                command: vec!["sh".into(), "-c".into(), "sleep 30 &".into()],
                gate: false,
                needs_credentials: false,
                timeout_seconds: 30,
            },
        );
        let broken = result.broken.expect("the hook is broken");
        assert!(broken.contains("background process"), "{broken}");
    }

    #[test]
    fn a_hook_log_never_holds_an_argument_value() {
        let (_dir, _, solution) = live_solution();
        let printer: Vec<String> = if cfg!(windows) {
            vec![
                "cmd".into(),
                "/C".into(),
                "echo".into(),
                "Bearer arg-secret-8c2f".into(),
            ]
        } else {
            vec!["echo".into(), "Bearer arg-secret-8c2f".into()]
        };
        let (_, logs) = crate::core::diagnostics::captured(|| {
            run_hook(
                &solution,
                &super::super::config::Check {
                    name: "arg-probe".to_string(),
                    command: printer,
                    gate: false,
                    needs_credentials: false,
                    timeout_seconds: 30,
                },
            )
        });
        assert!(
            logs.lines()
                .any(|l| l.contains("hook started") && l.contains("hook=arg-probe")),
            "{logs}"
        );
        assert!(!logs.contains("arg-secret-8c2f"), "{logs}");
    }

    #[test]
    fn a_hook_sees_no_credentials_unless_it_says_it_needs_them() {
        let (_dir, _, solution) = live_solution();
        std::env::set_var("TWACO_HOOK_PROBE_SECRET", "probe-value-7f3a");
        std::env::set_var("TWX_HOOK_PROBE_SECRET", "probe-value-7f3a");
        let printer: Vec<String> = if cfg!(windows) {
            vec!["cmd".into(), "/C".into(), "set".into()]
        } else {
            vec!["env".into()]
        };
        let run = |needs_credentials: bool| {
            run_hook(
                &solution,
                &super::super::config::Check {
                    name: "environment".to_string(),
                    command: printer.clone(),
                    gate: false,
                    needs_credentials,
                    timeout_seconds: 30,
                },
            )
        };
        let without = run(false);
        let with = run(true);
        std::env::remove_var("TWACO_HOOK_PROBE_SECRET");
        std::env::remove_var("TWX_HOOK_PROBE_SECRET");

        assert!(without.broken.is_none(), "{:?}", without.broken);
        assert!(
            !without.prose.is_empty(),
            "the hook printed its environment"
        );
        assert!(
            without
                .prose
                .iter()
                .all(|line| !line.contains("probe-value-7f3a")),
            "a hook that did not ask for credentials saw one: {:?}",
            without.prose
        );
        // It got them (the variables are set), and twaco does not print what it printed of them.
        assert!(
            with.prose
                .iter()
                .any(|line| line.contains("TWACO_HOOK_PROBE_SECRET=<redacted>"))
                && with
                    .prose
                    .iter()
                    .any(|line| line.contains("TWX_HOOK_PROBE_SECRET=<redacted>")),
            "a hook that declared needs_credentials gets them: {:?}",
            with.prose
        );
        assert!(
            with.prose
                .iter()
                .all(|line| !line.contains("probe-value-7f3a")),
            "what a hook prints of its credentials is not printed: {:?}",
            with.prose
        );
    }

    #[test]
    fn a_password_inside_a_server_url_is_hidden_from_what_a_hook_prints() {
        let (_dir, _, solution) = live_solution();
        std::env::set_var(
            "TWACO_URL_PROBE",
            "https://probe-user:probe-url-4b9e@host.invalid/Thingworx",
        );
        std::env::set_var(
            "TWX_URL_PROBE",
            "https://probe-user:probe%40url-6c1d@host.invalid/Thingworx",
        );
        // A short password, a username that is itself the secret, and what a hook that decodes
        // the URL prints.
        std::env::set_var(
            "TWACO_SHORT_URL_PROBE",
            "https://probe-token-2e7a:abc@host.invalid/",
        );
        std::fs::write(
            solution.root.join("decoded.txt"),
            "decoded probe@url-6c1d
",
        )
        .unwrap();
        let printer: Vec<String> = if cfg!(windows) {
            vec!["cmd".into(), "/C".into(), "set & type decoded.txt".into()]
        } else {
            vec!["sh".into(), "-c".into(), "env; cat decoded.txt".into()]
        };
        let result = run_hook(
            &solution,
            &super::super::config::Check {
                name: "environment".to_string(),
                command: printer,
                gate: false,
                needs_credentials: true,
                timeout_seconds: 30,
            },
        );
        std::env::remove_var("TWACO_URL_PROBE");
        std::env::remove_var("TWX_URL_PROBE");
        std::env::remove_var("TWACO_SHORT_URL_PROBE");

        assert!(
            result
                .prose
                .iter()
                .any(|line| line.contains("TWACO_URL_PROBE=https://<redacted>@host")),
            "{:?}",
            result.prose
        );
        assert!(
            result
                .prose
                .iter()
                .all(|line| !line.contains("probe-url-4b9e")
                    && !line.contains("probe%40url-6c1d")
                    && !line.contains("probe@url-6c1d")
                    && !line.contains("probe-token-2e7a")
                    && !line.contains(":abc@")),
            "{:?}",
            result.prose
        );
        assert!(
            result.prose.iter().any(|line| line == "decoded <redacted>"),
            "{:?}",
            result.prose
        );
    }

    /// Answers as the server was observed to: the fields right, the message's line one too high.
    struct Parser {
        unreachable: bool,
        seen: Mutex<Vec<String>>,
    }

    impl ScriptChecker for Parser {
        fn check_script(&self, script: &str) -> Result<ScriptCheck, ServerError> {
            self.seen.lock().unwrap().push(script.to_string());
            if self.unreachable {
                return Err(ServerError::Transport {
                    method: Method::Post,
                    url: "http://server/Thingworx".to_string(),
                    why: "connection refused".to_string(),
                });
            }
            Ok(if script.contains("= ;") {
                ScriptCheck {
                    status: false,
                    line_number: 2,
                    column_number: 9,
                    message: "syntax error at line 3 column 9 source: [var b = ;]".to_string(),
                }
            } else {
                ScriptCheck {
                    status: true,
                    line_number: 0,
                    column_number: 0,
                    message: String::new(),
                }
            })
        }
    }

    #[test]
    fn a_rejected_script_is_a_finding_on_its_sidecar_line() {
        let (_dir, _, solution) = live_solution();
        let parser = Parser {
            unreachable: false,
            seen: Mutex::new(Vec::new()),
        };
        let result = live_parse(&solution, Ok(&parser));
        assert_eq!(result.examined, 2);
        assert!(result.broken.is_none());
        assert_eq!(result.findings.len(), 1);
        let finding = &result.findings[0];
        assert_eq!(finding.file, "src/P.T/services/Bad/script.js");
        assert_eq!(finding.line, 2);
        assert_eq!(
            finding.message,
            "column 9: syntax error source: [var b = ;]"
        );
        assert!(result.blocks());
    }

    #[test]
    fn live_parse_reports_one_step_per_script() {
        use crate::core::progress::{Event, Recorder};
        let (_dir, _, solution) = live_solution();
        let parser = Parser {
            unreachable: false,
            seen: Mutex::new(Vec::new()),
        };
        let recorder = Recorder::default();
        let result = live_parse_with_progress(&solution, Ok(&parser), &recorder);
        assert_eq!(
            recorder.phases(),
            [("checking scripts".to_string(), Some(2))]
        );
        assert_eq!(recorder.advanced(), 2);
        assert_eq!(recorder.events().last(), Some(&Event::Finish));
        // The messages name entities and services, never script text.
        assert!(recorder
            .events()
            .iter()
            .any(|event| matches!(event, Event::Message(text) if text.ends_with(".Bad"))));
        assert!(!recorder
            .events()
            .iter()
            .any(|event| matches!(event, Event::Message(text) if text.contains("var b"))));
        assert_eq!(result.examined, 2);
    }

    #[test]
    fn an_unreachable_server_breaks_the_gate_rather_than_passing_it() {
        let (_dir, _, solution) = live_solution();
        let parser = Parser {
            unreachable: true,
            seen: Mutex::new(Vec::new()),
        };
        let result = live_parse(&solution, Ok(&parser));
        assert!(result.broken.is_some());
        assert!(result.findings.is_empty());
        assert!(result.blocks(), "fail closed");
    }

    #[test]
    fn no_profile_breaks_the_gate_too() {
        let (_dir, _, solution) = live_solution();
        let result = live_parse(
            &solution,
            Err("profile \"default\" was not found".to_string()),
        );
        assert!(result.blocks());
        assert!(result.broken.unwrap().contains("not found"));
    }

    #[test]
    fn the_misleading_position_in_the_parser_message_is_dropped() {
        assert_eq!(
            without_embedded_position(
                "missing ) after condition at line 4 column 7 source: [if (a {]"
            ),
            "missing ) after condition source: [if (a {]"
        );
        assert_eq!(
            without_embedded_position("TypeError: x at line 3 column 6"),
            "TypeError: x"
        );
        assert_eq!(
            without_embedded_position("no position here"),
            "no position here"
        );
    }

    #[test]
    fn a_json_line_becomes_a_finding() {
        let line = r#"{"file":"a.js","line":7,"rule":"length","message":"too long"}"#;
        let finding = parse_finding("comments", line).unwrap();
        assert_eq!(finding.gate, "comments");
        assert_eq!(finding.file, "a.js");
        assert_eq!(finding.line, 7);
        assert_eq!(finding.rule, "length");
        assert_eq!(finding.message, "too long");
    }

    #[test]
    fn a_finding_may_name_its_own_gate() {
        let line = r#"{"gate":"other","message":"m"}"#;
        assert_eq!(parse_finding("comments", line).unwrap().gate, "other");
    }

    #[test]
    fn ordinary_output_is_not_a_finding() {
        assert!(parse_finding("g", "123 scripts, 0 failing").is_none());
        assert!(parse_finding("g", "").is_none());
        // JSON, but saying nothing.
        assert!(parse_finding("g", r#"{"count": 3}"#).is_none());
    }

    #[test]
    fn a_finding_renders_with_and_without_a_line() {
        let with = Finding {
            gate: "g".into(),
            file: "f.js".into(),
            line: 4,
            rule: "r".into(),
            message: "m".into(),
        };
        assert_eq!(with.to_string(), "f.js:4 [g/r] m");
        let without = Finding { line: 0, ..with };
        assert_eq!(without.to_string(), "f.js [g/r] m");
    }

    #[test]
    fn a_gate_with_findings_has_not_passed() {
        let mut gate = GateResult::passed("g", 3);
        assert!(gate.ok());
        gate.findings.push(Finding {
            gate: "g".into(),
            file: "f".into(),
            line: 0,
            rule: "r".into(),
            message: "m".into(),
        });
        assert!(!gate.ok());
    }

    #[test]
    fn a_broken_gate_has_not_passed_either() {
        let mut gate = GateResult::passed("g", 0);
        gate.broken = Some("could not run".to_string());
        assert!(
            !gate.ok(),
            "a gate that could not run is not a gate that passed"
        );
    }

    #[test]
    fn the_mashup_content_gate_reports_a_binding_to_a_property_the_widget_lacks() {
        let (_dir, root, solution) = live_solution();
        std::fs::create_dir_all(root.join("Mashups")).unwrap();
        let mashup = |target: &str| {
            let content = serde_json::json!({
                "UI": {"Properties": {"Id": "mashup-root", "Type": "mashup", "ResponsiveLayout": true, "id_index": 4},
                    "Widgets": [{"Properties": {"Id": "flexcontainer-2", "Type": "flexcontainer", "DisplayName": "center"},
                        "Widgets": [{"Properties": {"Id": "ptcsgrid-3", "Type": "ptcsgrid", "DisplayName": "g"}, "Widgets": []}]}]},
                "Data": {"Things_P.T": {"DataName": "Things_P.T", "EntityName": "P.T", "EntityType": "Things",
                    "Id": "d1", "Services": [{"Name": "Good", "Target": "Good"}]}},
                "DataBindings": [{"Id": "b1", "PropertyMaps": [{"SourceProperty": "", "TargetProperty": target}],
                    "SourceArea": "Data", "SourceSection": "Things_P.T", "SourceId": "Good",
                    "TargetArea": "UI", "TargetSection": "", "TargetId": "ptcsgrid-3"}],
                "Events": [],
                "mashupType": "mashup"
            });
            format!("<Entities><Mashups><Mashup name=\"P.M\" projectName=\"P\"><mashupContent><![CDATA[{content}]]></mashupContent></Mashup></Mashups></Entities>")
        };
        std::fs::write(root.join("Mashups/P.M.xml"), mashup("Data")).unwrap();
        let discovery = workspace::discover(&solution);
        let clean = mashup_content(&solution, &discovery);
        assert!(clean.findings.is_empty(), "{:?}", clean.findings);
        assert_eq!(clean.examined, 1);

        std::fs::write(root.join("Mashups/P.M.xml"), mashup("Dta")).unwrap();
        let discovery = workspace::discover(&solution);
        let found = mashup_content(&solution, &discovery);
        assert_eq!(found.findings.len(), 1);
        assert_eq!(found.findings[0].rule, "unknown-property");
        assert_eq!(found.findings[0].file, "Mashups/P.M.xml");
        assert!(found.blocks());

        // Content written as escaped XML text is read like CDATA.
        let as_text = mashup("Dta")
            .replace("<![CDATA[", "")
            .replace("]]>", "")
            .replace('"', "&quot;");
        let as_text = as_text
            .replace("&quot;P.M&quot;", "\"P.M\"")
            .replace("&quot;P&quot;", "\"P\"");
        std::fs::write(root.join("Mashups/P.M.xml"), as_text).unwrap();
        let discovery = workspace::discover(&solution);
        assert_eq!(mashup_content(&solution, &discovery).findings.len(), 1);

        // Placeholders a new or untouched mashup has are not judged.
        for placeholder in [
            "<mashupContent/>",
            "<mashupContent></mashupContent>",
            "<mashupContent><![CDATA[{}]]></mashupContent>",
        ] {
            std::fs::write(
                root.join("Mashups/P.M.xml"),
                format!("<Entities><Mashups><Mashup name=\"P.M\" projectName=\"P\">{placeholder}</Mashup></Mashups></Entities>"),
            )
            .unwrap();
            let discovery = workspace::discover(&solution);
            let gate = mashup_content(&solution, &discovery);
            assert!(
                gate.findings.is_empty(),
                "{placeholder}: {:?}",
                gate.findings
            );
        }
    }
}

#[cfg(test)]
mod scope_tests {
    use super::*;

    fn finding(file: &str) -> Finding {
        Finding {
            gate: "g".into(),
            file: file.into(),
            line: 0,
            rule: "r".into(),
            message: "m".into(),
        }
    }

    fn thing(root: &Path, path: &str, name: &str, project: &str) {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            format!(r#"<Entities><Things><Thing name="{name}" projectName="{project}"/></Things></Entities>"#),
        )
        .unwrap();
    }

    fn acme_solution(root: &Path) -> Solution {
        std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"Acme\"\n").unwrap();
        Solution::load(&root.join("twaco.toml")).unwrap()
    }

    fn acme_entity(root: &Path, collection: &str, name: &str, body: &str) {
        let folder = root.join(collection);
        std::fs::create_dir_all(&folder).unwrap();
        let tag = collection.strip_suffix('s').unwrap();
        std::fs::write(folder.join(format!("{name}.xml")), format!(
            "<Entities><{collection}><{tag} name=\"{name}\" projectName=\"Acme\">{body}</{tag}></{collection}></Entities>"
        )).unwrap();
    }

    #[test]
    fn pushing_a_child_keeps_only_parent_findings_about_that_child() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let solution = acme_solution(root);
        for name in ["Acme.Child", "Acme.Other"] {
            acme_entity(
                root,
                "Mashups",
                name,
                "<mashupContent><![CDATA[{}]]></mashupContent>",
            );
        }
        let content = serde_json::json!({
            "UI": {"Widgets": [
                {"Properties": {"Id": "child", "Type": "mashupcontainer", "Name": "Acme.Child", "MashupParameters": [{"ParameterName": "removed"}]}},
                {"Properties": {"Id": "other", "Type": "mashupcontainer", "Name": "Acme.Other", "MashupParameters": [{"ParameterName": "removed"}]}}
            ]},
            "DataBindings": [
                {"TargetId": "child", "PropertyMaps": [{"TargetProperty": "removed"}]},
                {"TargetId": "other", "PropertyMaps": [{"TargetProperty": "removed"}]}
            ]
        });
        acme_entity(
            root,
            "Mashups",
            "Acme.Parent",
            &format!("<mashupContent><![CDATA[{content}]]></mashupContent>"),
        );
        let discovery = workspace::discover(&solution);
        let child = discovery
            .entities
            .iter()
            .find(|entity| entity.info.name == "Acme.Child")
            .unwrap();
        let report = run_entity(&solution, child);
        let gate = report
            .gates
            .iter()
            .find(|gate| gate.name == "contained mashups")
            .unwrap();
        assert!(gate.blocks());
        assert_eq!(gate.findings.len(), 1);
        assert_eq!(gate.findings[0].file, "Mashups/Acme.Parent.xml");
        assert!(gate.findings[0].message.contains("Acme.Child"));
        assert!(gate.warnings.is_empty());
    }

    #[test]
    fn pushing_a_service_owner_keeps_only_consumers_findings_about_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let solution = acme_solution(root);
        std::fs::create_dir_all(root.join(".twaco")).unwrap();
        std::fs::write(
            root.join(".twaco/platform.json"),
            r#"{"templates":{"GenericThing":{"services":{}}},"shapes":{},"resources":{}}"#,
        )
        .unwrap();
        for name in ["Acme.Owner", "Acme.Other"] {
            acme_entity(
                root,
                "Things",
                name,
                "<ThingShape><ServiceDefinitions/><ServiceImplementations/></ThingShape>",
            );
        }
        let content = serde_json::json!({"Data": {
            "Owner": {"EntityName": "Acme.Owner", "EntityType": "Things", "Services": [{"Name": "Removed", "Target": "Removed"}]},
            "Other": {"EntityName": "Acme.Other", "EntityType": "Things", "Services": [{"Name": "Removed", "Target": "Removed"}]}
        }});
        for name in ["Acme.Consumer", "Acme.Consumer2"] {
            acme_entity(
                root,
                "Mashups",
                name,
                &format!("<mashupContent><![CDATA[{content}]]></mashupContent>"),
            );
        }
        let discovery = workspace::discover(&solution);
        let owner = discovery
            .entities
            .iter()
            .find(|entity| entity.info.name == "Acme.Owner")
            .unwrap();
        let report = run_entity(&solution, owner);
        let gate = report
            .gates
            .iter()
            .find(|gate| gate.name == "mashup bindings")
            .unwrap();
        assert!(gate.blocks());
        assert_eq!(gate.findings.len(), 2);
        assert!(gate
            .findings
            .iter()
            .all(|finding| finding.rule == "unknown-service"
                && finding.message.contains("Acme.Owner")));
        assert!(gate.warnings.is_empty());
    }

    #[test]
    fn xml_only_script_overrides_use_entity_collection_and_service_identity() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        acme_solution(root);
        let service = |name: &str| {
            format!("<ServiceImplementation name=\"{name}\" handlerName=\"Script\"><ConfigurationTables><ConfigurationTable name=\"Script\"><Rows><Row><code><![CDATA[for (var i = 0; i < 6; i++) {{\n    const row = i;\n}}]]></code></Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation>")
        };
        let body = format!(
            "<ThingShape><ServiceImplementations>{}{}</ServiceImplementations></ThingShape>",
            service("Run"),
            service("Other")
        );
        acme_entity(root, "Things", "Acme.Owner", &body);
        acme_entity(root, "Things", "Acme.Other", &body);
        for (entity, service, severity, errors, warnings) in [
            ("Things/Acme.Owner", "Run", "off", 3, 0),
            ("Things/Acme.Owner", "Run", "warn", 3, 1),
            ("Things/Acme.Owner", "*", "off", 2, 0),
            ("ThingTemplates/Acme.Owner", "Run", "off", 4, 0),
            ("Things/Acme.Owner", "Absent", "off", 4, 0),
        ] {
            std::fs::write(root.join("twaco.toml"), format!("[[project]]\nname = \"Acme\"\n[[lint.override]]\nentity = \"{entity}\"\nservice = \"{service}\"\n[lint.override.rules.\"traps.const-in-loop\"]\nseverity = \"{severity}\"\n")).unwrap();
            let solution = Solution::load(&root.join("twaco.toml")).unwrap();
            let discovery = workspace::discover(&solution);
            let gate = script_traps_with(&solution, &discovery, &solution.effective_lint());
            assert_eq!(
                gate.findings
                    .iter()
                    .filter(|finding| finding.rule == "const-in-loop")
                    .count(),
                errors,
                "{entity} {service} {severity}"
            );
            assert_eq!(
                gate.warnings
                    .iter()
                    .filter(|finding| finding.rule == "const-in-loop")
                    .count(),
                warnings
            );
            assert!(gate
                .findings
                .iter()
                .chain(&gate.warnings)
                .all(|finding| finding.file.starts_with("Things/") && finding.line == 2));
        }
    }

    #[test]
    fn a_partial_deploy_sets_aside_only_what_another_project_owns() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("twaco.toml"),
            "[[project]]\nname = \"A\"\nroot = \"a\"\n\n[[project]]\nname = \"B\"\nroot = \"b\"\n",
        )
        .unwrap();
        thing(root, "a/Things/A.T.xml", "A.T", "A");
        thing(root, "b/Things/B.T.xml", "B.T", "B");
        // One name in both projects: its sidecar folder cannot be placed.
        thing(root, "a/Things/Shared.xml", "Shared", "A");
        thing(root, "b/ThingTemplates/Shared.xml", "Shared", "B");
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let mut gate = GateResult::passed("g", 6);
        gate.findings = vec![
            finding("a/Things/A.T.xml"),
            finding("src/A.T/services/Get/script.js"),
            finding("b/Things/B.T.xml"),
            finding("src/B.T/services/Get/script.js"),
            finding("src/Shared/services/Get/script.js"),
            finding("twaco.toml"),
            finding(""),
        ];
        let mut report = CheckReport { gates: vec![gate] };
        assert_eq!(report.scope_to_projects(&solution, &[]), 0);
        assert_eq!(report.gates[0].findings.len(), 7);

        let set_aside = report.scope_to_projects(&solution, &["A".to_string()]);
        assert_eq!(set_aside, 2);
        let kept: Vec<&str> = report.gates[0]
            .findings
            .iter()
            .map(|f| f.file.as_str())
            .collect();
        assert_eq!(
            kept,
            [
                "a/Things/A.T.xml",
                "src/A.T/services/Get/script.js",
                "src/Shared/services/Get/script.js",
                "twaco.toml",
                ""
            ]
        );
        let warned: Vec<&str> = report.gates[0]
            .warnings
            .iter()
            .map(|f| f.file.as_str())
            .collect();
        assert_eq!(
            warned,
            ["b/Things/B.T.xml", "src/B.T/services/Get/script.js"]
        );
        assert!(report.gates[0].prose[0].contains("B (2)"));
        // What is left in the deployed project and the unplaced findings still block.
        assert!(report.blocks());

        let mut only_b = CheckReport {
            gates: vec![{
                let mut gate = GateResult::passed("g", 1);
                gate.findings = vec![finding("a/Things/A.T.xml")];
                gate
            }],
        };
        only_b.scope_to_projects(&solution, &["B".to_string()]);
        assert!(
            !only_b.blocks(),
            "a finding only in A does not stop a deploy of B"
        );
        let mut broken = GateResult::passed("g", 0);
        broken.broken = Some("could not run".into());
        let mut report = CheckReport {
            gates: vec![broken],
        };
        report.scope_to_projects(&solution, &["B".to_string()]);
        assert!(report.blocks(), "a gate that could not run still blocks");
    }

    #[test]
    fn a_misfiled_entity_belongs_to_the_project_it_names_as_a_deploy_takes_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("twaco.toml"),
            "[[project]]\nname = \"A\"\nroot = \"a\"\n\n[[project]]\nname = \"B\"\nroot = \"b\"\n",
        )
        .unwrap();
        // Filed under A's folder, but its projectName is B: a deploy of B imports it.
        thing(root, "a/Things/B.Stray.xml", "B.Stray", "B");
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let report = |projects: &[&str]| {
            let mut gate = GateResult::passed("g", 2);
            gate.findings = vec![
                finding("a/Things/B.Stray.xml"),
                finding("src\\B.Stray\\services\\Get\\script.js"),
            ];
            let mut report = CheckReport { gates: vec![gate] };
            let projects: Vec<String> = projects.iter().map(|p| p.to_string()).collect();
            report.scope_to_projects(&solution, &projects);
            report
        };
        let for_b = report(&["B"]);
        assert_eq!(for_b.gates[0].findings.len(), 2, "both stop a deploy of B");
        let for_a = report(&["A"]);
        assert!(!for_a.blocks(), "neither stops a deploy of A");
    }

    #[test]
    fn a_partial_entity_deploy_sets_aside_only_findings_in_entities_it_leaves_out() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"Acme\"\n").unwrap();
        thing(root, "Things/Acme.A.xml", "Acme.A", "Acme");
        thing(root, "Things/Acme.B.xml", "Acme.B", "Acme");
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let selected = BTreeSet::from(["Things/Acme.A.xml".to_string()]);
        let report = |files: Vec<&str>| {
            let mut gate = GateResult::passed("g", files.len());
            gate.findings = files.into_iter().map(finding).collect();
            CheckReport { gates: vec![gate] }
        };

        let mut outside = report(vec![
            "Things/Acme.B.xml",
            "src/Acme.B/services/Get/script.js",
        ]);
        assert_eq!(outside.scope_to_entities(&solution, &selected), 2);
        assert!(
            !outside.blocks(),
            "an omitted entity does not stop the deploy"
        );
        assert_eq!(outside.gates[0].warnings.len(), 2);
        assert_eq!(
            outside.gates[0].prose,
            ["2 finding(s) in entities this deploy leaves out do not block it: Things/Acme.B (2)"]
        );

        let mut included = report(vec!["Things/Acme.A.xml"]);
        included.scope_to_entities(&solution, &selected);
        assert!(
            included.blocks(),
            "a selected entity still blocks the deploy"
        );

        let untouched = report(vec!["Things/Acme.B.xml"]);
        assert!(
            untouched.blocks(),
            "without an entity selector, an outside finding still blocks"
        );

        let mut unplaced = report(vec!["twaco.toml"]);
        unplaced.scope_to_entities(&solution, &selected);
        assert!(
            unplaced.blocks(),
            "an unplaced finding still blocks the deploy"
        );
    }
}
