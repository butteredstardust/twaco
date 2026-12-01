use super::super::*;
use super::command::Command;
use super::data::Db;
use super::entity::entity_delete_force_deprecation;
use super::entity_new::{New, NewEntity};
use super::mashup::Mashup;
use super::spec::{self, USAGE};
use clap::FromArgMatches as _;

/// The command a command line names: its path, how many words name it, and the flags it takes.
type Route = (&'static str, usize, Vec<String>);

#[test]
fn brief83_page_css_is_documented_and_unsupported_property_flags_are_refused() {
    for path in ["mashup spec", "mashup new", "new mashup", "mashup build"] {
        let usage = USAGE.iter().find(|u| u.path == path).unwrap();
        assert!(usage.text.contains("page.css"), "{path}: {}", usage.text);
    }
    for args in [
        vec![
            "entity",
            "set",
            "Acme.Thing",
            "--prop",
            "SourceURL=/Thingworx/Acme",
        ],
        vec![
            "new",
            "thing",
            "Acme.Thing",
            "--prop",
            "SourceURL=/Thingworx/Acme",
        ],
    ] {
        assert!(parse(&args).is_err(), "{args:?}");
    }
}

#[test]
fn the_help_index_shows_every_command_in_the_first_25_lines() {
    let listing = spec::listing();
    let first = listing.lines().take(25).collect::<Vec<_>>().join("\n");
    for command in USAGE {
        let name = command.path.split_whitespace().next().unwrap();
        assert!(
            first
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                .any(|word| word == name),
            "{name} is absent from the first 25 lines"
        );
    }
    let index = listing.split_once("\n\n").unwrap().1;
    let index = index.split_once("\n\n").unwrap().0;
    assert!(index.lines().count() + 2 <= 25);
    for line in index.lines() {
        assert!(line.chars().count() <= 100, "index line too long: {line}");
    }
}

#[test]
fn every_top_level_family_without_a_subcommand_prints_its_listing() {
    let tree = spec::tree();
    for family in tree
        .get_subcommands()
        .filter(|node| spec::command(node.get_name()).is_none() && node.has_subcommands())
    {
        let name = family.get_name();
        let error = tree
            .clone()
            .try_get_matches_from(["twaco", name])
            .unwrap_err();
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
        assert_eq!(error.to_string(), family.clone().render_help().to_string());
    }
}

fn route(args: &[String]) -> Result<Route, String> {
    let two = args.iter().take(2).cloned().collect::<Vec<_>>().join(" ");
    let one = args.first().cloned().unwrap_or_default();
    for (path, words) in [(two, 2), (one, 1)] {
        if let Some(command) = spec::command(&path) {
            return Ok((command.path, words, flags_of(command.path)));
        }
    }
    Err(format!("unknown command `{}`", args.join(" ")))
}

/// The command at `path` in the tree clap parses with, however it was declared.
fn node(tree: &clap::Command, path: &str) -> clap::Command {
    let mut node = tree;
    for word in path.split(' ') {
        node = node
            .find_subcommand(word)
            .unwrap_or_else(|| panic!("{path} is not in the tree"));
    }
    node.clone()
}

/// What a flag argument is called on the command line: `--name`, or `-q`.
fn flag_name(arg: &clap::Arg) -> Option<String> {
    arg.get_long()
        .map(|long| format!("--{long}"))
        .or_else(|| arg.get_short().map(|short| format!("-{short}")))
}

/// The flags the command at `path` takes in the built tree, without the diagnostic ones every
/// command takes.
fn flags_of(path: &str) -> Vec<String> {
    node(&spec::tree(), path)
        .get_arguments()
        .filter(|arg| !arg.is_positional())
        .filter_map(flag_name)
        .filter(|name| !spec::GLOBAL_FLAGS.iter().any(|(flag, _)| flag == name))
        .collect()
}

/// Parse a derived command's line as `twaco` does, up to what the command reads.
fn parse(words: &[&str]) -> Result<Command, String> {
    let mut all = vec!["twaco"];
    all.extend(words);
    let matches = spec::tree()
        .try_get_matches_from(all)
        .map_err(|e| e.to_string())?;
    let typed = Command::from_arg_matches(&matches).map_err(|e| e.to_string())?;
    typed.validate()?;
    Ok(typed)
}

/// What `twaco` with no arguments lists for one command.
fn usage_of(command: &str) -> String {
    spec::command(command)
        .map(|command| command.text.to_string())
        .unwrap_or_default()
}

#[derive(Debug)]
struct MutationRow {
    name: String,
    default: String,
    applied: String,
}

/// Read one of MUTATION_CLASSES.md's tables without adding a Markdown parser to the binary.
fn mutation_rows(document: &str, heading: &str) -> Vec<MutationRow> {
    let mut in_table = false;
    let mut rows = Vec::new();
    for line in document.lines() {
        if line == heading {
            in_table = true;
            continue;
        }
        if in_table && line.starts_with("## ") {
            break;
        }
        if !in_table || !line.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = line.split('|').map(str::trim).collect();
        if cells.len() != 8 || !cells[1].starts_with('`') || !cells[1].ends_with('`') {
            continue;
        }
        rows.push(MutationRow {
            name: cells[1].trim_matches('`').to_string(),
            default: cells[2].to_string(),
            applied: cells[3].to_string(),
        });
    }
    rows
}

/// Command paths as the usage headings name them.  A heading may describe several forms;
/// its shared path is enough to reject a table row for a command absent from usage.
fn usage_paths() -> std::collections::BTreeSet<String> {
    let two_words = [
        "entity",
        "rename",
        "db",
        "datatable",
        "data-shape",
        "move",
        "copy",
        "new",
        "export",
        "package",
        "import",
        "ext",
        "block",
        "repo",
        "localization",
        "help",
        "javadoc",
        "permissions",
        "requirements",
        "contract",
        "mashup",
        "thing",
        "group",
        "role",
        "timer",
        "scheduler",
        "style",
        "media",
        "menu",
        "state",
        "network",
        "mcp-namespace",
        "agent",
        "model",
        "access",
        "mcp",
        "lint",
    ];
    let mut paths = std::collections::BTreeSet::new();
    let blocks: String = USAGE
        .iter()
        .map(|c| {
            format!(
                "{}
",
                c.text
            )
        })
        .collect();
    for line in blocks
        .lines()
        .filter(|line| line.starts_with("  ") && !line.starts_with("    "))
    {
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some(first) = words.first() else { continue };
        if first.starts_with('-') {
            continue;
        }
        let path = if *first == "logs" && words.get(1) == Some(&"level") {
            "logs level".to_string()
        } else if two_words.contains(first) {
            words
                .get(1)
                .filter(|word| !word.starts_with(['[', '<']))
                .map(|word| format!("{first} {word}"))
                .unwrap_or_else(|| (*first).to_string())
        } else {
            (*first).to_string()
        };
        paths.insert(path);
    }
    paths
}

fn mutation_document() -> Option<String> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/documentation/MUTATION_CLASSES.md"
    );
    match std::fs::read_to_string(path) {
        Ok(document) => Some(document),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("skipping mutation-class documentation checks: {path} is not packaged");
            None
        }
        Err(error) => panic!("cannot read {path}: {error}"),
    }
}

#[test]
fn mutation_classes_name_every_cli_command_and_known_class() {
    let Some(document) = mutation_document() else {
        return;
    };
    let rows = mutation_rows(&document, "## CLI commands");
    let paths = usage_paths();
    let classes = [
        "read-only",
        "single-file atomic",
        "multi-file atomic",
        "best-effort batch",
        "server-partial",
    ];
    let mut names = std::collections::BTreeSet::new();
    for row in &rows {
        assert!(
            names.insert(&row.name),
            "CLI mutation class is duplicated: {}",
            row.name
        );
        assert!(
            classes.contains(&row.default.as_str()),
            "{} has invalid Default class {:?}",
            row.name,
            row.default
        );
        assert!(
            classes.contains(&row.applied.as_str()),
            "{} has invalid Applied class {:?}",
            row.name,
            row.applied
        );
        let path = row.name.split(" --").next().unwrap();
        assert!(
            paths.contains(path),
            "{} is not a command path in the listing",
            row.name
        );
    }
    for path in &paths {
        assert!(
            rows.iter()
                .any(|row| row.name == *path || row.name.starts_with(&format!("{path} --"))),
            "{path} has no CLI mutation-class row"
        );
    }
}

#[test]
fn mutation_classes_hold_cli_plans_and_workspace_writes() {
    let Some(document) = mutation_document() else {
        return;
    };
    let rows = mutation_rows(&document, "## CLI commands");
    for row in &rows {
        let command = row.name.split(" --").next().unwrap();
        let args: Vec<String> = command.split_whitespace().map(str::to_string).collect();
        if let Ok((_, _, flags)) = route(&args) {
            // `export` has one routed flag list, but only its source-control form uses
            // --apply; entity, collection and project write their requested local output.
            // `ext build` shares `ext`'s flags but refuses --apply: it runs the project's build.
            // fmt and sync keep their historical write default; --apply is an explicit alias.
            if flags.iter().any(|flag| flag == "--apply")
                && !matches!(
                    command,
                    "export entity"
                        | "export collection"
                        | "export project"
                        | "ext build"
                        | "fmt"
                        | "sync"
                )
            {
                assert_eq!(
                    row.default, "read-only",
                    "{command} plans by default, so its Default class must be read-only"
                );
            }
        }
    }
    for command in ["bundle", "deploy", "entity status", "repo pull"] {
        let row = rows
            .iter()
            .find(|row| row.name == command)
            .unwrap_or_else(|| panic!("{command} has no CLI mutation-class row"));
        assert_ne!(
            row.applied, "read-only",
            "{command} writes the workspace, so its Applied class cannot be read-only"
        );
    }
}

#[test]
fn mutation_classes_name_every_mcp_tool_and_its_dry_runs() {
    let Some(document) = mutation_document() else {
        return;
    };
    let rows = mutation_rows(&document, "## MCP tools");
    let tools = twaco::mcp::tool_definitions();
    let known: std::collections::BTreeSet<&str> = tools
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    let classes = [
        "read-only",
        "single-file atomic",
        "multi-file atomic",
        "best-effort batch",
        "server-partial",
    ];
    let mut names = std::collections::BTreeSet::new();
    for row in &rows {
        assert!(
            names.insert(&row.name),
            "MCP mutation class is duplicated: {}",
            row.name
        );
        assert!(
            known.contains(row.name.as_str()),
            "{} is not an MCP tool",
            row.name
        );
        assert!(
            classes.contains(&row.default.as_str()),
            "{} has invalid Default class {:?}",
            row.name,
            row.default
        );
        assert!(
            classes.contains(&row.applied.as_str()),
            "{} has invalid Applied class {:?}",
            row.name,
            row.applied
        );
    }
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        let row = rows
            .iter()
            .find(|row| row.name == name)
            .unwrap_or_else(|| panic!("{name} has no MCP mutation-class row"));
        let dry_run = tool
            .pointer("/inputSchema/properties/dry_run/default")
            .and_then(serde_json::Value::as_bool);
        if dry_run == Some(true) {
            assert_eq!(
                row.default, "read-only",
                "{name} has dry_run defaulting to true, so its Default class must be read-only"
            );
        }
    }
}

/// Whether `text` names `flag` as a whole word, so `--only` is not found inside
/// `--only-projects`.
fn names(text: &str, flag: &str) -> bool {
    text.match_indices(flag).any(|(at, _)| {
        !text[at + flag.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-')
    })
}

/// `--profile` and `--project` are described once, for every command that takes them.
fn missing(command: &str, known: &[String]) -> Vec<String> {
    let own = usage_of(command);
    known
        .iter()
        .filter(|flag| {
            let shared = matches!(flag.as_str(), "--profile" | "--project");
            !names(&own, flag) && !(shared && names(&spec::listing(), flag))
        })
        .map(|flag| format!("{command} {flag}"))
        .collect()
}

#[test]
fn usage_names_every_flag_each_command_accepts() {
    let mut absent = Vec::new();
    for command in USAGE {
        assert!(
            !command.text.is_empty(),
            "{} has no usage block",
            command.path
        );
        absent.extend(missing(command.path, &flags_of(command.path)));
    }
    assert!(
        absent.is_empty(),
        "flags accepted but not in the command's usage: {absent:?}"
    );
}

#[test]
fn every_command_has_a_handler_or_a_route_of_its_own() {
    // clap knows a command only from USAGE; a parse of each finds it again.
    for command in USAGE {
        let mut words = vec!["twaco".to_string()];
        words.extend(command.path.split(' ').map(str::to_string));
        let matches = spec::tree()
            .try_get_matches_from(&words)
            .unwrap_or_else(|e| panic!("{}: {e}", command.path));
        let (found, _) = spec::matched(&matches);
        assert_eq!(found, command.path);
        let parsed = Command::from_arg_matches(&matches).unwrap();
        assert_eq!(parsed.path(), command.path);
        parsed.validate().unwrap();
    }
    spec::tree().debug_assert();
}

/// What a flag takes, as the command line sees it.
fn kind(arg: &clap::Arg) -> &'static str {
    let optional = arg
        .get_num_args()
        .is_some_and(|range| range.min_values() == 0);
    match arg.get_action() {
        clap::ArgAction::SetTrue => "switch",
        clap::ArgAction::Set if optional => "optional value",
        clap::ArgAction::Set => "value",
        clap::ArgAction::Append => "repeated",
        other => panic!("unexpected action {other:?}"),
    }
}

/// A flag means the same in every command that takes it: it takes the same kind of value, under
/// the same name (clap's errors quote it). Operands are `operands`.
#[test]
fn every_flag_means_the_same_in_every_command() {
    let mut tree = spec::tree();
    tree.build();
    let mut seen: std::collections::BTreeMap<String, (&str, Vec<String>, &str)> =
        std::collections::BTreeMap::new();
    for command in USAGE {
        let node = node(&tree, command.path);
        let mut own = std::collections::BTreeSet::new();
        for arg in node.get_arguments() {
            if matches!(
                arg.get_action(),
                clap::ArgAction::Help | clap::ArgAction::Version
            ) {
                continue;
            }
            let value_names: Vec<String> = arg
                .get_value_names()
                .unwrap_or_default()
                .iter()
                .map(ToString::to_string)
                .collect();
            // Operands, and before them a word that takes only the words it names: a sub-action
            // (`users list`) or a shell.
            if arg.is_positional() && arg.get_id() != "operands" {
                assert_eq!(value_names, [arg.get_id().as_str()], "{}", command.path);
                assert!(
                    !arg.get_possible_values().is_empty(),
                    "{}: an action names its words",
                    command.path
                );
                assert_eq!(
                    node.get_positionals().next().map(clap::Arg::get_id),
                    Some(arg.get_id()),
                    "{}: the action is the first word",
                    command.path
                );
                continue;
            }
            if arg.is_positional() {
                assert_eq!(arg.get_id(), "operands", "{}", command.path);
                assert_eq!(value_names, ["operand"], "{}", command.path);
                continue;
            }
            let name =
                flag_name(arg).unwrap_or_else(|| panic!("{}: an unnamed flag", command.path));
            assert!(own.insert(name.clone()), "{} {name} twice", command.path);
            let kind = kind(arg);
            assert_eq!(
                value_names.is_empty(),
                kind == "switch",
                "{} {name}: a value is named, a switch is not",
                command.path
            );
            // Creation declares members, events and content cells; older flags select members
            // or mashup events and parameters, and DataShape fields have extra syntax.
            let declaration = match (command.path, name.as_str()) {
                ("new thing-group", "--member") => Some("Thing"),
                ("new notification", "--event") => Some("Type:Entity:Event"),
                ("thing subscription", "--event") => Some("address"),
                ("new notification-content", "--field") => Some("name:TYPE"),
                ("new notification-content", "--set") => Some("field=value"),
                _ => None,
            };
            if let Some(value) = declaration {
                assert_eq!(kind, "repeated");
                assert_eq!(value_names, [value]);
                continue;
            }
            // State-format's specified interface selects existing names. The older flags
            // declare repeated states, fields or columns, with their own declaration syntax.
            if command.path == "mashup state-format set" {
                let selector = match name.as_str() {
                    "--state" => Some("name"),
                    "--field" | "--column" => Some("field"),
                    _ => None,
                };
                if let Some(value) = selector {
                    assert_eq!(kind, "value");
                    assert_eq!(value_names, [value]);
                    continue;
                }
            }
            // Composer selects one existing tab; mashup new declares labelled tabs.
            if command.path == "url" && name == "--tab" {
                assert_eq!(kind, "value");
                assert_eq!(value_names, ["tab"]);
                continue;
            }
            // The collapsible recipe selects a native-tab position; new declares labelled tabs.
            if command.path == "mashup recipe" && name == "--tab" {
                assert_eq!(kind, "value");
                assert_eq!(value_names, ["inside|outside|none"]);
                continue;
            }
            // The nested-menu recipe takes the root Menu; collection add takes a StateDefinition.
            if command.path == "mashup recipe" && name == "--menu" {
                assert_eq!(kind, "value");
                assert_eq!(value_names, ["Menu"]);
                continue;
            }
            // Recipes select result fields or field[:Caption] pairs; new declares DataShape fields.
            if command.path == "mashup recipe" && name == "--field" {
                assert_eq!(kind, "repeated");
                assert_eq!(value_names, ["field"]);
                continue;
            }
            // label-pairs removes a widget; mashup new replaces tokens in copied text.
            if command.path == "mashup recipe" && name == "--replace" {
                assert_eq!(kind, "value");
                assert_eq!(value_names, ["widget"]);
                continue;
            }
            if matches!(command.path, "mashup new" | "new mashup") && name == "--replace" {
                assert_eq!(kind, "repeated");
                assert_eq!(value_names, ["old=new"]);
                continue;
            }
            // Tracker host selects a container; directory services take a network host.
            if command.path == "mashup recipe" && name == "--host" {
                assert_eq!(kind, "value");
                assert_eq!(value_names, ["widget"]);
                continue;
            }
            // Panel style selects a preset; mashup set --style assigns style properties.
            if command.path == "mashup recipe" && name == "--style" {
                assert_eq!(kind, "value");
                assert_eq!(value_names, ["style"]);
                continue;
            }
            // Recipe layout selects presentation; gadget creation declares dimensions.
            if command.path == "mashup recipe" && name == "--layout" {
                assert_eq!(kind, "value");
                assert_eq!(value_names, ["inline|stacked"]);
                continue;
            }
            if command.path == "mashup recipe" && name == "--row" {
                assert_eq!(kind, "value");
                assert_eq!(value_names, ["first|selected"]);
                continue;
            }
            // Calls assign values; the other --param flags declare or select parameters.
            if command.path == "call" && name == "--param" {
                assert_eq!(kind, "repeated");
                assert_eq!(value_names, ["name=value"]);
                continue;
            }
            // Offline entity status compares an export, while contract diff takes a revision.
            if command.path == "entity status" && name == "--against" {
                assert_eq!(kind, "value");
                assert_eq!(value_names, ["export.xml"]);
                continue;
            }
            let first =
                seen.entry(name.clone())
                    .or_insert((kind, value_names.clone(), command.path));
            assert_eq!(
                (first.0, &first.1),
                (kind, &value_names),
                "{name} takes one thing in {} and another in {}",
                first.2,
                command.path
            );
        }
    }
    for (flag, value) in spec::GLOBAL_FLAGS {
        assert_eq!(seen[*flag].1, [*value], "{flag}");
    }
}

/// The other way round from [`usage_names_every_flag_each_command_accepts`]: a flag a command's
/// help describes is one the command takes, so the text and the struct cannot drift apart.
#[test]
fn every_flag_a_command_describes_is_one_it_takes() {
    let mut absent = Vec::new();
    for command in USAGE {
        let takes = flags_of(command.path);
        let text = usage_of(command.path);
        let mut rest = text.as_str();
        while let Some(at) = rest.find("--") {
            let after = &rest[at..];
            let end = after[2..]
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .map_or(after.len(), |end| end + 2);
            let flag = &after[..end];
            let starts_word = rest[..at]
                .chars()
                .next_back()
                .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '-'));
            // `mashup on --event` names another command's flag.
            let elsewhere = USAGE
                .iter()
                .any(|other| rest[..at].ends_with(&format!("{} ", other.path)));
            if starts_word && !elsewhere && flag.len() > 2 && !takes.iter().any(|own| own == flag) {
                absent.push(format!("{} {flag}", command.path));
            }
            rest = &after[end.max(2)..];
        }
    }
    assert!(
        absent.is_empty(),
        "flags described but not taken: {absent:?}"
    );
}

#[test]
fn a_flag_typo_is_refused_with_a_suggestion_and_exit_2() {
    let error = spec::tree()
        .try_get_matches_from(["twaco", "sync", "--cehck"])
        .unwrap_err();
    assert_eq!(error.exit_code(), 2);
    assert!(error.to_string().contains("--check"), "{error}");
    let error = spec::tree()
        .try_get_matches_from(["twaco", "fmt", "stray"])
        .unwrap_err();
    assert_eq!(
        error.exit_code(),
        2,
        "a command without operands refuses one"
    );
}

#[test]
fn values_reach_the_fields_the_commands_read() {
    let Command::Deploy(deploy) = parse(&[
        "deploy",
        "--only",
        "A",
        "--only",
        "B",
        "--only-projects",
        "P, Q",
        "--profile",
        "x",
    ])
    .unwrap() else {
        panic!("deploy parses as deploy");
    };
    assert_eq!(deploy.only, ["A", "B"]);
    assert_eq!(deploy.only_projects.projects(), ["P", "Q"]);
    assert_eq!(deploy.profile.name(), "x");
    let Command::Logs(logs) = parse(&["logs", "ScriptLog", "--since", "10m", "--json"]).unwrap()
    else {
        panic!("logs parses as logs");
    };
    assert_eq!(logs.operands, ["ScriptLog"]);
    assert_eq!(logs.since.as_deref(), Some("10m"));
    assert!(logs.json.json);
    assert!(logs.action.is_none());
    // `logs level` is a subcommand with its own flags; reading flags are not among them.
    let Command::Logs(logs) = parse(&["logs", "level", "ScriptLog", "warn", "--apply"]).unwrap()
    else {
        panic!("logs level parses as logs");
    };
    let Some(super::data::LogsAction::Level(level)) = logs.action else {
        panic!("level is the subcommand");
    };
    assert_eq!(level.operands, ["ScriptLog", "warn"]);
    assert!(level.apply.apply);
    for refused in [
        &["logs", "ScriptLog", "--reset"][..],
        &["logs", "ScriptLog", "--sublogger", "x"],
        &["logs", "level", "ScriptLog", "--since", "1h"],
    ] {
        assert!(parse(refused).is_err(), "{refused:?}");
    }
    let Command::Init(init) =
        parse(&["init", "--from-server", "A", "B", "--apply", "--json"]).unwrap()
    else {
        panic!("init parses as init");
    };
    assert_eq!(init.from_server, ["A", "B"]);
    assert!(init.apply.apply && init.json.json);
    let Command::Db(Db::Query(query)) =
        parse(&["db", "query", "-q", "select 1", "--timeout", "30"]).unwrap()
    else {
        panic!("db query parses as db query");
    };
    assert_eq!(query.sql.as_deref(), Some("select 1"));
    assert_eq!(query.timeout.timeout, Some(Duration::from_secs(30)));
    // clap refuses a timeout or a project list that does not read, before the command runs.
    for (line, refusal) in [
        (
            &["call", "T", "S", "--timeout", "0"][..],
            "invalid value '0' for '--timeout <seconds>': needs a positive whole number of seconds",
        ),
        (
            &["db", "query", "q.sql", "--timeout", "soon"][..],
            "invalid value 'soon' for '--timeout <seconds>': needs a positive whole number of seconds",
        ),
        (
            &["deploy", "--only-projects", " , "][..],
            "invalid value ' , ' for '--only-projects <a,b>': needs at least one project",
        ),
    ] {
        let error = spec::tree().try_get_matches_from(
            std::iter::once("twaco").chain(line.iter().copied()),
        );
        let error = error.unwrap_err();
        assert_eq!(error.exit_code(), 2, "{line:?}");
        assert!(error.to_string().contains(refusal), "{line:?}: {error}");
    }
    let Command::Call(call) = parse(&["call", "T", "S", "--timeout", "30"]).unwrap() else {
        panic!("call parses as call");
    };
    assert_eq!(
        call.timeout.or(Duration::from_secs(120)),
        Duration::from_secs(30)
    );
    let Command::Call(call) = parse(&["call", "T", "S"]).unwrap() else {
        panic!("call parses as call");
    };
    assert_eq!(
        call.timeout.or(Duration::from_secs(120)),
        Duration::from_secs(120)
    );
    assert_eq!(
        parse(&["sync", "--all", "Acme.T"]).map(|_| ()),
        Err("--all and [\"Acme.T\"] say different things; pass one or the other".to_string())
    );
    // A value may begin with a dash, as a log filter can.
    let Command::Logs(grep) = parse(&["logs", "ScriptLog", "--grep", "-x"]).unwrap() else {
        panic!("logs parses as logs");
    };
    assert_eq!(grep.grep.as_deref(), Some("-x"));
    // A negative number is an operand; a mistyped flag after operands is still refused.
    let Command::Call(call) = parse(&["call", "T", "S", "-5"]).unwrap() else {
        panic!("call parses as call");
    };
    assert_eq!(call.operands, ["T", "S", "-5"]);
    assert!(parse(&["sync", "Acme.T", "--cehck"]).is_err());
    // A file named with a leading dash goes after `--`.
    let Command::Db(Db::Run(file)) = parse(&["db", "run", "--", "-migration.sql"]).unwrap() else {
        panic!("db run parses as db run");
    };
    assert_eq!(file.operands, ["-migration.sql"]);
    // A switch said twice is said once; a value given twice is refused, as before.
    let Command::Deploy(deploy) = parse(&["deploy", "--force", "--force"]).unwrap() else {
        panic!("deploy parses as deploy");
    };
    assert!(deploy.force);
    assert!(parse(&["deploy", "--profile", "a", "--profile", "b"]).is_err());
    // `--flag=value` works too.
    let Command::Deploy(deploy) = parse(&["deploy", "--profile=prod"]).unwrap() else {
        panic!("deploy parses as deploy");
    };
    assert_eq!(deploy.profile.name(), "prod");
    let Command::Doctor(doctor) = parse(&["doctor", "--profile=prod"]).unwrap() else {
        panic!("doctor parses as doctor");
    };
    assert_eq!(doctor.profile.name(), "prod");
    let Command::Doctor(doctor) = parse(&["doctor"]).unwrap() else {
        panic!("doctor parses as doctor");
    };
    assert_eq!(doctor.profile.name(), "default");
    assert!(parse(&["doctor", "--profile", "a", "--profile", "b"]).is_err());
    let Command::Update(update) = parse(&["update", "--apply", "--apply"]).unwrap() else {
        panic!("update parses as update");
    };
    assert!(update.apply.apply);
    let Command::Mcp(mcp) = parse(&["mcp", "--tools", "-core"]).unwrap() else {
        panic!("mcp parses as mcp");
    };
    assert_eq!(mcp.tools.as_deref(), Some("-core"));
    // An optional value given bare is followed by the next flag, never takes it as its value.
    let Command::New(New::Entity(NewEntity::Menu(menu))) = parse(&[
        "new",
        "menu",
        "Acme.Main_MN",
        "--item",
        "Home=Acme.Home_MU",
        "--default",
        "--label",
        "Main",
    ])
    .unwrap() else {
        panic!("new menu parses as new menu");
    };
    assert_eq!(menu.base.operands, ["Acme.Main_MN"]);
    assert_eq!(menu.default.as_deref(), Some(""));
    assert_eq!(menu.label.as_deref(), Some("Main"));
    // It may still be negative.
    let Command::Mashup(Mashup::Param(param)) = parse(&[
        "mashup",
        "param",
        "set",
        "Acme.Home_MU",
        "Count",
        "--default",
        "-1",
    ])
    .unwrap() else {
        panic!("mashup param parses as mashup param");
    };
    assert_eq!(param.default.as_deref(), Some("-1"));
    // A sub-action is read into its own field, and the operands follow it.
    assert_eq!(param.action, Some(super::mashup::ParamVerb::Set));
    assert_eq!(param.operands, ["Acme.Home_MU", "Count"]);
    let Command::Users(users) = parse(&["users", "seed", "--apply"]).unwrap() else {
        panic!("users parses as users");
    };
    assert_eq!(users.action, Some(super::users::UsersVerb::Seed));
    let Command::Help(help) = parse(&["help", "search", "mashup", "binding"]).unwrap() else {
        panic!("help parses as help");
    };
    assert_eq!(help.action, Some(super::info::HelpVerb::Search));
    assert_eq!(help.operands, ["mashup", "binding"]);
    let Command::Javadoc(javadoc) = parse(&["javadoc", "class", "Thing"]).unwrap() else {
        panic!("javadoc parses as javadoc");
    };
    assert_eq!(javadoc.action, Some(super::info::JavadocVerb::Class));
    assert!(parse(&["users", "list", "extra"]).is_err());
    assert!(parse(&["javadoc", "frob"]).is_err());
}

#[test]
fn an_unknown_command_has_no_route() {
    assert!(route(&["nonsense".to_string()]).is_err());
    assert!(route(&["entity".to_string()]).is_err());
    assert!(route(&["entity".to_string(), "frob".to_string()]).is_err());
    assert!(route(&["rename".to_string()]).is_err());
    assert!(route(&["rename".to_string(), "frob".to_string()]).is_err());
}

#[test]
fn entity_delete_acknowledgement_flags_are_scoped_to_entity_delete() {
    for flag in [
        "--allow-repository-defined",
        "--allow-outside-dependents",
        "--allow-file-repository-data-loss",
    ] {
        assert!(
            parse(&["entity", "delete", "Things/T", flag]).is_ok(),
            "{flag}"
        );
        assert!(
            parse(&["entity", "push", "Things/T", flag]).is_err(),
            "{flag}"
        );
    }
}

#[test]
fn entity_delete_force_deprecation_text_is_stable() {
    assert_eq!(
            entity_delete_force_deprecation(),
            "--force is deprecated for entity delete; it now means --allow-repository-defined --allow-outside-dependents and never covers FileRepository data loss"
        );
}

/// Shell completions describe each command and each flag that has a line of its own in the help
/// text, in the help text's words, and offer a sub-action's words.
#[test]
fn completions_describe_commands_and_flags_from_the_help_text() {
    let mut tree = spec::tree();
    tree.build();
    let help = |path: &str, flag: &str| {
        node(&tree, path)
            .get_arguments()
            .find(|arg| flag_name(arg).as_deref() == Some(flag))
            .and_then(|arg| arg.get_help().map(ToString::to_string))
    };
    assert_eq!(
        help("sync", "--check").as_deref(),
        Some("report what would change, write nothing")
    );
    // A description continued on the lines below is one line.
    assert_eq!(
        help("mcp", "--tools").as_deref(),
        Some(
            "only these tool groups, comma-separated (TWACO_MCP_TOOLS): core, entity, refactor, mashup, permissions, data, server, reference; default all"
        )
    );
    // The shared flags are described where the listing describes them.
    assert_eq!(
        help("doctor", "--profile").as_deref(),
        Some("the server profile (default: default)")
    );
    assert_eq!(
        help("check", "--log").as_deref(),
        Some("write diagnostic logs to stderr (or TWACO_LOG)")
    );
    // Several flags on one line share it; a flag named only in a synopsis has no description.
    assert_eq!(help("logs", "--thread").as_deref(), Some("exact matches"));
    assert_eq!(help("init", "--write"), None);
    // `--only` is not `--only-projects`.
    assert_ne!(help("deploy", "--only"), help("deploy", "--only-projects"));
    for command in USAGE {
        let about = node(&tree, command.path)
            .get_about()
            .map(ToString::to_string);
        let first = command.text.lines().next().unwrap_or_default();
        // A command whose synopsis line says what it does, or whose next line does, has it.
        let says = first.trim().contains("  ")
            || command
                .text
                .lines()
                .nth(1)
                .is_some_and(|line| line.starts_with(&" ".repeat(30)));
        assert_eq!(
            about.is_some_and(|about| !about.is_empty()),
            says,
            "{}: its description",
            command.path
        );
    }
    assert_eq!(
        node(&tree, "sync").get_about().map(ToString::to_string),
        Some("sidecars -> entity XML".to_string())
    );
    for shell in [
        clap_complete::Shell::Bash,
        clap_complete::Shell::Elvish,
        clap_complete::Shell::Fish,
        clap_complete::Shell::PowerShell,
        clap_complete::Shell::Zsh,
    ] {
        let mut script = Vec::new();
        clap_complete::generate(shell, &mut spec::tree(), "twaco", &mut script);
        let script = String::from_utf8(script).unwrap();
        for word in ["permissions", "only-projects"] {
            assert!(script.contains(word), "{shell}: {word}");
        }
        // Bash and zsh offer an action's words too; the others complete commands and flags.
        let values = matches!(
            shell,
            clap_complete::Shell::Bash | clap_complete::Shell::Zsh
        );
        assert_eq!(script.contains("seed"), values, "{shell}: seed");
        if shell != clap_complete::Shell::Bash {
            assert!(
                script.contains("report what would change, write nothing"),
                "{shell} describes flags"
            );
        }
    }
    let Command::Completions(completions) = parse(&["completions", "zsh"]).unwrap() else {
        panic!("completions parses as completions");
    };
    assert_eq!(completions.shell, Some(clap_complete::Shell::Zsh));
    assert!(parse(&["completions", "tcsh"]).is_err());
}

/// `documentation/COMMANDS.md` is the command table written out. `TWACO_BLESS=1` rewrites it.
#[test]
fn commands_md_is_the_command_table() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/documentation/COMMANDS.md");
    let generated = spec::commands_md();
    if std::env::var_os("TWACO_BLESS").is_some() {
        std::fs::write(path, &generated).unwrap();
        return;
    }
    let Ok(written) = std::fs::read_to_string(path) else {
        eprintln!("skipping: {path} is not packaged");
        return;
    };
    assert!(
        written.replace("\r\n", "\n") == generated,
        "documentation/COMMANDS.md is not the command table; run TWACO_BLESS=1 cargo test --bin twaco commands_md"
    );
}

/// The grammar clap parses with, written out: for the root, every family and every command, its
/// usage line, its help, its settings, and for each argument how it behaves, read from the built
/// tree and, where clap has no getter, by parsing. Two trees with equal dumps parse alike however
/// their commands were declared, so the dump holds a change of declaration to the grammar it
/// replaces. `TWACO_BLESS=1` rewrites `tests/fixtures/cli_grammar.txt`.
#[test]
fn the_grammar_is_the_dumped_grammar() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/cli_grammar.txt"
    );
    let generated = grammar_dump();
    if std::env::var_os("TWACO_BLESS").is_some() {
        std::fs::write(path, &generated).unwrap();
        return;
    }
    let Ok(written) = std::fs::read_to_string(path) else {
        eprintln!("skipping: {path} is not packaged");
        return;
    };
    assert!(
        written.replace("\r\n", "\n") == generated,
        "the command-line grammar is not tests/fixtures/cli_grammar.txt; if the change is meant, run TWACO_BLESS=1 cargo test --bin twaco grammar and review the diff"
    );
}

fn grammar_dump() -> String {
    let mut tree = spec::tree();
    tree.build();
    let mut probe = tree.clone();
    let mut out = String::new();
    dump_node(&mut probe, &tree, &[], &mut out);
    out
}

fn dump_node(probe: &mut clap::Command, node: &clap::Command, words: &[&str], out: &mut String) {
    use std::fmt::Write as _;
    let line = std::iter::once("twaco")
        .chain(words.iter().copied())
        .collect::<Vec<_>>()
        .join(" ");
    writeln!(out, "== {line}").unwrap();
    let usage = node
        .get_overridden_usage()
        .map_or_else(|| "-".to_string(), ToString::to_string);
    writeln!(out, "usage: {usage}").unwrap();
    let settings: Vec<&str> = [
        ("version", node.get_version().is_some()),
        ("disable-version-flag", node.is_disable_version_flag_set()),
        ("disable-help-flag", node.is_disable_help_flag_set()),
        (
            "disable-help-subcommand",
            node.is_disable_help_subcommand_set(),
        ),
        ("subcommand-required", node.is_subcommand_required_set()),
        (
            "arg-required-else-help",
            node.is_arg_required_else_help_set(),
        ),
        ("args-override-self", node.is_args_override_self()),
        (
            "allow-negative-numbers",
            node.is_allow_negative_numbers_set(),
        ),
        (
            "allow-missing-positional",
            node.is_allow_missing_positional_set(),
        ),
        (
            "allow-external-subcommands",
            node.is_allow_external_subcommands_set(),
        ),
        ("trailing-var-arg", node.is_trailing_var_arg_set()),
        ("no-binary-name", node.is_no_binary_name_set()),
        ("multicall", node.is_multicall_set()),
        ("hide", node.is_hide_set()),
        (
            "subcommand-negates-reqs",
            node.is_subcommand_negates_reqs_set(),
        ),
        (
            "subcommand-precedence-over-arg",
            node.is_subcommand_precedence_over_arg_set(),
        ),
        (
            "args-conflicts-with-subcommands",
            node.is_args_conflicts_with_subcommands_set(),
        ),
    ]
    .into_iter()
    .filter_map(|(name, set)| set.then_some(name))
    .collect();
    writeln!(out, "settings: {}", settings.join(" ")).unwrap();
    let aliases: Vec<&str> = node.get_all_aliases().collect();
    if !aliases.is_empty() {
        writeln!(out, "aliases: {}", aliases.join(" ")).unwrap();
    }
    let mut subcommands: Vec<&clap::Command> = node.get_subcommands().collect();
    subcommands.sort_by_key(|sub| sub.get_name());
    let names: Vec<&str> = subcommands.iter().map(|sub| sub.get_name()).collect();
    writeln!(out, "subcommands: {}", names.join(" ")).unwrap();
    if node.get_groups().next().is_some() {
        writeln!(out, "groups: {}", node.get_groups().count()).unwrap();
    }
    let mut args: Vec<&clap::Arg> = node.get_arguments().collect();
    args.sort_by_key(|arg| arg_key(arg));
    for arg in args {
        writeln!(out, "arg {}", arg_key(arg)).unwrap();
        for (field, value) in arg_fields(probe, words, arg) {
            writeln!(out, "    {field}: {value}").unwrap();
        }
    }
    writeln!(out, "help:").unwrap();
    for line in node.clone().render_help().to_string().lines() {
        writeln!(out, "| {line}").unwrap();
    }
    writeln!(out).unwrap();
    for sub in subcommands {
        let mut path = words.to_vec();
        path.push(sub.get_name());
        dump_node(probe, sub, &path, out);
    }
}

/// How the dump names an argument: `--name`, `-q`, or `<id>` for a positional.
fn arg_key(arg: &clap::Arg) -> String {
    if arg.is_positional() {
        format!("<{}>", arg.get_id())
    } else {
        flag_name(arg).unwrap_or_else(|| format!("({})", arg.get_id()))
    }
}

fn arg_fields(
    probe: &mut clap::Command,
    words: &[&str],
    arg: &clap::Arg,
) -> Vec<(&'static str, String)> {
    let yes = |set: bool| if set { "yes" } else { "no" }.to_string();
    let list = |items: Vec<String>| {
        if items.is_empty() {
            "-".to_string()
        } else {
            items.join(" ")
        }
    };
    let mut fields = vec![
        ("action", format!("{:?}", arg.get_action())),
        (
            "value_name",
            list(
                arg.get_value_names()
                    .unwrap_or_default()
                    .iter()
                    .map(ToString::to_string)
                    .collect(),
            ),
        ),
        (
            "num_args",
            arg.get_num_args()
                .map_or_else(|| "-".to_string(), |range| range.to_string()),
        ),
        ("allow_hyphen_values", yes(arg.is_allow_hyphen_values_set())),
        (
            "allow_negative_numbers",
            yes(arg.is_allow_negative_numbers_set()),
        ),
        ("required", yes(arg.is_required_set())),
        (
            "default",
            list(
                arg.get_default_values()
                    .iter()
                    .map(|value| format!("{:?}", value.to_string_lossy()))
                    .collect(),
            ),
        ),
        (
            "index",
            arg.get_index()
                .map_or_else(|| "-".to_string(), |index| index.to_string()),
        ),
    ];
    let mut flags: Vec<&str> = [
        ("global", arg.is_global_set()),
        ("hide", arg.is_hide_set()),
        ("require-equals", arg.is_require_equals_set()),
        ("exclusive", arg.is_exclusive_set()),
        ("last", arg.is_last_set()),
        ("trailing-var-arg", arg.is_trailing_var_arg_set()),
        ("ignore-case", arg.is_ignore_case_set()),
    ]
    .into_iter()
    .filter_map(|(name, set)| set.then_some(name))
    .collect();
    if arg.get_value_delimiter().is_some() {
        flags.push("value-delimiter");
    }
    if !arg.get_possible_values().is_empty() {
        flags.push("possible-values");
    }
    if arg.get_all_aliases().is_some() || arg.get_all_short_aliases().is_some() {
        flags.push("aliases");
    }
    fields.push((
        "other",
        list(flags.iter().map(ToString::to_string).collect()),
    ));
    // What clap has no getter for, asked of a parse: whether the flag may be given twice (a
    // switch overriding itself), and what it holds when given with no value (its default
    // missing value).
    let Some(name) = flag_name(arg).filter(|_| !words.is_empty()) else {
        return fields;
    };
    let takes_value = matches!(
        arg.get_action(),
        clap::ArgAction::Set | clap::ArgAction::Append
    );
    // A value the flag takes: any word, or a number where it takes a number (`--timeout`).
    let value = ["v", "1"]
        .into_iter()
        .find(|value| {
            let argv: Vec<&str> = std::iter::once("twaco")
                .chain(words.iter().copied())
                .chain([name.as_str(), value])
                .collect();
            !matches!(
                probe.try_get_matches_from_mut(argv),
                Err(error) if error.kind() == clap::error::ErrorKind::ValueValidation
            )
        })
        .unwrap_or("v");
    let given = |times: usize| -> Vec<String> {
        let mut argv: Vec<String> = std::iter::once("twaco")
            .chain(words.iter().copied())
            .map(str::to_string)
            .collect();
        for _ in 0..times {
            argv.push(name.clone());
            if takes_value {
                argv.push(value.to_string());
            }
        }
        argv
    };
    if !matches!(
        arg.get_action(),
        clap::ArgAction::Help | clap::ArgAction::Version
    ) {
        let twice = match probe.try_get_matches_from_mut(given(2)) {
            Ok(_) => "accepted".to_string(),
            Err(error) => format!("{:?}", error.kind()),
        };
        fields.push(("given twice", twice));
    }
    if takes_value {
        let mut argv = given(0);
        argv.push(name.clone());
        let bare = match probe.try_get_matches_from_mut(argv) {
            Ok(matches) => {
                let mut leaf = &matches;
                for word in words {
                    leaf = leaf
                        .subcommand_matches(word)
                        .expect("the probe names the leaf");
                }
                let raw: Vec<String> = leaf
                    .get_raw(arg.get_id().as_str())
                    .map(|values| {
                        values
                            .map(|value| format!("{:?}", value.to_string_lossy()))
                            .collect()
                    })
                    .unwrap_or_default();
                format!("holds {}", list(raw))
            }
            Err(error) => format!("{:?}", error.kind()),
        };
        fields.push(("given bare", bare));
    }
    fields
}

#[test]
fn a_blank_tools_variable_serves_every_group() {
    assert_eq!(crate::tool_groups(None, Some(String::new())), None);
    assert_eq!(crate::tool_groups(None, Some("  ".to_string())), None);
    assert_eq!(
        crate::tool_groups(None, Some("read".to_string())).as_deref(),
        Some("read")
    );
    assert_eq!(
        crate::tool_groups(Some("edit"), Some("read".to_string())).as_deref(),
        Some("edit")
    );
}

#[test]
fn state_format_selectors_reach_the_handler_and_refuse_repetition() {
    use super::mashup::MashupStateFormatCommand;
    let parsed = parse(&[
        "mashup",
        "state-format",
        "set",
        "Acme.Page",
        "dial",
        "--state",
        "Acme.Level",
        "--property",
        "TargetFormat",
        "--field",
        "Value",
        "--apply",
        "--json",
    ])
    .unwrap();
    let Command::Mashup(Mashup::StateFormat(format)) = parsed else {
        panic!("state-format route");
    };
    let MashupStateFormatCommand::Set(set) = format.command;
    assert_eq!(set.operands, ["Acme.Page", "dial"]);
    assert_eq!(set.state.as_deref(), Some("Acme.Level"));
    assert_eq!(set.property.as_deref(), Some("TargetFormat"));
    assert_eq!(set.field.as_deref(), Some("Value"));
    assert!(set.apply.apply && set.json.json);
    let parsed = parse(&[
        "mashup",
        "state-format",
        "set",
        "Acme.Page",
        "grid",
        "--state",
        "Acme.Status",
        "--column",
        "status",
        "--icon-only",
    ])
    .unwrap();
    let Command::Mashup(Mashup::StateFormat(format)) = parsed else {
        panic!("state-format route");
    };
    let MashupStateFormatCommand::Set(set) = format.command;
    assert_eq!(set.column.as_deref(), Some("status"));
    assert!(set.icon_only);
    for flag in ["--state", "--field", "--column"] {
        assert!(parse(&[
            "mashup",
            "state-format",
            "set",
            "Acme.Page",
            "grid",
            flag,
            "a",
            flag,
            "b"
        ])
        .is_err());
    }
}

#[test]
fn building_block_help_requires_a_namespaced_name() {
    let help = node(&spec::tree(), "new building-block")
        .render_help()
        .to_string();
    assert!(help.contains("namespaced name, e.g. Acme.Orders"), "{help}");
}

#[test]
fn diagnostic_filter_is_global_before_and_after_nested_commands() {
    for words in [
        vec![
            "twaco",
            "--log",
            "debug",
            "mashup",
            "new",
            "Acme.Copy",
            "--from",
            "Acme.Source",
        ],
        vec![
            "twaco",
            "menu",
            "item",
            "set",
            "Acme.Main",
            "Home",
            "--title",
            "Start",
            "--log",
            "debug",
        ],
    ] {
        let matches = spec::tree().try_get_matches_from(words).unwrap();
        assert_eq!(spec::log_options(&matches).0.as_deref(), Some("debug"));
        Command::from_arg_matches(&matches).unwrap();
    }
}

#[test]
fn label_pairs_cli_accepts_repeated_fields_and_panel_options() {
    let Command::Mashup(Mashup::Recipe(args)) = parse(&[
        "mashup",
        "recipe",
        "label-pairs",
        "Acme.Asset_MU",
        "details",
        "--data",
        "data:Acme.Manager.GetAssets",
        "--field",
        "id:Identifier",
        "--field",
        "assetName",
        "--title",
        "Details",
        "--columns",
        "3",
        "--replace",
        "ptcspropertydisplay-8",
        "--apply",
        "--json",
    ])
    .unwrap() else {
        panic!("recipe command")
    };
    assert_eq!(args.fields, ["id:Identifier", "assetName"]);
    assert_eq!(args.label_columns, Some(3));
    assert_eq!(args.replace.as_deref(), Some("ptcspropertydisplay-8"));
    assert_eq!(args.title.as_deref(), Some("Details"));
}

#[test]
fn detail_recipe_flags_parse() {
    let Command::Mashup(Mashup::Recipe(args)) = parse(&[
        "mashup",
        "recipe",
        "label-pairs",
        "Acme.Detail_MU",
        "details",
        "--data",
        "data:Acme.Records.GetRecord",
        "--row",
        "first",
        "--layout",
        "inline",
        "--status",
        "status",
        "--status-state",
        "Acme.Status",
        "--x-title",
        "Category",
        "--y-title",
        "Count",
    ])
    .unwrap() else {
        panic!("recipe");
    };
    assert_eq!(args.row.as_deref(), Some("first"));
    assert_eq!(args.layout.as_deref(), Some("inline"));
    assert_eq!(args.status.as_deref(), Some("status"));
    assert_eq!(args.status_state.as_deref(), Some("Acme.Status"));
    assert_eq!(args.x_title.as_deref(), Some("Category"));
    assert_eq!(args.y_title.as_deref(), Some("Count"));
}

#[test]
fn source_add_accepts_service_without_selection_options() {
    let Command::Mashup(Mashup::Source(source)) = parse(&[
        "mashup",
        "source",
        "add",
        "Acme.Detail_MU",
        "Acme.Records",
        "GetRecord",
    ])
    .unwrap() else {
        panic!("source command");
    };
    let super::mashup::MashupSourceCommand::Add(args) = source.command else {
        panic!("source add");
    };
    assert_eq!(
        args.operands,
        ["Acme.Detail_MU", "Acme.Records", "GetRecord"]
    );
    assert!(!args.apply.apply);
}

#[test]
fn task_index_precedes_the_full_listing_and_names_real_commands() {
    let tasks = twaco::core::guide::TASKS;
    let listing = spec::listing();
    assert!(listing.find(tasks).unwrap() < listing.find("The full listing follows.").unwrap());
    assert!(listing.contains("twaco <family> --help lists every subcommand of a family"));
    assert!(
        listing
            .find("Create a mashup -> `twaco mashup new")
            .unwrap()
            < listing
                .lines()
                .take(40)
                .map(|line| line.len() + 1)
                .sum::<usize>()
    );
    for line in tasks.lines().filter(|line| line.starts_with("- ")) {
        let plain = line.replace('`', "");
        let command = plain
            .split_once("twaco ")
            .expect("a task names a command")
            .1;
        let words = command
            .split_whitespace()
            .take_while(|word| !word.starts_with(['<', '-', '(']))
            .collect::<Vec<_>>();
        let path = words.join(" ");
        assert!(
            USAGE.iter().any(|usage| path == usage.path
                || path.starts_with(&format!("{} ", usage.path))
                || usage.path.starts_with(&format!("{path} "))),
            "unknown task command: {line}"
        );
    }
}

#[test]
fn every_suggested_deploy_command_uses_the_real_cli_grammar() {
    let sources = [
        include_str!("../core/entity/new.rs"),
        include_str!("../core/newblock.rs"),
        include_str!("refactor.rs"),
        include_str!("../mcp/refactor.rs"),
    ];
    let mut checked = 0;
    for source in sources {
        for tail in source.split("twaco deploy ").skip(1) {
            let end = tail.find(['"', '`', '\n']).unwrap_or(tail.len());
            let text = &tail[..end];
            // Prose after a command is outside the command's literal flags.
            let text = text
                .split(" to ")
                .next()
                .unwrap()
                .split("; then ")
                .next()
                .unwrap()
                .split(". ")
                .next()
                .unwrap();
            let command = format!("twaco deploy {}", text.replace("{}", "Acme"));
            let command = command.trim_end_matches(['.', ';']);
            spec::tree()
                .try_get_matches_from(command.split_whitespace())
                .unwrap_or_else(|e| panic!("{command}: {e}"));
            checked += 1;
        }
    }
    assert!(
        checked >= 4,
        "creation plans and both adapters must be checked"
    );
}

#[test]
fn root_help_makes_new_thing_discoverable_alongside_thing_group() {
    let mut tree = spec::tree();
    let help = tree.render_long_help().to_string();
    assert!(help.contains(
        "Create a Thing from a template -> `twaco new thing <name> --template <ThingTemplate>`"
    ));
    assert!(help.contains("  new thing <name>"));
    assert!(help.contains("  new thing-group <name>"));
}

#[test]
fn a_push_refusal_keeps_its_cli_wording() {
    use twaco::core::push::Refusal;
    let cases = [
        (
            Refusal::DeletedOnServer,
            "the entity was deleted on the server since the last sync; pushing would recreate it",
        ),
        (
            Refusal::UnknownAncestor { server: "s".into(), policy_changed: true },
            "the server has a different version (s) and the baseline was recorded under a different server-owned policy, so it cannot say which side changed; if the repository and the server agree, `twaco entity status Things/A.T --record` records a baseline under the current policy; otherwise look at the server's copy with `twaco entity diff Things/A.T`, then `twaco entity pull Things/A.T --apply` or overwrite it with --force --apply",
        ),
        (
            Refusal::UnknownAncestor { server: "s".into(), policy_changed: false },
            "the server has a different version (s) and there is no baseline to say which side changed; inspect `twaco entity diff Things/A.T` (or `twaco entity get Things/A.T`), then `twaco entity pull Things/A.T --apply` or overwrite it with --force --apply; once both sides agree, `twaco entity status Things/A.T --record` records the baseline",
        ),
        (
            Refusal::Conflict { server: "s".into(), baseline: "b".into() },
            "the server changed since the last sync (server baseline b, server now s); pushing would overwrite that change; inspect `twaco entity diff Things/A.T`, then `twaco entity pull Things/A.T --apply` or overwrite it with --force --apply",
        ),
        (
            Refusal::EncryptedServerOwned { parts: vec!["p".into(), "q".into()] },
            "the server's p, q holds an encrypted value, which an import cannot carry, so pushing would clear it; `twaco deploy` sets it again through its deploy hook, or pass --force and set it again yourself",
        ),
    ];
    for (refusal, expected) in cases {
        assert_eq!(
            super::entity::refusal_text(&refusal, "Things/A.T"),
            expected
        );
    }
}

#[test]
fn a_push_failure_keeps_its_cli_wording() {
    use twaco::core::push::{PushError, RecoveryStep};
    use twaco::core::server::{Method, ServerError};
    let push = |why| twaco::core::commands::push::PushCommandError::Push {
        label: "Things/A.T".into(),
        why,
        backup: None,
    };
    let word = |error: twaco::core::commands::push::PushCommandError| {
        error.describe(Some(&super::entity::recovery_step_text))
    };
    assert_eq!(
        word(push(PushError::MissingProject("P".into()))),
        "Things/A.T: project P is not on the server; push it first (`twaco entity push Projects/P --apply`)"
    );
    for (step, text) in [
        (
            RecoveryStep::ShowKeptCopy {
                entity: "Things/A.T".into(),
            },
            "`twaco entity diff Things/A.T`",
        ),
        (
            RecoveryStep::InspectDiff {
                entity: "Things/A.T".into(),
            },
            "`twaco entity diff Things/A.T`",
        ),
        (
            RecoveryStep::AdoptServerExport,
            "`twaco adopt <export.xml> --apply`",
        ),
        (
            RecoveryStep::ForcePush {
                entity: "Things/A.T".into(),
            },
            "`twaco entity push Things/A.T --force --apply`",
        ),
        (
            RecoveryStep::CheckStatus {
                entity: "Things/A.T".into(),
            },
            "`twaco entity status Things/A.T`",
        ),
        (
            RecoveryStep::CheckStatusAndDiff {
                entity: "Things/A.T".into(),
            },
            "`twaco entity status Things/A.T` and `twaco entity diff Things/A.T`",
        ),
    ] {
        assert_eq!(super::entity::recovery_step_text(&step), text);
    }
    assert_eq!(
        word(push(PushError::Remote(ServerError::Rejected {
            method: Method::Post,
            url: "http://localhost/x".into(),
            body: "DataShape [Acme.External] does not exist".into(),
        }))),
        format!(
            "Things/A.T: {}; run `twaco entity push DataShapes/Acme.External --apply` first, or `twaco deploy --apply`",
            ServerError::Rejected {
                method: Method::Post,
                url: "http://localhost/x".into(),
                body: "DataShape [Acme.External] does not exist".into(),
            }
        )
    );
    assert_eq!(
        word(twaco::core::commands::push::PushCommandError::DependencyAbsent {
            label: "Things/A.T".into(),
            dependency: "DataShapes/Acme.Rows".into(),
        }),
        "Things/A.T: referenced DataShapes/Acme.Rows is absent from the server; run `twaco entity push DataShapes/Acme.Rows --apply` first, or `twaco deploy --apply`"
    );
}

#[test]
fn refusal_advice_words_every_step_it_is_given() {
    use twaco::core::push::PushStep::*;
    // A sequence core does not produce today still gets every step worded.
    let text = super::entity::refusal_advice(&[ForceOverwrite, InspectServerCopy], "Things/A.T");
    assert!(text.contains("--force --apply"), "{text}");
    assert!(text.contains("`twaco entity diff Things/A.T`"), "{text}");
}

#[test]
fn a_failed_import_keeps_its_cli_wording() {
    assert_eq!(
        super::source::deploy_step_text(&twaco::core::deploy::DeployStep::LeaveOut {
            entity: "Things/A.Q".into()
        }),
        "the server refused Things/A.Q: `--exclude Things/A.Q --with-dependents` leaves it and what references it out of the import"
    );
}

#[test]
fn a_failed_import_puts_the_leave_out_advice_where_it_always_stood() {
    use twaco::core::deploy::{DeployError, DeployStep};
    use twaco::core::server::ServerError;
    let import = || DeployError::Import {
        project: "Acme".into(),
        source: Box::new(ServerError::InvalidUrl("x".into())),
        imported: vec!["Base".into()],
        notes: Box::new([
            "the Importer said no".to_string(),
            "AIAgents/A put back".to_string(),
        ]),
        steps: Box::new([(
            1,
            DeployStep::LeaveOut {
                entity: "Things/A.Q".into(),
            },
        )]),
        plans: Vec::new(),
    };
    let hint = "the server refused Things/A.Q: `--exclude Things/A.Q --with-dependents` leaves it and what references it out of the import";
    let inner = format!(
        "project Acme import failed: invalid server URL: x; already imported and recorded: Base; the Importer said no; {hint}; AIAgents/A put back"
    );
    let word = super::source::deploy_step_text;
    // (a) The advice follows the Importer's reason and precedes the put-back notes.
    assert_eq!(import().describe(Some(&word)), inner);
    // (b) The wrappers add their text after the advice.
    let after = DeployError::AfterImport {
        imported: vec!["Base".into()],
        source: Box::new(import()),
    };
    assert_eq!(
        after.describe(Some(&word)),
        format!("{inner}; already imported and recorded: Base")
    );
}
