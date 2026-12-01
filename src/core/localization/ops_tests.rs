use super::ops::{write_plans, PlannedFile};
use super::*;
use crate::core::codes::{Coded, ErrorCode};
use crate::core::config::Solution;
use crate::core::entity::key::EntityKey;
use crate::core::server::ServerError;
use crate::core::{imports, progress};
use serde_json::Value;
use std::sync::Mutex;

const FLAT_DEFAULT: &[u8] = include_bytes!(
    "../../../tests/fixtures/localization/flat/Acme.App_LocalizationTable_Default.xml"
);
const FLAT_DE: &[u8] =
    include_bytes!("../../../tests/fixtures/localization/flat/Acme.App_LocalizationTable_DE.xml");

fn single(path: &Path, src: &[u8]) -> TableFile {
    read_all(path, src).unwrap().into_iter().next().unwrap()
}

fn table_element(src: &[u8]) -> String {
    let text = String::from_utf8(src.to_vec()).unwrap();
    let start = text.find("<LocalizationTable\n").unwrap();
    let end = text.rfind("</LocalizationTable>").unwrap() + "</LocalizationTable>".len();
    text[start..end].to_string()
}

fn two_tables() -> Vec<u8> {
    format!(
        "<Entities>\n  <LocalizationTables>\n    {}\n    {}\n  </LocalizationTables>\n</Entities>\n",
        table_element(FLAT_DE),
        table_element(FLAT_DEFAULT)
    )
    .into_bytes()
}

/// A server that merges imported tables the way ThingWorx does: a missing table is created with
/// the file's header, an existing one takes the file's tokens and answers `partial-success`, and
/// no token is ever removed by an import.
#[derive(Default)]
struct Server {
    tables: Mutex<BTreeMap<String, (Header, Vec<Token>)>>,
    log: Mutex<Vec<String>>,
    /// A token an import silently does not take, to prove the read-back.
    drops: Option<String>,
    /// A table whose import the server refuses.
    fails: Option<String>,
}

impl Server {
    fn with(tables: &[(&str, Vec<Token>)]) -> Self {
        let server = Server::default();
        for (name, tokens) in tables {
            server
                .tables
                .lock()
                .unwrap()
                .insert(name.to_string(), (Header::default(), tokens.clone()));
        }
        server
    }

    fn tokens_of(&self, table: &str) -> Vec<Token> {
        let mut tokens = self.tables.lock().unwrap()[table].1.clone();
        tokens.sort();
        tokens
    }

    fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
}

impl imports::Remote for Server {
    fn exists(&self, key: &EntityKey) -> Result<bool, ServerError> {
        Ok(key.collection() == "LocalizationTables"
            && self.tables.lock().unwrap().contains_key(key.name()))
    }

    fn import_file(&self, _: &str, bytes: &[u8], _: bool, _: bool) -> Result<(), ServerError> {
        let file = single(Path::new("sent.xml"), bytes);
        self.log
            .lock()
            .unwrap()
            .push(format!("import {}", file.table));
        if self.fails.as_deref() == Some(file.table.as_str()) {
            return Err(ServerError::Rejected {
                method: crate::core::server::Method::Post,
                url: "http://example.invalid/Thingworx/Importer".to_string(),
                body: "refused".to_string(),
            });
        }
        let mut tables = self.tables.lock().unwrap();
        let existed = tables.contains_key(&file.table);
        let entry = tables
            .entry(file.table.clone())
            .or_insert_with(|| (file.header.clone(), Vec::new()));
        for token in file.tokens {
            if self.drops.as_deref() == Some(token.name.as_str()) {
                continue;
            }
            entry.1.retain(|old| old.name != token.name);
            entry.1.push(token);
        }
        if existed {
            Err(ServerError::Rejected {
                method: crate::core::server::Method::Post,
                url: "http://example.invalid/Thingworx/Importer".to_string(),
                body: "partial-success".to_string(),
            })
        } else {
            Ok(())
        }
    }

    fn source_control(&self, _: &str, _: &Value) -> Result<Option<Value>, ServerError> {
        unreachable!()
    }
}

impl Remote for Server {
    fn tables(&self) -> Result<Vec<String>, ServerError> {
        Ok(self.tables.lock().unwrap().keys().cloned().collect())
    }

    fn tokens(&self, table: &str) -> Result<Vec<Token>, ServerError> {
        Ok(self.tables.lock().unwrap()[table].1.clone())
    }

    fn header(&self, table: &str) -> Result<Header, ServerError> {
        Ok(self.tables.lock().unwrap()[table].0.clone())
    }

    fn delete_token(&self, table: &str, name: &str) -> Result<(), ServerError> {
        self.log
            .lock()
            .unwrap()
            .push(format!("delete {table}/{name}"));
        self.tables
            .lock()
            .unwrap()
            .get_mut(table)
            .unwrap()
            .1
            .retain(|token| token.name != name);
        Ok(())
    }
}

struct Workspace {
    _temp: tempfile::TempDir,
    solution: Solution,
}

impl Workspace {
    /// A solution with the given projects and the given files under `localization/`.
    fn new(projects: &[&str], files: &[(&str, &[u8])]) -> Self {
        let toml: String = projects
            .iter()
            .map(|name| format!("[[project]]\nname = \"{name}\"\n"))
            .collect();
        Self::configured(&toml, files)
    }

    /// A solution with this `twaco.toml` and the given files under `localization/`.
    fn configured(toml: &str, files: &[(&str, &[u8])]) -> Self {
        let temp = tempfile::Builder::new()
            .prefix("twaco-localization-")
            .tempdir()
            .unwrap();
        std::fs::write(temp.path().join("twaco.toml"), toml).unwrap();
        for (path, bytes) in files {
            let path = temp.path().join("localization").join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        let solution = Solution::load(&temp.path().join("twaco.toml")).unwrap();
        Workspace {
            _temp: temp,
            solution,
        }
    }

    /// The curated Default and de files of project Acme.App.
    fn curated() -> Self {
        Self::new(
            &["Acme.App"],
            &[
                ("Acme.App_LocalizationTable_Default.xml", FLAT_DEFAULT),
                ("Acme.App_LocalizationTable_DE.xml", FLAT_DE),
            ],
        )
    }

    /// The workspace lock an applied edit writes under.
    fn lock(&self) -> crate::core::lock::WorkspaceLock {
        crate::core::lock::acquire_for(&self.solution, "test").unwrap()
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.solution.root.join("localization").join(relative)
    }

    fn text(&self, relative: &str) -> String {
        String::from_utf8(std::fs::read(self.path(relative)).unwrap()).unwrap()
    }

    /// Every file under the root with its bytes, to prove a plan wrote nothing. twaco's own
    /// state is left out: the workspace lock is held open while a test checks.
    fn snapshot(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut out = BTreeMap::new();
        let mut stack = vec![self.solution.root.clone()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path == self.solution.root.join(".twaco") {
                    continue;
                }
                if path.is_dir() {
                    stack.push(path);
                } else {
                    out.insert(path.clone(), std::fs::read(path).unwrap());
                }
            }
        }
        out
    }
}

fn token(name: &str, value: &str) -> Token {
    Token {
        name: name.to_string(),
        value: value.to_string(),
        usage: "label".to_string(),
        context: "Acme label.".to_string(),
    }
}

fn plain(name: &str, value: &str) -> Token {
    Token {
        context: String::new(),
        ..token(name, value)
    }
}

const EN: [(&str, &str); 6] = [
    ("Save", "Save"),
    ("Open", "Open"),
    ("Delete", "Delete"),
    ("Close", "Close"),
    ("Cancel", "Cancel"),
    ("Help", "Help"),
];
const DE: [(&str, &str); 6] = [
    ("Save", "Speichern"),
    ("Open", "Öffnen"),
    ("Delete", "Löschen"),
    ("Close", "Schließen"),
    ("Cancel", "Abbrechen"),
    ("Help", "Hilfe"),
];

fn tokens(values: &[(&str, &str)]) -> Vec<Token> {
    values
        .iter()
        .map(|(name, value)| token(&format!("Acme.App.{name}"), value))
        .collect()
}

/// The server as the curated files say, plus tokens of another solution.
fn in_step() -> Server {
    let mut default = tokens(&EN);
    default.push(plain("Someone.Else", "theirs"));
    Server::with(&[(DEFAULT_TABLE, default), ("de", tokens(&DE))])
}

fn states(status: &Status) -> Vec<(String, String, State)> {
    status
        .compared
        .iter()
        .filter(|c| c.state != State::Same)
        .map(|c| (c.table.clone(), c.name.clone(), c.state))
        .collect()
}

fn names(change: &FileChange) -> (Vec<&str>, Vec<&str>) {
    (
        change.set.iter().map(String::as_str).collect(),
        change.removed.iter().map(String::as_str).collect(),
    )
}

// ---------- status ----------

#[test]
fn status_compares_the_owned_tokens_and_names_tables_the_server_lacks() {
    let workspace = Workspace::curated();
    let server = in_step();
    let found = super::status(&workspace.solution, &server, None).unwrap();
    assert!(states(&found).is_empty(), "{:?}", states(&found));
    assert_eq!(found.compared.len(), 12);
    assert!(found.problems.is_empty() && found.missing_tables.is_empty());

    let server = in_step();
    {
        let mut tables = server.tables.lock().unwrap();
        let default = &mut tables.get_mut(DEFAULT_TABLE).unwrap().1;
        default.retain(|t| t.name != "Acme.App.Help");
        default.push(token("Acme.App.Server", "s"));
        default
            .iter_mut()
            .find(|t| t.name == "Acme.App.Save")
            .unwrap()
            .value = "Store".to_string();
        tables.remove("de");
    }
    let found = super::status(&workspace.solution, &server, None).unwrap();
    assert_eq!(
        states(&found),
        [
            ("Default".into(), "Acme.App.Help".into(), State::LocalOnly),
            ("Default".into(), "Acme.App.Save".into(), State::Differs),
            (
                "Default".into(),
                "Acme.App.Server".into(),
                State::ServerOnly
            ),
            ("de".into(), "Acme.App.Cancel".into(), State::LocalOnly),
            ("de".into(), "Acme.App.Close".into(), State::LocalOnly),
            ("de".into(), "Acme.App.Delete".into(), State::LocalOnly),
            ("de".into(), "Acme.App.Help".into(), State::LocalOnly),
            ("de".into(), "Acme.App.Open".into(), State::LocalOnly),
            ("de".into(), "Acme.App.Save".into(), State::LocalOnly),
        ]
    );
    assert_eq!(found.missing_tables, ["de"]);

    let only_de = status_for(&workspace, &in_step(), "de");
    assert!(only_de.compared.iter().all(|c| c.table == "de"));
    let error = super::status(&workspace.solution, &in_step(), Some("xx")).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidArguments);
}

fn status_for(workspace: &Workspace, server: &Server, table: &str) -> Status {
    super::status(&workspace.solution, server, Some(table)).unwrap()
}

#[test]
fn status_reports_problems_and_unreadable_files() {
    let de_extra = String::from_utf8(FLAT_DE.to_vec())
        .unwrap()
        .replace("Acme.App.Help", "Acme.App.Extra");
    let workspace = Workspace::new(
        &["Acme.App"],
        &[
            ("Acme.App_LocalizationTable_Default.xml", FLAT_DEFAULT),
            ("Acme.App_LocalizationTable_DE.xml", de_extra.as_bytes()),
            ("broken.xml", b"<Entities><LocalizationTables><LocalizationTable/></LocalizationTables></Entities>"),
        ],
    );
    let found = super::status(&workspace.solution, &in_step(), None).unwrap();
    assert_eq!(
        found.problems,
        [
            Problem::NotInDefault {
                table: "de".to_string(),
                name: "Acme.App.Extra".to_string(),
                file: workspace.path("Acme.App_LocalizationTable_DE.xml"),
            },
            Problem::Untranslated {
                table: "de".to_string(),
                name: "Acme.App.Help".to_string()
            },
        ]
    );
    assert_eq!(found.unreadable.len(), 1);
}

// ---------- pull ----------

#[test]
fn a_pull_plan_writes_nothing() {
    let workspace = Workspace::curated();
    let server = in_step();
    server.tables.lock().unwrap().get_mut("de").unwrap().1[0].value = "Sichern".to_string();
    let before = workspace.snapshot();
    let pulled = pull(&workspace.solution, &server, None, true, None).unwrap();
    assert!(!pulled.applied);
    assert_eq!(pulled.files.len(), 1);
    assert_eq!(workspace.snapshot(), before);
}

#[test]
fn a_pull_updates_a_curated_file_in_place_and_adds_what_the_server_has() {
    let workspace = Workspace::curated();
    let server = in_step();
    {
        let mut tables = server.tables.lock().unwrap();
        let de = &mut tables.get_mut("de").unwrap().1;
        de[0].value = "  Sichern \n".to_string();
        de.push(token("Acme.App.Print", "Drucken"));
    }
    let pulled = pull(
        &workspace.solution,
        &server,
        None,
        false,
        Some(&workspace.lock()),
    )
    .unwrap();
    assert!(pulled.applied);
    assert_eq!(pulled.files.len(), 1);
    assert_eq!(
        names(&pulled.files[0]),
        (vec!["Acme.App.Print", "Acme.App.Save"], vec![])
    );
    let expected = String::from_utf8(
        edit(
            Path::new("de.xml"),
            FLAT_DE,
            "de",
            &[
                Edit::Set(token("Acme.App.Save", "Sichern")),
                Edit::Set(token("Acme.App.Print", "Drucken")),
            ],
        )
        .unwrap(),
    )
    .unwrap();
    let written = workspace.text("Acme.App_LocalizationTable_DE.xml");
    assert_eq!(written, expected);
    assert!(written.contains("<!-- Messages -->") && written.contains("<![CDATA[Sichern]]>"));
    // The Default file did not change by a byte.
    assert_eq!(
        workspace
            .text("Acme.App_LocalizationTable_Default.xml")
            .as_bytes(),
        FLAT_DEFAULT
    );
}

#[test]
fn a_pull_for_projects_leaves_other_project_tokens_byte_for_byte() {
    let a = String::from_utf8(FLAT_DEFAULT.to_vec())
        .unwrap()
        .replace("Acme.App", "Acme.A");
    let b = String::from_utf8(FLAT_DEFAULT.to_vec())
        .unwrap()
        .replace("Acme.App", "Acme.B");
    let workspace = Workspace::new(
        &["Acme.A", "Acme.B"],
        &[("a.xml", a.as_bytes()), ("b.xml", b.as_bytes())],
    );
    let server = Server::with(&[(
        "Default",
        vec![token("Acme.A.Save", "new"), token("Acme.B.Save", "other")],
    )]);
    let before_b = workspace.text("b.xml");
    let projects = vec!["Acme.A".to_string()];
    let pulled = super::ops::pull_projects(
        &workspace.solution,
        &server,
        None,
        false,
        Some(&workspace.lock()),
        Some(&projects),
    )
    .unwrap();
    assert_eq!(pulled.files.len(), 1);
    assert!(workspace.text("a.xml").contains("<![CDATA[new]]>"));
    assert_eq!(workspace.text("b.xml"), before_b);
}

#[test]
fn a_pull_edits_the_selected_table_of_a_multi_table_file() {
    let bundle = two_tables();
    let workspace = Workspace::new(&["Acme.App"], &[("bundle.xml", &bundle)]);
    let server = in_step();
    server.tables.lock().unwrap().get_mut("de").unwrap().1[0].value = "Sichern".to_string();

    let pulled = pull(
        &workspace.solution,
        &server,
        Some("de"),
        false,
        Some(&workspace.lock()),
    )
    .unwrap();

    assert_eq!(pulled.files.len(), 1);
    let changed = std::fs::read(workspace.path("bundle.xml")).unwrap();
    assert_eq!(
        table_export(Path::new("bundle.xml"), &changed, DEFAULT_TABLE).unwrap(),
        table_export(Path::new("bundle.xml"), &bundle, DEFAULT_TABLE).unwrap()
    );
    assert_eq!(
        read_all(Path::new("bundle.xml"), &changed).unwrap()[0].tokens[0].value,
        "Sichern"
    );
}

#[test]
fn a_pull_creates_a_file_for_a_server_table_the_solution_has_none_of() {
    let workspace = Workspace::curated();
    let server = in_step();
    let header = Header {
        description: Some("fr localization table".to_string()),
        language_common: Some("French".to_string()),
        language_native: Some("Français".to_string()),
    };
    server.tables.lock().unwrap().insert(
        "fr".to_string(),
        (
            header.clone(),
            vec![
                token("Acme.App.Save", "Enregistrer"),
                plain("Someone.Else", "x"),
            ],
        ),
    );
    server.tables.lock().unwrap().insert(
        "it".to_string(),
        (Header::default(), vec![plain("Someone.Else", "y")]),
    );
    let pulled = pull(
        &workspace.solution,
        &server,
        None,
        false,
        Some(&workspace.lock()),
    )
    .unwrap();
    assert_eq!(pulled.files.len(), 1, "it holds no token of this solution");
    let created = &pulled.files[0];
    assert!(created.created);
    assert_eq!(
        created.path,
        workspace.path("Acme.App/LocalizationTable_fr.xml")
    );
    assert_eq!(
        workspace
            .text("Acme.App/LocalizationTable_fr.xml")
            .as_bytes(),
        render("fr", &header, &[token("Acme.App.Save", "Enregistrer")]).unwrap()
    );
}

#[test]
fn a_pull_with_prune_removes_what_the_server_lacks() {
    let workspace = Workspace::curated();
    let server = in_step();
    server
        .tables
        .lock()
        .unwrap()
        .get_mut(DEFAULT_TABLE)
        .unwrap()
        .1
        .retain(|t| t.name != "Acme.App.Open");
    let kept = pull(&workspace.solution, &server, None, false, None).unwrap();
    assert!(kept.files.is_empty(), "without --prune a local token stays");
    let pulled = pull(
        &workspace.solution,
        &server,
        None,
        true,
        Some(&workspace.lock()),
    )
    .unwrap();
    assert_eq!(names(&pulled.files[0]), (vec![], vec!["Acme.App.Open"]));
    assert_eq!(
        workspace
            .text("Acme.App_LocalizationTable_Default.xml")
            .as_bytes(),
        edit(
            Path::new("d.xml"),
            FLAT_DEFAULT,
            DEFAULT_TABLE,
            &[Edit::Remove("Acme.App.Open".to_string())]
        )
        .unwrap()
    );
}

#[test]
fn a_pull_refuses_duplicates_before_writing_anything() {
    let workspace = Workspace::new(
        &["Acme.App"],
        &[
            ("Acme.App_LocalizationTable_DE.xml", FLAT_DE),
            ("copy/de.xml", FLAT_DE),
        ],
    );
    let server = in_step();
    server.tables.lock().unwrap().get_mut("de").unwrap().1[0].value = "Sichern".to_string();
    let lock = workspace.lock();
    let before = workspace.snapshot();
    let error = pull(&workspace.solution, &server, None, false, Some(&lock)).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidData);
    assert!(
        error
            .to_string()
            .contains("6 problem(s) to resolve before pulling"),
        "{error}"
    );
    assert!(
        error
            .to_string()
            .contains("de/Acme.App.Cancel is in 2 rows"),
        "{error}"
    );
    assert_eq!(workspace.snapshot(), before);
}

// ---------- push ----------

#[test]
fn a_push_plan_sends_nothing() {
    let workspace = Workspace::curated();
    let server = Server::with(&[(DEFAULT_TABLE, tokens(&EN[..3]))]);
    let pushed = push(
        &workspace.solution,
        &server,
        None,
        true,
        false,
        &progress::NONE,
    )
    .unwrap();
    assert!(!pushed.applied);
    assert_eq!(
        pushed
            .tables
            .iter()
            .map(|t| (t.table.as_str(), t.create, t.set.len()))
            .collect::<Vec<_>>(),
        [("Default", false, 3), ("de", true, 6)]
    );
    assert!(server.log().is_empty());
    assert_eq!(server.tokens_of(DEFAULT_TABLE).len(), 3);
}

#[test]
fn a_push_imports_default_first_creates_a_missing_table_and_reads_back() {
    let workspace = Workspace::curated();
    let server = Server::with(&[(DEFAULT_TABLE, vec![token("Acme.App.Save", "Old")])]);
    let pushed = push(
        &workspace.solution,
        &server,
        None,
        false,
        true,
        &progress::NONE,
    )
    .unwrap();
    assert!(pushed.applied);
    assert_eq!(server.log(), ["import Default", "import de"]);
    let mut want = tokens(&EN);
    want.sort();
    assert_eq!(server.tokens_of(DEFAULT_TABLE), want);
    assert_eq!(server.tokens_of("de").len(), 6);
    // Nothing left to do afterwards.
    let again = push(
        &workspace.solution,
        &server,
        None,
        false,
        false,
        &progress::NONE,
    )
    .unwrap();
    assert!(again.tables.is_empty());
}

#[test]
fn a_push_that_fails_after_an_import_says_what_reached_the_server() {
    let workspace = Workspace::curated();
    let mut server = Server::with(&[(DEFAULT_TABLE, vec![token("Acme.App.Save", "Old")])]);
    server.fails = Some("de".to_string());
    let error = push(
        &workspace.solution,
        &server,
        None,
        false,
        true,
        &progress::NONE,
    )
    .unwrap_err();
    assert_eq!(server.log(), ["import Default", "import de"]);
    let message = error.to_string();
    assert!(message.contains("already imported Default"), "{message}");
    assert!(message.contains("push again to finish"), "{message}");
}

#[test]
fn a_push_from_a_file_of_several_tables_imports_each_table_alone() {
    let bundle = two_tables();
    let workspace = Workspace::new(&["Acme.App"], &[("bundle.xml", &bundle)]);
    let server = Server::with(&[(DEFAULT_TABLE, vec![token("Acme.App.Save", "Old")])]);
    // The fake server reads each import as a file of one table, and fails on any other.
    let pushed = push(
        &workspace.solution,
        &server,
        None,
        false,
        true,
        &progress::NONE,
    )
    .unwrap();
    assert!(pushed.applied);
    assert_eq!(server.log(), ["import Default", "import de"]);
    assert_eq!(server.tokens_of("de").len(), 6);
    // Setting the second table leaves every byte of the first one alone.
    let lock = workspace.lock();
    set(
        &workspace.solution,
        "Acme.App.Save",
        "Store",
        None,
        None,
        None,
        None,
        Some(&lock),
    )
    .unwrap();
    let changed = std::fs::read(workspace.path("bundle.xml")).unwrap();
    assert_eq!(
        table_export(Path::new("bundle.xml"), &changed, "de").unwrap(),
        table_export(Path::new("bundle.xml"), &bundle, "de").unwrap()
    );
    assert_eq!(
        read_all(Path::new("bundle.xml"), &changed).unwrap()[1].tokens[0].value,
        "Store"
    );
}

#[test]
fn a_token_the_server_did_not_keep_is_not_verified() {
    let workspace = Workspace::curated();
    let server = Server {
        drops: Some("Acme.App.Help".to_string()),
        ..Server::with(&[(DEFAULT_TABLE, vec![])])
    };
    let error = push(
        &workspace.solution,
        &server,
        Some(DEFAULT_TABLE),
        false,
        true,
        &progress::NONE,
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::NotVerified);
    assert!(
        error.to_string().contains("Default/Acme.App.Help"),
        "{error}"
    );
}

#[test]
fn a_prune_deletes_language_tokens_before_default_and_imports_nothing_unchanged() {
    let workspace = Workspace::curated();
    let server = in_step();
    {
        let mut tables = server.tables.lock().unwrap();
        tables
            .get_mut(DEFAULT_TABLE)
            .unwrap()
            .1
            .push(token("Acme.App.Retired", "r"));
        tables
            .get_mut("de")
            .unwrap()
            .1
            .push(token("Acme.App.Retired", "r"));
    }
    let kept = push(
        &workspace.solution,
        &server,
        None,
        false,
        true,
        &progress::NONE,
    )
    .unwrap();
    assert!(kept.tables.is_empty(), "without --prune nothing is deleted");
    let pushed = push(
        &workspace.solution,
        &server,
        None,
        true,
        true,
        &progress::NONE,
    )
    .unwrap();
    assert_eq!(pushed.tables.len(), 2);
    assert_eq!(
        server.log(),
        [
            "delete de/Acme.App.Retired",
            "delete Default/Acme.App.Retired"
        ]
    );
    assert!(server
        .tokens_of(DEFAULT_TABLE)
        .iter()
        .any(|t| t.name == "Someone.Else"));
}

#[test]
fn a_push_refuses_a_language_token_default_lacks() {
    let de_extra = String::from_utf8(FLAT_DE.to_vec())
        .unwrap()
        .replace("Acme.App.Help", "Acme.App.Extra");
    let workspace = Workspace::new(
        &["Acme.App"],
        &[
            ("Acme.App_LocalizationTable_Default.xml", FLAT_DEFAULT),
            ("Acme.App_LocalizationTable_DE.xml", de_extra.as_bytes()),
        ],
    );
    let server = in_step();
    let error = push(
        &workspace.solution,
        &server,
        None,
        false,
        true,
        &progress::NONE,
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidData);
    assert!(error.to_string().contains("de/Acme.App.Extra"), "{error}");
    assert!(server.log().is_empty());
}

// ---------- new ----------

#[test]
fn new_seeds_from_default_and_refuses_a_table_the_project_has() {
    let workspace = Workspace::curated();
    let header = Header {
        description: None,
        language_common: Some("French".to_string()),
        language_native: Some("Français".to_string()),
    };
    let before = workspace.snapshot();
    let planned = new(&workspace.solution, "fr", None, header.clone(), None).unwrap();
    assert_eq!(workspace.snapshot(), before);
    let path = workspace.path("Acme.App/LocalizationTable_fr.xml");
    assert_eq!(planned.files[0].path, path);
    new(
        &workspace.solution,
        "fr",
        None,
        header.clone(),
        Some(&workspace.lock()),
    )
    .unwrap();
    assert_eq!(
        std::fs::read(&path).unwrap(),
        render("fr", &header, &tokens(&EN)).unwrap()
    );

    for table in ["fr", "de", DEFAULT_TABLE] {
        let error = new(
            &workspace.solution,
            table,
            None,
            Header::default(),
            Some(&workspace.lock()),
        )
        .unwrap_err();
        assert_eq!(error.code(), ErrorCode::AlreadyExists, "{table}");
    }
}

#[test]
fn new_needs_a_project_when_there_are_several() {
    let workspace = Workspace::new(&["Acme.App", "Acme.Other"], &[]);
    let error = new(&workspace.solution, "fr", None, Header::default(), None).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidArguments);
    assert!(error.to_string().contains("Acme.Other"), "{error}");
    let planned = new(
        &workspace.solution,
        "fr",
        Some("Acme.Other"),
        Header::default(),
        None,
    )
    .unwrap();
    assert_eq!(
        planned.files[0].path,
        workspace.path("Acme.Other/LocalizationTable_fr.xml")
    );
}

// ---------- set ----------

#[test]
fn set_updates_in_place_keeping_usage_and_context_unless_given() {
    let workspace = Workspace::curated();
    let before = workspace.snapshot();
    set(
        &workspace.solution,
        "Acme.App.Save",
        "Sichern",
        Some("de"),
        None,
        None,
        None,
        None,
    )
    .unwrap();
    assert_eq!(workspace.snapshot(), before);
    let edited = set(
        &workspace.solution,
        "Acme.App.Save",
        "Sichern",
        Some("de"),
        None,
        None,
        None,
        Some(&workspace.lock()),
    )
    .unwrap();
    assert!(!edited.files[0].created);
    assert_eq!(
        workspace.text("Acme.App_LocalizationTable_DE.xml"),
        String::from_utf8(FLAT_DE.to_vec())
            .unwrap()
            .replace("<![CDATA[Speichern]]>", "<![CDATA[Sichern]]>")
    );
    set(
        &workspace.solution,
        "Acme.App.Save",
        "Sichern",
        Some("de"),
        Some("tooltip"),
        Some("Button"),
        None,
        Some(&workspace.lock()),
    )
    .unwrap();
    let de = single(
        Path::new("de.xml"),
        workspace
            .text("Acme.App_LocalizationTable_DE.xml")
            .as_bytes(),
    );
    assert_eq!(de.tokens[0].usage, "tooltip");
    assert_eq!(de.tokens[0].context, "Button");
}

#[test]
fn set_adds_a_new_token_with_label_usage() {
    let workspace = Workspace::curated();
    set(
        &workspace.solution,
        "Acme.App.Print",
        "Print",
        None,
        None,
        None,
        None,
        Some(&workspace.lock()),
    )
    .unwrap();
    let default = single(
        Path::new("d.xml"),
        workspace
            .text("Acme.App_LocalizationTable_Default.xml")
            .as_bytes(),
    );
    assert_eq!(
        default.tokens.last().unwrap(),
        &plain("Acme.App.Print", "Print")
    );
}

#[test]
fn set_refuses_what_the_server_would_refuse_or_trim() {
    let workspace = Workspace::curated();
    let error = set(
        &workspace.solution,
        "Acme.App.New",
        "Neu",
        Some("de"),
        None,
        None,
        None,
        Some(&workspace.lock()),
    )
    .unwrap_err();
    assert!(error.to_string().contains("not in Default"), "{error}");
    let error = set(
        &workspace.solution,
        "Acme.App.Save",
        " x",
        None,
        None,
        None,
        None,
        Some(&workspace.lock()),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidArguments);
    let error = set(
        &workspace.solution,
        "Other.Thing",
        "x",
        None,
        None,
        None,
        None,
        Some(&workspace.lock()),
    )
    .unwrap_err();
    assert!(
        error.to_string().contains("matches no project prefix"),
        "{error}"
    );
    // A language with no file yet gets one, as Default does: an import merges its tokens into
    // the server's table and keeps that table's language names (observed live).
    let created = set(
        &workspace.solution,
        "Acme.App.Save",
        "x",
        Some("fr"),
        None,
        None,
        None,
        Some(&workspace.lock()),
    )
    .unwrap();
    assert!(created.files[0].created);
    assert!(created.files[0]
        .path
        .ends_with("Acme.App/LocalizationTable_fr.xml"));
}

#[test]
fn set_with_a_project_places_a_foreign_name_and_keeps_an_existing_one_where_it_is() {
    let workspace = Workspace::curated();
    set(
        &workspace.solution,
        "Legacy.Title",
        "Title",
        None,
        None,
        None,
        Some("Acme.App"),
        Some(&workspace.lock()),
    )
    .unwrap();
    let default = workspace.text("Acme.App_LocalizationTable_Default.xml");
    assert!(default.contains("Legacy.Title"));
    // Already in a file: no prefix or project is needed to change it.
    set(
        &workspace.solution,
        "Legacy.Title",
        "Heading",
        None,
        None,
        None,
        None,
        Some(&workspace.lock()),
    )
    .unwrap();
    assert!(workspace
        .text("Acme.App_LocalizationTable_Default.xml")
        .contains("<![CDATA[Heading]]>"));
}

#[test]
fn set_creates_the_default_file_when_the_project_has_none() {
    let workspace = Workspace::new(&["Acme.App"], &[]);
    let edited = set(
        &workspace.solution,
        "Acme.App.Title",
        "Title",
        None,
        None,
        None,
        None,
        Some(&workspace.lock()),
    )
    .unwrap();
    assert!(edited.files[0].created);
    assert_eq!(
        std::fs::read(workspace.path("Acme.App/LocalizationTable.xml")).unwrap(),
        render(
            DEFAULT_TABLE,
            &Header::default(),
            &[plain("Acme.App.Title", "Title")]
        )
        .unwrap()
    );
}

// ---------- remove ----------

#[test]
fn remove_takes_a_token_from_every_table_or_from_one() {
    let workspace = Workspace::curated();
    let before = workspace.snapshot();
    let planned = remove(&workspace.solution, "Acme.App.Open", None, None).unwrap();
    assert_eq!(planned.files.len(), 2);
    assert_eq!(workspace.snapshot(), before);

    let only = remove(
        &workspace.solution,
        "Acme.App.Open",
        Some("de"),
        Some(&workspace.lock()),
    )
    .unwrap();
    assert_eq!(only.files.len(), 1);
    assert_eq!(
        workspace
            .text("Acme.App_LocalizationTable_Default.xml")
            .as_bytes(),
        FLAT_DEFAULT
    );
    assert_eq!(
        workspace
            .text("Acme.App_LocalizationTable_DE.xml")
            .as_bytes(),
        edit(
            Path::new("de.xml"),
            FLAT_DE,
            "de",
            &[Edit::Remove("Acme.App.Open".to_string())]
        )
        .unwrap()
    );

    let every = remove(
        &workspace.solution,
        "Acme.App.Save",
        Some(DEFAULT_TABLE),
        Some(&workspace.lock()),
    )
    .unwrap();
    assert_eq!(every.files.len(), 2, "Default takes the languages with it");

    let error = remove(
        &workspace.solution,
        "Acme.App.Nothing",
        None,
        Some(&workspace.lock()),
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnknownEntity);
}

#[test]
fn remove_edits_each_matching_table_of_a_multi_table_file() {
    let bundle = two_tables();
    let workspace = Workspace::new(&["Acme.App"], &[("bundle.xml", &bundle)]);
    let removed = remove(
        &workspace.solution,
        "Acme.App.Open",
        None,
        Some(&workspace.lock()),
    )
    .unwrap();
    assert_eq!(removed.files.len(), 1);
    assert!(read_all(
        Path::new("bundle.xml"),
        &std::fs::read(workspace.path("bundle.xml")).unwrap()
    )
    .unwrap()
    .iter()
    .all(|table| table
        .tokens
        .iter()
        .all(|token| token.name != "Acme.App.Open")));

    let workspace = Workspace::new(&["Acme.App"], &[("bundle.xml", &bundle)]);
    remove(
        &workspace.solution,
        "Acme.App.Open",
        Some("de"),
        Some(&workspace.lock()),
    )
    .unwrap();
    let changed = std::fs::read(workspace.path("bundle.xml")).unwrap();
    let tables = read_all(Path::new("bundle.xml"), &changed).unwrap();
    assert!(tables[0]
        .tokens
        .iter()
        .all(|token| token.name != "Acme.App.Open"));
    assert_eq!(
        table_export(Path::new("bundle.xml"), &changed, DEFAULT_TABLE).unwrap(),
        table_export(Path::new("bundle.xml"), &bundle, DEFAULT_TABLE).unwrap()
    );
}

// ---------- review fixes ----------

fn with_toml(toml: &str, files: &[(&str, &[u8])]) -> Workspace {
    Workspace::configured(toml, files)
}

#[test]
fn a_language_push_needs_its_tokens_in_the_servers_default() {
    let workspace = Workspace::curated();
    let server = in_step();
    {
        let mut tables = server.tables.lock().unwrap();
        tables
            .get_mut(DEFAULT_TABLE)
            .unwrap()
            .1
            .retain(|t| t.name != "Acme.App.Help");
        tables
            .get_mut("de")
            .unwrap()
            .1
            .retain(|t| t.name != "Acme.App.Help");
    }
    let error = push(
        &workspace.solution,
        &server,
        Some("de"),
        false,
        true,
        &progress::NONE,
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidData);
    assert!(error.to_string().contains("de/Acme.App.Help"), "{error}");
    assert!(server.log().is_empty());
    // Without --table, Default goes first and carries it.
    push(
        &workspace.solution,
        &server,
        None,
        false,
        true,
        &progress::NONE,
    )
    .unwrap();
    assert_eq!(server.log(), ["import Default", "import de"]);
}

#[test]
fn a_token_pruned_from_default_goes_from_every_language_table_on_the_server() {
    let workspace = Workspace::curated();
    let server = in_step();
    {
        let mut tables = server.tables.lock().unwrap();
        tables
            .get_mut(DEFAULT_TABLE)
            .unwrap()
            .1
            .push(token("Acme.App.Retired", "r"));
        tables.insert(
            "fr".to_string(),
            (
                Header::default(),
                vec![token("Acme.App.Retired", "r"), plain("Someone.Else", "x")],
            ),
        );
    }
    let pushed = push(
        &workspace.solution,
        &server,
        Some(DEFAULT_TABLE),
        true,
        true,
        &progress::NONE,
    )
    .unwrap();
    assert_eq!(
        pushed
            .tables
            .iter()
            .map(|t| t.table.as_str())
            .collect::<Vec<_>>(),
        ["Default", "fr"]
    );
    assert_eq!(
        server.log(),
        [
            "delete fr/Acme.App.Retired",
            "delete Default/Acme.App.Retired"
        ]
    );
    assert_eq!(server.tokens_of("fr"), [plain("Someone.Else", "x")]);
}

#[test]
fn a_push_refuses_while_a_table_file_is_unreadable() {
    let workspace = Workspace::new(
        &["Acme.App"],
        &[
            ("Acme.App_LocalizationTable_Default.xml", FLAT_DEFAULT),
            ("bad.xml", b"<Entities><LocalizationTables><LocalizationTable/></LocalizationTables></Entities>"),
        ],
    );
    let server = Server::with(&[(DEFAULT_TABLE, vec![])]);
    let error = push(
        &workspace.solution,
        &server,
        None,
        false,
        true,
        &progress::NONE,
    )
    .unwrap_err();
    assert!(error.to_string().contains("bad.xml"), "{error}");
    assert!(server.log().is_empty());
}

#[test]
fn status_shows_the_solutions_tokens_in_a_table_it_has_no_file_for() {
    let workspace = Workspace::curated();
    let server = in_step();
    server.tables.lock().unwrap().insert(
        "fr".to_string(),
        (
            Header::default(),
            vec![
                token("Acme.App.Save", "Enregistrer"),
                plain("Someone.Else", "x"),
            ],
        ),
    );
    let found = super::status(&workspace.solution, &server, None).unwrap();
    assert_eq!(
        states(&found),
        [("fr".into(), "Acme.App.Save".into(), State::ServerOnly)]
    );
    let empty = Workspace::new(&["Acme.App"], &[]);
    let found = super::status(&empty.solution, &in_step(), None).unwrap();
    assert_eq!(
        found.compared.len(),
        12,
        "every token of the solution on the server"
    );
}

#[test]
fn a_file_of_a_project_with_a_longer_prefix_is_not_taken_for_anothers() {
    let workspace = with_toml(
        "[[project]]\nname = \"Acme.App\"\n[project.localization]\nprefixes = [\"Acme.\"]\n\n[[project]]\nname = \"Acme.B\"\n",
        &[("Acme.B/LocalizationTable_de.xml", &render("de", &Header::default(), &[token("Acme.B.X", "x")]).unwrap())],
    );
    let server = Server::with(&[
        (DEFAULT_TABLE, vec![]),
        ("de", vec![token("Acme.B.X", "x"), token("Acme.C.X", "c")]),
    ]);
    let pulled = pull(&workspace.solution, &server, None, false, None).unwrap();
    assert_eq!(pulled.files.len(), 1);
    assert_eq!(
        pulled.files[0].path,
        workspace.path("Acme.App/LocalizationTable_de.xml")
    );
    assert_eq!(names(&pulled.files[0]).0, ["Acme.C.X"]);
}

#[test]
fn two_projects_claiming_one_prefix_are_refused() {
    let workspace = with_toml(
        "[[project]]\nname = \"A\"\n[project.localization]\nprefixes = [\"Acme.\"]\n\n[[project]]\nname = \"B\"\n[project.localization]\nprefixes = [\"Acme.\"]\n",
        &[],
    );
    let error = set(
        &workspace.solution,
        "Acme.X",
        "x",
        None,
        None,
        None,
        None,
        None,
    )
    .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidArguments);
    assert!(error.to_string().contains("both claim"), "{error}");
}

#[test]
fn a_failed_write_changes_no_file() {
    let workspace = Workspace::new(&["Acme.App", "Acme.Other"], &[]);
    // A file where Acme.Other's folder would go: its table file cannot be created.
    std::fs::create_dir_all(workspace.path("")).unwrap();
    std::fs::write(workspace.path("Acme.Other"), b"in the way").unwrap();
    let server = Server::with(&[(
        DEFAULT_TABLE,
        vec![token("Acme.App.A", "a"), token("Acme.Other.B", "b")],
    )]);
    let lock = workspace.lock();
    let error = pull(&workspace.solution, &server, None, false, Some(&lock)).unwrap_err();
    assert!(matches!(error, LocalizationError::Write(_)), "{error:?}");
    assert!(
        error
            .to_string()
            .contains("no localization file was changed"),
        "{error}"
    );
    // Acme.App's file comes first and could be written; it was undone with the rest.
    assert!(!workspace.path("Acme.App/LocalizationTable.xml").exists());
    assert!(!workspace.path("Acme.App").exists());
    assert_eq!(
        std::fs::read(workspace.path("Acme.Other")).unwrap(),
        b"in the way"
    );
}

#[test]
fn a_localization_root_outside_the_solution_is_refused_even_when_nothing_changes() {
    let outside = tempfile::Builder::new()
        .prefix("twaco-localization-outside-")
        .tempdir()
        .unwrap();
    let workspace = with_toml(
        &format!(
            "[localization]\nroot = '{}'\n\n[[project]]\nname = \"Acme.App\"\n",
            outside.path().display()
        ),
        &[],
    );
    std::fs::write(
        outside
            .path()
            .join("Acme.App_LocalizationTable_Default.xml"),
        FLAT_DEFAULT,
    )
    .unwrap();
    let lock = workspace.lock();
    let planned = set(
        &workspace.solution,
        "Acme.App.Cancel",
        "Cancel",
        None,
        None,
        None,
        None,
        None,
    );
    assert!(planned.is_ok(), "a plan reads it: {planned:?}");
    let before = std::fs::read(
        outside
            .path()
            .join("Acme.App_LocalizationTable_Default.xml"),
    )
    .unwrap();
    let error = set(
        &workspace.solution,
        "Acme.App.Cancel",
        "Cancel",
        None,
        None,
        None,
        None,
        Some(&lock),
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("must be a folder inside the solution"),
        "{error}"
    );
    assert_eq!(
        std::fs::read(
            outside
                .path()
                .join("Acme.App_LocalizationTable_Default.xml")
        )
        .unwrap(),
        before
    );
}

/// A file edited after the plan read it is refused, and nothing else is written either.
#[test]
fn a_file_changed_after_planning_is_refused_and_no_file_changes() {
    let workspace = Workspace::curated();
    let mut plans = Vec::new();
    for relative in [
        "Acme.App_LocalizationTable_Default.xml",
        "Acme.App_LocalizationTable_DE.xml",
    ] {
        let before = std::fs::read(workspace.path(relative)).unwrap();
        let mut bytes = before.clone();
        bytes.extend_from_slice(
            b"<!-- planned -->
",
        );
        plans.push(PlannedFile {
            change: FileChange {
                path: workspace.path(relative),
                created: false,
                set: Vec::new(),
                removed: Vec::new(),
            },
            before: Some(before),
            bytes,
        });
    }
    std::fs::write(
        workspace.path("Acme.App_LocalizationTable_DE.xml"),
        b"someone's edit",
    )
    .unwrap();
    let lock = workspace.lock();
    let before = workspace.snapshot();
    let error = write_plans(&workspace.solution, &plans, &lock).unwrap_err();
    assert!(matches!(error, LocalizationError::Write(_)), "{error:?}");
    assert_eq!(workspace.snapshot(), before);
}

#[test]
fn an_unreadable_reason_holds_no_path() {
    let workspace = Workspace::new(
        &["Acme.App"],
        &[(
            "bad.xml",
            b"<Entities><LocalizationTables><LocalizationTable/></LocalizationTables></Entities>",
        )],
    );
    let found = discover(&root(&workspace.solution)).unwrap();
    assert_eq!(found.unreadable.len(), 1);
    assert!(
        !found.unreadable[0].1.contains("bad.xml"),
        "{}",
        found.unreadable[0].1
    );
}
