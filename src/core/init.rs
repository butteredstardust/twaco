//! `twaco init`: propose a `twaco.toml` for a repository that has none.
//!
//! Everything is read from the repository rather than asked. Projects come from the entities'
//! own `projectName`. A project's root is where its collection folders sit. The
//! sidecar root is a `src` found beside them. The script layout is the one the existing payloads
//! already use, so adopting twaco does not relayout a project that has not decided to.
//!
//! An entity file counts only when a folder above it is named after its own collection, as
//! `Things/X.xml` is. That keeps out bundles in `dist`, designer exports, and sidecar fragments,
//! which are XML too but not a project's source.

use super::{entity, fmt};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Folders never walked: tooling output, dependencies, and anything hidden.
const SKIPPED: [&str; 4] = ["target", "node_modules", "dist", "distribution-backend"];

#[derive(Debug, Default)]
pub struct Proposal {
    /// The proposed file.
    pub toml: String,
    /// What the proposal is based on, and what it could not decide.
    pub notes: Vec<String>,
    pub projects: usize,
}

#[derive(Default)]
struct Found {
    /// Entity count per candidate root. More than one root means the project is split.
    roots: BTreeMap<PathBuf, usize>,
    /// Payloads that start indented, and payloads that start flush left.
    indented: usize,
    flush: usize,
}

pub fn propose(root: &Path) -> Proposal {
    let mut files = Vec::new();
    walk(root, &mut files);
    let files = files
        .into_iter()
        .filter_map(|path| std::fs::read(&path).ok().map(|bytes| (path, bytes)))
        .collect();
    propose_files(root, files)
}

/// Propose a configuration from entity files that are about to exist.  Keeping this beside the
/// on-disk walker makes `init --from-server` and ordinary `init` make precisely the same choice.
pub(crate) fn propose_files(root: &Path, files: Vec<(PathBuf, Vec<u8>)>) -> Proposal {
    let mut projects: BTreeMap<String, Found> = BTreeMap::new();
    let mut scripts = Vec::new();
    let mut undeclared = 0usize;
    for (path, bytes) in files {
        let Ok(info) = entity::parse(&bytes) else {
            continue;
        };
        let Some(collection_dir) = path.ancestors().skip(1).find(|dir| {
            dir.file_name()
                .is_some_and(|n| n == info.collection.as_str())
        }) else {
            continue;
        };
        let project_root = collection_dir.parent().unwrap_or(root).to_path_buf();
        if info.project.is_empty() {
            undeclared += 1;
            continue;
        }
        let found = projects.entry(info.project).or_default();
        *found.roots.entry(project_root).or_default() += 1;
        let payloads = code_payloads(&bytes);
        let (indented, flush) = payload_layout(&payloads);
        found.indented += indented;
        found.flush += flush;
        scripts.extend(payloads);
    }

    let mut proposal = Proposal {
        projects: projects.len(),
        ..Proposal::default()
    };
    if projects.is_empty() {
        proposal.notes.push(format!(
            "no entity files found under {}: an entity must sit in a folder named after its collection, such as Things/",
            root.display()
        ));
        return proposal;
    }
    let relative = |path: &Path| -> String {
        let text = path
            .strip_prefix(root)
            .unwrap_or(path)
            .display()
            .to_string()
            .replace('\\', "/");
        if text.is_empty() {
            ".".to_string()
        } else {
            text
        }
    };

    // The sidecar root: one `src` beside a project's collections, shared by the solution.
    let mut src_roots: Vec<String> = projects
        .values()
        .filter_map(|found| {
            found
                .roots
                .iter()
                .max_by_key(|(_, n)| **n)
                .map(|(r, _)| r.join("src"))
        })
        .filter(|src| src.is_dir())
        .map(|src| relative(&src))
        .collect();
    src_roots.sort();
    src_roots.dedup();
    let src = match src_roots.as_slice() {
        [] => {
            proposal.notes.push(
                "no sidecar folder found; src is the default, `src` at the repository root"
                    .to_string(),
            );
            "src".to_string()
        }
        [one] => one.clone(),
        several => {
            proposal.notes.push(format!(
                "several sidecar folders ({}); twaco keeps one per solution, and the first is proposed",
                several.join(", ")
            ));
            several[0].clone()
        }
    };

    let (indented, flush) = projects.values().fold((0, 0), |(i, f), found| {
        (i + found.indented, f + found.flush)
    });
    let indent = indented > flush;
    proposal.notes.push(format!(
        "script payloads: {indented} indented, {flush} flush left, so indent_cdata_payload = {indent}{}",
        if indent { " (a compatibility layout)" } else { "" }
    ));
    let survey = fmt::survey(scripts.iter().map(String::as_str));
    let script_indent = survey.majority_indent().map_or(4, |(width, _, _)| width);
    let script_quote = survey
        .majority_quote()
        .map_or(super::config::QuoteStyle::Double, |(style, _, _)| style);
    proposal
        .notes
        .push(script_style_note(&survey, script_indent, script_quote));
    if undeclared > 0 {
        proposal.notes.push(format!(
            "{undeclared} entity file(s) declare no projectName and belong to no project"
        ));
    }
    proposal.notes.push(
        "not proposed, because the files cannot say: which services legitimately override an inherited \
         definition. `twaco check` names each one it finds; list them in [validate] inherited_overrides"
            .to_string(),
    );
    proposal.notes.push(
        "lint preset: platform-v1, today's gates without formatting and code order (adopted code keeps its own style); opt into the house style with `extends = [\"house-v1\"]` and `twaco fmt`".to_string(),
    );

    let name = projects.keys().next().cloned().unwrap_or_default();
    let mut toml = format!(
        "# Proposed by `twaco init`. Read it before committing it.\n\n[solution]\nname = {}\nsrc = {}\n\n[format]\nindent_cdata_payload = {indent}\n\n[format.script]\nindent_width = {script_indent}\nquote_style = \"{}\"\n\n[lint]\nextends = [\"platform-v1\"]\n",
        quote(&name),
        quote(&src),
        fmt::quote_name(script_quote)
    );
    for (project, found) in &projects {
        let (main_root, count) = found
            .roots
            .iter()
            .max_by_key(|(_, n)| **n)
            .expect("a project has a root");
        if found.roots.len() > 1 {
            let others: Vec<String> = found
                .roots
                .keys()
                .filter(|r| *r != main_root)
                .map(|r| relative(r))
                .collect();
            proposal.notes.push(format!(
                "{project}: {count} entities under {}, and more under {}; only the first root is proposed",
                relative(main_root),
                others.join(", ")
            ));
        }
        toml.push_str(&format!(
            "\n[[project]]\nname = {}\nroot = {}\n",
            quote(project),
            quote(&relative(main_root))
        ));
    }
    if projects.len() > 1 {
        toml.push_str("\n# Deploy order is not something the files can say. If a project imports after another,\n# give it depends_on = [\"<that project>\"].\n");
    }
    proposal.toml = toml;
    proposal
}

/// Whether the initialisation walk sees a source entity.  This deliberately shares ordinary
/// init's definition: arbitrary XML beside a repository is not a source entity.
pub fn has_entity_files(root: &Path) -> bool {
    let mut files = Vec::new();
    walk(root, &mut files);
    files.into_iter().any(|path| {
        let Ok(bytes) = std::fs::read(&path) else {
            return false;
        };
        let Ok(info) = entity::parse(&bytes) else {
            return false;
        };
        path.ancestors().skip(1).any(|dir| {
            dir.file_name()
                .is_some_and(|name| name == info.collection.as_str())
        })
    })
}

fn quote(text: &str) -> String {
    toml::Value::String(text.to_string()).to_string()
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if !name.starts_with('.') && !SKIPPED.contains(&name.as_str()) {
                walk(&path, out);
            }
        } else if kind.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("xml"))
        {
            out.push(path);
        }
    }
}

/// How many service script payloads in a document start indented, and how many flush left, by
/// their first non-blank line.
fn code_payloads(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut payloads = Vec::new();
    let mut rest = text.as_ref();
    while let Some(at) = rest.find("<code>") {
        rest = &rest[at + "<code>".len()..];
        let Some(open) = rest.find("<![CDATA[") else {
            break;
        };
        // The CDATA must belong to this <code>, not a later element.
        if rest[..open].contains('<') {
            continue;
        }
        let body = &rest[open + "<![CDATA[".len()..];
        let payload = &body[..body.find("]]>").unwrap_or(body.len())];
        payloads.push(payload.to_string());
    }
    payloads
}

fn payload_layout(payloads: &[String]) -> (usize, usize) {
    let (mut indented, mut flush) = (0, 0);
    for payload in payloads {
        if let Some(line) = payload.lines().find(|l| !l.trim().is_empty()) {
            if line.starts_with([' ', '\t']) {
                indented += 1;
            } else {
                flush += 1;
            }
        }
    }
    (indented, flush)
}

fn script_style_note(
    survey: &fmt::Survey,
    indent_width: u8,
    quote_style: super::config::QuoteStyle,
) -> String {
    let indent = match survey.majority_indent() {
        Some((width, count, determined)) => format!(
            "{count} of {determined} indented scripts use {width} spaces, so indent_width = {width}"
        ),
        None => format!(
            "no majority ({}); the default {indent_width} is proposed for indent_width",
            indent_counts(survey)
        ),
    };
    let quotes = match survey.majority_quote() {
        Some((style, count, determined)) => format!(
            "{count} of {determined} scripts with strings use {} quotes, so quote_style = \"{}\"",
            fmt::quote_name(style),
            fmt::quote_name(style)
        ),
        None => format!(
            "no majority ({}); the default \"{}\" is proposed for quote_style",
            quote_counts(survey),
            fmt::quote_name(quote_style)
        ),
    };
    let tabs = if survey.tabs == 0 {
        String::new()
    } else {
        format!("; {} use tabs, which twaco does not write", survey.tabs)
    };
    format!(
        "script style: {indent}; {quotes}{tabs}; line_width is not inferred; the default keeps lines unwrapped"
    )
}

fn indent_counts(survey: &fmt::Survey) -> String {
    if survey.indent.is_empty() {
        "no indented scripts".to_string()
    } else {
        survey
            .indent
            .iter()
            .map(|(width, count)| format!("{count} use {width} spaces"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn quote_counts(survey: &fmt::Survey) -> String {
    match (survey.double, survey.single) {
        (0, 0) => "no scripts with strings".to_string(),
        (double, single) => format!("{double} use double quotes, {single} use single quotes"),
    }
}

/// The files that route an agent to what it needs, for a solution of these projects: an
/// AGENTS.md whose first section is for people to fill in, and a CLAUDE.md pointing at it.
/// What twaco knows is in `twaco guide` and `twaco catalog`, so these stay short.
pub(crate) fn agent_files(solution_name: &str, projects: &[String]) -> [(&'static str, String); 2] {
    let name = if solution_name.is_empty() {
        projects.join(", ")
    } else {
        solution_name.to_string()
    };
    let listed: String = projects.iter().map(|p| format!("- `{p}`\n")).collect();
    let agents = format!(
        r#"# AGENTS.md

Guidance for coding agents working on {name}, a ThingWorx solution kept in source control
and managed with twaco. Read this file in full before changing anything.

## Project context

<!-- For people to fill in: what the solution is for, who uses it, where its data lives
     (DataTables, a database through a Thing, streams), the invariants that must hold, and
     which parts are fragile. An agent cannot derive these from the entities. -->

Projects, in deploy order (`twaco projects`):

{listed}
<!-- twaco:begin -->
## How to work here

- `twaco guide workflow`: how to change a service, deploy it, call it, and take a designer's
  drop. Follow it.
- `twaco guide --search <words>`: the ThingWorx platform's verified-live quirks, the
  service-code reference, and this repository's own documents. Search it before a live import,
  a hand-written mashup binding, a configuration-table change, or a service that touches JSON.
- Find before you grep: these read the repository and answer in one call what grepping XML
  takes many.
  - `twaco catalog <Entity>.<Service> --body`: a service's signature, where it comes from and
    its script; `twaco catalog <entity>` lists everything an entity can call.
  - `twaco impact <entity> --member <service>`: what depends on a service, property or field.
  - `twaco trace <Entity>.<Service>`: how each caller uses it (what sets each parameter, where
    each result field goes).
  - `twaco mashup describe <mashup>`: a mashup's widgets, data calls, bindings and events,
    without its XML.
  - `twaco entity status <entity>` and `twaco permissions diff <entity>`: how the repository
    and the server differ.
- New mashups start from a page spec, a YAML wireframe (`twaco guide page-specs`):
  `twaco new mashup <name> --spec <file>`, then edit `src/<Mashup>/page.yaml` and run
  `twaco mashup build <name>`; style with token presets
  (`twaco mashup tokens`), not hex values. Use `twaco mashup spec` before restructuring an
  existing mashup, and `mashup set` or recipes for small edits.
- `twaco check` before reporting a change complete. Then deploy only what changed and call
  the service; the gates check structure, never behaviour.
- Server writes plan unless given `--apply`; `twaco call` runs immediately.

## Create and change

{tasks}
<!-- twaco:end -->

## What we learned

<!-- Write here, or in docs/, what was expensive to find out about this solution: the next
     agent starts from these files, not from your conversation. Platform behaviour that is not
     specific to this solution belongs in a quirk instead. -->
"#,
        tasks = super::guide::TASKS
            .trim_start_matches("# Task index\n\n")
            .trim_end(),
    );
    let claude = "# CLAUDE.md\n\n<!-- twaco:begin -->\nRead `AGENTS.md` in full before making changes; `twaco guide tasks` is the task index and `twaco mcp` serves twaco tools.\n<!-- twaco:end -->\n".to_string();
    [("AGENTS.md", agents), ("CLAUDE.md", claude)]
}

const AGENT_BEGIN: &str = "<!-- twaco:begin -->";
const AGENT_END: &str = "<!-- twaco:end -->";

fn agent_block(text: &str) -> std::io::Result<Option<&str>> {
    let mut begin = None;
    let mut end = None;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        let slot = match trimmed {
            AGENT_BEGIN => Some(&mut begin),
            AGENT_END => Some(&mut end),
            _ => None,
        };
        if let Some(slot) = slot {
            if slot.is_some() {
                return Err(agent_marker_error());
            }
            *slot = Some(offset + line.find(trimmed).unwrap());
        }
        offset += line.len();
    }
    match (begin, end) {
        (None, None) => Ok(None),
        (Some(start), Some(end)) if end > start => Ok(Some(&text[start..end + AGENT_END.len()])),
        _ => Err(agent_marker_error()),
    }
}

fn agent_marker_error() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        "repair the incomplete or repeated twaco guidance markers before running `twaco init --agents`",
    )
}

/// Whether existing guidance is missing or differs from the block this version writes.
pub(crate) fn agent_guidance_stale(file: &str, text: &str) -> bool {
    let files = agent_files("", &[]);
    let Some((_, expected)) = files.iter().find(|(name, _)| *name == file) else {
        return false;
    };
    match agent_block(text) {
        Ok(Some(block)) => block.replace("\r\n", "\n") != agent_block(expected).unwrap().unwrap(),
        _ => true,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct AgentFileChange {
    pub file: &'static str,
    /// Created file, appended block, refreshed block, or unchanged block.
    pub action: &'static str,
}

/// Why `write_config` wrote nothing.
#[derive(Debug)]
pub enum WriteConfigError {
    /// A file or link already holds the name. It is left as it was.
    Exists,
    Io(std::io::Error),
}

/// Create `twaco.toml` at `path` from the proposal, never replacing what holds the name.
///
/// The file appears complete or not at all, so a failed write never blocks a retry.
pub fn write_config(path: &Path, proposal: &Proposal) -> Result<(), WriteConfigError> {
    super::workspace::atomic_create(path, proposal.toml.as_bytes()).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            WriteConfigError::Exists
        } else {
            WriteConfigError::Io(e)
        }
    })
}

/// Add or refresh only the marked guidance, preserving all other bytes and existing CRLF.
/// Validates both files before writing either, refusing incomplete, reversed or repeated markers.
pub fn write_agent_files(
    root: &Path,
    solution_name: &str,
    projects: &[String],
) -> std::io::Result<Vec<AgentFileChange>> {
    let planned = plan_agent_files(root, solution_name, projects)?;
    write_planned_agent_files(root, planned)
}

/// File name, new text, action, and the text the plan read (absent when the file was missing).
type PlannedAgentFile = (&'static str, Option<String>, &'static str, Option<String>);

/// Read both files and decide the new text of each. Writes nothing.
fn plan_agent_files(
    root: &Path,
    solution_name: &str,
    projects: &[String],
) -> std::io::Result<Vec<PlannedAgentFile>> {
    let mut planned = Vec::new();
    for (file, template) in agent_files(solution_name, projects) {
        let path = root.join(file);
        let result = (|| -> std::io::Result<_> {
            let mut original = None;
            let (text, action) = match std::fs::read_to_string(&path) {
                Ok(old) => {
                    original = Some(old.clone());
                    let newline = if old.contains("\r\n") { "\r\n" } else { "\n" };
                    let block = agent_block(&template)?.unwrap().replace('\n', newline);
                    if let Some(previous) = agent_block(&old)? {
                        if previous == block {
                            return Ok((None, "unchanged twaco guidance", original));
                        }
                        let start = previous.as_ptr() as usize - old.as_ptr() as usize;
                        let end = start + previous.len();
                        (
                            format!("{}{block}{}", &old[..start], &old[end..]),
                            "refreshed twaco block",
                        )
                    } else {
                        let separator = if old.is_empty() {
                            String::new()
                        } else if old.ends_with(newline) {
                            newline.to_string()
                        } else {
                            newline.repeat(2)
                        };
                        (
                            format!("{old}{separator}{block}{newline}"),
                            "appended twaco block",
                        )
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    (template, "created file")
                }
                Err(error) => return Err(error),
            };
            Ok((Some(text), action, original))
        })();
        let (text, action, original) = result
            .map_err(|error| std::io::Error::new(error.kind(), format!("{file}: {error}")))?;
        planned.push((file, text, action, original));
    }
    Ok(planned)
}

fn write_planned_agent_files(
    root: &Path,
    planned: Vec<PlannedAgentFile>,
) -> std::io::Result<Vec<AgentFileChange>> {
    let mut changes = Vec::new();
    for (file, text, action, original) in planned {
        if let Some(text) = text {
            let path = root.join(file);
            // An absent file is created, never replaced: a file that appears while twaco plans
            // is the user's. Only a block in an existing file is refreshed in place.
            let written = if action == "created file" {
                super::workspace::atomic_create(&path, text.as_bytes())
            } else {
                // A user edit saved since the plan read the file must not be lost.
                if std::fs::read(&path).ok().as_deref() != original.as_deref().map(str::as_bytes) {
                    return Err(std::io::Error::other(format!(
                        "{file} changed while twaco planned; it is kept. Run the command again"
                    )));
                }
                super::workspace::atomic_replace(&path, text.as_bytes())
            };
            written.map_err(|error| {
                if action == "created file" && error.kind() == std::io::ErrorKind::AlreadyExists {
                    std::io::Error::new(
                        error.kind(),
                        format!("{file} appeared while twaco planned; it is kept. Run the command again"),
                    )
                } else {
                    std::io::Error::new(error.kind(), format!("{file}: {error}"))
                }
            })?;
        }
        changes.push(AgentFileChange { file, action });
    }
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporaries(dir: &Path) -> usize {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".twaco-tmp"))
            .count()
    }

    #[test]
    fn an_agent_file_that_appears_between_plan_and_write_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let planned = plan_agent_files(dir.path(), "Acme", &[]).unwrap();
        assert!(planned
            .iter()
            .all(|(_, _, action, _)| *action == "created file"));
        std::fs::write(dir.path().join("AGENTS.md"), "mine\n").unwrap();
        let error = write_planned_agent_files(dir.path(), planned).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert!(error.to_string().contains("AGENTS.md"), "{error}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("AGENTS.md")).unwrap(),
            "mine\n"
        );
        assert_eq!(temporaries(dir.path()), 0);
    }

    fn existing_agents(dir: &Path) -> Vec<PlannedAgentFile> {
        std::fs::write(
            dir.join("AGENTS.md"),
            "# Mine\n\n<!-- twaco:begin -->\nold\n<!-- twaco:end -->\n",
        )
        .unwrap();
        plan_agent_files(dir, "Acme", &[]).unwrap()
    }

    #[test]
    fn an_agent_file_edited_between_plan_and_refresh_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let planned = existing_agents(dir.path());
        let refreshed = planned
            .iter()
            .find(|(file, _, _, _)| *file == "AGENTS.md")
            .unwrap();
        assert_ne!(refreshed.2, "created file");
        std::fs::write(dir.path().join("AGENTS.md"), "# Edited by the user\n").unwrap();
        let error = write_planned_agent_files(dir.path(), planned).unwrap_err();
        assert!(error.to_string().contains("AGENTS.md"), "{error}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("AGENTS.md")).unwrap(),
            "# Edited by the user\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_agent_file_refresh_publishes_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let planned = existing_agents(dir.path());
        let before = std::fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
        // A hard link keeps the old inode: an atomic rename leaves it unchanged.
        let old_inode = dir.path().join("old-inode");
        std::fs::hard_link(dir.path().join("AGENTS.md"), &old_inode).unwrap();
        write_planned_agent_files(dir.path(), planned).unwrap();
        assert_ne!(
            std::fs::read_to_string(dir.path().join("AGENTS.md")).unwrap(),
            before
        );
        assert_eq!(std::fs::read_to_string(&old_inode).unwrap(), before);
    }

    #[test]
    fn write_config_writes_the_whole_file_and_leaves_no_temporary() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("twaco.toml");
        let proposal = Proposal {
            toml: "[solution]\nname = \"S\"\n".into(),
            ..Proposal::default()
        };
        write_config(&path, &proposal).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), proposal.toml);
        assert_eq!(temporaries(dir.path()), 0);
    }

    #[test]
    fn write_config_refuses_an_existing_file_and_leaves_it_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("twaco.toml");
        std::fs::write(&path, "mine = true\n").unwrap();
        let proposal = Proposal {
            toml: "new = true\n".into(),
            ..Proposal::default()
        };
        assert!(matches!(
            write_config(&path, &proposal),
            Err(WriteConfigError::Exists)
        ));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine = true\n");
        assert_eq!(temporaries(dir.path()), 0);
    }

    #[cfg(unix)]
    #[test]
    fn write_config_refuses_a_symlink_and_leaves_its_target_alone() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("elsewhere.toml");
        std::fs::write(&target, "mine = true\n").unwrap();
        let path = dir.path().join("twaco.toml");
        std::os::unix::fs::symlink(&target, &path).unwrap();
        let proposal = Proposal {
            toml: "new = true\n".into(),
            ..Proposal::default()
        };
        assert!(matches!(
            write_config(&path, &proposal),
            Err(WriteConfigError::Exists)
        ));
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "mine = true\n");
        assert!(std::fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink());
    }

    #[test]
    fn a_quoted_value_reads_back_as_itself() {
        for text in [
            "plain",
            "with \"quotes\"",
            "C:\\src\\things",
            "line\nbreak",
            "bell\u{7}",
            "it's",
            "a\"b'c",
            "del\u{7f}",
        ] {
            let read: toml::Table = toml::from_str(&format!("value = {}", quote(text))).unwrap();
            assert_eq!(read["value"].as_str(), Some(text));
        }
    }

    fn write(path: PathBuf, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn thing(name: &str, project: &str, code: &str) -> String {
        format!(
            "<Entities><Things><Thing name=\"{name}\" projectName=\"{project}\"><ThingShape><ServiceImplementations>\
             <ServiceImplementation name=\"S\" handlerName=\"Script\"><ConfigurationTables><ConfigurationTable name=\"Script\">\
             <Rows><Row><code><![CDATA[{code}]]></code></Row></Rows></ConfigurationTable></ConfigurationTables>\
             </ServiceImplementation></ServiceImplementations></ThingShape></Thing></Things></Entities>"
        )
    }

    #[test]
    fn projects_roots_sidecars_and_layout_come_from_the_repository() {
        let root_guard = tempfile::Builder::new()
            .prefix("twaco-init-")
            .tempdir()
            .unwrap();
        let root = root_guard.path().to_path_buf();
        write(
            root.join("backend/Things/B.T.xml"),
            &thing("B.T", "Backend", "\nflush();\n"),
        );
        write(
            root.join("ui/Things/U.T.xml"),
            &thing("U.T", "UI", "\nalso();\n"),
        );
        write(
            root.join("backend/src/B.T/services/S/script.js"),
            "flush();",
        );
        // Not source: a bundle in dist and an export folder that is not a collection.
        write(
            root.join("dist/bundle.xml"),
            &thing("X.T", "Backend", "x();"),
        );
        write(
            root.join("exported/drop.xml"),
            &thing("Y.T", "Backend", "y();"),
        );

        let proposal = propose(&root);
        assert_eq!(proposal.projects, 2);
        assert!(
            proposal
                .toml
                .contains("name = \"Backend\"\nroot = \"backend\""),
            "{}",
            proposal.toml
        );
        assert!(proposal.toml.contains("name = \"UI\"\nroot = \"ui\""));
        assert!(proposal.toml.contains("src = \"backend/src\""));
        assert!(proposal.toml.contains("indent_cdata_payload = false"));
        assert!(proposal
            .toml
            .contains("[format.script]\nindent_width = 4\nquote_style = \"double\""));
        assert!(proposal
            .toml
            .contains("[lint]\nextends = [\"platform-v1\"]"));
        assert!(proposal
            .notes
            .iter()
            .any(|note| note.contains("lint preset: platform-v1")));
        assert!(
            proposal.toml.contains("depends_on"),
            "a multi-project solution is told about deploy order"
        );
    }

    #[test]
    fn the_agents_file_says_what_to_run_before_grepping() {
        let [(_, agents), _] = agent_files("Acme", &["Acme".to_string()]);
        for command in [
            "twaco catalog <Entity>.<Service> --body",
            "twaco impact <entity> --member <service>",
            "twaco trace <Entity>.<Service>",
            "twaco mashup describe <mashup>",
            "twaco entity status <entity>",
            "twaco permissions diff <entity>",
        ] {
            assert!(agents.contains(command), "{command}");
        }
    }

    #[test]
    fn agent_files_create_append_refresh_and_preserve_human_bytes() {
        for newline in ["\n", "\r\n"] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let changes = write_agent_files(root, "Acme", &["Acme.Project".into()]).unwrap();
            assert!(changes.iter().all(|change| change.action == "created file"));
            for (file, _) in agent_files("Acme", &[]) {
                let created = std::fs::read_to_string(root.join(file)).unwrap();
                assert!(!agent_guidance_stale(file, &created));
                if file == "AGENTS.md" {
                    assert!(
                        created.find("## Project context").unwrap()
                            < created.find(AGENT_BEGIN).unwrap()
                    );
                    assert!(
                        created.find("## What we learned").unwrap()
                            > created.find(AGENT_END).unwrap()
                    );
                    assert!(created.contains(
                        super::super::guide::TASKS
                            .trim_start_matches("# Task index\n\n")
                            .trim_end()
                    ));
                }
                let human = format!("# Acme notes{newline}{newline}Keep these bytes.  {newline}");
                std::fs::write(root.join(file), &human).unwrap();
                assert!(agent_guidance_stale(file, &human));
                let changes = write_agent_files(root, "Acme", &[]).unwrap();
                assert_eq!(
                    changes
                        .iter()
                        .find(|change| change.file == file)
                        .unwrap()
                        .action,
                    "appended twaco block"
                );
                let appended = std::fs::read_to_string(root.join(file)).unwrap();
                assert!(appended.starts_with(&human));
                assert!(!agent_guidance_stale(file, &appended));
                let suffix = format!("{newline}Human tail without final newline");
                let old = format!(
                    "{human}{AGENT_BEGIN}{newline}old guidance{newline}{AGENT_END}{suffix}"
                );
                assert!(agent_guidance_stale(file, &old));
                std::fs::write(root.join(file), &old).unwrap();
                let changes = write_agent_files(root, "Acme", &[]).unwrap();
                assert_eq!(
                    changes
                        .iter()
                        .find(|change| change.file == file)
                        .unwrap()
                        .action,
                    "refreshed twaco block"
                );
                let refreshed = std::fs::read_to_string(root.join(file)).unwrap();
                assert!(refreshed.starts_with(&human) && refreshed.ends_with(&suffix));
                assert!(!agent_guidance_stale(file, &refreshed));
                if newline == "\r\n" {
                    assert!(!refreshed.replace("\r\n", "").contains('\n'));
                }
            }
            let changes = write_agent_files(root, "Acme", &[]).unwrap();
            assert!(changes
                .iter()
                .all(|change| change.action == "unchanged twaco guidance"));
        }
    }

    #[test]
    fn appending_guidance_keeps_a_bom_and_human_text_without_a_final_newline() {
        let dir = tempfile::tempdir().unwrap();
        let human = "\u{feff}# Acme human context";
        std::fs::write(dir.path().join("AGENTS.md"), human).unwrap();
        write_agent_files(dir.path(), "Acme", &[]).unwrap();
        let updated = std::fs::read_to_string(dir.path().join("AGENTS.md")).unwrap();
        assert!(updated.starts_with(&format!("{human}\n\n{AGENT_BEGIN}")));
    }

    #[test]
    fn malformed_guidance_markers_refuse_to_overwrite_human_text() {
        for old in [
            AGENT_BEGIN.to_string(),
            format!("{AGENT_END}\n{AGENT_BEGIN}"),
            format!("{AGENT_BEGIN}\n{AGENT_BEGIN}\n{AGENT_END}"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("AGENTS.md");
            std::fs::write(&path, &old).unwrap();
            let error = write_agent_files(dir.path(), "Acme", &[]).unwrap_err();
            assert!(error.to_string().contains("AGENTS.md"));
            assert_eq!(std::fs::read_to_string(path).unwrap(), old);
        }
    }

    #[test]
    fn prose_markers_are_preserved_and_only_trimmed_marker_lines_are_replaced() {
        for newline in ["\n", "\r\n"] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("AGENTS.md");
            let prose = format!("Use {AGENT_BEGIN} and {AGENT_END} as markers{newline}");
            std::fs::write(&path, &prose).unwrap();
            write_agent_files(dir.path(), "Acme", &[]).unwrap();
            let appended = std::fs::read_to_string(&path).unwrap();
            assert!(appended.starts_with(&prose));
            assert!(!agent_guidance_stale("AGENTS.md", &appended));
            let old = format!("{prose}  {AGENT_BEGIN}{newline}old{newline}  {AGENT_END}{newline}Human tail{newline}");
            std::fs::write(&path, old).unwrap();
            write_agent_files(dir.path(), "Acme", &[]).unwrap();
            let refreshed = std::fs::read_to_string(&path).unwrap();
            assert!(refreshed.starts_with(&format!("{prose}  {AGENT_BEGIN}{newline}")));
            assert!(refreshed.ends_with(&format!("{AGENT_END}{newline}Human tail{newline}")));
            assert!(!refreshed.contains(&format!("{newline}old{newline}")));
        }
    }

    #[test]
    fn malformed_claude_guidance_changes_neither_file() {
        for agents in [
            None,
            Some("Human guidance\n"),
            Some("<!-- twaco:begin -->\nold\n<!-- twaco:end -->\n"),
        ] {
            for malformed in [
                format!("{AGENT_END}\n{AGENT_BEGIN}\n"),
                format!("{AGENT_BEGIN}\n{AGENT_END}\n{AGENT_END}\n"),
                AGENT_BEGIN.to_string(),
            ] {
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join("AGENTS.md");
                if let Some(old) = agents {
                    std::fs::write(&path, old).unwrap();
                }
                let claude = dir.path().join("CLAUDE.md");
                std::fs::write(&claude, &malformed).unwrap();
                let error = write_agent_files(dir.path(), "Acme", &[]).unwrap_err();
                assert!(error.to_string().contains("CLAUDE.md"));
                assert_eq!(std::fs::read_to_string(path).ok().as_deref(), agents);
                assert_eq!(std::fs::read_to_string(claude).unwrap(), malformed);
            }
        }
    }

    #[test]
    fn indented_payloads_propose_the_compatibility_layout() {
        let root_guard = tempfile::Builder::new()
            .prefix("twaco-init-")
            .tempdir()
            .unwrap();
        let root = root_guard.path().to_path_buf();
        write(
            root.join("Things/P.A.xml"),
            &thing("P.A", "P", "\n            a();\n            "),
        );
        write(
            root.join("Things/P.B.xml"),
            &thing("P.B", "P", "\n            b();\n            "),
        );
        let proposal = propose(&root);
        assert!(proposal.toml.contains("root = \".\""));
        assert!(proposal.toml.contains("indent_cdata_payload = true"));
    }

    #[test]
    fn script_style_is_proposed_from_two_space_single_quote_payloads() {
        let root_guard = tempfile::tempdir().unwrap();
        let root = root_guard.path();
        write(
            root.join("Things/P.A.xml"),
            &thing("P.A", "P", "\n  if (ok) {\n    result = 'one';\n  }\n"),
        );
        write(
            root.join("Things/P.B.xml"),
            &thing("P.B", "P", "\n  if (ok) {\n    result = 'two';\n  }\n"),
        );

        let proposal = propose(root);
        assert!(proposal
            .toml
            .contains("[format.script]\nindent_width = 2\nquote_style = \"single\""));
        assert!(proposal.notes.iter().any(|note| {
            note.contains("2 of 2 indented scripts use 2 spaces")
                && note.contains("2 of 2 scripts with strings use single quotes")
                && note.contains("line_width is not inferred")
        }));
    }

    #[test]
    fn mixed_script_styles_propose_defaults_and_explain_the_tie() {
        let root_guard = tempfile::tempdir().unwrap();
        let root = root_guard.path();
        write(
            root.join("Things/P.A.xml"),
            &thing("P.A", "P", "\n  if (ok) {\n    result = \"one\";\n  }\n"),
        );
        write(
            root.join("Things/P.B.xml"),
            &thing(
                "P.B",
                "P",
                "\n    if (ok) {\n        result = 'two';\n    }\n",
            ),
        );

        let proposal = propose(root);
        assert!(proposal
            .toml
            .contains("[format.script]\nindent_width = 4\nquote_style = \"double\""));
        assert!(proposal
            .notes
            .iter()
            .any(|note| note.contains("no majority (1 use 2 spaces, 1 use 4 spaces)")));
    }

    #[test]
    fn scripts_without_style_evidence_propose_defaults() {
        let root_guard = tempfile::tempdir().unwrap();
        let root = root_guard.path();
        write(root.join("Things/P.A.xml"), &thing("P.A", "P", ""));

        let proposal = propose(root);
        assert!(proposal
            .toml
            .contains("[format.script]\nindent_width = 4\nquote_style = \"double\""));
        assert!(proposal
            .notes
            .iter()
            .any(|note| note.contains("no indented scripts")
                && note.contains("no scripts with strings")));
    }

    #[test]
    fn a_repository_without_entities_proposes_nothing_and_says_why() {
        let root_guard = tempfile::Builder::new()
            .prefix("twaco-init-")
            .tempdir()
            .unwrap();
        let root = root_guard.path().to_path_buf();
        std::fs::create_dir_all(&root).unwrap();
        let proposal = propose(&root);
        assert_eq!(proposal.projects, 0);
        assert!(proposal.toml.is_empty());
        assert!(proposal.notes[0].contains("no entity files"));
    }
}
