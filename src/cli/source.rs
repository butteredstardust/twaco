use super::flags::{Apply, Detail, Json, OnlyProjects, Profile, Project, Selection};
use super::style;
use crate::{print_notices, DRIFT, FAILED, OK};
use twaco::core::commands::{self, Mode};
use twaco::core::config::Solution;
use twaco::core::{deploy, profile, push, server, types, workflow};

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
                eprintln!("{} skipped {skipped}", style::prefix());
            }
            println!(
                "fetched {} templates, {} shapes and {} resources from the server into .twaco/platform.json",
                outcome.templates, outcome.shapes, outcome.resources
            );
            OK
        }
        Ok(commands::types::TypesOutcome::Checked(outcome)) => {
            for skipped in &outcome.declarations.skipped {
                eprintln!("{} skipped {skipped}", style::prefix());
            }
            for finding in &outcome.findings {
                if args.json.json {
                    println!("{}", types::finding_json(finding));
                } else {
                    println!(
                        "{}:{}:{}: TS{} {}",
                        finding.file, finding.line, finding.column, finding.code, finding.message
                    );
                }
            }
            if args.json.json {
                eprintln!("{}", types::check_summary(&outcome));
            } else {
                println!("{}", types::check_summary(&outcome));
            }
            if outcome.findings.is_empty() {
                OK
            } else {
                DRIFT
            }
        }
        Ok(commands::types::TypesOutcome::Generated(outcome)) => {
            for skipped in &outcome.skipped {
                eprintln!("{} skipped {skipped}", style::prefix());
            }
            println!(
                "typed {} entities, {} DataShapes and {} services ({} files written)",
                outcome.entities, outcome.data_shapes, outcome.services, outcome.files_written
            );
            if !outcome.gitignore_covers_types {
                eprintln!(
                    "{} note: add `.twaco/types/`, `**/services/*/jsconfig.json`, and \
                     `**/services/*/twaco-globals.d.ts` to the solution root's .gitignore",
                    style::prefix()
                );
            }
            OK
        }
        Err(error) => {
            eprintln!("{} types: {error}", style::prefix());
            FAILED
        }
    }
}

pub(crate) fn print_types_refresh(refresh: &types::Refresh) {
    if let Some(files) = refresh.files_written {
        println!("types: refreshed ({files} files written)");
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
            eprintln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    print_log(&outcome.log);
    print_types_refresh(&outcome.types);
    // "part" rather than "service": an entity yields services or fields depending on what
    // it is, and one counter covers both.
    println!(
        "{} part(s) from {} entity file(s)",
        outcome.written, outcome.entities
    );
    if outcome.failed > 0 {
        eprintln!("{} {} file(s) failed", style::prefix(), outcome.failed);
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
            eprintln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    if args.json.json {
        let report = twaco::mcp::sync_json(&outcome, check, &notices);
        println!(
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
        eprintln!("{} {} file(s) failed", style::prefix(), outcome.failed);
        return FAILED;
    }
    if outcome.changed == 0 {
        println!("{} entity file(s) already in sync", outcome.checked);
        return OK;
    }
    if check {
        println!(
            "{} of {} entity file(s) would change",
            outcome.changed, outcome.checked
        );
        DRIFT
    } else {
        println!(
            "{} of {} entity file(s) updated",
            outcome.changed, outcome.checked
        );
        OK
    }
}

/// A workflow log as the CLI shows it: changes on stdout, errors on stderr, in order.
fn print_log(log: &workflow::Log) {
    for line in &log.lines {
        match line {
            workflow::Line::Change(text) => println!("{text}"),
            workflow::Line::Error(text) => eprintln!("{} {text}", style::prefix()),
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
            eprintln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    if outcome.files == 0 && outcome.changed.is_empty() && outcome.failed == 0 && others.is_none() {
        println!("no service scripts under {}", solution.src_root().display());
        return OK;
    }
    print_log(&outcome.log);
    for path in &outcome.changed {
        println!(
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
        eprintln!("{} {} file(s) failed", style::prefix(), outcome.failed);
        return FAILED;
    }
    if let Some(others) = others {
        // The default scope is the changed files; say what it left alone.
        let rest = if others == 0 {
            String::new()
        } else {
            format!("; {others} other script(s) unformatted, run `twaco fmt --all`")
        };
        println!("formatted {} changed file(s){rest}", outcome.changed.len());
        return OK;
    }
    if outcome.changed.is_empty() {
        println!("{} service script(s) are formatted", outcome.files);
        return OK;
    }
    if outcome
        .changed
        .iter()
        .any(|path| path.extension().is_some_and(|ext| ext == "xml"))
    {
        println!(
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
    println!(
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
        println!(
            "  {} {:<width$} {why}",
            style::ok(&format!("{:<7}", "skip")),
            gate.name,
            width = width
        );
        return;
    }
    match &gate.broken {
        Some(why) => println!(
            "  {} {:<width$} {why}",
            style::fail(&format!("{:<7}", "BROKEN")),
            gate.name,
            width = width
        ),
        None if gate.findings.is_empty() && gate.warnings.is_empty() => println!(
            "  {} {:<width$} {} examined",
            style::ok(&format!("{:<7}", "ok")),
            gate.name,
            gate.examined,
            width = width
        ),
        // A check that reports without blocking says so, rather than reading as a failure
        // someone has to chase.
        None if gate.findings.is_empty() => println!(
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
            println!(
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
            println!(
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
    let mut report = twaco::core::check::run(solution);
    if args.live || solution.gates.live {
        // Credentials are read only here, so the offline gates never need a profile.
        let profile_name = args.profile.name();
        let client = profile::load(&solution.root, profile_name)
            .map(server::Client::new)
            .map_err(|error| error.to_string());
        let checker = client
            .as_ref()
            .map(|client| client as &dyn twaco::core::check::ScriptChecker)
            .map_err(Clone::clone);
        report
            .gates
            .push(twaco::core::check::live_parse_with_progress(
                solution,
                checker,
                &super::progress::reporter(),
            ));
    }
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
                println!("    {}: {line}", gate.name);
            }
            for finding in &gate.findings {
                println!("    {finding}");
            }
            for warning in &gate.warnings {
                println!("    warning: {warning}");
            }
        }
    }

    println!();
    if report.ok() {
        println!("{} gate(s) passed", report.gates.len());
        return OK;
    }
    println!(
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
        println!("run `twaco check --detail` to see them");
    }
    if !report.blocks() {
        // Everything found came from a check that reports without blocking.
        println!("nothing found blocks the run");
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
    println!();
}

/// What each gate that stopped a deploy found, so the deploy says why: a gate that read the
/// server cannot be reproduced by `twaco check`.
fn print_blocking(report: &twaco::core::check::CheckReport) {
    for gate in report.blocking(8) {
        let name = gate["gate"].as_str().unwrap_or_default();
        if let Some(why) = gate["broken"].as_str() {
            println!("  {name}: could not run: {why}");
        }
        for finding in gate["first"].as_array().into_iter().flatten() {
            println!("  {}", finding.as_str().unwrap_or_default());
        }
        let total = gate["findings"].as_u64().unwrap_or(0);
        if total > 8 {
            println!(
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
                println!("    {}: {line}", gate.name);
            }
            for finding in &gate.findings {
                println!("    {finding}");
            }
            for warning in &gate.warnings {
                println!("    warning: {warning}");
            }
        }
    }
    println!();
    if report.ok() {
        println!("{} gate(s) passed", report.gates.len());
    } else {
        println!(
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
            println!("run `twaco check --detail` to see them");
        }
        if !report.blocks() {
            println!("nothing found blocks the run");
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
            eprintln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    if args.json.json {
        let report = twaco::mcp::bundle_json(solution, &outcome, &notices);
        println!(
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
        println!("  note: {dangling}");
    }
    if args.profile.profile.is_some() {
        println!("  note: server-owned parts are preserved only by deploy, push and import; a bundle imported by hand does not preserve them");
    }
    match outcome {
        commands::bundle::BundleOutcome::Current { target, bundle, .. } => {
            println!(
                "{} is current: {} entities from {} file(s)",
                target.display(),
                bundle.entities.len(),
                bundle.files
            );
            OK
        }
        commands::bundle::BundleOutcome::OutOfDate { target, .. } => {
            println!("{} is out of date; run `twaco bundle`", target.display());
            DRIFT
        }
        commands::bundle::BundleOutcome::Missing { target, .. } => {
            println!(
                "{} has not been built; run `twaco bundle`",
                target.display()
            );
            DRIFT
        }
        commands::bundle::BundleOutcome::Written { target, bundle, .. } => {
            println!(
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
        let (value, code) = deploy_json(result, apply);
        println!(
            "{}",
            serde_json::to_string_pretty(&value).expect("deploy result is JSON")
        );
        return code;
    }
    let outcome = match result {
        Ok(outcome) => outcome,
        Err(error) => {
            print_notices(&notices);
            if let Some(gates) = error.gates() {
                print_deploy_gates(gates);
            }
            if matches!(error, commands::deploy::DeployCommandError::Backup { .. }) {
                eprintln!(
                    "{} {error} (--no-backup deploys without one)",
                    style::prefix()
                );
                return FAILED;
            }
            if let Some(dir) = error.backup() {
                println!(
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
                            eprintln!(
                                "{} {}/{} {}:{} {}",
                                style::prefix(),
                                failure.entity,
                                failure.service,
                                failure.line,
                                failure.column,
                                failure.message
                            );
                        }
                        eprintln!("{} live parse failed; no import was sent", style::prefix());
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
                            println!("  {}/{}: {would}", plan.collection, plan.name);
                            for member in &plan.removed_members {
                                println!(
                                    "  {}/{}: removes member {member}",
                                    plan.collection, plan.name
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
                                eprintln!(
                                    "{} {collection}/{name}: refused: {}",
                                    style::prefix(),
                                    reason.for_entity(&format!("{collection}/{name}"))
                                );
                            }
                            if let Some(hint) = &conflict.hint {
                                eprintln!("{hint}");
                            }
                        }
                        eprintln!(
                            "{} nothing was imported; pass --force to overwrite these changes",
                            style::prefix()
                        );
                        DRIFT
                    }
                    deploy::DeployError::NotKept(report) => {
                        print_deploy_report(&report, true, force);
                        for item in &report.not_kept {
                            eprintln!(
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
                                eprintln!(
                                        "{} {}/{}: only its permissions differ, and an import never removes a grant or changes the server's allow/deny; `twaco permissions diff {}` shows them, `twaco permissions push {} --apply` makes them the repository's", style::prefix(),
                                        item.collection, item.name, item.name, item.name
                                    );
                            }
                            if !item.added_dependencies.is_empty() {
                                eprintln!(
                                    "{} {}/{}: the server added {} to its dependsOn, because entities sent with it need them; the server keeps what the file declares, so pulling it once settles this",
                                    style::prefix(),
                                    item.collection,
                                    item.name,
                                    item.added_dependencies.join(", ")
                                );
                            } else if !item.only_permissions {
                                for difference in &item.differences {
                                    eprintln!(
                                        "{} {}/{}: {difference}",
                                        style::prefix(),
                                        item.collection,
                                        item.name
                                    );
                                }
                            }
                            eprintln!(
                                "{} to take what the server made of it: twaco entity pull {}/{} --apply",
                                style::prefix(), item.collection, item.name
                            );
                        }
                        FAILED
                    }
                    why => {
                        eprintln!("{} {why}", style::prefix());
                        FAILED
                    }
                },
                error => {
                    eprintln!("{} {error}", style::prefix());
                    FAILED
                }
            };
        }
    };
    print_notices(&notices);
    match outcome {
        commands::deploy::DeployOutcome::GatesBlocked { report, .. } => {
            println!("gates:");
            print_gate_lines(&report);
            print_blocking(&report);
            if report
                .gates
                .iter()
                .any(|gate| gate.name == "structure" && !gate.gates_the_run)
            {
                print_deploy_structure_findings(&report);
            }
            eprintln!("{} gates block deploy", style::prefix());
            println!("deploy stopped: gates failed; nothing was sent");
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
                println!("{note}");
            }
            if let Some(dir) = backup {
                println!(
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

fn print_deploy_gates(gates: &twaco::core::check::CheckReport) {
    println!("gates:");
    print_check_report(gates, false);
    print_deploy_structure_findings(gates);
    println!();
}

fn print_deploy_structure_findings(gates: &twaco::core::check::CheckReport) {
    for finding in gates.structure_findings() {
        println!("  {finding}");
    }
}

fn deploy_json(
    result: Result<commands::deploy::DeployOutcome, commands::deploy::DeployCommandError>,
    apply: bool,
) -> (serde_json::Value, u8) {
    use serde_json::json;
    let gates = match &result {
        Ok(commands::deploy::DeployOutcome::Complete { gates, .. }) => gates.as_ref(),
        Ok(commands::deploy::DeployOutcome::GatesBlocked { report, .. }) => Some(report),
        Err(error) => error.gates(),
    };
    let findings = gates.map_or_else(Vec::new, |gates| gates.structure_findings());
    let (mut value, code) = match result {
        Ok(commands::deploy::DeployOutcome::Complete {
            report,
            notes,
            backup,
            localization,
            ..
        }) => {
            let plans: Vec<_> = report.plans.iter().map(|p| json!({"entity": format!("{}/{}", p.collection, p.name), "decision": format!("{:?}", p.decision), "warnings": p.warnings, "removed_members": p.removed_members, "server_owned": p.server_owned, "cleared": p.cleared, "repository_values": p.repository_values})).collect();
            let result = json!({"ok": true, "dry_run": !apply, "projects": notes, "scripts_parsed": report.scripts_checked, "plans": plans,
                "warnings": report.plans.iter().flat_map(|p| p.warnings.clone()).collect::<Vec<_>>(),
                "server_owned": report.plans.iter().filter(|p| !p.server_owned.is_empty() || !p.cleared.is_empty() || !p.repository_values.is_empty()).map(|p| json!({"entity": format!("{}/{}", p.collection, p.name), "parts": p.server_owned, "clears": p.cleared, "repository_values": p.repository_values})).collect::<Vec<_>>(),
                "imported": report.imported, "unchanged_projects": report.unchanged, "kept": report.kept.len(), "backup": backup,
                "calls": report.calls.iter().map(|c| json!({"project": c.project, "call": c.call.to_string(), "skipped": c.skipped})).collect::<Vec<_>>(),
                "localization": localization.map(|l| l.tables.iter().map(|t| json!({"table": t.table, "create": t.create, "set": t.set.len(), "imported": l.applied})).collect::<Vec<_>>()),
                "network_connections": report.network_changes.iter().map(|n| json!({"name": n.name, "adds": n.adds, "moves": n.moves, "removes": n.removes})).collect::<Vec<_>>(),
                "agents_narrowed_first": report.agents_narrowed.iter().map(agent_narrowing_json).collect::<Vec<_>>(),
                "building_blocks": report.blocks.iter().map(block_step_json).collect::<Vec<_>>() });
            (result, OK)
        }
        Ok(commands::deploy::DeployOutcome::GatesBlocked { report, .. }) => (
            json!({"ok":false,"deployed":false,"stage":"gates","findings":report.findings(),"broken":report.broken(),"blocking_gates":report.blocking(8)}),
            FAILED,
        ),
        Err(error) => {
            let mut value = json!({"ok":false,"error":error.to_string(),"backup":error.backup()});
            let code = if let commands::deploy::DeployCommandError::Deploy { why, .. } = &error {
                value["warnings"] = json!(why.warnings());
                if let deploy::DeployError::Conflicts(plans) = why.as_ref() {
                    value["refused"] = json!(deploy::refused(plans).map(|p| json!({"entity":format!("{}/{}",p.collection,p.name),"decision":format!("{:?}",p.decision),"hint":p.hint,"warnings":p.warnings,"server_owned":p.server_owned,"cleared":p.cleared,"repository_values":p.repository_values})).collect::<Vec<_>>());
                    DRIFT
                } else {
                    FAILED
                }
            } else {
                FAILED
            };
            (value, code)
        }
    };
    if !findings.is_empty() {
        value["structure_findings"] = json!(findings);
    }
    (value, code)
}

/// The localization tables a whole-solution deploy carries.
fn print_deploy_localization(pushed: &twaco::core::localization::Pushed) {
    if pushed.tables.is_empty() {
        println!("localization: every table matches the server");
    }
    for table in &pushed.tables {
        let what = format!(
            "{}{} token(s) to set",
            if table.create { "new table, " } else { "" },
            table.set.len()
        );
        if pushed.applied {
            println!(
                "localization {}: {} ({what})",
                table.table,
                style::ok("imported")
            );
        } else {
            println!("localization {}: would import ({what})", table.table);
        }
    }
}

fn agent_narrowing_json(narrowing: &deploy::AgentNarrowing) -> serde_json::Value {
    serde_json::json!({
        "agent": format!("AIAgents/{}", narrowing.name),
        "project": narrowing.project,
        "dropped": narrowing.dropped.iter().map(|d| serde_json::json!({"namespace": d.namespace, "tools": d.tools, "resources": d.resources, "prompts": d.prompts})).collect::<Vec<_>>(),
    })
}

fn block_step_json(step: &deploy::BlockStep) -> serde_json::Value {
    serde_json::json!({
        "project": step.project, "entry_point": step.entry_point, "state": step.state,
        "runs": step.runs, "configured": step.done,
    })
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
        println!("project {}: building block: {line}", step.project);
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
        println!(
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
        println!("{line}");
    }
}

fn print_deploy_report(report: &deploy::Report, apply: bool, force: bool) {
    println!(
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
            println!("  {label}: removes member {member}");
        }
        if !plan.server_owned.is_empty() {
            println!(
                "  {label}: keeps the server's {}",
                plan.server_owned.join(", ")
            );
        }
        if !plan.cleared.is_empty() {
            println!(
                "  {label}: the import clears the server's {} (an encrypted value cannot be \
                 carried); a deploy hook must set it again",
                plan.cleared.join(", ")
            );
        }
        if !plan.repository_values.is_empty() {
            println!("  {label}: sends the repository's {} as written (the server's encrypted value cannot be carried); keep a plain value there, since an exported, already-encrypted value is encrypted again", plan.repository_values.join(", "));
        }
        // An apply reports what it sends; the import and read-back lines below say how it went.
        let would = if apply { "" } else { "would " };
        match &plan.decision {
            push::Decision::AlreadyThere => println!("  {label}: nothing to push"),
            push::Decision::Create => println!("  {label}: {would}create"),
            push::Decision::Update => {
                println!("  {label}: {would}update; server unchanged since baseline")
            }
            push::Decision::Refuse(reason) if force => {
                println!(
                    "  {label}: {would}overwrite with --force ({})",
                    reason.short_reason()
                )
            }
            push::Decision::Refuse(reason) => {
                println!(
                    "  {label}: {} ({})",
                    style::warn("would refuse"),
                    reason.for_entity(&label)
                )
            }
        }
    }
    if !apply {
        for project in &report.projects {
            if report.unchanged.contains(project) {
                println!("project {project}: nothing to import");
            } else {
                println!("project {project}: would import one bundle");
            }
        }
        print_deploy_calls(report, false);
        print_block_steps(&report.blocks, apply);
        println!("dry run: no import was sent and no baseline was written; pass --apply to deploy");
    } else {
        for project in &report.imported {
            println!("project {project}: {}", style::ok("imported"));
        }
        for project in &report.unchanged {
            println!("project {project}: nothing to import; read back only");
        }
        println!(
            "import read-back: {} matching, {} not kept",
            report.kept.len(),
            report.not_kept.len()
        );
        print_deploy_calls(report, true);
        print_block_steps(&report.blocks, apply);
        for (collection, name) in &report.changed_by_deploy {
            println!("changed by the deploy step: {collection}/{name}");
        }
        println!(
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
            println!(
                "project {}: post-import {} skipped because --only was used",
                planned.project, planned.call
            );
        } else if apply {
            println!("project {}: called {}", planned.project, planned.call);
        } else {
            println!("project {}: would call {}", planned.project, planned.call);
        }
    }
}
