//! The lazy-credential regression: offline commands must run in a genuinely empty environment.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

fn contract_git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn contract_repo(subdir: bool) -> Option<(tempfile::TempDir, PathBuf)> {
    if Command::new("git").arg("--version").output().is_err() {
        eprintln!("skipping contract git integration test: git is not on PATH");
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    contract_git(dir.path(), &["init", "--quiet"]);
    contract_git(dir.path(), &["config", "user.name", "Acme Test"]);
    contract_git(
        dir.path(),
        &["config", "user.email", "test@example.invalid"],
    );
    std::fs::write(dir.path().join("README.md"), "Acme solution\n").unwrap();
    contract_git(dir.path(), &["add", "."]);
    contract_git(
        dir.path(),
        &[
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "-m",
            "before solution",
        ],
    );
    let root = if subdir {
        dir.path().join("nested/solution")
    } else {
        dir.path().to_path_buf()
    };
    std::fs::create_dir_all(root.join("ThingShapes")).unwrap();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname='Acme.App'\n").unwrap();
    contract_entity(&root, "STRING");
    contract_git(dir.path(), &["add", "."]);
    contract_git(
        dir.path(),
        &[
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "-m",
            "solution",
        ],
    );
    Some((dir, root))
}

fn contract_entity(root: &Path, base_type: &str) {
    std::fs::write(root.join("ThingShapes/Acme.Shape.xml"), format!(r#"<Entities><ThingShapes><ThingShape name="Acme.Shape" projectName="Acme.App"><PropertyDefinitions><PropertyDefinition name="value" baseType="{base_type}"/></PropertyDefinitions></ThingShape></ThingShapes></Entities>"#)).unwrap();
}

fn run_contract(root: &Path, args: &[&str]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_twaco"));
    command
        .current_dir(root)
        .args(["contract", "diff"])
        .args(args)
        .env_clear();
    // Only git and Windows process startup need these; no profile or credentials are supplied.
    for key in ["PATH", "SystemRoot", "TEMP", "TMP"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command.output().unwrap()
}

#[test]
fn contract_git_reports_breaking_and_compatible_changes_offline_without_writes() {
    let Some((_dir, root)) = contract_repo(false) else {
        return;
    };
    let before = Command::new("git")
        .current_dir(&root)
        .args(["status", "--porcelain=v1"])
        .output()
        .unwrap();
    let no_change = run_contract(&root, &["--against", "HEAD"]);
    assert!(
        no_change.status.success(),
        "{}",
        String::from_utf8_lossy(&no_change.stderr)
    );
    assert!(String::from_utf8_lossy(&no_change.stdout).contains("contract against HEAD: no change"));
    let after = Command::new("git")
        .current_dir(&root)
        .args(["status", "--porcelain=v1"])
        .output()
        .unwrap();
    assert_eq!(before.stdout, after.stdout);
    contract_entity(&root, "NUMBER");
    let output = run_contract(&root, &["--against", "HEAD", "--json"]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["breaking"][0]["kind"], "property");
    assert_eq!(report["breaking"][0]["entity"], "ThingShapes/Acme.Shape");
    assert_eq!(report["compatible"].as_array().unwrap().len(), 0);
    contract_entity(&root, "STRING");
    let path = root.join("ThingShapes/Acme.Shape.xml");
    let xml = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        xml.replace(
            "</PropertyDefinitions>",
            "<PropertyDefinition name=\"added\" baseType=\"STRING\"/></PropertyDefinitions>",
        ),
    )
    .unwrap();
    let output = run_contract(&root, &["--against", "HEAD", "--detail", "--json"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(report["breaking"].as_array().unwrap().is_empty());
    assert_eq!(report["compatible"][0]["member"], "added");
    assert!(!root.join(".twaco").exists());
}

#[test]
fn contract_git_loads_the_revision_solution_in_a_subdirectory() {
    let Some((_dir, root)) = contract_repo(true) else {
        return;
    };
    contract_entity(&root, "NUMBER");
    let output = run_contract(&root, &["--against", "HEAD", "--json"]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["breaking"].as_array().unwrap().len(), 1);
    let refused = run_contract(&root, &["--against", "HEAD~1"]);
    assert!(!refused.status.success());
    let error = String::from_utf8_lossy(&refused.stderr);
    assert!(error.contains("HEAD~1 has no twaco.toml at nested/solution; contract diff compares two twaco solutions"), "{error}");
}

#[test]
fn contract_git_uses_each_revisions_own_layout_configuration() {
    let Some((_dir, root)) = contract_repo(false) else {
        return;
    };
    std::fs::create_dir(root.join("new-layout")).unwrap();
    std::fs::rename(
        root.join("ThingShapes"),
        root.join("new-layout/ThingShapes"),
    )
    .unwrap();
    std::fs::write(
        root.join("twaco.toml"),
        "[[project]]\nname='Acme.App'\nroot='new-layout'\n",
    )
    .unwrap();
    let output = run_contract(&root, &["--against", "HEAD", "--json"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"], "contract against HEAD: no change");
}

#[test]
fn contract_git_project_filter_can_report_a_project_removed_from_the_new_config() {
    let Some((_dir, root)) = contract_repo(false) else {
        return;
    };
    std::fs::write(
        root.join("twaco.toml"),
        "[[project]]\nname='Acme.Other'\nroot='Other'\n",
    )
    .unwrap();
    let output = run_contract(
        &root,
        &["--against", "HEAD", "--project", "Acme.App", "--json"],
    );
    assert_eq!(
        output.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["breaking"].as_array().unwrap().len(), 1);
    assert_eq!(report["breaking"][0]["entity"], "ThingShapes/Acme.Shape");
    assert_eq!(report["breaking"][0]["change"], "removed");
    let unknown = run_contract(&root, &["--against", "HEAD", "--project", "Acme.Unknown"]);
    assert!(!unknown.status.success());
    assert!(String::from_utf8_lossy(&unknown.stderr)
        .contains("neither solution has a project named Acme.Unknown"));
}

#[test]
fn contract_git_refuses_missing_config_bad_revision_missing_flag_and_non_git_solution() {
    let Some((_dir, root)) = contract_repo(false) else {
        return;
    };
    for (args, expected) in [
        (
            vec!["--against", "HEAD~1"],
            "HEAD~1 has no twaco.toml at .; contract diff compares two twaco solutions",
        ),
        (
            vec!["--against", "Acme.NotARevision"],
            "bad git revision Acme.NotARevision",
        ),
        (vec![], "needs --against <git rev>"),
    ] {
        let output = run_contract(&root, &args);
        assert!(!output.status.success());
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains(expected), "{error}");
        if args.contains(&"Acme.NotARevision") {
            assert!(error.contains("origin/main"));
            assert!(error.contains("fatal:"));
        }
    }
    let non_git = tempfile::tempdir().unwrap();
    std::fs::write(
        non_git.path().join("twaco.toml"),
        "[[project]]\nname='Acme.App'\n",
    )
    .unwrap();
    let output = run_contract(non_git.path(), &["--against", "HEAD"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("not a git repository"));
}

#[test]
fn requirements_init_and_check_are_offline_and_missing_declarations_exit_one() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname='Acme.App'\n").unwrap();
    std::fs::create_dir_all(root.join("Things")).unwrap();
    std::fs::write(root.join("Things/Acme.Ref.xml"), r#"<Entities majorVersion="10" minorVersion="1"><Things><Thing name="Acme.Ref" projectName="Acme.App" thingTemplate="GenericThing"/></Things></Entities>"#).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap()
    };
    let offline_profile = run(&["requirements", "check", "--profile", "production"]);
    assert_eq!(offline_profile.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&offline_profile.stderr).contains("it needs --server"));
    let missing = run(&["requirements", "check"]);
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("requirements init"));
    let gates = run(&["check"]);
    assert!(String::from_utf8_lossy(&gates.stdout).contains("skip    requirements"));
    assert!(String::from_utf8_lossy(&gates.stdout).contains("requirements.toml is absent"));
    let plan = run(&["requirements", "init"]);
    assert!(
        plan.status.success(),
        "{}",
        String::from_utf8_lossy(&plan.stderr)
    );
    assert!(String::from_utf8_lossy(&plan.stdout).contains("--apply writes requirements.toml"));
    assert!(!root.join("requirements.toml").exists());
    let init = run(&["requirements", "init", "--apply", "--json"]);
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&init.stdout).unwrap();
    assert_eq!(value["written"], true);
    let check = run(&["requirements", "check", "--json"]);
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&check.stdout).unwrap();
    assert_eq!(value["ok"], true);
    let path = root.join("requirements.toml");
    let bytes = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        bytes
            .lines()
            .filter(|line| !line.contains("\"GenericThing\""))
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let check = run(&["requirements", "check", "--detail", "--json"]);
    assert_eq!(check.status.code(), Some(1));
    let value: serde_json::Value = serde_json::from_slice(&check.stdout).unwrap();
    assert_eq!(
        value["findings"][0]["requirement"],
        "ThingTemplates/GenericThing"
    );
    assert_eq!(value["findings"][0]["referrers"][0], "Things/Acme.Ref");
    assert!(!run(&["requirements", "init", "--apply"]).status.success());
    assert!(!root.join(".twaco/profiles/default.toml").exists());
}

#[test]
fn offline_projects_needs_no_profile_or_environment() {
    let root_guard = tempfile::Builder::new()
        .prefix("twaco-offline-")
        .tempdir()
        .unwrap();
    let root = root_guard.path().to_path_buf();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"Offline\"\n").unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .arg("projects")
        .current_dir(&root)
        .env_clear()
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!root.join(".twaco/profiles/default.toml").exists());

    let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .args(["projects", "--json"])
        .current_dir(&root)
        .env_clear()
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["projects"][0]["name"], "Offline");
    assert_eq!(report["misfiled"], serde_json::json!([]));
}

#[test]
fn doctor_json_is_structured_like_its_mcp_report() {
    let root_guard = tempfile::tempdir().unwrap();
    let root = root_guard.path();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .args(["doctor", "--json"])
        .current_dir(root)
        .env_clear()
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(report["ok"].is_boolean(), "{report}");
    assert!(report["failed"].is_u64(), "{report}");
    assert!(report["items"].is_array(), "{report}");
    assert_eq!(
        output.status.code() == Some(0),
        report["ok"].as_bool().unwrap(),
        "{report}"
    );
}

#[test]
fn localization_edits_plan_then_apply_without_a_server() {
    let directory = tempfile::Builder::new()
        .prefix("twaco-localization-")
        .tempdir()
        .unwrap();
    let root = directory.path();
    std::fs::write(
        root.join("twaco.toml"),
        "[[project]]\nname = \"Acme.App\"\n",
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap()
    };

    let plan = run(&["localization", "set", "Acme.App.Title", "--value", "Title"]);
    assert!(plan.status.success());
    assert!(String::from_utf8_lossy(&plan.stdout).contains("plan: 1 file(s)"));
    assert!(!root
        .join("localization/Acme.App/LocalizationTable.xml")
        .exists());
    let applied = run(&[
        "localization",
        "set",
        "Acme.App.Title",
        "--value",
        "Title",
        "--apply",
    ]);
    assert!(applied.status.success());
    assert!(String::from_utf8_lossy(&applied.stdout).contains("wrote 1 file(s)"));
    assert!(root
        .join("localization/Acme.App/LocalizationTable.xml")
        .exists());

    assert!(run(&[
        "localization",
        "new",
        "de",
        "--language-common",
        "German",
        "--apply"
    ])
    .status
    .success());
    assert!(run(&[
        "localization",
        "set",
        "Acme.App.Title",
        "--value",
        "Titel",
        "--table",
        "de",
        "--apply"
    ])
    .status
    .success());
    assert!(
        run(&["localization", "remove", "Acme.App.Title", "--apply"])
            .status
            .success()
    );
    for file in [
        "localization/Acme.App/LocalizationTable.xml",
        "localization/Acme.App/LocalizationTable_de.xml",
    ] {
        assert!(
            !String::from_utf8_lossy(&std::fs::read(root.join(file)).unwrap())
                .contains("Acme.App.Title")
        );
    }
    assert_eq!(
        run(&["localization", "set", "Acme.App.Title"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(run(&["localization", "new"]).status.code(), Some(2));
    assert_eq!(
        run(&["localization", "status", "--profile", "missing"])
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn types_command_writes_shared_declarations_and_second_run_is_clean() {
    let root_guard = tempfile::Builder::new()
        .prefix("twaco-types-command-")
        .tempdir()
        .unwrap();
    let root = root_guard.path().to_path_buf();
    std::fs::create_dir_all(root.join("Things")).unwrap();
    std::fs::create_dir_all(root.join("DataShapes")).unwrap();
    std::fs::create_dir_all(root.join("src/T/services/Run")).unwrap();
    std::fs::create_dir_all(root.join("src/T/services/Stale")).unwrap();
    std::fs::write(
        root.join("twaco.toml"),
        "[[project]]\nname = \"P\"\ncollections = [\"Things\", \"DataShapes\"]\n",
    )
    .unwrap();
    std::fs::write(
        root.join(".gitignore"),
        ".twaco/types/\n**/services/*/jsconfig.json\n**/services/*/twaco-globals.d.ts\n",
    )
    .unwrap();
    std::fs::write(
        root.join("Things/T.xml"),
        "<Entities><Things><Thing name=\"T\" projectName=\"P\" thingTemplate=\"GenericThing\"><ThingShape>\
         <PropertyDefinitions><PropertyDefinition name=\"Rows\" baseType=\"INFOTABLE\" aspect.dataShape=\"Rows\"/></PropertyDefinitions>\
         <ServiceDefinitions><ServiceDefinition name=\"Run\"><ParameterDefinitions>\
         <FieldDefinition name=\"count\" baseType=\"NUMBER\" description=\"How many\"/>\
         </ParameterDefinitions><ResultType baseType=\"STRING\"/></ServiceDefinition></ServiceDefinitions>\
         </ThingShape></Thing></Things></Entities>",
    )
    .unwrap();
    std::fs::write(
        root.join("src/T/services/Run/script.js"),
        "result = count;\n",
    )
    .unwrap();
    std::fs::write(root.join("src/T/services/Stale/script.js"), "stale();\n").unwrap();
    std::fs::write(
        root.join("Things/Broken.xml"),
        "<Entities><Things><Thing name=\"Broken\"",
    )
    .unwrap();
    std::fs::write(
        root.join("DataShapes/Rows.xml"),
        "<Entities><DataShapes><DataShape name=\"Rows\" projectName=\"P\"><FieldDefinitions>\
         <FieldDefinition name=\"Value\" baseType=\"NUMBER\"/>\
         </FieldDefinitions></DataShape></DataShapes></Entities>",
    )
    .unwrap();

    let run = || {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .arg("types")
            .current_dir(&root)
            .env_clear()
            .output()
            .unwrap()
    };
    let first = run();
    assert!(
        first.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert!(String::from_utf8_lossy(&first.stderr).contains("skipped"));
    assert!(String::from_utf8_lossy(&first.stdout)
        .contains("typed 1 entities, 1 DataShapes and 1 services (6 files written)"));
    let directory = root.join(".twaco/types");
    let before: Vec<Vec<u8>> = [
        "twx.d.ts",
        "datashapes.d.ts",
        "entities.d.ts",
        "collections.d.ts",
    ]
    .iter()
    .map(|name| std::fs::read(directory.join(name)).unwrap())
    .collect();
    assert!(String::from_utf8_lossy(&before[2]).contains("Rows: twx.INFOTABLE<twx.ds.D_Rows>"));
    let project = root.join("src/T/services/Run");
    assert!(std::fs::read_to_string(project.join("jsconfig.json"))
        .unwrap()
        .contains("../../../../.twaco/types/*.d.ts"));
    let globals = std::fs::read_to_string(project.join("twaco-globals.d.ts")).unwrap();
    assert!(globals.contains("declare const me: twx.E_T;"));
    assert!(globals.contains("/** How many */\ndeclare let count: number;"));
    assert!(globals.contains("declare let result: string;"));
    assert!(!root.join("src/T/services/Stale/jsconfig.json").exists());

    let second = run();
    assert!(
        second.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert!(String::from_utf8_lossy(&second.stdout).contains("(0 files written)"));
    let after: Vec<Vec<u8>> = [
        "twx.d.ts",
        "datashapes.d.ts",
        "entities.d.ts",
        "collections.d.ts",
    ]
    .iter()
    .map(|name| std::fs::read(directory.join(name)).unwrap())
    .collect();
    assert_eq!(after, before);
}

#[test]
fn sync_check_relayout_reports_without_writing_then_the_migration_settles() {
    let root_guard = tempfile::Builder::new()
        .prefix("twaco-relayout-")
        .tempdir()
        .unwrap();
    let root = root_guard.path().to_path_buf();
    let entity_dir = root.join("Things");
    let service_dir = root.join("src/T/services/S");
    std::fs::create_dir_all(&entity_dir).unwrap();
    std::fs::create_dir_all(&service_dir).unwrap();
    std::fs::write(
        root.join("twaco.toml"),
        "[format]\nindent_cdata_payload = false\n\n[[project]]\nname = \"P\"\ncollections = [\"Things\"]\n",
    )
    .unwrap();
    let entity = b"<Entities><Things><Thing name=\"T\" projectName=\"P\"><ThingShape>\
<ServiceDefinitions><ServiceDefinition name=\"S\"></ServiceDefinition></ServiceDefinitions>\
<ServiceImplementations><ServiceImplementation name=\"S\" handlerName=\"Script\">\
<ConfigurationTables><ConfigurationTable name=\"Script\"><Rows><Row>\
<code><![CDATA[\n            var a = 1;\n            ]]></code>\
</Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations>\
</ThingShape></Thing></Things></Entities>";
    let entity_path = entity_dir.join("T.xml");
    std::fs::write(&entity_path, entity).unwrap();
    std::fs::write(
        service_dir.join("definition.xml"),
        "<ServiceDefinition name=\"S\"></ServiceDefinition>\n",
    )
    .unwrap();
    std::fs::write(service_dir.join("script.js"), "var a = 1;").unwrap();

    let check = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .args(["sync", "--all", "--check", "--relayout"])
        .current_dir(&root)
        .env_clear()
        .output()
        .unwrap();
    assert_eq!(
        check.status.code(),
        Some(1),
        "the migration should be reported as drift"
    );
    assert_eq!(
        std::fs::read(&entity_path).unwrap(),
        entity,
        "--check must not write"
    );

    let apply = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .args(["sync", "--all", "--relayout"])
        .current_dir(&root)
        .env_clear()
        .output()
        .unwrap();
    assert!(
        apply.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&apply.stderr)
    );
    let migrated = std::fs::read_to_string(&entity_path).unwrap();
    assert!(migrated.contains("<code><![CDATA[\nvar a = 1;\n]]></code>"));

    let settled = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .args(["sync", "--all", "--check", "--relayout"])
        .current_dir(&root)
        .env_clear()
        .output()
        .unwrap();
    assert!(
        settled.status.success(),
        "a second relayout check must be clean"
    );
}

#[test]
fn a_writing_command_is_refused_while_another_holds_the_workspace() {
    let root_guard = tempfile::Builder::new()
        .prefix("twaco-locked-")
        .tempdir()
        .unwrap();
    let root = root_guard.path().to_path_buf();
    std::fs::create_dir_all(root.join("Things")).unwrap();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
    std::fs::write(
        root.join("Things/T.xml"),
        "<Entities><Things><Thing name=\"T\" projectName=\"P\"></Thing></Things></Entities>",
    )
    .unwrap();

    // This test process plays the other command, a deploy in progress.
    let held = twaco::core::lock::acquire(&root, "deploy", &[]).unwrap();
    let twaco = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(&root)
            .env_clear()
            .output()
            .unwrap()
    };

    let writing = twaco(&["sync", "--all"]);
    assert_eq!(writing.status.code(), Some(2));
    let said = String::from_utf8_lossy(&writing.stderr);
    assert!(
        said.contains("another twaco command") && said.contains("twaco deploy"),
        "{said}"
    );

    let reading = twaco(&["sync", "--all", "--check"]);
    assert_ne!(
        reading.status.code(),
        Some(2),
        "a read-only run is not blocked: {}",
        String::from_utf8_lossy(&reading.stderr)
    );

    let types = twaco(&["types"]);
    assert_eq!(
        types.status.code(),
        Some(2),
        "types must take the workspace lock"
    );

    drop(held);
    let free = twaco(&["sync", "--all"]);
    assert!(!String::from_utf8_lossy(&free.stderr).contains("another twaco command"));
}

#[test]
fn a_service_sidecar_missing_its_script_fails_the_sidecars_gate() {
    let root_guard = tempfile::Builder::new()
        .prefix("twaco-incomplete-")
        .tempdir()
        .unwrap();
    let root = root_guard.path().to_path_buf();
    let service_dir = root.join("src/T/services/S");
    std::fs::create_dir_all(root.join("Things")).unwrap();
    std::fs::create_dir_all(&service_dir).unwrap();
    std::fs::write(
        root.join("twaco.toml"),
        "[[project]]\nname = \"P\"\ncollections = [\"Things\"]\n",
    )
    .unwrap();
    std::fs::write(
        root.join("Things/T.xml"),
        "<Entities><Things><Thing name=\"T\" projectName=\"P\"><ThingShape>\
<ServiceDefinitions><ServiceDefinition name=\"S\"></ServiceDefinition></ServiceDefinitions>\
<ServiceImplementations><ServiceImplementation name=\"S\" handlerName=\"Script\">\
<ConfigurationTables><ConfigurationTable name=\"Script\"><Rows><Row>\
<code><![CDATA[\nvar a = 1;\n]]></code>\
</Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations>\
</ThingShape></Thing></Things></Entities>",
    )
    .unwrap();
    // The definition is there; the script was deleted.
    std::fs::write(
        service_dir.join("definition.xml"),
        "<ServiceDefinition name=\"S\"></ServiceDefinition>\n",
    )
    .unwrap();

    let check = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .args(["check", "--detail"])
        .current_dir(&root)
        .env_clear()
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&check.stdout);
    assert!(!check.status.success(), "stdout={stdout}");
    assert!(
        stdout.contains("incomplete") && stdout.contains("script.js"),
        "stdout={stdout}"
    );
}

#[test]
fn the_line_endings_gate_skips_what_git_ignores() {
    // The solution sits in a folder whose own .gitignore would hide notes.md: it must not count.
    let outer_guard = tempfile::Builder::new()
        .prefix("twaco-ignored-")
        .tempdir()
        .unwrap();
    let outer = outer_guard.path().to_path_buf();
    std::fs::create_dir_all(&outer).unwrap();
    std::fs::write(outer.join(".gitignore"), "notes.md\n").unwrap();
    let root = outer.join("solution");
    std::fs::create_dir_all(root.join("Things")).unwrap();
    std::fs::create_dir_all(root.join("raw")).unwrap();
    std::fs::write(
        root.join("twaco.toml"),
        "[[project]]\nname = \"P\"\ncollections = [\"Things\"]\n",
    )
    .unwrap();
    std::fs::write(root.join(".gitignore"), "raw/\n").unwrap();
    std::fs::write(root.join("raw/config.yaml"), "a: 1\r\nb: 2\n").unwrap();
    std::fs::write(root.join("notes.md"), "one\r\ntwo\n").unwrap();
    // A ripgrep-style .ignore excludes what git still tracks, such as verbatim exports.
    std::fs::create_dir_all(root.join("exports")).unwrap();
    std::fs::write(root.join(".ignore"), "exports/\n").unwrap();
    std::fs::write(root.join("exports/E.xml"), "<a>\r\n</a>\n").unwrap();

    let check = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .args(["check", "--detail"])
        .current_dir(&root)
        .env_clear()
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&check.stdout);
    assert!(
        stdout.contains("notes.md [line endings/mixed]"),
        "a tracked file is still checked: {stdout}"
    );
    assert!(
        !stdout.contains("config.yaml"),
        "an ignored file is not: {stdout}"
    );
    assert!(!stdout.contains("E.xml"), ".ignore is honoured: {stdout}");
}

#[test]
fn bundle_carries_10_2_ai_entities_and_refuses_an_unknown_collection() {
    let root_guard = tempfile::Builder::new()
        .prefix("twaco-collections-")
        .tempdir()
        .unwrap();
    let root = root_guard.path().to_path_buf();
    for dir in ["Things", "AIAgents", "MCPNamespaces"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
    let entity = |collection: &str, tag: &str, name: &str| {
        format!("<Entities><{collection}><{tag} name=\"{name}\" projectName=\"P\"></{tag}></{collection}></Entities>")
    };
    std::fs::write(root.join("Things/T.xml"), entity("Things", "Thing", "T")).unwrap();
    let twaco_here = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(&root)
            .env_clear()
            .output()
            .unwrap()
    };
    // Without agents, the 10.2 collections are not written at all: a 10.1 server does not know them.
    assert!(twaco_here(&["bundle"]).status.success());
    let plain = std::fs::read_to_string(root.join("dist/bundle.xml")).unwrap();
    assert!(
        plain.contains("<Things>")
            && !plain.contains("AIAgents")
            && !plain.contains("MCPNamespaces"),
        "{plain}"
    );
    std::fs::write(
        root.join("AIAgents/A.xml"),
        entity("AIAgents", "AIAgent", "A"),
    )
    .unwrap();
    std::fs::write(
        root.join("MCPNamespaces/N.xml"),
        entity("MCPNamespaces", "MCPNamespace", "N"),
    )
    .unwrap();
    let twaco = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(&root)
            .env_clear()
            .output()
            .unwrap()
    };

    let built = twaco(&["bundle"]);
    assert!(
        built.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&built.stderr)
    );
    let bundle = std::fs::read_to_string(root.join("dist/bundle.xml")).unwrap();
    let at = |needle: &str| {
        bundle
            .find(needle)
            .unwrap_or_else(|| panic!("{needle} missing:\n{bundle}"))
    };
    assert!(at("<Thing name=\"T\"") < at("<MCPNamespace name=\"N\""));
    assert!(at("<MCPNamespace name=\"N\"") < at("<AIAgent name=\"A\""));

    // Filed in a folder not named for its collection: still a Thing, still bundled.
    std::fs::create_dir_all(root.join("DataTables")).unwrap();
    std::fs::write(
        root.join("DataTables/D.xml"),
        entity("Things", "Thing", "D"),
    )
    .unwrap();
    assert!(twaco(&["bundle"]).status.success());
    let bundle = std::fs::read_to_string(root.join("dist/bundle.xml")).unwrap();
    assert!(bundle.contains("<Thing name=\"D\""), "{bundle}");

    std::fs::create_dir_all(root.join("Timers")).unwrap();
    std::fs::write(root.join("Timers/G.xml"), entity("Gizmos", "Gizmo", "G")).unwrap();
    let refused = twaco(&["bundle"]);
    let said = String::from_utf8_lossy(&refused.stderr);
    assert!(
        !refused.status.success() && said.contains("<Gizmos>"),
        "an unknown collection must not vanish: {said}"
    );
}

#[test]
fn handoffs_are_recorded_selected_by_adopt_and_bundled() {
    let root_guard = tempfile::Builder::new()
        .prefix("twaco-handoff-")
        .tempdir()
        .unwrap();
    let root = root_guard.path();
    std::fs::create_dir_all(root.join("Things")).unwrap();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
    let xml = "<Entities><Things><Thing name=\"Acme.T\" projectName=\"P\"><ThingShape/></Thing></Things></Entities>";
    std::fs::write(root.join("Things/Acme.T.xml"), xml).unwrap();
    std::fs::write(root.join("base.xml"), xml).unwrap();
    std::fs::write(root.join("export.xml"), xml).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap()
    };
    let record = run(&["handoff", "record", "base.xml", "--name", "h1", "--apply"]);
    assert!(
        record.status.success(),
        "{}",
        String::from_utf8_lossy(&record.stderr)
    );
    let listed = run(&["handoff", "list"]);
    assert!(String::from_utf8_lossy(&listed.stdout).contains("h1"));
    let report = run(&["adopt", "export.xml", "--json"]);
    let json: serde_json::Value = serde_json::from_slice(&report.stdout).unwrap();
    assert!(json["base"]
        .as_str()
        .unwrap_or_default()
        .starts_with("handoff h1"));
    assert!(json["entities"][0].get("change").is_some());
    assert!(json["entities"][0].get("kind").is_some());
    assert_eq!(
        run(&["adopt", "export.xml", "--take", "bad"]).status.code(),
        Some(2)
    );
    assert!(run(&["bundle", "--handoff", "h2", "--apply"])
        .status
        .success());
    assert!(String::from_utf8_lossy(&run(&["handoff", "list"]).stdout).contains("h2"));
}

#[test]
fn adopt_json_lists_changed_and_new_entities_as_objects() {
    let root_guard = tempfile::tempdir().unwrap();
    let root = root_guard.path();
    std::fs::create_dir_all(root.join("Things")).unwrap();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
    let thing = |name: &str, value: &str| {
        format!("<Thing name=\"{name}\" projectName=\"P\"><value>{value}</value></Thing>")
    };
    std::fs::write(
        root.join("Things/Acme.T.xml"),
        format!(
            "<Entities><Things>{}</Things></Entities>",
            thing("Acme.T", "here")
        ),
    )
    .unwrap();
    std::fs::write(
        root.join("export.xml"),
        format!(
            "<Entities><Things>{}{}</Things></Entities>",
            thing("Acme.T", "there"),
            thing("Acme.Fresh", "x")
        ),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .args(["adopt", "export.xml", "--json"])
        .current_dir(root)
        .env_clear()
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["changed"][0]["entity"], "Things/Acme.T", "{json}");
    assert_eq!(json["changed"][0]["nodes"], 1, "{json}");
    assert_eq!(json["new"][0]["entity"], "Things/Acme.Fresh", "{json}");
    assert_eq!(json["new"][0]["project"], "P", "{json}");
    assert_eq!(json["reverts"], 0, "{json}");
    assert!(json["unmatched_services"].as_array().is_some(), "{json}");
    assert!(json["changed"][0].get("differences").is_none(), "{json}");
    let detailed = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .args(["adopt", "export.xml", "--json", "--detail"])
        .current_dir(root)
        .env_clear()
        .output()
        .unwrap();
    let detailed: serde_json::Value = serde_json::from_slice(&detailed.stdout).unwrap();
    assert!(
        detailed["changed"][0]["differences"][0]["path"].is_string(),
        "{detailed}"
    );
}

#[test]
fn adopt_apply_json_prints_one_json_value_with_the_outcome() {
    let root_guard = tempfile::tempdir().unwrap();
    let root = root_guard.path();
    std::fs::create_dir_all(root.join("Things")).unwrap();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
    let wrap = |value: &str| {
        format!("<Entities><Things><Thing name=\"Acme.T\" projectName=\"P\"><value>{value}</value></Thing></Things></Entities>")
    };
    std::fs::write(root.join("Things/Acme.T.xml"), wrap("here")).unwrap();
    std::fs::write(root.join("base.xml"), wrap("here")).unwrap();
    std::fs::write(root.join("export.xml"), wrap("there")).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap()
    };
    // With no base the difference is a conflict: it is listed apart from what was applied.
    let refused = run(&["adopt", "export.xml", "--apply", "--json"]);
    let refused: serde_json::Value = serde_json::from_slice(&refused.stdout).unwrap();
    assert_eq!(refused["applied"], serde_json::json!([]), "{refused}");
    assert_eq!(
        refused["not_applied"][0]["outcome"], "conflict",
        "{refused}"
    );
    let applied = run(&[
        "adopt",
        "export.xml",
        "--base",
        "base.xml",
        "--apply",
        "--json",
    ]);
    assert!(
        applied.status.success(),
        "{}",
        String::from_utf8_lossy(&applied.stderr)
    );
    // The whole of stdout must be one JSON value: prose after it fails the parse.
    let json: serde_json::Value = serde_json::from_slice(&applied.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&applied.stdout)));
    assert!(
        json["applied"].as_array().is_some_and(|a| !a.is_empty()),
        "{json}"
    );
    assert!(json["not_applied"].as_array().is_some(), "{json}");
    assert!(json["unmapped"].as_array().is_some(), "{json}");
    // The report keys ride in the same value as the result keys.
    assert_eq!(json["changed"][0]["entity"], "Things/Acme.T", "{json}");
    assert!(json["reverts"].is_u64(), "{json}");
    assert!(json["new"].as_array().is_some(), "{json}");
    assert_eq!(
        json["next"], "Backend changes are already folded; run `twaco check`.",
        "{json}"
    );
    assert!(std::fs::read_to_string(root.join("Things/Acme.T.xml"))
        .unwrap()
        .contains("there"));
}

#[test]
fn adopt_without_a_handoff_explains_how_to_choose_a_base() {
    let root_guard = tempfile::tempdir().unwrap();
    let root = root_guard.path();
    std::fs::create_dir_all(root.join("Things")).unwrap();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
    let local = "<Entities><Things><Thing name=\"Acme.T\" projectName=\"P\"><value>here</value></Thing></Things></Entities>";
    let export = local.replace("here", "there");
    std::fs::write(root.join("Things/Acme.T.xml"), local).unwrap();
    std::fs::write(root.join("export.xml"), export).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .args(["adopt", "export.xml", "--json"])
        .current_dir(root)
        .env_clear()
        .output()
        .unwrap();
    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(result["notes"][0]
        .as_str()
        .unwrap()
        .contains("no recorded handoff matches this export"));
}

#[test]
fn an_advisory_gate_reports_without_failing_the_run() {
    let root_guard = tempfile::Builder::new()
        .prefix("twaco-advisory-")
        .tempdir()
        .unwrap();
    let root = root_guard.path().to_path_buf();
    let service_dir = root.join("src/T/services/S");
    std::fs::create_dir_all(root.join("Things")).unwrap();
    std::fs::create_dir_all(&service_dir).unwrap();
    // A for-in loop: a script trap, in a script that is otherwise formatted and in sync.
    let script = "for (var k in obj) {\n    logger.info(k);\n}\n";
    std::fs::write(
        root.join("Things/T.xml"),
        format!(
            "<Entities><Things><Thing name=\"T\" projectName=\"P\"><ThingShape>\
<ServiceDefinitions><ServiceDefinition name=\"S\"></ServiceDefinition></ServiceDefinitions>\
<ServiceImplementations><ServiceImplementation name=\"S\" handlerName=\"Script\">\
<ConfigurationTables><ConfigurationTable name=\"Script\"><Rows><Row>\
<code><![CDATA[\n{script}]]></code>\
</Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations>\
</ThingShape></Thing></Things></Entities>"
        ),
    )
    .unwrap();
    std::fs::write(
        service_dir.join("definition.xml"),
        "<ServiceDefinition name=\"S\"></ServiceDefinition>\n",
    )
    .unwrap();
    std::fs::write(service_dir.join("script.js"), script).unwrap();
    let project = "[[project]]\nname = \"P\"\ncollections = [\"Things\"]\n";
    // Settle formatting and the sidecar the way twaco writes them, so only the trap remains.
    std::fs::write(root.join("twaco.toml"), project).unwrap();
    for args in [&["fmt"][..], &["sync", "--all"][..]] {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(&root)
            .env_clear()
            .output()
            .unwrap();
    }
    let check = |config: &str| {
        std::fs::write(root.join("twaco.toml"), config).unwrap();
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(["check"])
            .current_dir(&root)
            .env_clear()
            .output()
            .unwrap()
    };

    let blocking = check(project);
    let said = String::from_utf8_lossy(&blocking.stdout);
    assert!(
        !blocking.status.success() && said.contains("FAIL    script traps"),
        "{said}"
    );

    let advisory = check(&format!(
        "[gates]\nadvisory = [\"script traps\"]\n\n{project}"
    ));
    let said = String::from_utf8_lossy(&advisory.stdout);
    assert!(
        advisory.status.success(),
        "an advisory gate must not fail the run: {said}"
    );
    assert!(
        said.contains("warn    script traps"),
        "its findings are still reported: {said}"
    );

    let live = check(&format!(
        "[gates]\nadvisory = [\"live parse\"]\n\n{project}"
    ));
    let said = String::from_utf8_lossy(&live.stderr);
    // The fixture's script trap blocks anyway, so the refusal itself is what is asserted.
    assert!(
        !live.status.success() && said.contains("live parse") && said.contains("not a gate"),
        "deploy always parses, so the live parse cannot be advisory: {said}"
    );
    let typo = check(&format!(
        "[gates]\nadvisory = [\"script trap\"]\n\n{project}"
    ));
    let said = String::from_utf8_lossy(&typo.stderr);
    assert!(
        !typo.status.success() && said.contains("not a gate"),
        "a misspelt gate is refused: {said}"
    );
}

#[test]
fn a_reader_that_stops_early_is_not_a_crash() {
    // Like `twaco guide | head -1`: the reader closes the pipe before twaco has written.
    let mut child = Command::new(env!("CARGO_BIN_EXE_twaco"))
        // Long enough that twaco is still writing when the reader leaves, whatever the buffer.
        .args(["guide", "service-code"])
        .env_clear()
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.contains("panicked"),
        "a closed pipe is not a panic: {stderr}"
    );
    // 141 is a shell's closed-pipe status: twaco cannot know the rest of its output was wanted,
    // so it must not claim success.
    assert_eq!(output.status.code(), Some(141), "{stderr}");
}

struct RenameFixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

fn rename_fixture(tag: &str) -> RenameFixture {
    let root_guard = tempfile::Builder::new()
        .prefix(&format!("twaco-rename-{tag}-"))
        .tempdir()
        .unwrap();
    let root = root_guard.path().to_path_buf();
    for directory in ["Things", "Projects", "src/A.Manager", "docs"] {
        std::fs::create_dir_all(root.join(directory)).unwrap();
    }
    std::fs::write(
        root.join("twaco.toml"),
        "[[project]]\nname = \"A\"\ncollections = [\"Things\", \"Projects\"]\n",
    )
    .unwrap();
    std::fs::write(
        root.join("Things/A.Manager.xml"),
        "<Entities><Things><Thing name=\"A.Manager\" projectName=\"A\"><Description>A.Manager</Description></Thing></Things></Entities>\n",
    ).unwrap();
    std::fs::write(
        root.join("Things/A.Manager.Child.xml"),
        "<Entities><Things><Thing name=\"A.Manager.Child\" projectName=\"A\"></Thing></Things></Entities>\n",
    ).unwrap();
    std::fs::write(
        root.join("Things/Taken.xml"),
        "<Entities><Things><Thing name=\"Taken\" projectName=\"A\"></Thing></Things></Entities>\n",
    )
    .unwrap();
    std::fs::write(
        root.join("Projects/A.xml"),
        "<Entities><Projects><Project name=\"A\" projectName=\"A\"></Project></Projects></Entities>\n",
    ).unwrap();
    std::fs::write(
        root.join("src/A.Manager/note.txt"),
        "A.Manager belongs to A.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/guide.md"),
        "Use A.Manager from project A.\n",
    )
    .unwrap();
    RenameFixture {
        _dir: root_guard,
        root,
    }
}

fn field_rename_fixture(tag: &str) -> RenameFixture {
    let root_guard = tempfile::Builder::new()
        .prefix(&format!("twaco-field-rename-{tag}-"))
        .tempdir()
        .unwrap();
    let root = root_guard.path().to_path_buf();
    for directory in ["DataShapes", "Things", "src/P.D"] {
        std::fs::create_dir_all(root.join(directory)).unwrap();
    }
    std::fs::write(
        root.join("twaco.toml"),
        "[[project]]\nname = \"P\"\ncollections = [\"DataShapes\", \"Things\"]\n",
    )
    .unwrap();
    let shape = "<Entities><DataShapes><DataShape name=\"P.D\" projectName=\"P\"><FieldDefinitions><FieldDefinition name=\"Name\" baseType=\"STRING\" ordinal=\"1\" description=\"\"/><FieldDefinition name=\"Period\" baseType=\"STRING\" ordinal=\"2\" description=\"\"/><FieldDefinition name=\"UID\" baseType=\"STRING\" ordinal=\"3\" description=\"\"/></FieldDefinitions></DataShape></DataShapes></Entities>\n";
    std::fs::write(root.join("DataShapes/P.D.xml"), shape).unwrap();
    let fields = twaco::core::datashape::extract(shape.as_bytes()).unwrap();
    std::fs::write(
        root.join("src/P.D/fields.json"),
        twaco::core::datashape::to_sidecar(&fields),
    )
    .unwrap();
    std::fs::write(root.join("Things/P.T.xml"), "<Entities><Things><Thing name=\"P.T\" projectName=\"P\"><ConfigurationTables><ConfigurationTable dataShapeName=\"P.D\" name=\"T\"><DataShape><FieldDefinitions><FieldDefinition name=\"Period\"/></FieldDefinitions></DataShape><Rows><Row><Period><![CDATA[value]]></Period></Row><Row><Period/></Row></Rows></ConfigurationTable></ConfigurationTables></Thing></Things></Entities>\n").unwrap();
    RenameFixture {
        _dir: root_guard,
        root,
    }
}

fn service_rename_fixture(tag: &str) -> RenameFixture {
    let root_guard = tempfile::Builder::new()
        .prefix(&format!("twaco-service-rename-{tag}-"))
        .tempdir()
        .unwrap();
    let root = root_guard.path().to_path_buf();
    for directory in ["ThingShapes", "src/P.Shape/services/Run"] {
        std::fs::create_dir_all(root.join(directory)).unwrap();
    }
    std::fs::write(
        root.join("twaco.toml"),
        "[[project]]\nname = \"P\"\ncollections = [\"ThingShapes\"]\n",
    )
    .unwrap();
    std::fs::write(root.join("ThingShapes/P.Shape.xml"), "<Entities><ThingShapes><ThingShape name=\"P.Shape\" projectName=\"P\"><ServiceDefinitions><ServiceDefinition name=\"Run\"/></ServiceDefinitions><ServiceImplementations><ServiceImplementation name=\"Run\" handlerName=\"Script\"><ConfigurationTables><ConfigurationTable name=\"Script\"><Rows><Row><code><![CDATA[me.Run();]]></code></Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations></ThingShape></ThingShapes></Entities>\n").unwrap();
    std::fs::write(
        root.join("src/P.Shape/services/Run/definition.xml"),
        "<ServiceDefinition name=\"Run\"/>\n",
    )
    .unwrap();
    std::fs::write(root.join("src/P.Shape/services/Run/script.js"), "me.Run();").unwrap();
    RenameFixture {
        _dir: root_guard,
        root,
    }
}

fn table_rename_fixture(tag: &str) -> RenameFixture {
    let root_guard = tempfile::Builder::new()
        .prefix(&format!("twaco-table-rename-{tag}-"))
        .tempdir()
        .unwrap();
    let root = root_guard.path().to_path_buf();
    std::fs::create_dir_all(root.join("Things")).unwrap();
    std::fs::write(
        root.join("twaco.toml"),
        "[[project]]\nname = \"P\"\ncollections = [\"Things\"]\n",
    )
    .unwrap();
    std::fs::write(root.join("Things/P.T.xml"), "<Entities><Things><Thing name=\"P.T\" projectName=\"P\" thingTemplate=\"GenericThing\"><ConfigurationTableDefinitions><ConfigurationTableDefinition dataShapeName=\"P.Limits_CT\" name=\"Limits_CT\"/></ConfigurationTableDefinitions><ConfigurationTables><ConfigurationTable dataShapeName=\"P.Limits_CT\" name=\"Limits_CT\"><DataShape><FieldDefinitions><FieldDefinition name=\"Value\"/></FieldDefinitions></DataShape><Rows><Row><Value>kept</Value></Row></Rows></ConfigurationTable></ConfigurationTables></Thing></Things></Entities>\n").unwrap();
    RenameFixture {
        _dir: root_guard,
        root,
    }
}

fn rename_twaco(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_twaco"))
        .args(args)
        .current_dir(root)
        .env_clear()
        .output()
        .unwrap()
}

fn tree_hash(root: &Path, include_ledger: bool) -> [u8; 32] {
    fn visit(root: &Path, directory: &Path, paths: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(root, &path, paths);
            } else {
                paths.push(path.strip_prefix(root).unwrap().to_path_buf());
            }
        }
    }
    let mut paths = Vec::new();
    visit(root, root, &mut paths);
    paths.sort();
    let mut hash = Sha256::new();
    for relative in paths {
        if !include_ledger && relative.starts_with(".twaco") {
            continue;
        }
        hash.update(relative.to_string_lossy().as_bytes());
        hash.update([0]);
        hash.update(std::fs::read(root.join(&relative)).unwrap());
        hash.update([0]);
    }
    hash.finalize().into()
}

#[test]
fn rename_plan_is_read_only_and_reports_plain_json_and_detail() {
    let fixture = rename_fixture("plan");
    let before = tree_hash(&fixture.root, true);
    let plan = rename_twaco(&fixture.root, &["rename", "prefix", "A", "B"]);
    assert!(
        plan.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&plan.stderr)
    );
    let stdout = String::from_utf8_lossy(&plan.stdout);
    assert!(
        stdout.contains("rename prefix A -> B: a plan, nothing was written"),
        "{stdout}"
    );
    assert!(
        stdout.contains("moves") && stdout.contains("entity files") && stdout.contains("elsewhere"),
        "{stdout}"
    );
    assert!(
        stdout.contains("not changed unless --text")
            && stdout.contains("Not carried over by a rename"),
        "{stdout}"
    );
    assert_eq!(
        tree_hash(&fixture.root, true),
        before,
        "a plan must leave the whole tree byte-identical"
    );

    let json = rename_twaco(&fixture.root, &["rename", "prefix", "A", "B", "--json"]);
    assert!(json.status.success());
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    for field in [
        "spec",
        "moves",
        "counts",
        "review",
        "outside_applied",
        "applied",
        "verification",
        "follow_up",
        "skipped",
    ] {
        assert!(value.get(field).is_some(), "missing {field}: {value}");
    }
    assert_eq!(value["applied"], false);
    assert!(value["verification"].is_null());
    assert!(value["counts"]["entity"]["files"].as_u64().unwrap() > 0);

    let detail = rename_twaco(&fixture.root, &["rename", "prefix", "A", "B", "--detail"]);
    let stdout = String::from_utf8_lossy(&detail.stdout);
    assert!(
        stdout.contains("Things\\A.Manager.xml:1") || stdout.contains("Things/A.Manager.xml:1"),
        "{stdout}"
    );
}

#[test]
fn rename_apply_moves_files_records_and_verifies_then_round_trips() {
    let fixture = rename_fixture("apply");
    let before = tree_hash(&fixture.root, false);
    let applied = rename_twaco(&fixture.root, &["rename", "prefix", "A", "B", "--apply"]);
    assert!(
        applied.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&applied.stdout),
        String::from_utf8_lossy(&applied.stderr)
    );
    let stdout = String::from_utf8_lossy(&applied.stdout);
    assert!(
        stdout.contains("applied")
            && stdout.contains("sync: in step")
            && stdout.contains("check: all gates pass"),
        "{stdout}"
    );
    assert!(!fixture.root.join("Things/A.Manager.xml").exists());
    assert!(fixture.root.join("Things/B.Manager.xml").exists());
    assert!(!fixture.root.join("src/A.Manager").exists());
    assert!(fixture.root.join("src/B.Manager").exists());
    let ledger: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fixture.root.join(".twaco/renames.json")).unwrap())
            .unwrap();
    assert_eq!(ledger.as_array().unwrap().len(), 1);
    assert!(rename_twaco(&fixture.root, &["check"]).status.success());
    let sync = rename_twaco(&fixture.root, &["sync", "--all", "--check"]);
    assert!(
        sync.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&sync.stdout),
        String::from_utf8_lossy(&sync.stderr)
    );
    assert!(String::from_utf8_lossy(&sync.stdout).contains("already in sync"));

    let reversed = rename_twaco(&fixture.root, &["rename", "prefix", "B", "A", "--apply"]);
    assert!(
        reversed.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&reversed.stdout),
        String::from_utf8_lossy(&reversed.stderr)
    );
    assert_eq!(
        tree_hash(&fixture.root, false),
        before,
        "A -> B -> A must restore every source byte"
    );
    let ledger: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fixture.root.join(".twaco/renames.json")).unwrap())
            .unwrap();
    assert_eq!(ledger.as_array().unwrap().len(), 2);
}

#[test]
fn rename_entity_leaves_a_dotted_child_alone_and_text_is_opt_in() {
    let fixture = rename_fixture("entity");
    let child = std::fs::read(fixture.root.join("Things/A.Manager.Child.xml")).unwrap();
    let docs = std::fs::read(fixture.root.join("docs/guide.md")).unwrap();
    let applied = rename_twaco(
        &fixture.root,
        &["rename", "entity", "A.Manager", "A.Director", "--apply"],
    );
    assert!(
        applied.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&applied.stderr)
    );
    assert_eq!(
        std::fs::read(fixture.root.join("Things/A.Manager.Child.xml")).unwrap(),
        child
    );
    assert_eq!(
        std::fs::read(fixture.root.join("docs/guide.md")).unwrap(),
        docs
    );

    let text_fixture = rename_fixture("text");
    let applied = rename_twaco(
        &text_fixture.root,
        &[
            "rename",
            "entity",
            "A.Manager",
            "A.Director",
            "--text",
            "--apply",
        ],
    );
    assert!(
        applied.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&applied.stderr)
    );
    assert!(
        std::fs::read_to_string(text_fixture.root.join("docs/guide.md"))
            .unwrap()
            .contains("A.Director")
    );
    assert!(
        String::from_utf8_lossy(&applied.stdout).contains("elsewhere")
            && String::from_utf8_lossy(&applied.stdout).contains("changed")
    );
}

#[test]
fn rename_refusals_and_unknown_flag_exit_failed() {
    let fixture = rename_fixture("refuse");
    for args in [
        &["rename", "entity", "Missing", "B"][..],
        &["rename", "entity", "A.Manager", "Taken"][..],
        &["rename", "entity", "A.Manager", "bad/name"][..],
        &["rename", "prefix", "A", "A.New"][..],
        &["rename", "entity", "A.Manager", "B", "--wat"][..],
    ] {
        let output = rename_twaco(&fixture.root, args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "args={args:?}\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stderr).contains("twaco:"));
    }

    std::fs::write(fixture.root.join("notes.md"), "mixed\r\nlines\n").unwrap();
    let blocked = rename_twaco(&fixture.root, &["rename", "entity", "A.Manager", "B"]);
    assert_eq!(blocked.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&blocked.stderr);
    assert!(
        stderr.contains("line endings") && stderr.contains("--skip-checks"),
        "{stderr}"
    );
    let skipped = rename_twaco(
        &fixture.root,
        &["rename", "entity", "A.Manager", "B", "--skip-checks"],
    );
    assert!(
        skipped.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&skipped.stderr)
    );
}

#[test]
fn rename_field_plans_applies_verifies_and_reports_scope() {
    let fixture = field_rename_fixture("cli");
    let before = tree_hash(&fixture.root, true);
    let plan = rename_twaco(
        &fixture.root,
        &["rename", "field", "P.D", "Period", "PeriodKey"],
    );
    assert!(
        plan.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&plan.stderr)
    );
    let stdout = String::from_utf8_lossy(&plan.stdout);
    assert!(
        stdout.contains("rename field P.D: Period -> PeriodKey") && stdout.contains("1 tables"),
        "{stdout}"
    );
    assert_eq!(tree_hash(&fixture.root, true), before);

    let json = rename_twaco(
        &fixture.root,
        &["rename", "field", "P.D", "Period", "PeriodKey", "--json"],
    );
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(value["spec"]["scope"], "P.D");
    assert_eq!(value["applied"], false);

    let applied = rename_twaco(
        &fixture.root,
        &["rename", "field", "P.D", "Period", "PeriodKey", "--apply"],
    );
    assert!(
        applied.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&applied.stdout),
        String::from_utf8_lossy(&applied.stderr)
    );
    assert!(std::fs::read_to_string(fixture.root.join("Things/P.T.xml"))
        .unwrap()
        .contains("<PeriodKey>"));
    assert!(rename_twaco(&fixture.root, &["check"]).status.success());
    let sync = rename_twaco(&fixture.root, &["sync", "--all", "--check"]);
    assert!(
        sync.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&sync.stdout),
        String::from_utf8_lossy(&sync.stderr)
    );

    let text = rename_twaco(
        &fixture.root,
        &["rename", "field", "P.D", "PeriodKey", "Period", "--text"],
    );
    assert_eq!(text.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&text.stderr).contains("a field rename has no text pass"));
}

#[test]
fn rename_service_plans_applies_checks_json_and_refuses_text() {
    let fixture = service_rename_fixture("cli");
    let before = tree_hash(&fixture.root, true);
    let plan = rename_twaco(
        &fixture.root,
        &["rename", "service", "P.Shape", "Run", "Execute"],
    );
    assert!(
        plan.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&plan.stdout),
        String::from_utf8_lossy(&plan.stderr)
    );
    let stdout = String::from_utf8_lossy(&plan.stdout);
    assert!(
        stdout.contains("rename service P.Shape: Run -> Execute") && stdout.contains("mashups"),
        "{stdout}"
    );
    assert_eq!(tree_hash(&fixture.root, true), before);

    let json = rename_twaco(
        &fixture.root,
        &["rename", "service", "P.Shape", "Run", "Execute", "--json"],
    );
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(value["spec"]["kind"], "service");
    assert_eq!(value["spec"]["scope"], "P.Shape");
    assert_eq!(value["applied"], false);

    let applied = rename_twaco(
        &fixture.root,
        &["rename", "service", "P.Shape", "Run", "Execute", "--apply"],
    );
    assert!(
        applied.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&applied.stdout),
        String::from_utf8_lossy(&applied.stderr)
    );
    assert!(fixture.root.join("src/P.Shape/services/Execute").is_dir());
    assert!(rename_twaco(&fixture.root, &["check"]).status.success());
    let sync = rename_twaco(&fixture.root, &["sync", "--all", "--check"]);
    assert!(
        sync.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&sync.stdout),
        String::from_utf8_lossy(&sync.stderr)
    );

    let text = rename_twaco(
        &fixture.root,
        &["rename", "service", "P.Shape", "Execute", "Run", "--text"],
    );
    assert_eq!(text.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&text.stderr).contains("a service rename has no text pass"));
}

#[test]
fn rename_param_plans_applies_checks_round_trips_and_refuses_text() {
    let root_guard = tempfile::Builder::new()
        .prefix("twaco-param-rename-")
        .tempdir()
        .unwrap();
    let root = root_guard.path().to_path_buf();
    std::fs::create_dir_all(root.join("ThingShapes")).unwrap();
    std::fs::create_dir_all(root.join("src/P.Shape/services/Run")).unwrap();
    std::fs::write(
        root.join("twaco.toml"),
        "[[project]]\nname = \"P\"\ncollections = [\"ThingShapes\"]\n",
    )
    .unwrap();
    let definition = "<ServiceDefinition name=\"Run\"><ParameterDefinitions><FieldDefinition baseType=\"NUMBER\" name=\"cardUid\" ordinal=\"1\"/></ParameterDefinitions></ServiceDefinition>";
    let script = "const n = Number(cardUid);\nlogger.warn(\"x\", me.name, cardUid);\nreturn n;";
    std::fs::write(
        root.join("ThingShapes/P.Shape.xml"),
        format!("<Entities><ThingShapes><ThingShape name=\"P.Shape\" projectName=\"P\"><ServiceDefinitions>{definition}</ServiceDefinitions><ServiceImplementations><ServiceImplementation name=\"Run\" handlerName=\"Script\"><ConfigurationTables><ConfigurationTable name=\"Script\"><Rows><Row><code><![CDATA[{script}]]></code></Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations></ThingShape></ThingShapes></Entities>\n"),
    )
    .unwrap();
    std::fs::write(
        root.join("src/P.Shape/services/Run/definition.xml"),
        format!("{definition}\n"),
    )
    .unwrap();
    std::fs::write(root.join("src/P.Shape/services/Run/script.js"), script).unwrap();
    let fixture = RenameFixture {
        _dir: root_guard,
        root,
    };

    let before = tree_hash(&fixture.root, true);
    let plan = rename_twaco(
        &fixture.root,
        &["rename", "param", "P.Shape", "Run", "cardUid", "cardId"],
    );
    assert!(
        plan.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&plan.stdout),
        String::from_utf8_lossy(&plan.stderr)
    );
    let stdout = String::from_utf8_lossy(&plan.stdout);
    assert!(
        stdout.contains("rename param P.Shape.Run: cardUid -> cardId"),
        "{stdout}"
    );
    assert_eq!(
        tree_hash(&fixture.root, true),
        before,
        "a plan writes nothing"
    );

    // A new name the script already uses would capture it (`n = Number(n)`), and a reserved word
    // or a name every script has would shadow or not compile: both are refused, nothing written.
    let capture = rename_twaco(
        &fixture.root,
        &["rename", "param", "P.Shape", "Run", "cardUid", "n"],
    );
    assert_eq!(capture.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&capture.stderr).contains("already used"),
        "{}",
        String::from_utf8_lossy(&capture.stderr)
    );
    let reserved = rename_twaco(
        &fixture.root,
        &["rename", "param", "P.Shape", "Run", "cardUid", "me"],
    );
    assert_eq!(reserved.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&reserved.stderr).contains("reserved"),
        "{}",
        String::from_utf8_lossy(&reserved.stderr)
    );
    assert_eq!(tree_hash(&fixture.root, true), before);

    let json = rename_twaco(
        &fixture.root,
        &[
            "rename", "param", "P.Shape", "Run", "cardUid", "cardId", "--json",
        ],
    );
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(value["spec"]["kind"], "param");
    assert_eq!(value["applied"], false);

    let applied = rename_twaco(
        &fixture.root,
        &[
            "rename", "param", "P.Shape", "Run", "cardUid", "cardId", "--apply",
        ],
    );
    assert!(
        applied.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&applied.stdout),
        String::from_utf8_lossy(&applied.stderr)
    );
    let entity = std::fs::read_to_string(fixture.root.join("ThingShapes/P.Shape.xml")).unwrap();
    assert!(
        entity.contains("name=\"cardId\"") && !entity.contains("cardUid"),
        "{entity}"
    );
    assert!(
        entity.contains("Number(cardId)") && entity.contains("me.name, cardId"),
        "{entity}"
    );
    assert!(rename_twaco(&fixture.root, &["check"]).status.success());
    let sync = rename_twaco(&fixture.root, &["sync", "--all", "--check"]);
    assert!(
        sync.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&sync.stdout),
        String::from_utf8_lossy(&sync.stderr)
    );

    // And back: every file is byte-identical again (the ledger is the only addition).
    let back = rename_twaco(
        &fixture.root,
        &[
            "rename", "param", "P.Shape", "Run", "cardId", "cardUid", "--apply",
        ],
    );
    assert!(
        back.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&back.stderr)
    );
    assert_eq!(tree_hash(&fixture.root, false), before);

    let text = rename_twaco(
        &fixture.root,
        &[
            "rename", "param", "P.Shape", "Run", "cardUid", "cardId", "--text",
        ],
    );
    assert_eq!(text.status.code(), Some(2));
}

#[test]
fn rename_table_plans_applies_checks_json_and_refuses_text() {
    let fixture = table_rename_fixture("cli");
    let before = tree_hash(&fixture.root, true);
    let plan = rename_twaco(
        &fixture.root,
        &["rename", "table", "P.T", "Limits_CT", "Bounds_CT"],
    );
    assert!(
        plan.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&plan.stdout),
        String::from_utf8_lossy(&plan.stderr)
    );
    let stdout = String::from_utf8_lossy(&plan.stdout);
    assert!(
        stdout.contains("rename table P.T: Limits_CT -> Bounds_CT")
            && stdout.contains("2 tables")
            && stdout.contains("scripts"),
        "{stdout}"
    );
    assert_eq!(tree_hash(&fixture.root, true), before);

    let json = rename_twaco(
        &fixture.root,
        &["rename", "table", "P.T", "Limits_CT", "Bounds_CT", "--json"],
    );
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(value["spec"]["kind"], "table");
    assert_eq!(value["spec"]["scope"], "P.T");
    assert_eq!(value["tables"], 2);
    assert_eq!(value["applied"], false);

    let applied = rename_twaco(
        &fixture.root,
        &[
            "rename",
            "table",
            "P.T",
            "Limits_CT",
            "Bounds_CT",
            "--apply",
        ],
    );
    assert!(
        applied.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&applied.stdout),
        String::from_utf8_lossy(&applied.stderr)
    );
    let entity = std::fs::read_to_string(fixture.root.join("Things/P.T.xml")).unwrap();
    assert_eq!(entity.matches("name=\"Bounds_CT\"").count(), 2);
    assert!(
        entity.contains("dataShapeName=\"P.Limits_CT\"") && entity.contains("<Value>kept</Value>")
    );
    assert!(rename_twaco(&fixture.root, &["check"]).status.success());
    let sync = rename_twaco(&fixture.root, &["sync", "--all", "--check"]);
    assert!(
        sync.status.success(),
        "stdout={}\nstderr={}",
        String::from_utf8_lossy(&sync.stdout),
        String::from_utf8_lossy(&sync.stderr)
    );

    let text = rename_twaco(
        &fixture.root,
        &["rename", "table", "P.T", "Bounds_CT", "Limits_CT", "--text"],
    );
    assert_eq!(text.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&text.stderr).contains("a table rename has no text pass"));
}

#[test]
fn docs_check_fails_a_stale_document_and_writes_nothing() {
    let root_guard = tempfile::Builder::new()
        .prefix("twaco-docs-check-")
        .tempdir()
        .unwrap();
    let root = root_guard.path().to_path_buf();
    std::fs::create_dir_all(root.join("Things")).unwrap();
    std::fs::write(
        root.join("twaco.toml"),
        "[[project]]\nname = \"P\"\ncollections = [\"Things\"]\n",
    )
    .unwrap();
    std::fs::write(
        root.join("Things/T.xml"),
        "<Entities><Things><Thing name=\"T\" projectName=\"P\"></Thing></Things></Entities>\n",
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(&root)
            .env_clear()
            .output()
            .unwrap()
    };
    let document = root.join("SOLUTION.md");

    let written = run(&["docs", "--out", "SOLUTION.md"]);
    assert!(written.status.success(), "{written:?}");
    let checked = run(&["docs", "--out", "SOLUTION.md", "--check"]);
    assert_eq!(checked.status.code(), Some(0), "{checked:?}");
    assert!(String::from_utf8_lossy(&checked.stdout).contains("is up to date"));

    // git on Windows may check the file out with CRLF: that is not drift.
    let text = std::fs::read_to_string(&document).unwrap();
    std::fs::write(&document, text.replace('\n', "\r\n")).unwrap();
    let crlf = run(&["docs", "--out", "SOLUTION.md", "--check"]);
    assert_eq!(crlf.status.code(), Some(0), "{crlf:?}");

    // A new entity the document does not mention makes it stale, and --check leaves it alone.
    std::fs::write(
        root.join("Things/U.xml"),
        "<Entities><Things><Thing name=\"U\" projectName=\"P\"></Thing></Things></Entities>\n",
    )
    .unwrap();
    let before = std::fs::read(&document).unwrap();
    let stale = run(&["docs", "--out", "SOLUTION.md", "--check"]);
    assert_eq!(stale.status.code(), Some(1), "{stale:?}");
    assert!(
        String::from_utf8_lossy(&stale.stdout)
            .contains("regenerate it with `twaco docs --out SOLUTION.md --force`"),
        "{stale:?}"
    );
    assert_eq!(std::fs::read(&document).unwrap(), before);

    // A document generated in another format is compared in that format.
    let json = run(&["docs", "--json", "--out", "SOLUTION.json"]);
    assert!(json.status.success(), "{json:?}");
    let json_check = run(&["docs", "--json", "--out", "SOLUTION.json", "--check"]);
    assert_eq!(json_check.status.code(), Some(0), "{json_check:?}");
    let markdown_check = run(&["docs", "--out", "SOLUTION.json", "--check"]);
    assert_eq!(markdown_check.status.code(), Some(1), "{markdown_check:?}");
}

#[test]
fn completions_write_the_script_to_stdout_and_logs_to_stderr_outside_a_solution() {
    let directory = tempfile::Builder::new()
        .prefix("twaco-completions-")
        .tempdir()
        .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .args(["completions", "bash", "--log", "debug"])
        .current_dir(directory.path())
        .env_clear()
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stdout.starts_with("_twaco()"), "{stdout}");
    assert!(stdout.contains("complete -F _twaco"), "{stdout}");
    assert!(!stdout.contains("command finished"), "a log line on stdout");
    assert!(stderr.contains("command finished"), "{stderr}");
}

#[test]
fn zsh_completions_escape_the_colons_in_value_names() {
    let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .args(["completions", "zsh"])
        .env_clear()
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let script = String::from_utf8_lossy(&output.stdout);
    // `_arguments` reads `--param=[help]:message:action`; a bare colon in the message splits it.
    let param = script
        .lines()
        .find(|line| line.contains("'*--param=[") && line.contains("TYPE"))
        .expect("a --param spec");
    assert!(param.contains(r":name\:TYPE[\:...]:"), "{param}");
    assert!(!script.contains(":name:TYPE"), "an unescaped value name");
}

#[cfg(unix)]
#[test]
fn a_profile_other_users_can_read_is_warned_about_once_without_logs() {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::Builder::new()
        .prefix("twaco-shared-profile-")
        .tempdir()
        .unwrap();
    let root = directory.path();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
    let profiles = root.join(".twaco/profiles");
    std::fs::create_dir_all(&profiles).unwrap();
    let profile = profiles.join("default.toml");
    std::fs::write(
        &profile,
        "url = \"http://127.0.0.1:1/Thingworx/\"\nusername = \"u\"\npassword = \"p\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&profile, std::fs::Permissions::from_mode(0o644)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .arg("settings")
        .current_dir(root)
        .env_clear()
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        stderr.matches("can be read by other users").count(),
        1,
        "{stderr}"
    );
    assert!(stderr.contains("run chmod 600 on it"), "{stderr}");
}

#[test]
fn a_deploy_the_gates_stop_says_what_each_blocking_gate_found() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname='Acme.App'\n").unwrap();
    std::fs::create_dir_all(root.join("Things")).unwrap();
    std::fs::write(root.join("Things/Broken.xml"), "<Entities><Things><Thing").unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap()
    };
    let text = run(&["deploy"]);
    assert_eq!(text.status.code(), Some(2));
    let stdout = String::from_utf8_lossy(&text.stdout);
    assert!(stdout.starts_with("gates:"), "{stdout}");
    assert!(stdout.contains("deploy stopped: gates failed; nothing was sent"));
    // Each blocking gate's finding, its file whole (not cut at a Windows drive letter).
    assert!(
        stdout.contains("Broken.xml [sidecars/unreadable]"),
        "{stdout}"
    );
    assert!(
        stdout.contains("  Things/Broken.xml [project/unreadable]"),
        "{stdout}"
    );
    assert!(String::from_utf8_lossy(&text.stderr).contains("gates block deploy"));
    let json = run(&["deploy", "--json"]);
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(value["stage"], "gates");
    assert_eq!(value["deployed"], false);
    assert_eq!(json.status.code(), Some(2));
    assert!(value["blocking_gates"]
        .as_array()
        .unwrap()
        .iter()
        .any(|gate| gate["first"][0]
            .as_str()
            .is_some_and(|f| f.contains("Broken.xml [sidecars/unreadable]"))));
}

#[test]
fn deploy_reports_advisory_subscription_structure_in_text_json_and_mcp() {
    use serde_json::{json, Value};
    use std::io::{Read, Write};

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let thing = r#"<Entities><Things><Thing name="Acme.T" projectName="Acme" thingTemplate="GenericThing"><ThingShape><Subscriptions><Subscription name="Watch" version="2" aspect.isStateful="true" aspect.isDistributed="false" sequential="true"><Events><Event alias="Me_Start" eventName="ThingStart" source="" sourceProperty="" sourceType="Thing"/></Events></Subscription></Subscriptions></ThingShape></Thing></Things></Entities>"#;
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname='Acme'\n").unwrap();
    std::fs::create_dir(root.join("Things")).unwrap();
    std::fs::write(root.join("Things/Acme.T.xml"), thing).unwrap();
    std::fs::create_dir(root.join("Projects")).unwrap();
    std::fs::write(
        root.join("Projects/Acme.xml"),
        r#"<Entities><Projects><Project name="Acme" projectName="Acme"/></Projects></Entities>"#,
    )
    .unwrap();

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut bytes = [0; 4096];
            let read = stream.read(&mut bytes).unwrap();
            assert!(bytes[..read].starts_with(b"GET "));
            stream
                .write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
        }
    });
    std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
    std::fs::write(
        root.join(".twaco/profiles/default.toml"),
        format!("url='http://{address}/Thingworx/'\nusername='user'\npassword='pass'\n"),
    )
    .unwrap();

    let run = |args: &[&str]| {
        let result = Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .envs(std::env::var_os("SystemRoot").map(|value| ("SystemRoot", value)))
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        result.stdout
    };
    let text = String::from_utf8(run(&["deploy"])).unwrap();
    assert!(text.contains("/Subscription/@sequential"), "{text}");
    let cli: Value = serde_json::from_slice(&run(&["deploy", "--json"])).unwrap();
    assert_eq!(cli["dry_run"], true);
    assert!(cli["structure_findings"][0]
        .as_str()
        .unwrap()
        .contains("/Subscription/@sequential"));

    let messages = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"deploy","arguments":{}}}),
    ];
    let input: String = messages
        .iter()
        .map(|message| format!("{message}\n"))
        .collect();
    let mut output = Vec::new();
    twaco::mcp::serve_tools(
        root,
        &twaco::mcp::Selection::ALL,
        input.as_bytes(),
        &mut output,
    )
    .unwrap();
    let replies: Vec<Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let tool = replies.iter().find(|reply| reply["id"] == 2).unwrap()["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "deploy")
        .unwrap();
    let reply = replies.iter().find(|reply| reply["id"] == 3).unwrap();
    let mcp = &reply["result"]["structuredContent"];
    assert_eq!(mcp["ok"], true, "{reply}");
    assert!(mcp["structure_findings"]
        .as_array()
        .unwrap()
        .contains(&cli["structure_findings"][0]));
    assert!(jsonschema::draft202012::is_valid(
        &tool["outputSchema"],
        mcp
    ));
}

/// An extension widget is placed and reported by the command line as a catalogue one is; the
/// report used to look the widget up in the catalogue again and panic.
#[test]
fn mashup_add_reports_an_extension_widget() {
    let root_guard = tempfile::tempdir().unwrap();
    let root = root_guard.path();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"Acme\"\n").unwrap();
    std::fs::create_dir_all(root.join(".twaco")).unwrap();
    let code = "(function(TW){ const widgetName = 'acmechat'; const config = {\"flags\":{\"name\":\"Acme Chat\"},\"properties\":{}}; TW.Widget.widgetWrapper.config(widgetName, config); }(TW));";
    std::fs::write(
        root.join(".twaco/platform.json"),
        serde_json::json!({ "extension_widgets": code }).to_string(),
    )
    .unwrap();
    let twaco = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap()
    };
    let new = twaco(&["mashup", "new", "Acme.Chat_MU", "--apply"]);
    assert!(new.status.success(), "{new:?}");
    let add = twaco(&["mashup", "add", "Acme.Chat_MU", "acmechat", "--apply"]);
    let stdout = String::from_utf8_lossy(&add.stdout);
    assert!(add.status.success(), "{add:?}");
    assert!(
        stdout.contains("added acmechat-3 (Acme Chat) to Acme.Chat_MU in center"),
        "{stdout}"
    );
}

#[test]
fn lint_prints_json_lines_and_exits_one_only_on_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
    let script = root.join("src/P.T/services/Run");
    std::fs::create_dir_all(&script).unwrap();
    std::fs::write(
        script.join("script.js"),
        "for (var k in m) {\n    use(k);\n}",
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap()
    };

    let json = run(&["lint", "--json"]);
    assert_eq!(json.status.code(), Some(1));
    let lines: Vec<serde_json::Value> = String::from_utf8_lossy(&json.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let keys: Vec<&str> = lines[0]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys.len(), 6, "{keys:?}");
    for key in ["gate", "file", "line", "rule", "severity", "message"] {
        assert!(keys.contains(&key), "{keys:?}");
    }
    assert_eq!(lines[0]["rule"], "traps.for-in");

    let human = run(&["lint"]);
    assert!(
        String::from_utf8_lossy(&human.stdout).contains("1 error(s), 0 warning(s) in 1 script(s)")
    );
    assert_eq!(run(&["lint", "--rule", "order"]).status.code(), Some(0));
    assert_eq!(
        run(&["lint", "--rule", "traps.nope"]).status.code(),
        Some(2)
    );

    std::fs::write(
        root.join("twaco.toml"),
        "[lint.rules.\"traps.for-in\"]\nseverity = \"warn\"\n\n[[project]]\nname = \"P\"\n",
    )
    .unwrap();
    assert_eq!(
        run(&["lint"]).status.code(),
        Some(0),
        "a warning does not fail"
    );
    let config = String::from_utf8_lossy(&run(&["lint", "--print-config"]).stdout).into_owned();
    assert!(config.contains("traps.for-in"), "{config}");
    assert!(config.contains("\"warn\"  # [lint.rules]"), "{config}");
    let explained =
        String::from_utf8_lossy(&run(&["lint", "--explain", "traps.for-in"]).stdout).into_owned();
    assert!(
        explained.contains("syntax error in the ThingWorx script engine"),
        "{explained}"
    );
}

#[test]
fn lint_fix_headers_plans_with_exit_one_then_applies_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        root.join("twaco.toml"),
        "[lint]
extends = [\"house-v1\"]

[[project]]
name = \"P\"
",
    )
    .unwrap();
    let folder = root.join("src/P.T/services/Run");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("definition.xml"),
        "<ServiceDefinition name=\"Run\"><ResultType baseType=\"NOTHING\" name=\"result\" ordinal=\"0\"></ResultType><ParameterDefinitions></ParameterDefinitions></ServiceDefinition>",
    )
    .unwrap();
    std::fs::write(folder.join("script.js"), "result = 1;").unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap()
    };
    let plan = run(&["lint", "fix-headers"]);
    assert_eq!(plan.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&plan.stdout).contains("would fix"));
    assert_eq!(
        std::fs::read_to_string(folder.join("script.js")).unwrap(),
        "result = 1;"
    );
    assert_eq!(
        run(&["lint", "fix-headers", "--apply"]).status.code(),
        Some(0)
    );
    assert_eq!(run(&["lint", "fix-headers"]).status.code(), Some(0));
    assert_eq!(
        run(&["lint", "--rule", "comments.header"]).status.code(),
        Some(0)
    );
}

/// `--end` reaches the split from the command line, says where it puts the widget, and is
/// refused without `--right-of`.
#[test]
fn mashup_add_end_splits_the_row_from_the_command_line() {
    let root_guard = tempfile::tempdir().unwrap();
    let root = root_guard.path();
    std::fs::write(
        root.join("twaco.toml"),
        "[[project]]
name = \"Acme\"
",
    )
    .unwrap();
    let twaco = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap()
    };
    let ok = |args: &[&str]| {
        let out = twaco(args);
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    ok(&["mashup", "new", "Acme.Kpi_MU", "--apply"]);
    ok(&["mashup", "add", "Acme.Kpi_MU", "label", "--apply"]);
    ok(&[
        "mashup",
        "add",
        "Acme.Kpi_MU",
        "label",
        "--below",
        "ptcslabel-3",
        "--apply",
    ]);
    let plan = ok(&[
        "mashup",
        "add",
        "Acme.Kpi_MU",
        "label",
        "--right-of",
        "ptcslabel-4",
        "--end",
    ]);
    assert!(plan.contains("at the end of ptcslabel-4's row"), "{plan}");
    ok(&[
        "mashup",
        "add",
        "Acme.Kpi_MU",
        "label",
        "--right-of",
        "ptcslabel-4",
        "--end",
        "--apply",
    ]);
    let content =
        std::fs::read_to_string(root.join("src/Acme.Kpi_MU/mashup/content.json")).unwrap();
    let value: serde_json::Value = serde_json::from_str(&content).unwrap();
    let text = value.to_string();
    assert!(
        text.contains("\"justify-content\":\"space-between\""),
        "{text}"
    );
    assert!(text.contains("\"justify-content\":\"flex-end\""), "{text}");
    let refused = twaco(&[
        "mashup",
        "add",
        "Acme.Kpi_MU",
        "label",
        "--below",
        "ptcslabel-3",
        "--end",
    ]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--end goes with --right-of"));
    for placement in [
        vec![],
        vec!["--in", "center"],
        vec!["--right-of", "ptcslabel-3"],
        vec!["--above", "ptcslabel-3"],
        vec!["--in", "center", "--bottom"],
    ] {
        let mut args = vec!["mashup", "add", "Acme.Kpi_MU", "label", "--in-column"];
        args.extend(placement);
        let refused = twaco(&args);
        assert!(!refused.status.success());
        assert!(String::from_utf8_lossy(&refused.stderr).contains("--in-column goes with --below"));
    }
}

/// `thing service override` and `--revert` from the command line, and the flags it refuses.
#[test]
fn thing_service_override_and_revert_from_the_command_line() {
    let root_guard = tempfile::tempdir().unwrap();
    let root = root_guard.path();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"Acme\"\n").unwrap();
    let twaco = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap()
    };
    let ok = |args: &[&str]| {
        let out = twaco(args);
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    ok(&["new", "thing-template", "Acme.Base_TT", "--apply"]);
    ok(&[
        "new",
        "thing",
        "Acme.Press",
        "--template",
        "Acme.Base_TT",
        "--apply",
    ]);
    ok(&[
        "thing",
        "service",
        "add",
        "Acme.Base_TT",
        "Read",
        "--returns",
        "NUMBER",
        "--apply",
    ]);
    let plan = ok(&["thing", "service", "override", "Acme.Press", "Read"]);
    assert!(
        !root.join("src/Acme.Press/services/Read").exists(),
        "{plan}"
    );
    ok(&[
        "thing",
        "service",
        "override",
        "Acme.Press",
        "Read",
        "--apply",
    ]);
    assert!(root
        .join("src/Acme.Press/services/Read/script.js")
        .is_file());
    let refused = twaco(&[
        "thing",
        "service",
        "override",
        "Acme.Press",
        "Read",
        "--returns",
        "NUMBER",
    ]);
    assert!(!refused.status.success());
    ok(&[
        "thing",
        "service",
        "override",
        "--revert",
        "Acme.Press",
        "Read",
        "--apply",
    ]);
    assert!(!root.join("src/Acme.Press/services/Read").exists());
}

/// `thing service set` swaps a body and keeps the signature; a stray operand from a split
/// argument is explained.
#[test]
fn thing_service_set_replaces_a_body_from_the_command_line() {
    let root_guard = tempfile::tempdir().unwrap();
    let root = root_guard.path();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"Acme\"\n").unwrap();
    let twaco = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap()
    };
    let ok = |args: &[&str]| {
        let out = twaco(args);
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    ok(&["new", "thing", "Acme.Press", "--apply"]);
    ok(&[
        "thing",
        "service",
        "add",
        "Acme.Press",
        "Read",
        "--param",
        "limit:NUMBER",
        "--returns",
        "NUMBER",
        "--then",
        "result = 1;",
        "--apply",
    ]);
    let folder = root.join("src/Acme.Press/services/Read");
    let definition = std::fs::read_to_string(folder.join("definition.xml")).unwrap();
    ok(&[
        "thing",
        "service",
        "set",
        "Acme.Press",
        "Read",
        "--then",
        "result = limit + 1;",
    ]);
    assert!(!std::fs::read_to_string(folder.join("script.js"))
        .unwrap()
        .contains("limit + 1"));
    ok(&[
        "thing",
        "service",
        "set",
        "Acme.Press",
        "Read",
        "--then",
        "result = limit + 1;",
        "--apply",
    ]);
    assert!(std::fs::read_to_string(folder.join("script.js"))
        .unwrap()
        .contains("result = limit + 1;"));
    assert_eq!(
        std::fs::read_to_string(folder.join("definition.xml")).unwrap(),
        definition
    );
    let refused = twaco(&["thing", "service", "set", "Acme.Press", "Read"]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("--then <code> or --script"));
    let split = twaco(&[
        "mashup",
        "set",
        "Acme.Page_MU",
        "ptcslabel-3",
        "Black\"",
        "--style",
        "font-family=\"Arial",
    ]);
    assert!(!split.status.success());
    assert!(
        String::from_utf8_lossy(&split.stderr).contains("font-family='Arial Black'"),
        "{split:?}"
    );
}

#[test]
fn mashup_add_reports_which_widgets_new_containers_hold() {
    let root_guard = tempfile::tempdir().unwrap();
    let root = root_guard.path();
    std::fs::write(
        root.join("twaco.toml"),
        r#"[[project]]
name = "Acme"
"#,
    )
    .unwrap();
    let ok = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    ok(&["mashup", "new", "Acme.Holders_MU", "--apply"]);
    ok(&["mashup", "add", "Acme.Holders_MU", "grid", "--apply"]);
    for placement in [vec!["--above", "ptcsgrid-3"], vec!["--in", "center"]] {
        let mut args = vec!["mashup", "add", "Acme.Holders_MU", "label"];
        args.extend(placement);
        let text = ok(&args);
        args.push("--json");
        let json: serde_json::Value = serde_json::from_str(&ok(&args)).unwrap();
        let containers = json["containers"].as_array().unwrap();
        let contents = json["container_contents"].as_array().unwrap();
        assert_eq!(containers.len(), contents.len());
        assert!(!contents.is_empty());
        for (id, container) in containers.iter().zip(contents) {
            assert_eq!(id, &container["id"]);
            let holds = container["holds"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap())
                .collect::<Vec<_>>();
            assert!(
                text.contains(&format!(
                    "  new container {} (holds {})",
                    id.as_str().unwrap(),
                    holds.join(", ")
                )),
                "{text}"
            );
        }
        assert!(contents
            .iter()
            .any(|c| c["holds"] == serde_json::json!([json["id"]])));
        if args.contains(&"--above") {
            assert_eq!(contents.len(), 2);
            assert_eq!(contents[0]["holds"], serde_json::json!(["ptcsgrid-3"]));
            assert_eq!(contents[1]["holds"], serde_json::json!([json["id"]]));
            assert!(contents
                .iter()
                .any(|c| c["holds"] == serde_json::json!(["ptcsgrid-3"])));
            args.pop();
            args.push("--apply");
            ok(&args);
        } else {
            assert_eq!(contents.len(), 1);
        }
    }
}

#[test]
fn guide_search_joins_extra_words() {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap()
    };
    let quoted = run(&["guide", "--search", "menu title", "--json"]);
    let words = run(&["guide", "--search", "menu", "title", "--json"]);
    assert!(
        quoted.status.success(),
        "{}",
        String::from_utf8_lossy(&quoted.stderr)
    );
    assert!(
        words.status.success(),
        "{}",
        String::from_utf8_lossy(&words.stderr)
    );
    assert!(!quoted.stdout.is_empty());
    assert_eq!(quoted.stdout, words.stdout);
}

#[test]
fn fmt_checks_and_orders_subscription_events_without_script_sidecars() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("twaco.toml"), "[[project]]\nname='Acme'\n").unwrap();
    std::fs::create_dir(dir.path().join("Things")).unwrap();
    let path = dir.path().join("Things/Acme.T.xml");
    std::fs::write(&path, r#"<Entities><Things><Thing name="Acme.T" projectName="Acme"><Subscriptions><Subscription version="2"><Events><Event alias="Temperature"/><Event alias="Pressure"/></Events></Subscription></Subscriptions></Thing></Things></Entities>"#).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap()
    };
    let checked = run(&["fmt", "--check"]);
    assert_eq!(
        checked.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    assert!(String::from_utf8_lossy(&checked.stdout).contains("1 file(s) need formatting"));
    assert!(run(&["fmt"]).status.success());
    let once = std::fs::read(&path).unwrap();
    assert!(run(&["fmt", "--check"]).status.success());
    assert!(run(&["fmt"]).status.success());
    assert_eq!(std::fs::read(path).unwrap(), once);
}

#[test]
fn rbac_cli_creation_and_members_are_offline_and_plan_by_default() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("twaco.toml"), "[[project]]\nname='Acme'\n").unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
            .current_dir(dir.path())
            .args(args)
            .env_clear()
            .env(
                "SystemRoot",
                std::env::var_os("SystemRoot").unwrap_or_default(),
            )
            .env("TEMP", std::env::temp_dir())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()
    };
    for (kind, collection) in [
        ("role", "Roles"),
        ("permission-group", "PermissionGroups"),
        ("group", "Groups"),
    ] {
        let path = dir.path().join(format!("{collection}/Acme.Access.xml"));
        assert_eq!(
            run(&["new", kind, "Acme.Access", "--json"])["applied"],
            false
        );
        assert!(!path.exists());
        assert_eq!(
            run(&[
                "new",
                kind,
                "Acme.Access",
                "--description",
                "Access",
                "--project",
                "Acme",
                "--apply",
                "--json"
            ])["applied"],
            true
        );
        if kind == "permission-group" {
            continue;
        }
        let before = std::fs::read(&path).unwrap();
        assert_eq!(
            run(&[
                kind,
                "member",
                "add",
                "Acme.Access",
                "User/Acme.Runtime",
                "--json"
            ])["applied"],
            false
        );
        assert_eq!(before, std::fs::read(&path).unwrap());
        assert_eq!(
            run(&[
                kind,
                "member",
                "add",
                "Acme.Access",
                "User/Acme.Runtime",
                "--apply",
                "--json"
            ])["applied"],
            true
        );
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("Acme.Runtime"));
        assert_eq!(
            run(&[
                kind,
                "member",
                "remove",
                "Acme.Access",
                "User/Acme.Runtime",
                "--apply",
                "--json"
            ])["applied"],
            true
        );
        assert_eq!(before, std::fs::read(&path).unwrap());
    }
}

#[test]
fn composer_url_uses_the_named_profile_and_prints_json_without_network() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("Things")).unwrap();
    std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname='Acme.App'\n").unwrap();
    std::fs::write(root.join("Things/Acme.Thing.xml"), r#"<Entities><Things><Thing name="Acme.Thing" projectName="Acme.App"/></Things></Entities>"#).unwrap();
    std::fs::write(
        root.join(".twaco/profiles/field.toml"),
        "url='https://example.invalid/Thingworx'\nusername='user'\npassword='secret'\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .current_dir(root)
        .args([
            "url",
            "Acme.Thing",
            "--profile",
            "field",
            "--tab",
            "services",
            "--json",
        ])
        .env_clear()
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        result,
        serde_json::json!({"url":"https://example.invalid/Thingworx/Composer/index.html#/modeler/details/Thing~Acme.Thing/services"})
    );
}

#[test]
fn deploy_excluded_comma_name_does_not_become_two_targets() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("Things")).unwrap();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname='Acme'\n").unwrap();
    for name in ["A", "B", "A,B"] {
        std::fs::write(
            root.join(format!("Things/{name}.xml")),
            format!(
                r#"<Entities><Things><Thing name="{name}" projectName="Acme"/></Things></Entities>"#
            ),
        )
        .unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .current_dir(root)
        .args(["deploy", "--only", "A,B", "--exclude", "Things/A,B"])
        .env_clear()
        .output()
        .unwrap();
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        error.contains("no entity named") && error.contains("A,B"),
        "{error}"
    );
}

#[test]
fn new_mashup_alias_has_plan_apply_and_file_parity() {
    for extra in [vec![], vec!["--gadget", "--layout", "4x2"]] {
        let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
        let run = |index: usize, apply: bool| {
            let mut command = Command::new(env!("CARGO_BIN_EXE_twaco"));
            command.current_dir(dirs[index].path()).env_clear();
            command.args(if index == 0 {
                ["mashup", "new"]
            } else {
                ["new", "mashup"]
            });
            command.args(["Acme.Gadget", "--json"]).args(&extra);
            if apply {
                command.arg("--apply");
            }
            let result = command.output().unwrap();
            assert!(result.status.success(), "{result:?}");
            serde_json::from_slice::<serde_json::Value>(&result.stdout).unwrap()
        };
        for dir in &dirs {
            std::fs::write(dir.path().join("twaco.toml"), "[[project]]\nname='Acme'\n").unwrap();
        }
        assert_eq!(run(0, false), run(1, false));
        assert!(!dirs[0].path().join("Mashups").exists());
        assert_eq!(run(0, true), run(1, true));
        for path in [
            "Mashups/Acme.Gadget.xml",
            "src/Acme.Gadget/mashup/content.json",
            "src/Acme.Gadget/mashup/custom.css",
        ] {
            assert_eq!(
                std::fs::read(dirs[0].path().join(path)).unwrap(),
                std::fs::read(dirs[1].path().join(path)).unwrap()
            );
        }
    }
}

#[test]
fn legacy_gadget_files_are_reported_by_check_and_status_offline() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("twaco.toml"), "[[project]]\nname='Acme'\n").unwrap();
    std::fs::create_dir(dir.path().join("MashupGadgets")).unwrap();
    std::fs::write(
        dir.path().join("MashupGadgets/Acme.Gadget.xml"),
        include_bytes!("fixtures/gadget.xml"),
    )
    .unwrap();
    for args in [vec!["check", "--detail"], vec!["entity", "status", "--all"]] {
        let result = Command::new(env!("CARGO_BIN_EXE_twaco"))
            .current_dir(dir.path())
            .env_clear()
            .args(args)
            .output()
            .unwrap();
        assert!(!result.status.success());
        let output = format!(
            "{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(
            output.contains("move the file under Mashups with a <Mashups> wrapper"),
            "{output}"
        );
    }
}

#[test]
fn entity_status_refuses_an_unreadable_file_with_exit_code_two_with_or_without_record() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("twaco.toml"), "[[project]]\nname='Acme'\n").unwrap();
    std::fs::create_dir(dir.path().join("MashupGadgets")).unwrap();
    std::fs::write(
        dir.path().join("MashupGadgets/Acme.Gadget.xml"),
        include_bytes!("fixtures/gadget.xml"),
    )
    .unwrap();
    for args in [
        vec!["entity", "status", "--all"],
        vec!["entity", "status", "--all", "--record"],
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_twaco"))
            .current_dir(dir.path())
            .env_clear()
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(2), "{args:?}");
        assert!(result.stdout.is_empty(), "{args:?}");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            stderr.contains("move the file under Mashups with a <Mashups> wrapper"),
            "{args:?}: {stderr}"
        );
    }
}

#[test]
fn a_checkout_under_a_folder_named_mashupgadgets_is_not_legacy() {
    let outer = tempfile::tempdir().unwrap();
    let root = outer.path().join("MashupGadgets").join("repo");
    std::fs::create_dir_all(root.join("Mashups")).unwrap();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname='Acme'\n").unwrap();
    let gadget = String::from_utf8(include_bytes!("fixtures/gadget.xml").to_vec()).unwrap();
    std::fs::write(root.join("Mashups/Acme.Gadget.xml"), gadget).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .current_dir(&root)
        .env_clear()
        .args(["check", "--detail"])
        .output()
        .unwrap();
    let output = format!(
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(!output.contains("legacy folder"), "{output}");
}

#[test]
fn new_notification_kinds_plan_and_apply_offline_as_json() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("twaco.toml"), "[[project]]\nname='Acme'\n").unwrap();
    for (kind, collection, flags) in [
        ("thing-group", "ThingGroups", vec!["--member", "Acme.Pump"]),
        (
            "notification-content",
            "NotificationContents",
            vec![
                "--handler",
                "Acme.Mail",
                "--handler-id",
                "11111111-2222-4333-8444-555555555555",
                "--field",
                "subject:STRING",
                "--set",
                "subject=Ready",
            ],
        ),
        (
            "notification",
            "NotificationDefinitions",
            vec![
                "--content",
                "Acme.notification-content",
                "--event",
                "Thing:Acme.Pump:ThingStart",
            ],
        ),
    ] {
        let name = format!("Acme.{kind}");
        let path = dir.path().join(collection).join(format!("{name}.xml"));
        for apply in [false, true] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_twaco"));
            command
                .current_dir(dir.path())
                .env_clear()
                .args(["new", kind, &name, "--json"])
                .args(&flags);
            if apply {
                command.arg("--apply");
            }
            let result = command.output().unwrap();
            assert!(result.status.success(), "{result:?}");
            let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
            assert_eq!(report["applied"], apply);
            assert_eq!(report["scope"], "repository");
            assert_eq!(path.exists(), apply);
        }
    }
}

#[test]
fn sync_explicit_apply_matches_default_for_selected_and_all_targets() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname='Acme'\n").unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap()
    };
    assert!(run(&["new", "thing", "Acme.Thing", "--apply"])
        .status
        .success());
    assert!(
        run(&["thing", "service", "add", "Acme.Thing", "Run", "--apply"])
            .status
            .success()
    );
    let path = root.join("Things/Acme.Thing.xml");
    let script = root.join("src/Acme.Thing/services/Run/script.js");
    let before = std::fs::read(&path).unwrap();
    std::fs::write(script, "result = 42;\n").unwrap();
    for target in ["Acme.Thing", "--all"] {
        std::fs::write(&path, &before).unwrap();
        let default = run(&["sync", target, "--json"]);
        assert!(default.status.success(), "{default:?}");
        let expected = std::fs::read(&path).unwrap();
        assert_ne!(expected, before);
        std::fs::write(&path, &before).unwrap();
        let explicit = run(&["sync", target, "--apply", "--json"]);
        assert!(explicit.status.success(), "{explicit:?}");
        assert_eq!(explicit.stdout, default.stdout);
        assert_eq!(std::fs::read(&path).unwrap(), expected);
        let refused = run(&["sync", target, "--apply", "--check"]);
        assert!(!refused.status.success());
        assert_eq!(std::fs::read(&path).unwrap(), expected);
    }
}

#[test]
fn mashup_move_bottom_and_end_preserve_ids_and_repeat_without_edits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname='Acme'\n").unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()
    };
    run(&["mashup", "new", "Acme.Move", "--apply", "--json"]);
    let first = run(&["mashup", "add", "Acme.Move", "label", "--apply", "--json"])["id"]
        .as_str()
        .unwrap()
        .to_string();
    let second = run(&[
        "mashup",
        "add",
        "Acme.Move",
        "label",
        "--below",
        &first,
        "--apply",
        "--json",
    ])["id"]
        .as_str()
        .unwrap()
        .to_string();
    let third = run(&[
        "mashup",
        "add",
        "Acme.Move",
        "label",
        "--below",
        &second,
        "--apply",
        "--json",
    ])["id"]
        .as_str()
        .unwrap()
        .to_string();
    for flags in [
        vec!["--right-of", first.as_str(), "--end"],
        vec!["--in", "center", "--bottom"],
    ] {
        let mut args = vec!["mashup", "move", "Acme.Move", third.as_str()];
        args.extend(flags);
        args.extend(["--apply", "--json"]);
        let moved = run(&args);
        assert_eq!(moved["id"], third);
        assert_eq!(moved["moved"], serde_json::json!([third]));
        assert_eq!(moved["changed"], true);
        let path = root.join("src/Acme.Move/mashup/content.json");
        let before = std::fs::read(&path).unwrap();
        let again = run(&args);
        assert_eq!(again["changed"], false, "{again}");
        assert_eq!(std::fs::read(path).unwrap(), before);
    }
}

#[test]
fn mashup_content_advisories_warn_and_errors_and_strict_advisories_exit_one() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("Mashups")).unwrap();
    let content = serde_json::json!({"UI": {"Properties": {"Id":"mashup-root", "Type":"mashup", "ResponsiveLayout":true, "id_index":4},
        "Widgets":[{"Properties":{"Id":"flexcontainer-2", "Type":"flexcontainer", "DisplayName":"title", "flex-direction":"row", "flex-size":"fixed"},
            "Widgets":[{"Properties":{"Id":"ptcslabel-3", "Type":"ptcslabel", "MultiLine":true, "LabelText":"A sentence that needs room to wrap onto multiple lines"}}]}]},
        "Data":{}, "DataBindings":[], "Events":[], "mashupType":"mashup"});
    let xml = format!("<Entities><Mashups><Mashup name=\"Acme.Form_MU\" projectName=\"Acme\"><mashupContent><![CDATA[{content}]]></mashupContent></Mashup></Mashups></Entities>");
    std::fs::write(dir.path().join("Mashups/Acme.Form_MU.xml"), &xml).unwrap();
    for (gates, expected) in [
        ("", 0),
        ("[gates]\nstrict=['mashup content']\n", 1),
        ("[gates]\nadvisory=['mashup content']\n", 0),
    ] {
        std::fs::write(
            dir.path().join("twaco.toml"),
            format!("{gates}[[project]]\nname='Acme'\n"),
        )
        .unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
            .current_dir(dir.path())
            .env_clear()
            .args(["check", "--detail"])
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.status.code(), Some(expected), "{text}");
        assert!(text.contains("wrapped-content-clipping"), "{text}");
        if gates.is_empty() {
            assert!(text.contains("warning"), "{text}");
        }
    }
    std::fs::write(dir.path().join("twaco.toml"), "[[project]]\nname='Acme'\n").unwrap();
    let mut invalid = content.clone();
    invalid["DataBindings"] = serde_json::json!([{"Id":"binding-1", "SourceArea":"UI", "SourceId":"ptcslabel-3", "SourceSection":"", "TargetArea":"UI", "TargetSection":"", "TargetId":"ptcslabel-3", "PropertyMaps":[{"SourceProperty":"NoSuchProperty", "TargetProperty":"LabelText"}]}]);
    std::fs::write(
        dir.path().join("Mashups/Acme.Form_MU.xml"),
        xml.replace(&content.to_string(), &invalid.to_string()),
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .current_dir(dir.path())
        .env_clear()
        .args(["check", "--detail"])
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(1),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn recipe_columns_wrong_plural_flag_explains_the_repeatable_singular_flag() {
    for flag in [vec!["--columns", "a,b"], vec!["--columns=a,b"]] {
        let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
            .env_clear()
            .args(["mashup", "recipe", "columns", "Acme.List_MU", "grid"])
            .args(flag)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(
            text.contains("--column field[:Title[:width]] (repeatable)")
                && text.contains("label-pairs' column count"),
            "{text}"
        );
        assert!(!text.contains("invalid digit"), "{text}");
    }
}

#[test]
fn task_discovery_and_agent_guidance_refresh_work_offline() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"Acme\"\n").unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    assert!(run(&["--help"])
        .lines()
        .take(40)
        .any(|line| line.contains("twaco mashup new")));
    assert!(run(&["guide", "tasks"]).contains("twaco thing service add"));
    assert!(run(&["widgets", "--search", "html"]).contains("ReadOnly=true"));
    assert!(run(&["widgets", "--search", "collapsible"]).contains("mashup recipe collapsible"));
    let first = run(&["init", "--agents"]);
    assert!(first.contains("AGENTS.md: created file") && first.contains("CLAUDE.md: created file"));
    std::fs::write(root.join("AGENTS.md"), "# Acme human guidance\r\n").unwrap();
    let appended = run(&["init", "--agents"]);
    assert!(appended.contains("AGENTS.md: appended twaco block"));
    assert!(appended.contains("CLAUDE.md: unchanged twaco guidance"));
    let agents = std::fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert!(agents.starts_with("# Acme human guidance\r\n"));
    assert!(!agents.replace("\r\n", "").contains('\n'));
    run(&["mashup", "new", "Acme.Tasks_MU", "--apply"]);
    run(&[
        "mashup",
        "add",
        "Acme.Tasks_MU",
        "ptcstabset",
        "--in",
        "center",
        "--prop",
        "NumberOfTabs=3",
        "--prop",
        "Tab1Name=Overview",
        "--prop",
        "Tab2Name=Details",
        "--prop",
        "Tab3Name=History",
        "--prop",
        "TabStyle=contained-tabs",
    ]);
    let plan = run(&["mashup", "add", "Acme.Tasks_MU", "label"]);
    assert!(plan.contains("after --apply, see the result: twaco mashup describe Acme.Tasks_MU"));
    let json: serde_json::Value =
        serde_json::from_str(&run(&["mashup", "add", "Acme.Tasks_MU", "label", "--json"])).unwrap();
    assert_eq!(
        json["next_steps"],
        serde_json::json!(["after --apply, see the result: twaco mashup describe Acme.Tasks_MU"])
    );
    let applied = run(&["mashup", "add", "Acme.Tasks_MU", "label", "--apply"]);
    assert!(applied.contains("\nsee the result: twaco mashup describe Acme.Tasks_MU"));
    assert!(!applied.contains("after --apply"));
}

#[test]
fn entity_push_prints_each_gate_finding_once_and_ends_with_the_summary() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname='Acme'\n").unwrap();
    std::fs::create_dir_all(root.join("Things")).unwrap();
    std::fs::write(
        root.join("Things/Acme.T.xml"),
        "<Entities><Things><Thing name=\"Acme.T\" projectName=\"Acme\"><ThingShape><ServiceDefinitions><ServiceDefinition name=\"Run\"/></ServiceDefinitions><ServiceImplementations><ServiceImplementation name=\"Run\" handlerName=\"Script\"><ConfigurationTables><ConfigurationTable name=\"Script\"><Rows><Row><code><![CDATA[for (var i = 0; i < 6; i++) {\n    const row = i;\n}]]></code></Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations></ThingShape></Thing></Things></Entities>",
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap()
    };
    for apply in [false, true] {
        let mut args = vec!["entity", "push", "Things/Acme.T", "--force"];
        if apply {
            args.push("--apply");
        }
        let output = run(&args);
        assert_eq!(output.status.code(), Some(2));
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            stdout.matches("[script traps/const-in-loop]").count(),
            1,
            "{stdout}"
        );
        assert!(stdout.contains("Things/Acme.T.xml:2"), "{stdout}");
        assert!(!stderr.contains("const-in-loop"), "{stderr}");
        assert!(!stdout.contains("0 finding(s)"), "{stdout}");
        assert_eq!(stdout.lines().last(), Some("gates block entity push; nothing was imported; fix the findings or pass --skip-checks"));
        assert!(stderr.is_empty(), "{stderr}");

        args.push("--json");
        let output = run(&args);
        assert_eq!(output.status.code(), Some(2));
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(value["error"].as_str().unwrap().contains("const-in-loop"));
        assert!(!value["notices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line.as_str().unwrap().contains("const-in-loop")));
    }
    std::fs::write(
        root.join("twaco.toml"),
        "[gates]\nadvisory = [\"script traps\"]\n[[project]]\nname='Acme'\n",
    )
    .unwrap();
    let output = run(&["entity", "push", "Things/Acme.T"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        stdout.matches("[script traps/const-in-loop]").count(),
        1,
        "{stdout}"
    );
    assert!(stdout.contains("(advisory)"), "{stdout}");
    assert_eq!(stdout.lines().last(), Some("16 gate(s) passed"));
}

#[test]
fn init_platform_v1_accepts_adopted_style_but_house_v1_and_real_bugs_fail() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("Things")).unwrap();
    let script = "function helper(){return 1;}\nresult=helper();";
    let entity = |script: &str| {
        format!(
            r#"<Entities><Things><Thing name="Acme.Adopted" projectName="Acme"><ThingShape><ServiceDefinitions><ServiceDefinition name="Run"/></ServiceDefinitions><ServiceImplementations><ServiceImplementation name="Run" handlerName="Script"><ConfigurationTables><ConfigurationTable name="Script"><Rows><Row><code><![CDATA[{script}]]></code></Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation></ServiceImplementations></ThingShape></Thing></Things></Entities>"#
        )
    };
    let file = root.join("Things/Acme.Adopted.xml");
    std::fs::write(&file, entity(script)).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .envs(
                ["TEMP", "TMP"]
                    .into_iter()
                    .filter_map(|name| std::env::var_os(name).map(|value| (name, value))),
            )
            .output()
            .unwrap()
    };
    let init = run(&["init", "--write"]);
    assert!(init.status.success(), "{init:?}");
    assert!(String::from_utf8_lossy(&init.stderr).contains("lint preset: platform-v1"));
    let config = std::fs::read_to_string(root.join("twaco.toml")).unwrap();
    assert!(config.contains("extends = [\"platform-v1\"]"), "{config}");
    let extracted = run(&["extract", "--all"]);
    assert!(extracted.status.success(), "{extracted:?}");
    let check = run(&["check", "--detail"]);
    assert!(check.status.success(), "{check:?}");
    std::fs::write(
        root.join("twaco.toml"),
        config.replace("platform-v1", "house-v1"),
    )
    .unwrap();
    let house = run(&["check", "--detail"]);
    assert!(!house.status.success(), "{house:?}");
    let output = format!(
        "{}{}",
        String::from_utf8_lossy(&house.stdout),
        String::from_utf8_lossy(&house.stderr)
    );
    assert!(output.contains("unformatted"), "{output}");
    assert!(output.contains("main-code-below-a-helper"), "{output}");
    std::fs::write(root.join("twaco.toml"), config).unwrap();
    for (script, rule) in [
        ("var broken = ;", "will-not-parse"),
        ("for (var key in me) { result = key; }", "for-in"),
    ] {
        std::fs::write(&file, entity(script)).unwrap();
        let extracted = run(&["extract", "--all"]);
        assert!(extracted.status.success(), "{extracted:?}");
        let check = run(&["check", "--detail"]);
        assert!(!check.status.success(), "{rule}: {check:?}");
        let output = format!(
            "{}{}",
            String::from_utf8_lossy(&check.stdout),
            String::from_utf8_lossy(&check.stderr)
        );
        assert!(output.contains(rule), "{output}");
    }
}

#[test]
fn brief99_cli_authors_and_reads_new_settings_offline() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname='Acme.App'\n").unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    run(&["new", "thing", "Acme.Watcher", "--apply"]);
    run(&[
        "thing",
        "property",
        "add",
        "Acme.Watcher",
        "Temperature:NUMBER",
        "--data-change-type",
        "VALUE",
        "--data-change-threshold",
        "2.5",
        "--apply",
    ]);
    let plan = run(&[
        "thing",
        "subscription",
        "add",
        "Acme.Watcher",
        "Watch",
        "--event",
        "me:DataChange:Temperature",
        "--event",
        "ThingStart=Startup",
        "--stateful",
        "--then",
        "logger.info('Acme');",
        "--json",
    ]);
    assert!(plan.contains("\"applied\": false"), "{plan}");
    run(&[
        "new",
        "data-shape",
        "Acme.Rows",
        "--field",
        "uid:STRING:primary",
        "--apply",
    ]);
    run(&[
        "data-shape",
        "field",
        "add",
        "Acme.Rows",
        "value:NUMBER",
        "--apply",
    ]);
    let remove = run(&[
        "data-shape",
        "field",
        "remove",
        "Acme.Rows",
        "value",
        "--json",
    ]);
    assert!(remove.contains("\"applied\": false"), "{remove}");
    run(&["new", "mashup", "Acme.View", "--apply"]);
    let tabs = run(&[
        "mashup",
        "add",
        "Acme.View",
        "ptcstabset",
        "--tabs",
        "One,Two,Three",
        "--tab-width",
        "fixed",
        "--apply",
        "--json",
    ]);
    assert!(tabs.contains("3 tab container(s)"), "{tabs}");
    let widgets = run(&["widgets", "ptcsgrid"]);
    assert!(widgets
        .lines()
        .any(|line| line.contains("RowLazyLoading") && line.contains("auto (\"On-Demand\")")));
    run(&["sync", "--all", "--check"]);
}

#[test]
fn network_list_warns_about_an_unreadable_network_and_still_lists_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("Networks")).unwrap();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname = \"P\"\n").unwrap();
    std::fs::write(root.join("Networks/P.Good.xml"), "<Entities><Networks><Network name=\"P.Good\" projectName=\"P\"><Connections><Connection connectionType=\"Contains\" from=\"\" to=\"P.A\"></Connection></Connections></Network></Networks></Entities>").unwrap();
    std::fs::write(root.join("Networks/P.Bad.xml"), "<Entities><Networks><Network name=\"P.Bad\" projectName=\"P\"><Connections><Connection connectionType=\"Contains\" from=\"\"></Connection></Connections></Network></Networks></Entities>").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .args(["network", "list"])
        .current_dir(root)
        .env_clear()
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("P.Good  1 connections"));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("could not read"), "{stderr}");
    assert!(stderr.contains("P.Bad.xml"), "{stderr}");
    assert!(
        stderr.contains("Connection has no to attribute"),
        "{stderr}"
    );
}

/// A CLI upload may name a file outside the solution. The profile points at a closed port, so
/// the command reads the file first and then fails at the network step. A containment refusal or
/// a read failure would stop it earlier, with another message.
#[test]
fn repo_put_accepts_a_file_outside_the_solution() {
    let solution = tempfile::tempdir().unwrap();
    std::fs::write(
        solution.path().join("twaco.toml"),
        "[[project]]\nname = \"Offline\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(solution.path().join(".twaco/profiles")).unwrap();
    std::fs::write(
        solution.path().join(".twaco/profiles/default.toml"),
        "url = \"http://127.0.0.1:9/Thingworx/\"\nusername = \"u\"\npassword = \"p\"\n",
    )
    .unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let file = elsewhere.path().join("a.png");
    std::fs::write(&file, b"png").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_twaco"));
    command
        .current_dir(solution.path())
        .args(["repo", "put", "Repo"])
        .arg(&file)
        .arg("/a.png")
        .env_clear();
    for key in ["PATH", "SystemRoot", "TEMP", "TMP"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let output = command.output().unwrap();
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{error}");
    assert!(!error.contains("outside the solution"), "{error}");
    assert!(!error.contains("No such file"), "{error}");
    // The file was read, so the command went on to ask the server about the target.
    assert!(
        error.contains("GetFileInfo") && error.contains("could not be reached"),
        "{error}"
    );
}

#[test]
fn a_delete_plan_with_a_refusal_exits_2_and_says_not_ok() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname='Acme'\n").unwrap();
    // Nothing listens on the port: a Composer-only collection is refused without a request.
    std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
    std::fs::write(
        root.join(".twaco/profiles/default.toml"),
        "url = \"http://127.0.0.1:9/Thingworx/\"\nusername = \"u\"\npassword = \"p\"\n",
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_twaco"))
            .args(args)
            .current_dir(root)
            .env_clear()
            .output()
            .unwrap()
    };
    let plan = run(&["entity", "delete", "Authenticators/Acme.X", "--json"]);
    assert_eq!(
        plan.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&plan.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&plan.stdout).unwrap();
    assert_eq!(value["plan"], true);
    assert_eq!(value["ok"], false);
    assert_eq!(value["entities"][0]["status"], "refused");
}

#[test]
fn a_carry_plan_with_a_failed_entity_exits_2_and_says_not_ok() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname='Acme'\n").unwrap();
    // Nothing listens on the port, so reading the permissions fails.
    std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
    std::fs::write(
        root.join(".twaco/profiles/default.toml"),
        "url = \"http://127.0.0.1:9/Thingworx/\"\nusername = \"u\"\npassword = \"p\"\n",
    )
    .unwrap();
    let plan = Command::new(env!("CARGO_BIN_EXE_twaco"))
        .args([
            "entity",
            "carry",
            "Things/Acme.A",
            "Things/Acme.B",
            "--json",
        ])
        .current_dir(root)
        .env_clear()
        .output()
        .unwrap();
    assert_eq!(
        plan.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&plan.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&plan.stdout).unwrap();
    assert_eq!(value["plan"], true);
    assert_eq!(value["ok"], false);
    assert_eq!(value["entities"][0]["status"], "failed");
}

#[test]
fn a_rename_reports_ok_in_its_json() {
    let fixture = rename_fixture("ok-field");
    let plan = rename_twaco(&fixture.root, &["rename", "prefix", "A", "B", "--json"]);
    let value: serde_json::Value = serde_json::from_slice(&plan.stdout).unwrap();
    assert_eq!(value["ok"], true, "{value}");
    let applied = rename_twaco(
        &fixture.root,
        &["rename", "prefix", "A", "B", "--apply", "--json"],
    );
    assert!(applied.status.success());
    let value: serde_json::Value = serde_json::from_slice(&applied.stdout).unwrap();
    assert_eq!(value["applied"], true, "{value}");
    assert_eq!(value["ok"], true, "{value}");
}

/// Run twaco in `root` with an empty environment and return the output.
fn run_failing(root: &Path, args: &[&str]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_twaco"));
    command.current_dir(root).args(args).env_clear();
    for key in ["PATH", "SystemRoot", "TEMP", "TMP"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command.output().unwrap()
}

/// A solution with one Thing and a profile whose password is `password`.
fn envelope_solution(password: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("Things")).unwrap();
    std::fs::create_dir_all(root.join(".twaco/profiles")).unwrap();
    std::fs::write(root.join("twaco.toml"), "[[project]]\nname='Acme.App'\n").unwrap();
    std::fs::write(root.join("Things/Acme.Thing.xml"), r#"<Entities><Things><Thing name="Acme.Thing" projectName="Acme.App"/></Things></Entities>"#).unwrap();
    std::fs::write(
        root.join(".twaco/profiles/default.toml"),
        format!("url='http://127.0.0.1:9/Thingworx/'\nusername='u'\npassword='{password}'\n"),
    )
    .unwrap();
    dir
}

/// Assert the failure envelope: one JSON value on stdout, `ok` false, the exit code, an error.
fn assert_envelope(output: &std::process::Output) -> serde_json::Value {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not one JSON value ({e}): {stdout:?}"));
    assert_eq!(value["ok"], false, "{stdout}");
    assert_eq!(
        value["exit"].as_i64(),
        i64::from(output.status.code().unwrap()).into(),
        "{stdout}"
    );
    assert_ne!(output.status.code(), Some(0));
    assert!(value["error"].as_str().is_some_and(|e| !e.is_empty()));
    assert!(!value["error"].as_str().unwrap().starts_with("twaco:"));
    value
}

#[test]
fn a_failed_json_command_outside_a_solution_prints_the_envelope() {
    let dir = tempfile::tempdir().unwrap();
    let output = run_failing(dir.path(), &["projects", "--json"]);
    let value = assert_envelope(&output);
    assert!(value["error"]
        .as_str()
        .unwrap()
        .contains("no twaco.toml found"));
}

#[test]
fn a_json_command_that_fails_after_discovery_prints_the_envelope() {
    let dir = envelope_solution("p");
    for args in [
        ["url", "Nope.Thing", "--json"],
        ["catalog", "Nope", "--json"],
    ] {
        let output = run_failing(dir.path(), &args);
        let value = assert_envelope(&output);
        assert!(
            value["error"].as_str().unwrap().contains("Nope"),
            "{args:?}: {value}"
        );
    }
}

#[test]
fn a_command_with_its_own_failure_json_prints_exactly_one_value() {
    let dir = envelope_solution("p");
    let output = run_failing(dir.path(), &["entity", "push", "Nope", "--json"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not one JSON value ({e}): {stdout:?}"));
    // The command's own shape stays; the envelope adds no second value.
    assert_eq!(value["ok"], false);
    assert!(value.get("backup").is_some(), "{stdout}");
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn a_json_usage_error_prints_the_envelope() {
    let dir = tempfile::tempdir().unwrap();
    let output = run_failing(dir.path(), &["projects", "--bogus", "--json"]);
    let value = assert_envelope(&output);
    assert!(value["error"].as_str().unwrap().contains("--bogus"));
}

#[test]
fn a_failure_without_json_leaves_stdout_empty() {
    let dir = envelope_solution("p");
    for args in [["projects"], ["url"]] {
        let outside = tempfile::tempdir().unwrap();
        let output = run_failing(outside.path(), &args);
        assert_ne!(output.status.code(), Some(0));
        assert!(output.stdout.is_empty(), "{args:?}");
    }
    let output = run_failing(dir.path(), &["url", "Nope.Thing"]);
    assert_ne!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
}

#[test]
fn a_failed_server_call_in_json_mode_never_shows_the_password() {
    use base64::Engine;
    use std::io::{Read, Write};
    let password = "hunter2-unique-pw";
    let dir = envelope_solution(password);
    // A server that fails and echoes the password it was given in the error body.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut bytes = [0; 8192];
            let read = stream.read(&mut bytes).unwrap_or(0);
            let request = String::from_utf8_lossy(&bytes[..read]).to_string();
            let body = format!(
                "denied; request was: {request}; password {}",
                "hunter2-unique-pw"
            );
            let reply = format!(
                "HTTP/1.1 500 Internal Server Error\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    std::fs::write(
        dir.path().join(".twaco/profiles/default.toml"),
        format!("url='http://{address}/Thingworx/'\nusername='u'\npassword='{password}'\n"),
    )
    .unwrap();
    let output = run_failing(
        dir.path(),
        &["entity", "pull", "Acme.Thing", "--apply", "--json"],
    );
    assert_envelope(&output);
    // Positive control: the echoed body reaches the output, so the absence checks prove something.
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(combined.contains("denied"), "{combined}");
    // The Authorization header carries `user:password` in base64; the echo must not show it either.
    let basic = base64::engine::general_purpose::STANDARD.encode(format!("u:{password}"));
    for (name, text) in [
        ("stdout", String::from_utf8_lossy(&output.stdout)),
        ("stderr", String::from_utf8_lossy(&output.stderr)),
    ] {
        assert!(!text.contains(password), "{name}: {text}");
        assert!(!text.contains(&basic), "{name}: {text}");
    }
}

#[test]
fn a_command_without_a_json_flag_gets_no_envelope_for_a_literal_json_flag_value() {
    let dir = tempfile::tempdir().unwrap();
    let output = run_failing(dir.path(), &["sync", "--project", "--json"]);
    assert_ne!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty(), "{:?}", output.stdout);
    assert!(!output.stderr.is_empty());
}

#[test]
fn a_group_without_a_command_and_with_json_prints_the_envelope() {
    let dir = tempfile::tempdir().unwrap();
    for args in [["entity", "--json"], ["mashup", "--json"]] {
        let output = run_failing(dir.path(), &args);
        assert_envelope(&output);
    }
    // Without --json the listing stays on stderr and stdout stays empty.
    let output = run_failing(dir.path(), &["entity"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
}
