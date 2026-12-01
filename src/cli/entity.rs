use super::flags::{Apply, Detail, Json, Profile, Project, Selection};
use super::style;
use crate::{print_notices, DRIFT, FAILED, OK};
use std::io::Write;
use std::path::PathBuf;
use twaco::core::commands::{self, Mode};
use twaco::core::config::Solution;
use twaco::core::{backup, entity, profile, push, server, status};

/// `twaco entity <command>`.
#[derive(Debug, clap::Subcommand)]
pub(crate) enum Entity {
    Set(EntitySet),
    Status(EntityStatus),
    Get(EntityGet),
    Diff(EntityDiff),
    Push(EntityPush),
    Pull(EntityPull),
    Delete(EntityDelete),
    Carry(EntityCarry),
    Restore(EntityRestore),
    Inspect(super::live::EntityInspect),
}

impl Entity {
    /// The command's [`USAGE`](super::spec::USAGE) path.
    pub(crate) fn path(&self) -> &'static str {
        match self {
            Entity::Set(_) => "entity set",
            Entity::Status(_) => "entity status",
            Entity::Get(_) => "entity get",
            Entity::Diff(_) => "entity diff",
            Entity::Push(_) => "entity push",
            Entity::Pull(_) => "entity pull",
            Entity::Delete(_) => "entity delete",
            Entity::Carry(_) => "entity carry",
            Entity::Restore(_) => "entity restore",
            Entity::Inspect(_) => "entity inspect",
        }
    }
}

/// `twaco entity pull <name>...|--all`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct EntityPull {
    #[command(flatten)]
    pub(crate) selection: Selection,
    #[command(flatten)]
    pub(crate) apply: Apply,
    #[command(flatten)]
    pub(crate) profile: Profile,
    #[command(flatten)]
    pub(crate) json: Json,
}

/// Take server-changed entity exports, preserving the repository's presentation.
pub(crate) fn entity_pull(solution: &Solution, args: &EntityPull) -> u8 {
    let request = commands::pull::PullRequest {
        target: if args.selection.all {
            commands::pull::Target::All
        } else {
            commands::pull::Target::Names(args.selection.operands.clone())
        },
        mode: if args.apply.apply {
            Mode::Apply
        } else {
            Mode::Plan
        },
        profile: args.profile.name().to_string(),
        lock_label: "entity pull",
    };
    let mut notices = commands::Notices::default();
    let progress = super::progress::reporter();
    match commands::pull::execute(
        solution,
        &request,
        server::Client::new,
        &mut notices,
        &progress,
    ) {
        Ok(outcome) => {
            print_notices(&notices);
            if args.json.json {
                outln!(
                    "{}",
                    serde_json::json!({"dry_run":!outcome.applied,"entities":outcome.entities,"skipped_no_baseline":outcome.skipped_no_baseline,"in_sync":outcome.in_sync,"recorded":outcome.recorded})
                );
                return OK;
            }
            if outcome.applied && !outcome.entities.is_empty() {
                outln!(
                    "pulled {} entit{}; baseline recorded for {} entit{}",
                    outcome.entities.len(),
                    if outcome.entities.len() == 1 {
                        "y"
                    } else {
                        "ies"
                    },
                    outcome.recorded,
                    if outcome.recorded == 1 { "y" } else { "ies" }
                );
            } else {
                for entity in &outcome.entities {
                    outln!("{entity}: would take the server's version");
                }
            }
            for entity in &outcome.skipped_no_baseline {
                outln!(
                    "{entity}: skipped (no baseline; name it to pull, or `twaco entity status {entity} --record` once both agree)"
                );
            }
            if outcome.entities.is_empty() {
                match outcome.in_sync.as_slice() {
                    [] => outln!("nothing to pull"),
                    [one] => outln!("{one}: already in sync with the server; nothing to pull"),
                    many => outln!(
                        "nothing to pull: {} entities already in sync with the server",
                        many.len()
                    ),
                }
            } else if !outcome.applied {
                outln!("dry run: nothing was written; pass --apply to pull");
            }
            OK
        }
        Err(error) => {
            print_notices(&notices);
            errln!("{} {error}", style::prefix());
            FAILED
        }
    }
}

/// `twaco entity get <Collection/Name> [--out <path> [--force]] [--rest]`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct EntityGet {
    #[arg(long = "out", value_name = "path", value_parser = super::flags::path())]
    pub(crate) out: Option<PathBuf>,
    #[arg(long = "rest")]
    pub(crate) rest: bool,
    /// Replace the --out file if it exists.
    #[arg(long = "force")]
    pub(crate) force: bool,
    #[command(flatten)]
    pub(crate) profile: Profile,
    #[arg(id = "operands", value_name = "operand")]
    pub(crate) operands: Vec<String>,
}

/// Fetch one importable export without ever replacing a file that belongs to the solution.
pub(crate) fn entity_get(solution: &Solution, args: &EntityGet) -> u8 {
    if args.operands.len() != 1 {
        errln!(
            "{} entity get needs exactly one entity name",
            style::prefix()
        );
        return FAILED;
    }
    use twaco::core::entity;
    let key = match entity::get::target(solution, &args.operands[0]) {
        Ok(key) => key,
        Err(error) => {
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    if let Some(out) = &args.out {
        if let Err(error) = entity::get::check_output(solution, out) {
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    }

    let profile_name = args.profile.name();
    let profile = match profile::load(&solution.root, profile_name) {
        Ok(profile) => profile,
        Err(error) => {
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    let view = if args.rest {
        entity::get::View::Rest
    } else {
        entity::get::View::Export
    };
    let live = match entity::get::fetch(&server::Client::new(profile), &key, view) {
        Ok(bytes) => bytes,
        Err(error) => {
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    };

    if let Some(out) = &args.out {
        if let Err(error) = entity::get::write_output(solution, out, &live, args.force) {
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
        let source = if args.rest {
            "REST read, not importable"
        } else {
            "export"
        };
        outln!("wrote {} bytes ({source}) to {}", live.len(), out.display());
    } else if let Err(error) = {
        crate::cli::output::mark_stdout();
        std::io::stdout().write_all(&live)
    } {
        errln!("{} stdout: {error}", style::prefix());
        return FAILED;
    }
    OK
}

/// `twaco entity diff <entity> [--profile <name>] [--json]`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct EntityDiff {
    #[command(flatten)]
    pub(crate) profile: Profile,
    #[command(flatten)]
    pub(crate) json: Json,
    #[arg(id = "operands", value_name = "operand")]
    pub(crate) operands: Vec<String>,
}

/// Where the repository's copy of one entity and the server's differ. Read-only.
pub(crate) fn entity_diff(solution: &Solution, args: &EntityDiff) -> u8 {
    if args.operands.len() != 1 {
        errln!(
            "{} entity diff needs exactly one repository entity",
            style::prefix()
        );
        return FAILED;
    }
    let profile_name = args.profile.name();
    let profile = match profile::load(&solution.root, profile_name) {
        Ok(profile) => profile,
        Err(error) => {
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    let outcome = match entity::diff::diff(
        &server::Client::new(profile),
        solution,
        &args.operands[0],
        profile_name,
    ) {
        Ok(outcome) => outcome,
        Err(error) => {
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    if args.json.json {
        let value = serde_json::json!({
            "ok": true,
            "entity": outcome.entity,
            "identical": outcome.identical,
            "differences": outcome.differences,
            "server_owned": outcome.server_owned,
        });
        outln!(
            "{}",
            serde_json::to_string_pretty(&value).expect("diff result is JSON")
        );
        return OK;
    }
    if outcome.identical {
        outln!("{}: the repository and the server agree", outcome.entity);
    } else {
        outln!(
            "{}: {} difference(s) between the repository and the server",
            outcome.entity,
            outcome.differences.len()
        );
        for difference in &outcome.differences {
            outln!("  {difference}");
        }
    }
    if !outcome.server_owned.is_empty() {
        outln!(
            "not compared (server-owned): {}",
            outcome.server_owned.join(", ")
        );
    }
    OK
}

/// `twaco entity status <name>|--all`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct EntityStatus {
    #[command(flatten)]
    pub(crate) selection: Selection,
    #[command(flatten)]
    pub(crate) project: Project,
    #[command(flatten)]
    pub(crate) profile: Profile,
    #[command(flatten)]
    pub(crate) detail: Detail,
    #[arg(long = "record")]
    pub(crate) record: bool,
    #[arg(long = "ancestor", value_name = "export.xml", value_parser = super::flags::path())]
    pub(crate) ancestor: Option<std::path::PathBuf>,
    #[arg(long = "against", value_name = "export.xml", value_parser = super::flags::path())]
    pub(crate) against: Option<std::path::PathBuf>,
    #[command(flatten)]
    pub(crate) json: Json,
}

/// Compare with an export offline, or with the server and tracked ancestor.
pub(crate) fn entity_status(solution: &Solution, args: &EntityStatus) -> u8 {
    if args.selection.operands.len() > 1 {
        errln!(
            "{} entity status accepts one entity name, or --all",
            style::prefix()
        );
        return FAILED;
    }
    if let Some(path) = &args.against {
        if args.record || args.ancestor.is_some() || args.profile.profile.is_some() {
            errln!(
                "{} --against is offline; drop --record, --ancestor and --profile",
                style::prefix()
            );
            return FAILED;
        }
        let target = if args.selection.operands.is_empty() {
            commands::status::StatusTarget::All
        } else {
            commands::status::StatusTarget::Names(args.selection.operands.clone())
        };
        let mut notices = commands::Notices::default();
        let result = commands::status::offline::execute(
            solution,
            path,
            &target,
            args.project.project.as_deref(),
            &mut notices,
        );
        print_notices(&notices);
        return match result {
            Ok(report) => {
                if args.json.json {
                    outln!(
                        "{}",
                        serde_json::to_string_pretty(&report.json(args.detail.detail)).unwrap()
                    );
                } else {
                    outln!("{} entity status(es) against export", report.entries.len());
                    for (verdict, count) in report.counts() {
                        outln!("  {verdict:<19} {count}");
                    }
                    outln!("Only-in-repository means absent from this export; a partial export does not prove deletion.");
                    // Without --detail, only what needs attention, as entity status does.
                    for entry in &report.entries {
                        if !args.detail.detail && entry.verdict == "same" {
                            continue;
                        }
                        outln!("{}  {}", entry.entity, entry.verdict);
                        if args.detail.detail {
                            for path in &entry.paths {
                                outln!("  {path}");
                            }
                        }
                    }
                }
                if report.ok() {
                    OK
                } else {
                    DRIFT
                }
            }
            Err(error) => {
                errln!("{} {error}", style::prefix());
                FAILED
            }
        };
    }
    let request = commands::status::StatusRequest {
        target: if args.selection.all {
            commands::status::StatusTarget::All
        } else {
            commands::status::StatusTarget::Names(args.selection.operands.clone())
        },
        project: args.project.project.clone(),
        record: args.record,
        profile: args.profile.name().to_string(),
        lock_label: "entity status",
        ancestor: args.ancestor.clone(),
    };
    let mut notices = commands::Notices::default();
    let progress = super::progress::reporter();
    let outcome = match commands::status::execute(
        solution,
        &request,
        server::Client::new,
        &mut notices,
        &progress,
    ) {
        Ok(outcome) => outcome,
        Err(error) => {
            print_notices(&notices);
            if let commands::status::StatusCommandError::Unreadable(items) = &error {
                for problem in items {
                    errln!("{} {problem}", style::prefix());
                }
            } else {
                errln!("{} {error}", style::prefix());
            }
            return FAILED;
        }
    };
    print_notices(&notices);
    if args.json.json {
        let mut result = outcome.json(args.detail.detail);
        if let (Some(file), Some(entities)) = (&args.ancestor, outcome.ancestor) {
            result["ancestor"] = serde_json::json!({ "file": file, "entities": entities });
        }
        outln!("{}", serde_json::to_string_pretty(&result).unwrap());
        return if !outcome.failures.is_empty() {
            FAILED
        } else if outcome.statuses.iter().any(|s| s.verdict.is_drift()) {
            DRIFT
        } else {
            OK
        };
    }
    if !outcome.failures.is_empty() {
        for failure in &outcome.failures {
            errln!("{} {failure}", style::prefix());
        }
        errln!(
            "{} {} entity status request(s) failed",
            style::prefix(),
            outcome.failures.len()
        );
        return FAILED;
    }

    for note in &outcome.server_notes {
        errln!("{} {note}", style::prefix());
    }

    outln!(
        "{}",
        style::heading(&format!("{} entity status(es)", outcome.statuses.len()))
    );
    if let (Some(path), Some(entities)) = (&args.ancestor, outcome.ancestor) {
        outln!(
            "ancestor: {} ({entities} entit{}), not the recorded baseline",
            path.display(),
            if entities == 1 { "y" } else { "ies" }
        );
    }
    for (verdict, count) in status::counts(&outcome.statuses) {
        let label = format!("{:<19}", verdict.label());
        let label = if count == 0 {
            style::dim(&label)
        } else if verdict.is_drift() {
            style::warn(&label)
        } else {
            style::ok(&label)
        };
        outln!("  {label} {count}");
    }
    if let Some(recorded) = outcome.recorded {
        if recorded == 0 {
            outln!("nothing to record: no entity matches the server");
        } else {
            outln!(
                "baseline recorded for {recorded} entit{}",
                if recorded == 1 { "y" } else { "ies" }
            );
        }
    }
    if !outcome.pruned.is_empty() {
        outln!(
            "pruned {} stale baseline entr{} (in neither the repository nor the server)",
            outcome.pruned.len(),
            if outcome.pruned.len() == 1 {
                "y"
            } else {
                "ies"
            }
        );
        if args.detail.detail {
            for entity in &outcome.pruned {
                outln!("  {entity}");
            }
        }
    }
    if args.detail.detail {
        outln!();
        for status in &outcome.statuses {
            outln!(
                "{}/{}  {}",
                status.collection,
                status.name,
                status.verdict.label()
            );
            outln!("  working  {}", status.working);
            if !status.server_owned.is_empty() {
                outln!("  server-owned  {}", status.server_owned.join(", "));
            }
            outln!("  server   {}", status.server.as_deref().unwrap_or("-"));
            outln!(
                "  baseline local  {}",
                status.local_baseline.as_deref().unwrap_or("-")
            );
            outln!(
                "  baseline server {}",
                status.server_baseline.as_deref().unwrap_or("-")
            );
        }
    }
    if !outcome.server_only.is_empty() {
        outln!();
        outln!("only on the server");
        for entity in &outcome.server_only {
            outln!("  {} ({})", entity.entity, entity.project);
            if let Some(note) = &entity.note {
                outln!("    {note}");
            }
        }
        outln!("{}", commands::status::SERVER_ONLY_HINT);
    }
    if outcome
        .statuses
        .iter()
        .all(|status| !status.verdict.is_drift())
    {
        OK
    } else {
        DRIFT
    }
}

#[cfg(test)]
mod status_tests {
    use super::*;

    #[test]
    fn against_uses_drift_exit_code_and_refuses_live_options() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("twaco.toml"),
            "[[project]]\nname = \"Acme.Project\"\n",
        )
        .unwrap();
        std::fs::create_dir(root.join("Things")).unwrap();
        let xml = "<Entities><Things><Thing name=\"Acme.Thing\" projectName=\"Acme.Project\"/></Things></Entities>";
        std::fs::write(root.join("Things/Acme.Thing.xml"), xml).unwrap();
        let path = root.join("export.xml");
        std::fs::write(&path, xml).unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let mut args = EntityStatus {
            selection: Selection::default(),
            project: Project::default(),
            profile: Profile::default(),
            detail: Detail::default(),
            record: false,
            ancestor: None,
            against: Some(path.clone()),
            json: Json::default(),
        };
        assert_eq!(entity_status(&solution, &args), OK);
        std::fs::write(
            &path,
            xml.replace("<Thing name", "<Thing description=\"different\" name"),
        )
        .unwrap();
        args.json.json = true;
        assert_eq!(entity_status(&solution, &args), DRIFT);
        args.record = true;
        assert_eq!(entity_status(&solution, &args), FAILED);
        args.record = false;
        args.ancestor = Some(path);
        assert_eq!(entity_status(&solution, &args), FAILED);
        args.ancestor = None;
        args.profile.profile = Some("default".into());
        assert_eq!(entity_status(&solution, &args), FAILED);
        assert!(!root.join(".twaco").exists());
    }
}

/// `twaco entity push <name>`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct EntityPush {
    #[arg(long = "skip-checks")]
    pub(crate) skip_checks: bool,
    #[command(flatten)]
    pub(crate) json: Json,
    #[command(flatten)]
    pub(crate) apply: Apply,
    #[arg(long = "force")]
    pub(crate) force: bool,
    #[arg(long = "no-backup")]
    pub(crate) no_backup: bool,
    #[command(flatten)]
    pub(crate) profile: Profile,
    #[arg(id = "operands", value_name = "operand")]
    pub(crate) operands: Vec<String>,
}

/// Push one entity. A dry run unless `--apply`: the blast radius is a server.
pub(crate) fn entity_push(solution: &Solution, args: &EntityPush) -> u8 {
    if args.operands.len() != 1 {
        errln!(
            "{} entity push takes exactly one entity name",
            style::prefix()
        );
        return FAILED;
    }
    let request = commands::push::PushRequest {
        entity: args.operands[0].clone(),
        mode: if args.apply.apply {
            Mode::Apply
        } else {
            Mode::Plan
        },
        force: args.force,
        skip_checks: args.skip_checks,
        backup: !args.no_backup,
        profile: args.profile.name().to_string(),
    };
    let mut notices = commands::Notices::default();
    let progress = super::progress::reporter();
    let mut gates = PushGates::default();
    let mut reporter = |report: &twaco::core::check::CheckReport| gates.record(report);
    let result = commands::push::execute_with_gate_reporter(
        solution,
        &request,
        server::Client::new,
        &mut notices,
        &progress,
        if args.json.json {
            None
        } else {
            Some(&mut reporter)
        },
    );
    print_notices(&notices);
    if args.json.json {
        let (mut value, code) = push_json(result, request.force);
        value["notices"] = serde_json::json!(notices.lines());
        outln!(
            "{}",
            serde_json::to_string_pretty(&value).expect("push result is JSON")
        );
        return code;
    }
    for line in &gates.lines {
        outln!("{line}");
    }
    let code = match result {
        Ok(commands::push::PushOutcome::Plan {
            entity,
            decision,
            server_owned,
            ..
        }) => {
            let label = entity.to_string();
            // An encrypted part's refusal says why the import cannot keep it.
            if !server_owned.is_empty()
                && !matches!(
                    decision,
                    push::Decision::Create
                        | push::Decision::Refuse(push::Refusal::EncryptedServerOwned { .. })
                )
            {
                outln!("{label}: keeps the server's {}", server_owned.join(", "));
            }
            match decision {
                push::Decision::AlreadyThere => {
                    outln!("{label}: nothing to push")
                }
                push::Decision::Create => outln!("{label}: would create it on the server"),
                push::Decision::Update => {
                    outln!("{label}: would update it; the server is unchanged since the last sync")
                }
                push::Decision::Refuse(refusal) => {
                    outln!(
                        "{label}: {}: {}",
                        style::warn("would refuse"),
                        refusal_text(&refusal, &label)
                    );
                    if request.force {
                        outln!("  --force would push anyway");
                    } else {
                        gates.print_summary();
                        return DRIFT;
                    }
                }
            }
            outln!("dry run: nothing was sent; pass --apply to push");
            OK
        }
        Ok(commands::push::PushOutcome::Applied {
            entity,
            result,
            backup: saved,
            ..
        }) => {
            let label = entity.to_string();
            if let Some(dir) = saved {
                outln!("{label}: the server's copy was saved to {dir} before it is overwritten");
            }
            match result {
                push::Outcome::AlreadyThere => {
                    outln!("{label}: nothing to push; baseline is current");
                    OK
                }
                push::Outcome::Pushed { created } => {
                    let verb = if created { "created" } else { "updated" };
                    outln!("{label}: {verb}, read back and matching; baseline recorded");
                    OK
                }
                push::Outcome::Refused(refusal) => {
                    errln!(
                        "{} {label}: refused: {}",
                        style::prefix(),
                        refusal_text(&refusal, &label)
                    );
                    errln!(
                        "{} nothing was sent; --force pushes anyway",
                        style::prefix()
                    );
                    DRIFT
                }
                push::Outcome::WouldDo(_) => unreachable!("an applied outcome cannot be a plan"),
            }
        }
        Err(error) => {
            if matches!(error, commands::push::PushCommandError::Gates(_)) {
                // The final gate summary includes the refusal after every finding.
            } else if let commands::push::PushCommandError::Unreadable(unreadable) = &error {
                for problem in unreadable {
                    errln!("{} {problem}", style::prefix());
                }
            } else if matches!(error, commands::push::PushCommandError::Backup { .. }) {
                errln!(
                    "{} {} (--no-backup pushes without one)",
                    style::prefix(),
                    error.describe(Some(&recovery_step_text))
                );
            } else {
                if let (Some(label), Some(dir)) = (error.label(), error.backup()) {
                    outln!(
                        "{label}: the server's copy was saved to {dir} before it is overwritten"
                    );
                }
                errln!(
                    "{} {}",
                    style::prefix(),
                    error.describe(Some(&recovery_step_text))
                );
            }
            FAILED
        }
    };
    gates.print_summary();
    code
}

#[derive(Default)]
struct PushGates {
    count: usize,
    blocked: bool,
    lines: Vec<String>,
}

impl PushGates {
    fn record(&mut self, report: &twaco::core::check::CheckReport) {
        self.count += report.gates.len();
        self.blocked |= report.blocks();
        for gate in &report.gates {
            for finding in &gate.findings {
                self.lines.push(format!(
                    "  {finding}{}",
                    if gate.gates_the_run {
                        ""
                    } else {
                        " (advisory)"
                    }
                ));
            }
            for warning in &gate.warnings {
                self.lines.push(format!("  warning: {warning}"));
            }
            if let Some(why) = &gate.broken {
                self.lines
                    .push(format!("  {}: could not run: {why}", gate.name));
            }
        }
    }

    fn print_summary(&self) {
        if self.blocked {
            outln!("gates block entity push; nothing was imported; fix the findings or pass --skip-checks");
        } else if self.count > 0 {
            outln!("{} gate(s) passed", self.count);
        }
    }
}

/// Word a push refusal for the CLI: the reason from core, then the commands and flags that settle it.
pub(crate) fn refusal_text(refusal: &push::Refusal, entity: &str) -> String {
    let advice = refusal_advice(&refusal.next_steps(), entity);
    if advice.is_empty() {
        refusal.reason_text()
    } else {
        format!("{}; {advice}", refusal.reason_text())
    }
}

/// Word the next steps of a push refusal with CLI commands and flags. Each step has its own
/// wording; a step no sequence uses yet still appears in the text.
pub(crate) fn refusal_advice(steps: &[push::PushStep], entity: &str) -> String {
    let mut text = String::new();
    for (at, step) in steps.iter().enumerate() {
        let (glue, words) = refusal_step_text(step, &steps[..at], &steps[at + 1..]);
        if at > 0 {
            text.push_str(glue);
        }
        text.push_str(words);
    }
    text.replace("<entity>", entity)
}

/// Word one step of a push refusal. `before` and `after` are the steps around it, which fix the
/// connecting words. Returns the glue that joins the step to the one before it, and the words.
fn refusal_step_text(
    step: &push::PushStep,
    before: &[push::PushStep],
    after: &[push::PushStep],
) -> (&'static str, &'static str) {
    use push::PushStep::*;
    match step {
        InspectServerCopy if before.contains(&RecordBaseline) => (
            " ",
            "look at the server's copy with `twaco entity diff <entity>`,",
        ),
        InspectServerCopy if after.contains(&RecordBaseline) => (
            " ",
            "inspect `twaco entity diff <entity>` (or `twaco entity get <entity>`),",
        ),
        InspectServerCopy => (" ", "inspect `twaco entity diff <entity>`,"),
        PullServerCopy => (" ", "then `twaco entity pull <entity> --apply`"),
        ForceOverwrite if before.contains(&DeploySetsEncryptedValue) => {
            (", ", "or pass --force and set it again yourself")
        }
        ForceOverwrite => (" ", "or overwrite it with --force --apply"),
        RecordBaseline if before.is_empty() => (
            " ",
            "if the repository and the server agree, `twaco entity status <entity> --record` records \
             a baseline under the current policy; otherwise",
        ),
        RecordBaseline => (
            "; ",
            "once both sides agree, `twaco entity status <entity> --record` records the baseline",
        ),
        DeploySetsEncryptedValue => (
            " ",
            "`twaco deploy` sets it again through its deploy hook",
        ),
    }
}

/// Word one recovery step of a failed push with CLI commands and flags.
pub(crate) fn recovery_step_text(step: &push::RecoveryStep) -> String {
    use push::RecoveryStep::*;
    match step {
        PushEntity { entity } => format!("`twaco entity push {entity} --apply`"),
        Deploy => "`twaco deploy --apply`".to_string(),
        CheckStatus { entity } => format!("`twaco entity status {entity}`"),
        CheckStatusAndDiff { entity } => {
            format!("`twaco entity status {entity}` and `twaco entity diff {entity}`")
        }
        ShowKeptCopy { entity } | InspectDiff { entity } => {
            format!("`twaco entity diff {entity}`")
        }
        AdoptServerExport => "`twaco adopt <export.xml> --apply`".to_string(),
        ForcePush { entity } => format!("`twaco entity push {entity} --force --apply`"),
    }
}

/// The reason beside an already-selected `--force`. A refusal with no short form keeps its full text.
pub(crate) fn forced_reason(refusal: &push::Refusal, entity: &str) -> String {
    match refusal {
        push::Refusal::EncryptedServerOwned { .. } => refusal_text(refusal, entity),
        _ => refusal.short_reason(),
    }
}

fn push_json(
    result: Result<commands::push::PushOutcome, commands::push::PushCommandError>,
    force: bool,
) -> (serde_json::Value, u8) {
    use serde_json::json;
    match result {
        Ok(commands::push::PushOutcome::Plan {
            entity,
            decision,
            server_owned,
            ..
        }) => {
            let owned = if matches!(decision, push::Decision::Create) {
                Vec::new()
            } else {
                server_owned
            };
            let code = if !force && matches!(decision, push::Decision::Refuse(_)) {
                DRIFT
            } else {
                OK
            };
            let mut value = json!({"entity":entity.to_string(),"dry_run":true,"force":force,"server_owned":owned});
            value
                .as_object_mut()
                .expect("push result is an object")
                .extend(decision.json_fields());
            (value, code)
        }
        Ok(commands::push::PushOutcome::Applied {
            entity,
            result,
            server_owned,
            backup,
            ..
        }) => {
            let owned = if matches!(result, push::Outcome::Pushed { created: true }) {
                Vec::new()
            } else {
                server_owned
            };
            let code = if matches!(result, push::Outcome::Refused(_)) {
                DRIFT
            } else {
                OK
            };
            let mut value = json!({"entity":entity.to_string(),"dry_run":false,"server_owned":owned,"backup":backup});
            value
                .as_object_mut()
                .expect("push result is an object")
                .extend(result.json_fields());
            (value, code)
        }
        Err(error) => (
            json!({"ok":false,"error":error.describe(Some(&recovery_step_text)),"backup":error.backup()}),
            FAILED,
        ),
    }
}

/// `twaco entity delete <name>...|--renamed`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct EntityDelete {
    #[arg(long = "renamed")]
    pub(crate) renamed: bool,
    /// Deprecated: the two acknowledgements below, with a warning.
    #[arg(long = "force")]
    pub(crate) force: bool,
    #[arg(long = "allow-repository-defined")]
    pub(crate) allow_repository_defined: bool,
    #[arg(long = "allow-outside-dependents")]
    pub(crate) allow_outside_dependents: bool,
    #[arg(long = "allow-file-repository-data-loss")]
    pub(crate) allow_file_repository_data_loss: bool,
    #[command(flatten)]
    pub(crate) apply: Apply,
    #[arg(long = "no-backup")]
    pub(crate) no_backup: bool,
    #[command(flatten)]
    pub(crate) profile: Profile,
    #[command(flatten)]
    pub(crate) json: Json,
    #[arg(id = "operands", value_name = "operand")]
    pub(crate) operands: Vec<String>,
}

/// Delete server entities in dependency-safe order. Planning is read-only. A plan or an apply
/// that holds a refusal or a failed confirmation exits 2; an apply attempts the rest first.
pub(crate) fn entity_delete_cmd(solution: &Solution, args: &EntityDelete) -> u8 {
    let (acknowledged, force_used) = entity::delete::Acknowledged {
        repository_defined: args.allow_repository_defined,
        outside_dependents: args.allow_outside_dependents,
        file_repository_data_loss: args.allow_file_repository_data_loss,
    }
    .with_force(args.force);
    if force_used {
        errln!("{} {}", style::prefix(), entity_delete_force_deprecation());
    }
    let request = commands::delete::EntityDeleteRequest {
        entities: args.operands.clone(),
        renamed: args.renamed,
        mode: if args.apply.apply {
            Mode::Apply
        } else {
            Mode::Plan
        },
        acknowledgements: acknowledged,
        legacy_force_used: force_used,
        backup: !args.no_backup,
        profile: args.profile.name().to_string(),
    };
    let mut notices = commands::Notices::default();
    let result = commands::delete::execute(solution, &request, server::Client::new, &mut notices);
    print_notices(&notices);
    let outcome = match result {
        Ok(outcome) => outcome,
        Err(error) => {
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    let (report, date, apply) = match outcome {
        commands::delete::EntityDeleteOutcome::Plan { report, .. } => (report, None, false),
        commands::delete::EntityDeleteOutcome::Applied { report, date, .. } => {
            (report, Some(date), true)
        }
    };
    if args.json.json {
        let key = if apply { "applied" } else { "plan" };
        let value = serde_json::json!({ (key): true, "ok": report.ok(), "entities": report.entities, "dependency_limit": report.dependency_limit, "backup": report.backup });
        outln!(
            "{}",
            serde_json::to_string_pretty(&value).expect("delete report serialises")
        );
    } else {
        outln!("{}:", if apply { "applied" } else { "plan" });
        for (at, entity) in report.entities.iter().enumerate() {
            outln!(
                "  {}. {}/{}  {:?}  {}",
                at + 1,
                entity.collection,
                entity.name,
                entity.status,
                entity.method
            );
            for (code, refusal) in entity.refusal_pairs() {
                outln!("     refused [{}]: {refusal}", code.as_str());
            }
            for dependent in &entity.dependents {
                outln!(
                    "     dependent: {}/{}",
                    dependent.collection,
                    dependent.name
                );
            }
            for warning in &entity.warnings {
                outln!("     warning: {warning}");
            }
            if let Some(error) = &entity.error {
                outln!("     failed: {error}");
            }
        }
        outln!("limit: {}", report.dependency_limit);
        if let Some(dir) = &report.backup {
            outln!("backup: the server's copies were saved to {dir}; `twaco entity restore` puts them back");
        }
        if !apply {
            outln!("dry run: nothing was deleted; pass --apply to delete");
        } else if report.ledger_changed {
            outln!(
                "rename ledger marked with {}",
                date.expect("an applied delete outcome has a date")
            );
        }
    }
    if report.ok() {
        OK
    } else {
        FAILED
    }
}

pub(crate) fn entity_delete_force_deprecation() -> &'static str {
    entity::delete::FORCE_DEPRECATION
}

/// `twaco entity restore [<set> [<entity>...]]`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct EntityRestore {
    #[command(flatten)]
    pub(crate) apply: Apply,
    #[command(flatten)]
    pub(crate) profile: Profile,
    #[command(flatten)]
    pub(crate) json: Json,
    #[arg(id = "operands", value_name = "operand")]
    pub(crate) operands: Vec<String>,
}

/// List backup sets, or plan (and with --apply perform) importing one back.
pub(crate) fn entity_restore_cmd(solution: &Solution, args: &EntityRestore) -> u8 {
    let json = args.json.json;
    let request = commands::restore::RestoreRequest {
        set: args.operands.first().cloned(),
        only: args.operands.iter().skip(1).cloned().collect(),
        mode: if args.apply.apply {
            Mode::Apply
        } else {
            Mode::Plan
        },
        profile: args.profile.name().to_string(),
    };
    let mut notices = commands::Notices::default();
    let outcome =
        match commands::restore::execute(solution, &request, server::Client::new, &mut notices) {
            Ok(outcome) => outcome,
            Err(error) => {
                print_notices(&notices);
                errln!("{} {error}", style::prefix());
                return FAILED;
            }
        };
    print_notices(&notices);
    let (set, report, apply) = match outcome {
        commands::restore::RestoreOutcome::Sets { sets, .. } => {
            if json {
                let value = serde_json::json!({ "sets": sets.iter().map(|set| serde_json::json!({
                "id": set.id, "created": set.manifest.created, "reason": set.manifest.reason, "entities": set.manifest.entities.len(),
            })).collect::<Vec<_>>() });
                outln!(
                    "{}",
                    serde_json::to_string_pretty(&value).expect("sets serialise")
                );
            } else if sets.is_empty() {
                outln!("no backup sets under {}", backup::DIR);
            } else {
                for set in &sets {
                    outln!(
                        "{}  {}  {} entit{}",
                        set.id,
                        set.manifest.reason,
                        set.manifest.entities.len(),
                        if set.manifest.entities.len() == 1 {
                            "y"
                        } else {
                            "ies"
                        }
                    );
                }
            }
            return OK;
        }
        commands::restore::RestoreOutcome::Plan { set, entities, .. } => (set, entities, false),
        commands::restore::RestoreOutcome::Applied { set, entities, .. } => (set, entities, true),
    };
    if json {
        let value = serde_json::json!({ (if apply { "applied" } else { "plan" }): true, "set": set.id, "entities": report });
        outln!(
            "{}",
            serde_json::to_string_pretty(&value).expect("restore report serialises")
        );
    } else {
        outln!("{} of {}:", if apply { "applied" } else { "plan" }, set.id);
        for entry in &report {
            outln!("  {}/{}  {:?}", entry.collection, entry.name, entry.status);
            if let Some(error) = &entry.error {
                outln!("     failed: {error}");
            }
        }
        if !apply {
            outln!("dry run: nothing was imported; pass --apply to restore");
        }
    }
    if report
        .iter()
        .any(|entry| entry.status == backup::Status::Failed)
    {
        FAILED
    } else {
        OK
    }
}

/// `twaco entity carry <old> <new>...|--renamed`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct EntityCarry {
    #[arg(long = "renamed")]
    pub(crate) renamed: bool,
    #[command(flatten)]
    pub(crate) apply: Apply,
    #[command(flatten)]
    pub(crate) detail: Detail,
    #[command(flatten)]
    pub(crate) profile: Profile,
    #[command(flatten)]
    pub(crate) json: Json,
    #[arg(id = "operands", value_name = "operand")]
    pub(crate) operands: Vec<String>,
}

/// Copy permissions from old entities to the ones that replaced them. A plan only reads; an apply
/// writes what differs and reports any failure as exit 2 after attempting the rest. Only an apply
/// that reads the ledger's pending entries writes the workspace, and so takes its lock.
pub(crate) fn entity_carry_cmd(solution: &Solution, args: &EntityCarry) -> u8 {
    let pairs = match entity::carry::pairs_from_names(&args.operands) {
        Ok(pairs) => pairs,
        Err(error) => {
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    let request = commands::carry::CarryRequest {
        pairs,
        renamed: args.renamed,
        mode: if args.apply.apply {
            Mode::Apply
        } else {
            Mode::Plan
        },
        detail: args.detail.detail,
        profile: args.profile.name().to_string(),
        lock_label: "entity carry",
    };
    let mut notices = commands::Notices::default();
    let outcome =
        match commands::carry::execute(solution, &request, server::Client::new, &mut notices) {
            Ok(outcome) => outcome,
            Err(error) => {
                print_notices(&notices);
                errln!("{} {error}", style::prefix());
                return FAILED;
            }
        };
    print_notices(&notices);
    let (report, apply, date) = match outcome {
        commands::carry::CarryOutcome::Plan { report, .. } => (report, false, None),
        commands::carry::CarryOutcome::Applied { report, date, .. } => (report, true, Some(date)),
    };
    if args.json.json {
        let key = if apply { "applied" } else { "plan" };
        let value =
            serde_json::json!({ (key): true, "ok": report.ok(), "entities": report.entities });
        outln!(
            "{}",
            serde_json::to_string_pretty(&value).expect("carry report serialises")
        );
    } else {
        outln!("{}:", if apply { "applied" } else { "plan" });
        for entity in &report.entities {
            let kinds = if entity.kinds.is_empty() {
                String::new()
            } else {
                format!("  [{}]", entity.kinds.join(", "))
            };
            outln!(
                "  {}/{} -> {}  {:?}{kinds}",
                entity.collection,
                entity.old,
                entity.new,
                entity.status
            );
            if let Some(count) = entity.differences {
                outln!("     the platform reports {count} difference(s) between them");
            }
            if let Some(error) = &entity.error {
                outln!("     failed: {error}");
            }
        }
        if !apply {
            outln!("dry run: nothing was written; pass --apply to carry");
        } else if report.ledger_changed {
            outln!(
                "rename ledger marked with {}",
                date.expect("an applied carry has a date")
            );
        }
    }
    if report.ok() {
        OK
    } else {
        FAILED
    }
}

/// `twaco permissions <command>`.
#[derive(Debug, clap::Subcommand)]
pub(crate) enum Permissions {
    Init(PermissionsInit),
    Audit(PermissionsAudit),
    Apply(PermissionsApply),
    Diff(PermissionsDiff),
    Push(PermissionsPush),
}

impl Permissions {
    /// The command's [`USAGE`](super::spec::USAGE) path.
    pub(crate) fn path(&self) -> &'static str {
        match self {
            Permissions::Init(_) => "permissions init",
            Permissions::Audit(_) => "permissions audit",
            Permissions::Apply(_) => "permissions apply",
            Permissions::Diff(_) => "permissions diff",
            Permissions::Push(_) => "permissions push",
        }
    }
}

/// `twaco permissions diff <name>...|--all`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct PermissionsDiff {
    #[command(flatten)]
    pub(crate) selection: Selection,
    #[command(flatten)]
    pub(crate) project: Project,
    #[command(flatten)]
    pub(crate) profile: Profile,
    #[command(flatten)]
    pub(crate) json: Json,
}

/// `twaco permissions push <name>...|--all|--platform`: what diff takes, and how to push.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct PermissionsPush {
    #[command(flatten)]
    pub(crate) diff: PermissionsDiff,
    #[arg(long = "platform")]
    pub(crate) platform: bool,
    #[command(flatten)]
    pub(crate) apply: Apply,
}

/// `twaco permissions audit [--server]`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct PermissionsAudit {
    #[command(flatten)]
    pub(crate) project: Project,
    #[arg(long = "server")]
    pub(crate) server: bool,
    #[command(flatten)]
    pub(crate) profile: Profile,
    #[command(flatten)]
    pub(crate) detail: Detail,
    #[command(flatten)]
    pub(crate) json: Json,
}

/// `twaco permissions apply`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct PermissionsApply {
    #[command(flatten)]
    pub(crate) project: Project,
    #[command(flatten)]
    pub(crate) apply: Apply,
    #[command(flatten)]
    pub(crate) detail: Detail,
    #[command(flatten)]
    pub(crate) json: Json,
}

/// `twaco permissions init [--from-helper]`.
#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct PermissionsInit {
    #[command(flatten)]
    pub(crate) project: Project,
    #[arg(long = "from-helper")]
    pub(crate) from_helper: bool,
    #[command(flatten)]
    pub(crate) apply: Apply,
    #[command(flatten)]
    pub(crate) json: Json,
}

/// Compare entity permissions with the server's (`permissions diff`), or make them the
/// repository's (`permissions push`). A diff exits 1 when any entity differs, like a check; a push
/// is a plan without `--apply`, and an applied push that fails anywhere exits 2.
pub(crate) fn permissions_cmd(
    solution: &Solution,
    args: &PermissionsDiff,
    push_args: Option<&PermissionsPush>,
) -> u8 {
    let push = push_args.is_some();
    let apply = push_args.is_some_and(|push| push.apply.apply);
    if push_args.is_some_and(|push| push.platform) {
        if args.selection.all || !args.selection.operands.is_empty() {
            errln!(
                "{} --platform pushes the policy's platform entries; push entities separately",
                style::prefix()
            );
            return FAILED;
        }
        return permissions_platform_cmd(solution, args, apply);
    }
    let request = commands::permissions::PermissionsRequest {
        target: if args.selection.all {
            commands::status::StatusTarget::All
        } else {
            commands::status::StatusTarget::Names(args.selection.operands.clone())
        },
        project: args.project.project.clone(),
        mode: if apply { Mode::Apply } else { Mode::Plan },
        profile: args.profile.name().to_string(),
        lock_label: "permissions push",
    };
    let mut notices = commands::Notices::default();
    let outcome = match commands::permissions::execute_with_progress(
        solution,
        &request,
        server::Client::new,
        &mut notices,
        &super::progress::reporter(),
    ) {
        Ok(outcome) => outcome,
        Err(error) => {
            print_notices(&notices);
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    print_notices(&notices);
    let report = &outcome.report;
    if args.json.json {
        let value = serde_json::json!({
            "applied": report.applied,
            "entities": report.entities,
            "recorded": outcome.recorded,
        });
        outln!(
            "{}",
            serde_json::to_string_pretty(&value).expect("permissions report serialises")
        );
    } else {
        let mut counts = Vec::new();
        for status in [
            twaco::core::permissions::Status::Same,
            twaco::core::permissions::Status::Differs,
            twaco::core::permissions::Status::Pushed,
            twaco::core::permissions::Status::NotOnServer,
            twaco::core::permissions::Status::Unmanaged,
            twaco::core::permissions::Status::NotChecked,
            twaco::core::permissions::Status::Failed,
        ] {
            let count = report.count(status);
            if count > 0 {
                counts.push(format!("{count} {}", status.label()));
            }
        }
        outln!(
            "{} entit{}: {}",
            report.entities.len(),
            if report.entities.len() == 1 {
                "y"
            } else {
                "ies"
            },
            counts.join(", ")
        );
        for entity in &report.entities {
            if entity.differences.is_empty() && entity.error.is_none() && entity.notes.is_empty() {
                continue;
            }
            outln!(
                "{}/{}  {}",
                entity.collection,
                entity.name,
                entity.status.label()
            );
            for difference in &entity.differences {
                outln!("  {difference}");
            }
            for note in &entity.notes {
                outln!("  note: {note}");
            }
            if let Some(error) = &entity.error {
                outln!("  failed: {error}");
            }
        }
        if let Some(recorded) = outcome.recorded {
            outln!(
                "baseline recorded for {recorded} pushed entit{} now matching the server",
                if recorded == 1 { "y" } else { "ies" }
            );
        }
        let differs = report.count(twaco::core::permissions::Status::Differs);
        if !push && differs > 0 {
            outln!(
                "an import never removes a grant or changes the server's allow/deny; \
                 `twaco permissions push` reconciles target XML grants; deploy the named PermissionGroup for derived grants"
            );
        } else if push && !report.applied && differs > 0 {
            outln!("dry run: nothing was written; pass --apply to push");
        }
    }
    if report.count(twaco::core::permissions::Status::Failed) > 0
        || (report.applied && report.count(twaco::core::permissions::Status::NotOnServer) > 0)
    {
        FAILED
    } else if !push && report.count(twaco::core::permissions::Status::Differs) > 0 {
        DRIFT
    } else {
        OK
    }
}

/// Audit each project's permission policy against its entity XML (`permissions audit`). Exits 1
/// when any finding is an error, like a check.
pub(crate) fn permissions_audit_cmd(solution: &Solution, args: &PermissionsAudit) -> u8 {
    use twaco::core::permissions::audit::Severity;
    let request = commands::permissions::AuditRequest {
        project: args.project.project.clone(),
        server: args.server.then(|| args.profile.name().to_string()),
    };
    let report = match commands::permissions::execute_audit_with_progress(
        solution,
        &request,
        server::Client::new,
        &super::progress::reporter(),
    ) {
        Ok(report) => report,
        Err(error) => {
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    let detail = args.detail.detail;
    if args.json.json {
        let mut value = serde_json::to_value(&report).expect("audit report serialises");
        if !detail {
            for project in value["projects"].as_array_mut().into_iter().flatten() {
                for finding in project["findings"].as_array_mut().into_iter().flatten() {
                    if let Some(object) = finding.as_object_mut() {
                        object.remove("details");
                    }
                }
            }
        }
        outln!(
            "{}",
            serde_json::to_string_pretty(&value).expect("audit report serialises")
        );
    } else {
        for project in &report.projects {
            let mut counts = Vec::new();
            for severity in [Severity::Error, Severity::Warning, Severity::Note] {
                let count = project.count(severity);
                if count > 0 {
                    counts.push(format!(
                        "{count} {}{}",
                        severity.label(),
                        if count == 1 { "" } else { "s" }
                    ));
                }
            }
            let mode = match &project.helper {
                Some(helper) => format!("helper mode, {helper}"),
                None => "plain mode".to_string(),
            };
            outln!(
                "{} ({mode}): {} entities, {}",
                project.project,
                project.entities,
                if counts.is_empty() {
                    "as the policy says".to_string()
                } else {
                    counts.join(", ")
                }
            );
            for finding in &project.findings {
                outln!("  {finding}");
                if detail {
                    for line in &finding.details {
                        outln!("      {line}");
                    }
                }
            }
        }
        if !report.without_policy.is_empty() {
            outln!(
                "without a permissions.toml: {}",
                report.without_policy.join(", ")
            );
        }
        if !detail
            && report
                .projects
                .iter()
                .any(|p| p.findings.iter().any(|f| !f.details.is_empty()))
        {
            outln!("--detail lists every grant behind a finding");
        }
    }
    if report.count(Severity::Error) > 0 {
        DRIFT
    } else {
        OK
    }
}

/// Write each project's permission policy into its entity XML (`permissions apply`); a plan
/// unless `--apply`.
pub(crate) fn permissions_apply_cmd(solution: &Solution, args: &PermissionsApply) -> u8 {
    let request = commands::permissions::ApplyRequest {
        project: args.project.project.clone(),
        mode: if args.apply.apply {
            Mode::Apply
        } else {
            Mode::Plan
        },
        lock_label: "permissions apply",
    };
    let mut notices = commands::Notices::default();
    let outcome = match commands::permissions::execute_apply_with_progress(
        solution,
        &request,
        &mut notices,
        &super::progress::reporter(),
    ) {
        Ok(outcome) => outcome,
        Err(error) => {
            print_notices(&notices);
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    print_notices(&notices);
    let detail = args.detail.detail;
    let plan = &outcome.plan;
    if args.json.json {
        let mut value = serde_json::to_value(plan).expect("apply plan serialises");
        if !detail {
            for project in value["projects"].as_array_mut().into_iter().flatten() {
                for change in project["changes"].as_array_mut().into_iter().flatten() {
                    if let Some(object) = change.as_object_mut() {
                        object.remove("details");
                    }
                }
                for finding in project["remaining"].as_array_mut().into_iter().flatten() {
                    if let Some(object) = finding.as_object_mut() {
                        object.remove("details");
                    }
                }
            }
        }
        value["applied"] = serde_json::json!(outcome.applied);
        outln!(
            "{}",
            serde_json::to_string_pretty(&value).expect("apply plan serialises")
        );
        return if plan.remaining_errors() > 0 {
            DRIFT
        } else {
            OK
        };
    }
    for project in &plan.projects {
        let mode = match &project.helper {
            Some(helper) => format!("helper mode, {helper}"),
            None => "plain mode".to_string(),
        };
        let (added, removed) = project
            .changes
            .iter()
            .fold((0, 0), |(a, r), c| (a + c.added, r + c.removed));
        if project.changes.is_empty() {
            outln!(
                "{} ({mode}): the entity XML is as the policy says",
                project.project
            );
        } else {
            outln!(
                "{} ({mode}): {} file{}, {added} grant{} added, {removed} removed",
                project.project,
                project.changes.len(),
                if project.changes.len() == 1 { "" } else { "s" },
                if added == 1 { "" } else { "s" },
            );
        }
        for change in &project.changes {
            let mut sets: Vec<&str> = change.sets.iter().map(|kind| kind.label()).collect();
            if change.helper {
                sets.push(if change.entity.starts_with("DataShapes/") {
                    "helper columns"
                } else {
                    "helper tables"
                });
            }
            outln!(
                "  {}  {}  +{} -{}",
                change.entity,
                sets.join(", "),
                change.added,
                change.removed
            );
            if detail {
                for line in &change.details {
                    outln!("      {line}");
                }
            }
        }
        if !project.remaining.is_empty() {
            outln!("  left for you (`permissions audit` explains):");
            for finding in &project.remaining {
                outln!("    {finding}");
            }
        }
    }
    let changed = plan.changes().count();
    if changed > 0 {
        if outcome.applied {
            outln!(
                "wrote {changed} file{}; deploy them, then `twaco permissions push` removes on the server what an import cannot",
                if changed == 1 { "" } else { "s" }
            );
        } else {
            outln!("dry run: nothing was written; pass --apply to write");
        }
    }
    if plan.remaining_errors() > 0 {
        DRIFT
    } else {
        OK
    }
}

/// Add the policies' platform grants and memberships the server lacks (`permissions push
/// --platform`); a plan unless `--apply`. Exits 2 when anything failed.
fn permissions_platform_cmd(solution: &Solution, args: &PermissionsDiff, apply: bool) -> u8 {
    use twaco::core::permissions::platform::State;
    let request = commands::permissions::PlatformRequest {
        project: args.project.project.clone(),
        mode: if apply { Mode::Apply } else { Mode::Plan },
        profile: args.profile.name().to_string(),
    };
    let report = match commands::permissions::execute_platform_with_progress(
        solution,
        &request,
        server::Client::new,
        &super::progress::reporter(),
    ) {
        Ok(report) => report,
        Err(error) => {
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    if args.json.json {
        outln!(
            "{}",
            serde_json::to_string_pretty(&report).expect("platform report serialises")
        );
    } else {
        let counts: Vec<String> = [
            State::Present,
            State::Missing,
            State::Added,
            State::Skipped,
            State::Failed,
        ]
        .into_iter()
        .filter(|state| report.count(*state) > 0)
        .map(|state| format!("{} {}", report.count(state), state.label()))
        .collect();
        outln!(
            "{} platform grant(s) and membership(s): {}",
            report.items.len(),
            if counts.is_empty() {
                "none in any policy".to_string()
            } else {
                counts.join(", ")
            }
        );
        for item in &report.items {
            if item.state == State::Present {
                continue;
            }
            out!(
                "  {:<8} {} {}: {}",
                item.state.label(),
                item.entity,
                item.what,
                item.group
            );
            match &item.error {
                Some(error) => outln!(" ({error})"),
                None => outln!(),
            }
        }
        if !report.applied && report.count(State::Missing) > 0 {
            outln!("dry run: nothing was written; pass --apply to add what is missing (nothing is ever removed)");
        }
    }
    if report.count(State::Failed) > 0 {
        FAILED
    } else {
        OK
    }
}

/// Draft a permissions.toml for each project without one (`permissions init`); prints the drafts
/// unless `--apply` writes them.
pub(crate) fn permissions_init_cmd(solution: &Solution, args: &PermissionsInit) -> u8 {
    let request = commands::permissions::InitRequest {
        project: args.project.project.clone(),
        from_helper: args.from_helper,
        mode: if args.apply.apply {
            Mode::Apply
        } else {
            Mode::Plan
        },
        lock_label: "permissions init",
    };
    let mut notices = commands::Notices::default();
    let outcome = match commands::permissions::execute_init(solution, &request, &mut notices) {
        Ok(outcome) => outcome,
        Err(error) => {
            print_notices(&notices);
            errln!("{} {error}", style::prefix());
            return FAILED;
        }
    };
    print_notices(&notices);
    if args.json.json {
        let drafts: Vec<serde_json::Value> = outcome
            .drafts
            .iter()
            .map(|draft| {
                serde_json::json!({
                    "project": draft.project,
                    "path": draft.path.display().to_string(),
                    "source": draft.source,
                    "text": draft.text,
                    "notes": draft.notes,
                })
            })
            .collect();
        outln!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "written": outcome.written,
                "drafts": drafts,
            }))
            .expect("drafts serialise")
        );
        return OK;
    }
    for draft in &outcome.drafts {
        if outcome.written {
            outln!("wrote {} (from {})", draft.path.display(), draft.source);
        } else {
            outln!("# {} would be:\n{}", draft.path.display(), draft.text);
        }
        for note in &draft.notes {
            outln!("  note: {note}");
        }
    }
    if outcome.written {
        outln!(
            "`twaco permissions audit` checks it; `permissions apply` changes nothing but what the notes name"
        );
    } else if !outcome.drafts.is_empty() {
        outln!("dry run: nothing was written; pass --apply to write the drafts");
    }
    OK
}

#[derive(Debug, clap::Args)]
#[group(skip)]
pub(crate) struct EntitySet {
    #[arg(long = "description", value_name = "text")]
    pub(crate) description: Option<String>,
    #[arg(long = "icon", value_name = "image")]
    pub(crate) icon: Option<String>,
    #[command(flatten)]
    pub(crate) apply: Apply,
    #[command(flatten)]
    pub(crate) json: Json,
    #[arg(id = "operands", value_name = "operand")]
    pub(crate) operands: Vec<String>,
}

impl EntitySet {
    pub(crate) fn edit(&self) -> super::entity_edit::Edit {
        let found = match self.operands.as_slice() {
            [entity] => Ok((
                entity.clone(),
                entity::edit::Action::EntitySet {
                    description: self.description.clone(),
                    icon: self.icon.clone(),
                },
            )),
            _ => Err("entity set needs one <entity>".into()),
        };
        super::entity_edit::Edit::new(found, &self.apply, &self.json)
    }
}
