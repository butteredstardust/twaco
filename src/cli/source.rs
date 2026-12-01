use super::flags::{Apply, Detail, Json, OnlyProjects, Profile, Project, Selection};
use super::style;
use crate::{print_notices, DRIFT, FAILED, OK};
use twaco::core::commands::{self, Mode};
use twaco::core::config::Solution;
use twaco::core::{deploy, push, server, types, workflow};

/// `twaco types [--platform | --check [--json]]`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct Types {
    #[arg(long = "platform")]
    pub(crate) platform: bool,
    #[arg(long = "check")]
    pub(crate) check: bool,
    #[command(flatten)]
    pub(crate) json: Json,
    #[command(flatten)]
    pub(crate) profile: Profile,
}

pub(crate) fn types_cmd(solution: &Solution, args: &Types) -> u8 {
    let action = if args.check && args.platform {
        commands::types::TypesAction::Invalid(
            "--check and --platform cannot be used together".to_string(),
        )
    } else if args.json.json && !args.check {
        commands::types::TypesAction::Invalid("--json requires --check".to_string())
    } else if args.platform {
        commands::types::TypesAction::Platform
    } else if args.check {
        commands::types::TypesAction::Check
    } else {
        commands::types::TypesAction::Generate
    };
    let request = commands::types::TypesRequest {
        action,
        profile: args.profile.name().to_string(),
        lock_label: "types",
    };
    let mut notices = commands::Notices::default();
    let progress = super::progress::reporter();
    let result = commands::types::execute(
        solution,
        &request,
        server::Client::new,
        None,
        &mut notices,
        &progress,
    );
    print_notices(&notices);
    match result {
        Ok(commands::types::TypesOutcome::Platform(outcome)) => {
            for skipped in outcome.skipped.iter().chain(&outcome.types.skipped) {
                errln!("{} skipped {skipped}", style::prefix());
            }
            outln!(
                "fetched {} templates, {} shapes and {} resources from the server into .twaco/platform.json",
                outcome.templates, outcome.shapes, outcome.resources
            );
            OK
        }
        Ok(commands::types::TypesOutcome::Checked(outcome)) => {
            for skipped in &outcome.declarations.skipped {
                errln!("{} skipped {skipped}", style::prefix());
            }
            for finding in &outcome.findings {
                if args.json.json {
                    outln!("{}", types::finding_json(finding));
                } else {
                    outln!(
                        "{}:{}:{}: TS{} {}",
                        finding.file,
                        finding.line,
                        finding.column,
                        finding.code,
                        finding.message
                    );
                }
            }
            if args.json.json {
                errln!("{}", types::check_summary(&outcome));
            } else {
                outln!("{}", types::check_summary(&outcome));
            }
            if outcome.findings.is_empty() {
                OK
            } else {
                DRIFT
            }
        }
        Ok(commands::types::TypesOutcome::Generated(outcome)) => {
            for skipped in &outcome.skipped {
                errln!("{} skipped {skipped}", style::prefix());
            }
            outln!(
                "typed {} entities, {} DataShapes and {} services ({} files written)",
                outcome.entities,
                outcome.data_shapes,
                outcome.services,
                outcome.files_written
            );
            if !outcome.gitignore_covers_types {
                errln!(
                    "{} note: add `.twaco/types/`, `**/services/*/jsconfig.json`, and \
                     `**/services/*/twaco-globals.d.ts` to the solution root's .gitignore",
                    style::prefix()
                );
            }
            OK
        }
        Err(error) => {
            errln!("{} types: {error}", style::prefix());
            FAILED
        }
    }
}

pub(crate) fn print_types_refresh(refresh: &types::Refresh) {
    if let Some(files) = refresh.files_written {
        outln!("types: refreshed ({files} files written)");
    }
    if let Some(warning) = &refresh.warning {
        eprintln!("{} warning: types: {warning}", style::prefix());
    }
}

/// `twaco extract (<entity>... | --all) [--project <name>]`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct Extract {
    #[command(flatten)]
    pub(crate) selection: Selection,
    #[command(flatten)]
    pub(crate) project: Project,
}

pub(crate) fn extract(solution: &Solution, args: &Extract) -> u8 {
    let request = commands::extract::ExtractRequest {
        target: commands::extract::ExtractTarget {
            project: args.project.project.clone(),
            entities: args.selection.operands.clone(),
            all: args.selection.all,
            reject_entities_with_all: false,
            missing_target: "name an entity, or pass --all",
        },
        lock_label: "extract",
    };
    let mut notices = commands::Notices::default();
    let result = commands::extract::execute(solution, &request, &mut notices);
    print_notices(&notices);
    let outcome = match result {
        Ok(outcome) => outcome.report,
        Err(error) => {
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    print_log(&outcome.log);
    print_types_refresh(&outcome.types);
    // "part" rather than "service": an entity yields services or fields depending on what
    // it is, and one counter covers both.
    outln!(
        "{} part(s) from {} entity file(s)",
        outcome.written,
        outcome.entities
    );
    if outcome.failed > 0 {
        errln!("{} {} file(s) failed", style::prefix(), outcome.failed);
        return FAILED;
    }
    OK
}

/// `twaco sync (<entity>... | --all) [--check] [--allow-add-remove] [--relayout]`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct Sync {
    #[command(flatten)]
    pub(crate) selection: Selection,
    #[arg(long = "check")]
    pub(crate) check: bool,
    #[arg(long = "apply", conflicts_with = "check")]
    pub(crate) apply: bool,
    #[arg(long = "allow-add-remove")]
    pub(crate) allow_add_remove: bool,
    #[arg(long = "relayout")]
    pub(crate) relayout: bool,
    #[command(flatten)]
    pub(crate) project: Project,
    #[command(flatten)]
    pub(crate) json: Json,
}

pub(crate) fn sync_cmd(solution: &Solution, args: &Sync) -> u8 {
    let check = args.check;
    let request = commands::sync::SyncRequest {
        target: commands::sync::SyncTarget {
            project: args.project.project.clone(),
            entities: args.selection.operands.clone(),
            all: args.selection.all,
            reject_entities_with_all: false,
            missing_target: "name an entity, or pass --all",
        },
        mode: if check { Mode::Plan } else { Mode::Apply },
        allow_structural: args.allow_add_remove,
        relayout: args.relayout,
        lock_label: "sync",
    };
    let mut notices = commands::Notices::default();
    let result = commands::sync::execute(solution, &request, &mut notices);
    if !args.json.json {
        print_notices(&notices);
    }
    let outcome = match result {
        Ok(outcome) => outcome.report,
        Err(error) => {
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    if args.json.json {
        let report = twaco::mcp::sync_json(&outcome, check, &notices);
        outln!(
            "{}",
            serde_json::to_string_pretty(&report).expect("JSON values serialise")
        );
        return if outcome.failed > 0 {
            FAILED
        } else if check && outcome.changed > 0 {
            DRIFT
        } else {
            OK
        };
    }
    print_log(&outcome.log);
    print_types_refresh(&outcome.types);

    if outcome.failed > 0 {
        errln!("{} {} file(s) failed", style::prefix(), outcome.failed);
        return FAILED;
    }
    if outcome.changed == 0 {
        outln!("{} entity file(s) already in sync", outcome.checked);
        return OK;
    }
    if check {
        outln!(
            "{} of {} entity file(s) would change",
            outcome.changed,
            outcome.checked
        );
        DRIFT
    } else {
        outln!(
            "{} of {} entity file(s) updated",
            outcome.changed,
            outcome.checked
        );
        OK
    }
}

/// A workflow log as the CLI shows it: changes on stdout, errors on stderr, in order.
fn print_log(log: &workflow::Log) {
    for line in &log.lines {
        match line {
            workflow::Line::Change(text) => outln!("{text}"),
            workflow::Line::Error(text) => errln!("{} {text}", style::prefix()),
        }
    }
}

/// `twaco fmt [--check] [--entity <name>] [--changed-since <git-rev>]`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct Fmt {
    #[command(flatten)]
    pub(crate) apply: Apply,
    #[arg(long = "check")]
    pub(crate) check: bool,
    /// Format everything, not only the files changed against HEAD.
    #[arg(long = "all", conflicts_with_all = ["entity", "changed_since"])]
    pub(crate) all: bool,
    #[arg(long = "entity", value_name = "name")]
    pub(crate) entity: Vec<String>,
    #[arg(long = "changed-since", value_name = "git-rev")]
    pub(crate) changed_since: Option<String>,
}

pub(crate) fn fmt(solution: &Solution, args: &Fmt) -> u8 {
    let check = args.check;
    let request = commands::fmt::FmtRequest {
        mode: if check { Mode::Plan } else { Mode::Apply },
        entities: args.entity.clone(),
        changed_since: args.changed_since.clone(),
        changed_default: !args.all,
        lock_label: "fmt",
    };
    let mut notices = commands::Notices::default();
    let result = commands::fmt::execute(solution, &request, &mut notices);
    print_notices(&notices);
    let (outcome, others) = match result {
        Ok(outcome) => (outcome.report, outcome.others_unformatted),
        Err(error) => {
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    if outcome.files == 0 && outcome.changed.is_empty() && outcome.failed == 0 && others.is_none() {
        outln!("no service scripts under {}", solution.src_root().display());
        return OK;
    }
    print_log(&outcome.log);
    for path in &outcome.changed {
        outln!(
            "{} {}",
            if check {
                "would reformat"
            } else {
                "reformatted"
            },
            path.display()
        );
    }
    if outcome.failed > 0 {
        errln!("{} {} file(s) failed", style::prefix(), outcome.failed);
        return FAILED;
    }
    if let Some(others) = others {
        // The default scope is the changed files; say what it left alone.
        let rest = if others == 0 {
            String::new()
        } else {
            format!("; {others} other script(s) unformatted, run `twaco fmt --all`")
        };
        outln!("formatted {} changed file(s){rest}", outcome.changed.len());
        return OK;
    }
    if outcome.changed.is_empty() {
        outln!("{} service script(s) are formatted", outcome.files);
        return OK;
    }
    if outcome
        .changed
        .iter()
        .any(|path| path.extension().is_some_and(|ext| ext == "xml"))
    {
        outln!(
            "{} file(s) {}",
            outcome.changed.len(),
            if check {
                "need formatting"
            } else {
                "reformatted"
            }
        );
        return if check { DRIFT } else { OK };
    }
    outln!(
        "{} of {} service script(s) {}",
        outcome.changed.len(),
        outcome.files,
        if check {
            "need formatting"
        } else {
            "reformatted"
        }
    );
    if check {
        DRIFT
    } else {
        OK
    }
}

/// Print the one-line result of a gate. Pad the plain word first, then style it.
fn print_gate_line(gate: &twaco::core::check::GateResult, width: usize) {
    if let Some(why) = &gate.skipped {
        outln!(
            "  {} {:<width$} {why}",
            style::ok(&format!("{:<7}", "skip")),
            gate.name,
            width = width
        );
        return;
    }
    match &gate.broken {
        Some(why) => outln!(
            "  {} {:<width$} {why}",
            style::fail(&format!("{:<7}", "BROKEN")),
            gate.name,
            width = width
        ),
        None if gate.findings.is_empty() && gate.warnings.is_empty() => outln!(
            "  {} {:<width$} {} examined",
            style::ok(&format!("{:<7}", "ok")),
            gate.name,
            gate.examined,
            width = width
        ),
        // A check that reports without blocking says so, rather than reading as a failure
        // someone has to chase.
        None if gate.findings.is_empty() => outln!(
            "  {} {:<width$} {} warning(s) in {} examined",
            style::warn(&format!("{:<7}", "warn")),
            gate.name,
            gate.warnings.len(),
            gate.examined,
            width = width
        ),
        None if gate.warnings.is_empty() => {
            let (word, paint): (_, fn(&str) -> String) = if gate.gates_the_run {
                ("FAIL", style::fail)
            } else {
                ("warn", style::warn)
            };
            outln!(
                "  {} {:<width$} {} finding(s) in {} examined",
                paint(&format!("{word:<7}")),
                gate.name,
                gate.findings.len(),
                gate.examined,
                width = width
            );
        }
        None => {
            let (word, paint): (_, fn(&str) -> String) = if gate.gates_the_run {
                ("FAIL", style::fail)
            } else {
                ("warn", style::warn)
            };
            outln!(
                "  {} {:<width$} {} finding(s), {} warning(s) in {} examined",
                paint(&format!("{word:<7}")),
                gate.name,
                gate.findings.len(),
                gate.warnings.len(),
                gate.examined,
                width = width
            );
        }
    }
}

/// `twaco check [--detail] [--live]`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct Check {
    #[command(flatten)]
    pub(crate) detail: Detail,
    #[arg(long = "live")]
    pub(crate) live: bool,
    #[command(flatten)]
    pub(crate) profile: Profile,
}

/// The gate: every built-in check, then every one the solution declares.
pub(crate) fn check(solution: &Solution, args: &Check) -> u8 {
    let request = commands::check::CheckRequest {
        live: args.live.then_some(true),
        profile: args.profile.name().to_string(),
    };
    let report = commands::check::execute(
        solution,
        &request,
        server::Client::new,
        &super::progress::reporter(),
    );
    // Summary by default, detail on request.
    let detail = args.detail.detail;

    let width = report
        .gates
        .iter()
        .map(|gate| gate.name.len())
        .max()
        .unwrap_or(0);
    for gate in &report.gates {
        print_gate_line(gate, width);
    }

    if detail {
        for gate in &report.gates {
            for line in &gate.prose {
                outln!("    {}: {line}", gate.name);
            }
            for finding in &gate.findings {
                outln!("    {finding}");
            }
            for warning in &gate.warnings {
                outln!("    warning: {warning}");
            }
        }
    }

    outln!();
    if report.ok() {
        outln!("{} gate(s) passed", report.gates.len());
        return OK;
    }
    outln!(
        "{} finding(s) across {} gate(s); {} gate(s) could not run",
        report.findings(),
        report
            .gates
            .iter()
            .filter(|g| !g.findings.is_empty())
            .count(),
        report.broken()
    );
    if !detail {
        outln!("run `twaco check --detail` to see them");
    }
    if !report.blocks() {
        // Everything found came from a check that reports without blocking.
        outln!("nothing found blocks the run");
        return OK;
    }
    // A gate that could not run is a failure; a gate that ran and found something is drift.
    if report.broken() > 0 {
        FAILED
    } else {
        DRIFT
    }
}

/// Print a gate report in the command-line form shared by `check` and deploy's gate outcome.
fn print_gate_lines(report: &twaco::core::check::CheckReport) {
    let width = report
        .gates
        .iter()
        .map(|gate| gate.name.len())
        .max()
        .unwrap_or(0);
    for gate in &report.gates {
        print_gate_line(gate, width);
    }
    outln!();
}

/// What each gate that stopped a deploy found, so the deploy says why: a gate that read the
/// server cannot be reproduced by `twaco check`.
fn print_blocking(report: &twaco::core::check::CheckReport) {
    for gate in report.blocking(8) {
        let name = gate["gate"].as_str().unwrap_or_default();
        if let Some(why) = gate["broken"].as_str() {
            outln!("  {name}: could not run: {why}");
        }
        for finding in gate["first"].as_array().into_iter().flatten() {
            outln!("  {}", finding.as_str().unwrap_or_default());
        }
        let total = gate["findings"].as_u64().unwrap_or(0);
        if total > 8 {
            outln!(
                "  {name}: {} more; `twaco check --detail` lists every offline one",
                total - 8
            );
        }
    }
}

fn print_check_report(report: &twaco::core::check::CheckReport, detail: bool) {
    let width = report
        .gates
        .iter()
        .map(|gate| gate.name.len())
        .max()
        .unwrap_or(0);
    for gate in &report.gates {
        print_gate_line(gate, width);
    }
    if detail {
        for gate in &report.gates {
            for line in &gate.prose {
                outln!("    {}: {line}", gate.name);
            }
            for finding in &gate.findings {
                outln!("    {finding}");
            }
            for warning in &gate.warnings {
                outln!("    warning: {warning}");
            }
        }
    }
    outln!();
    if report.ok() {
        outln!("{} gate(s) passed", report.gates.len());
    } else {
        outln!(
            "{} finding(s) across {} gate(s); {} gate(s) could not run",
            report.findings(),
            report
                .gates
                .iter()
                .filter(|gate| !gate.findings.is_empty())
                .count(),
            report.broken()
        );
        if !detail {
            outln!("run `twaco check --detail` to see them");
        }
        if !report.blocks() {
            outln!("nothing found blocks the run");
        }
    }
}

/// `twaco bundle [--backend-only] [--handoff <name>] [--check]`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct Bundle {
    #[arg(long = "backend-only")]
    pub(crate) backend_only: bool,
    #[arg(long = "check")]
    pub(crate) check: bool,
    #[arg(long = "handoff", value_name = "name")]
    pub(crate) handoff: Option<String>,
    #[arg(long = "changed-since", value_name = "git-rev")]
    pub(crate) changed_since: Option<String>,
    #[arg(long = "exclude", value_name = "entity-or-glob")]
    pub(crate) exclude: Vec<String>,
    #[arg(long = "out", value_name = "path", value_parser = super::flags::path())]
    pub(crate) out: Option<std::path::PathBuf>,
    #[arg(long = "force")]
    pub(crate) force: bool,
    #[command(flatten)]
    pub(crate) profile: Profile,
    /// Accepted, and changes nothing: the bundle is a local file, written unless `--check`.
    #[command(flatten)]
    pub(crate) apply: Apply,
    #[command(flatten)]
    pub(crate) json: Json,
}

/// Assemble one importable document from the split entity files.
pub(crate) fn bundle(solution: &Solution, args: &Bundle) -> u8 {
    let backend_only = args.backend_only;
    let request = commands::bundle::BundleRequest {
        backend_only,
        handoff: args.handoff.clone(),
        changed_since: args.changed_since.clone(),
        exclude: args.exclude.clone(),
        out: args.out.clone(),
        force: args.force,
        profile: args.profile.profile.clone(),
        mode: if args.check { Mode::Plan } else { Mode::Apply },
        lock_label: "bundle",
    };
    let mut notices = commands::Notices::default();
    let outcome = match commands::bundle::execute(solution, &request, &mut notices) {
        Ok(outcome) => outcome,
        Err(error) => {
            print_notices(&notices);
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    if args.json.json {
        let report = twaco::mcp::bundle_json(solution, &outcome, &notices);
        outln!(
            "{}",
            serde_json::to_string_pretty(&report).expect("JSON values serialise")
        );
        return match outcome {
            commands::bundle::BundleOutcome::OutOfDate { .. }
            | commands::bundle::BundleOutcome::Missing { .. } => DRIFT,
            _ => OK,
        };
    }
    print_notices(&notices);
    // A reference to something this repository owns but this bundle leaves out. Scoped to the
    // selection, so a backend-only build reports what it dropped rather than what it kept.
    for dangling in outcome.notes() {
        outln!("  note: {dangling}");
    }
    if args.profile.profile.is_some() {
        outln!("  note: server-owned parts are preserved only by deploy, push and import; a bundle imported by hand does not preserve them");
    }
    match outcome {
        commands::bundle::BundleOutcome::Current { target, bundle, .. } => {
            outln!(
                "{} is current: {} entities from {} file(s)",
                target.display(),
                bundle.entities.len(),
                bundle.files
            );
            OK
        }
        commands::bundle::BundleOutcome::OutOfDate { target, .. } => {
            outln!("{} is out of date; run `twaco bundle`", target.display());
            DRIFT
        }
        commands::bundle::BundleOutcome::Missing { target, .. } => {
            outln!(
                "{} has not been built; run `twaco bundle`",
                target.display()
            );
            DRIFT
        }
        commands::bundle::BundleOutcome::Written { target, bundle, .. } => {
            outln!(
                "wrote {}: {} entities from {} file(s), {} bytes",
                target.display(),
                bundle.entities.len(),
                bundle.files,
                bundle.bytes.len()
            );
            OK
        }
    }
}

/// `twaco deploy [--apply] [--force] [--only <entity>]... [--only-projects <a,b>] ...`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct Deploy {
    #[command(flatten)]
    pub(crate) json: Json,
    #[command(flatten)]
    pub(crate) apply: Apply,
    #[arg(long = "force")]
    pub(crate) force: bool,
    #[arg(long = "backend-only")]
    pub(crate) backend_only: bool,
    #[arg(long = "only", value_name = "entity")]
    pub(crate) only: Vec<String>,
    #[arg(long = "changed-since", value_name = "git-rev")]
    pub(crate) changed_since: Option<String>,
    #[arg(long = "exclude", value_name = "entity-or-glob")]
    pub(crate) exclude: Vec<String>,
    #[arg(long = "with-dependents")]
    pub(crate) with_dependents: bool,
    #[command(flatten)]
    pub(crate) only_projects: OnlyProjects,
    #[arg(long = "skip-checks")]
    pub(crate) skip_checks: bool,
    #[arg(long = "redeploy-blocks")]
    pub(crate) redeploy_blocks: bool,
    #[arg(long = "no-backup")]
    pub(crate) no_backup: bool,
    #[command(flatten)]
    pub(crate) profile: Profile,
}

/// Deploy through import, read-back, configured service calls, and a post-service re-read.
pub(crate) fn deploy_cmd(solution: &Solution, args: &Deploy) -> u8 {
    let apply = args.apply.apply;
    let force = args.force;
    let request = commands::deploy::DeployRequest {
        mode: if apply { Mode::Apply } else { Mode::Plan },
        force,
        backup: !args.no_backup,
        skip_checks: args.skip_checks,
        // clap refused a list that names no project.
        only_projects: args.only_projects.projects(),
        only: args.only.clone(),
        backend_only: args.backend_only,
        changed_since: args.changed_since.clone(),
        exclude: args.exclude.clone(),
        with_dependents: args.with_dependents,
        profile: args.profile.name().to_string(),
        lock_label: "deploy",
        redeploy_blocks: args.redeploy_blocks,
    };
    let mut notices = commands::Notices::default();
    let progress = super::progress::reporter();
    let result = commands::deploy::execute(
        solution,
        &request,
        server::Client::new,
        &mut notices,
        &progress,
    );
    if args.json.json {
        print_notices(&notices);
        let mut projection = commands::deploy::deploy_json(&result, !apply, true);
        projection.add_override_hint(override_hint);
        projection.add_refusal_advice(super::entity::refusal_advice);
        projection.add_step_advice(result.as_ref().err(), deploy_step_text);
        outln!(
            "{}",
            serde_json::to_string_pretty(&projection.value).expect("deploy result is JSON")
        );
        return match projection.kind {
            commands::deploy::DeployJsonKind::Done => OK,
            commands::deploy::DeployJsonKind::Drift => DRIFT,
            commands::deploy::DeployJsonKind::Failed | commands::deploy::DeployJsonKind::Error => {
                FAILED
            }
        };
    }
    let outcome = match result {
        Ok(outcome) => outcome,
        Err(error) => {
            print_notices(&notices);
            if let Some(gates) = error.gates() {
                print_deploy_gates(gates);
            }
            if matches!(error, commands::deploy::DeployCommandError::Backup { .. }) {
                errln!(
                    "{} {error} (--no-backup deploys without one)",
                    style::prefix()
                );
                return FAILED;
            }
            if let Some(dir) = error.backup() {
                outln!(
                    "the server's copies of the entities --force overwrites were saved to {dir}"
                );
            }
            return match error {
                commands::deploy::DeployCommandError::Deploy {
                    why,
                    network_changes,
                    ..
                } => match *why {
                    deploy::DeployError::ParseFailed(failures) => {
                        for failure in failures {
                            errln!(
                                "{} {}/{} {}:{} {}",
                                style::prefix(),
                                failure.entity,
                                failure.service,
                                failure.line,
                                failure.column,
                                failure.message
                            );
                        }
                        errln!("{} live parse failed; no import was sent", style::prefix());
                        FAILED
                    }
                    deploy::DeployError::Conflicts(plans) => {
                        print_network_changes(&network_changes);
                        for warning in plans.iter().flat_map(|p| &p.warnings) {
                            eprintln!("warning: {warning}");
                        }
                        // What the rest would do, as a dry run says it, then the refusals.
                        for plan in plans
                            .iter()
                            .filter(|plan| !matches!(plan.decision, push::Decision::Refuse(_)))
                        {
                            let would = match plan.decision {
                                push::Decision::AlreadyThere => "nothing to push",
                                push::Decision::Create => "would create",
                                _ => "would update; server unchanged since baseline",
                            };
                            outln!("  {}/{}: {would}", plan.collection, plan.name);
                            for member in &plan.removed_members {
                                outln!(
                                    "  {}/{}: removes member {member}",
                                    plan.collection,
                                    plan.name
                                );
                            }
                        }
                        for conflict in deploy::refused(&plans) {
                            let deploy::EntityPlan {
                                collection,
                                name,
                                decision,
                                ..
                            } = conflict;
                            if let push::Decision::Refuse(reason) = decision {
                                errln!(
                                    "{} {collection}/{name}: refused: {}",
                                    style::prefix(),
                                    super::entity::refusal_text(
                                        reason,
                                        &format!("{collection}/{name}")
                                    )
                                );
                            }
                            if let Some(hint) = &conflict.hint {
                                errln!("{hint}");
                            }
                        }
                        errln!(
                            "{} nothing was imported; pass --force to overwrite these changes",
                            style::prefix()
                        );
                        DRIFT
                    }
                    deploy::DeployError::NotKept(report) => {
                        print_deploy_report(&report, true, force);
                        for item in &report.not_kept {
                            errln!(
                                "{} {}/{}: not kept (sent {}, read back {}{})",
                                style::prefix(),
                                item.collection,
                                item.name,
                                item.sent,
                                item.read_back.as_deref().unwrap_or("nothing"),
                                item.error
                                    .as_ref()
                                    .map(|why| format!("; {why}"))
                                    .unwrap_or_default()
                            );
                            if item.only_permissions {
                                errln!(
                                        "{} {}/{}: only its permissions differ, and an import never removes a grant or changes the server's allow/deny; `twaco permissions diff {}` shows them, `twaco permissions push {} --apply` makes them the repository's", style::prefix(),
                                        item.collection, item.name, item.name, item.name
                                    );
                            }
                            if !item.added_dependencies.is_empty() {
                                errln!(
                                    "{} {}/{}: the server added {} to its dependsOn, because entities sent with it need them; the server keeps what the file declares, so pulling it once settles this",
                                    style::prefix(),
                                    item.collection,
                                    item.name,
                                    item.added_dependencies.join(", ")
                                );
                            } else if !item.only_permissions {
                                for difference in &item.differences {
                                    errln!(
                                        "{} {}/{}: {difference}",
                                        style::prefix(),
                                        item.collection,
                                        item.name
                                    );
                                }
                            }
                            errln!(
                                "{} to take what the server made of it: twaco entity pull {}/{} --apply",
                                style::prefix(), item.collection, item.name
                            );
                        }
                        FAILED
                    }
                    why => {
                        errln!(
                            "{} {}",
                            style::prefix(),
                            why.describe(Some(&deploy_step_text))
                        );
                        FAILED
                    }
                },
                error => {
                    errln!("{} {error}", style::prefix());
                    FAILED
                }
            };
        }
    };
    print_notices(&notices);
    match outcome {
        commands::deploy::DeployOutcome::GatesBlocked { report, .. } => {
            outln!("gates:");
            print_gate_lines(&report);
            print_blocking(&report);
            if report
                .gates
                .iter()
                .any(|gate| gate.name == "structure" && !gate.gates_the_run)
            {
                print_deploy_structure_findings(&report);
            }
            errln!("{} gates block deploy", style::prefix());
            outln!("deploy stopped: gates failed; nothing was sent");
            FAILED
        }
        commands::deploy::DeployOutcome::Complete {
            report,
            gates,
            notes,
            backup,
            localization,
            ..
        } => {
            if let Some(gates) = gates {
                print_deploy_gates(&gates);
            }
            for note in notes {
                outln!("{note}");
            }
            if let Some(dir) = backup {
                outln!(
                    "the server's copies of the entities --force overwrites were saved to {dir}"
                );
            }
            print_deploy_report(&report, apply, force);
            if let Some(pushed) = localization {
                print_deploy_localization(&pushed);
            }
            OK
        }
    }
}

/// Word one step of a failed deploy with CLI flags.
pub(crate) fn deploy_step_text(step: &deploy::DeployStep) -> String {
    match step {
        deploy::DeployStep::LeaveOut { entity } => format!(
            "the server refused {entity}: `--exclude {entity} --with-dependents` leaves it and what references it out of the import"
        ),
    }
}

/// Name the CLI flag that overrides the stage a deploy result stopped at.
fn override_hint(needed: commands::deploy::DeployOverride) -> &'static str {
    match needed {
        commands::deploy::DeployOverride::SkipChecks => "; pass --skip-checks to skip the gates",
        commands::deploy::DeployOverride::Force => "; --force overwrites all of these",
    }
}

fn print_deploy_gates(gates: &twaco::core::check::CheckReport) {
    outln!("gates:");
    print_check_report(gates, false);
    print_deploy_structure_findings(gates);
    outln!();
}

fn print_deploy_structure_findings(gates: &twaco::core::check::CheckReport) {
    for finding in gates.structure_findings() {
        outln!("  {finding}");
    }
}

/// The localization tables a whole-solution deploy carries.
fn print_deploy_localization(pushed: &twaco::core::localization::Pushed) {
    if pushed.tables.is_empty() {
        outln!("localization: every table matches the server");
    }
    for table in &pushed.tables {
        let what = format!(
            "{}{} token(s) to set",
            if table.create { "new table, " } else { "" },
            table.set.len()
        );
        if pushed.applied {
            outln!(
                "localization {}: {} ({what})",
                table.table,
                style::ok("imported")
            );
        } else {
            outln!("localization {}: would import ({what})", table.table);
        }
    }
}

/// Each building block's deploy step: whether DeployComponent runs, and why.
fn print_block_steps(steps: &[deploy::BlockStep], apply: bool) {
    for step in steps {
        let state = step.state.as_deref().unwrap_or("not on the server yet");
        let line = match (apply, step.runs) {
            (true, true) => format!(
                "ran {}.DeployComponent; the block is Configured",
                step.entry_point
            ),
            (true, false) => {
                "skipped DeployComponent: the block is Configured (--redeploy-blocks runs it)"
                    .to_string()
            }
            (false, true) => format!(
                "would run {}.DeployComponent as the Solution Framework does ({state})",
                step.entry_point
            ),
            (false, false) => {
                "would skip DeployComponent: the block is Configured (--redeploy-blocks runs it)"
                    .to_string()
            }
        };
        outln!("project {}: building block: {line}", step.project);
    }
}

/// Agents imported before the bundles without what the namespaces drop.
fn print_agent_narrowings(narrowings: &[deploy::AgentNarrowing], apply: bool) {
    for narrowing in narrowings {
        let dropped = narrowing
            .dropped
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        outln!(
            "  AIAgents/{}: {} first without {dropped}, which the server refuses to remove from a namespace while an agent allows it",
            narrowing.name,
            if apply { "imported" } else { "would import" }
        );
    }
}

fn print_network_changes(changes: &[deploy::NetworkChange]) {
    for change in changes {
        let mut line = format!(
            "Network {}: import adds {} and moves {} connection(s)",
            change.name, change.adds, change.moves
        );
        if change.removes != 0 {
            line.push_str(&format!(
                ", {} {} server connection(s) {}",
                style::warn("REMOVES"),
                change.removes,
                style::warn("(data loss)")
            ));
        }
        outln!("{line}");
    }
}

fn print_deploy_report(report: &deploy::Report, apply: bool, force: bool) {
    outln!(
        "live parse: {} script service(s) passed",
        report.scripts_checked
    );
    print_network_changes(&report.network_changes);
    print_agent_narrowings(&report.agents_narrowed, apply);
    for plan in &report.plans {
        let label = format!("{}/{}", plan.collection, plan.name);
        for warning in &plan.warnings {
            if !apply {
                eprintln!("warning: {warning}");
            }
        }
        for member in &plan.removed_members {
            outln!("  {label}: removes member {member}");
        }
        if !plan.server_owned.is_empty() {
            outln!(
                "  {label}: keeps the server's {}",
                plan.server_owned.join(", ")
            );
        }
        if !plan.cleared.is_empty() {
            outln!(
                "  {label}: the import clears the server's {} (an encrypted value cannot be \
                 carried); a deploy hook must set it again",
                plan.cleared.join(", ")
            );
        }
        if !plan.repository_values.is_empty() {
            outln!("  {label}: sends the repository's {} as written (the server's encrypted value cannot be carried); keep a plain value there, since an exported, already-encrypted value is encrypted again", plan.repository_values.join(", "));
        }
        // An apply reports what it sends; the import and read-back lines below say how it went.
        let would = if apply { "" } else { "would " };
        match &plan.decision {
            push::Decision::AlreadyThere => outln!("  {label}: nothing to push"),
            push::Decision::Create => outln!("  {label}: {would}create"),
            push::Decision::Update => {
                outln!("  {label}: {would}update; server unchanged since baseline")
            }
            push::Decision::Refuse(reason) if force => {
                outln!(
                    "  {label}: {would}overwrite with --force ({})",
                    super::entity::forced_reason(reason, &label)
                )
            }
            push::Decision::Refuse(reason) => {
                outln!(
                    "  {label}: {} ({})",
                    style::warn("would refuse"),
                    super::entity::refusal_text(reason, &label)
                )
            }
        }
    }
    if !apply {
        for project in &report.projects {
            if report.unchanged.contains(project) {
                outln!("project {project}: nothing to import");
            } else {
                outln!("project {project}: would import one bundle");
            }
        }
        print_deploy_calls(report, false);
        print_block_steps(&report.blocks, apply);
        outln!("dry run: no import was sent and no baseline was written; pass --apply to deploy");
    } else {
        for project in &report.imported {
            outln!("project {project}: {}", style::ok("imported"));
        }
        for project in &report.unchanged {
            outln!("project {project}: nothing to import; read back only");
        }
        outln!(
            "import read-back: {} matching, {} not kept",
            report.kept.len(),
            report.not_kept.len()
        );
        print_deploy_calls(report, true);
        print_block_steps(&report.blocks, apply);
        for (collection, name) in &report.changed_by_deploy {
            outln!("changed by the deploy step: {collection}/{name}");
        }
        outln!(
            "baseline recorded for {} entit{}",
            report.kept.len(),
            if report.kept.len() == 1 { "y" } else { "ies" }
        );
    }
}

fn print_deploy_calls(report: &deploy::Report, apply: bool) {
    for planned in &report.calls {
        // A building block's deploy step has its own line.
        if !planned.is_post_import()
            && report
                .blocks
                .iter()
                .any(|step| step.project == planned.project)
        {
            continue;
        }
        if planned.skipped {
            outln!(
                "project {}: post-import {} skipped because --only was used",
                planned.project,
                planned.call
            );
        } else if apply {
            outln!("project {}: called {}", planned.project, planned.call);
        } else {
            outln!("project {}: would call {}", planned.project, planned.call);
        }
    }
}
