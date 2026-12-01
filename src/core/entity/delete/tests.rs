use super::*;
use crate::core::backup;
use crate::core::config::Solution;
use crate::core::entity::key::EntityKey;
use crate::core::server::ServerError;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

struct Fake {
    held: RefCell<BTreeSet<(String, String)>>,
    dependencies: BTreeMap<(String, String), Vec<Dependent>>,
    repository_things: BTreeSet<String>,
    calls: RefCell<Vec<String>>,
    keep_after_delete: BTreeSet<(String, String)>,
    backup_fails: bool,
    disabled: BTreeSet<String>,
    /// A Project's `dependsOn` projects, as `A:1.0.0,B:1.0.0`.
    depends_on: BTreeMap<String, String>,
    /// Exporter XML by entity name.
    exports: BTreeMap<String, String>,
    gateways: BTreeSet<String>,
    industrial: Vec<(String, String)>,
    template_xml: BTreeMap<String, String>,
    /// How many DeleteProject calls the server refuses with "contains 1 other entities".
    refuse_projects: RefCell<u32>,
    /// Refuse DeleteProject while another held Project's dependsOn names it.
    enforce_project_dependents: bool,
    /// Projects whose dependsOn was imported empty.
    cleared: RefCell<BTreeSet<String>>,
}

impl Fake {
    fn new(held: &[(&str, &str)]) -> Self {
        Self {
            held: RefCell::new(
                held.iter()
                    .map(|(c, n)| ((*c).to_string(), (*n).to_string()))
                    .collect(),
            ),
            dependencies: BTreeMap::new(),
            repository_things: BTreeSet::new(),
            calls: RefCell::new(Vec::new()),
            keep_after_delete: BTreeSet::new(),
            backup_fails: false,
            disabled: BTreeSet::new(),
            depends_on: BTreeMap::new(),
            exports: BTreeMap::new(),
            gateways: BTreeSet::new(),
            industrial: Vec::new(),
            template_xml: BTreeMap::new(),
            refuse_projects: RefCell::new(0),
            enforce_project_dependents: false,
            cleared: RefCell::new(BTreeSet::new()),
        }
    }
}

impl Remote for Fake {
    fn industrial_references(&self) -> Result<Vec<(String, String)>, ServerError> {
        self.calls
            .borrow_mut()
            .push("QueryImplementingThingsWithData".into());
        Ok(self.industrial.clone())
    }

    fn exists(&self, key: &EntityKey) -> Result<bool, ServerError> {
        self.calls.borrow_mut().push(format!("GET {key}"));
        Ok(self
            .held
            .borrow()
            .contains(&(key.collection().to_string(), key.name().to_string())))
    }
    fn incoming(&self, key: &EntityKey) -> Result<Vec<Dependent>, ServerError> {
        self.calls.borrow_mut().push(format!("DEPS {key}"));
        if self.disabled.contains(key.name()) {
            return Err(ServerError::Http {
                method: crate::core::server::Method::Post,
                status: 503,
                url: format!("{key}/Services/GetIncomingDependencies"),
                body: format!("Thing [{}] is not enabled", key.name()),
            });
        }
        Ok(self
            .dependencies
            .get(&(key.collection().to_string(), key.name().to_string()))
            .cloned()
            .unwrap_or_default())
    }
    fn backup(
        &self,
        _: &Solution,
        entities: &[EntityKey],
        stamp: &str,
    ) -> Result<Option<String>, backup::BackupError> {
        let names: Vec<&str> = entities.iter().map(EntityKey::name).collect();
        self.calls
            .borrow_mut()
            .push(format!("BACKUP {stamp} {}", names.join(",")));
        if self.backup_fails {
            return Err(backup::BackupError::Unreadable {
                entity: "Things/X".to_string(),
            });
        }
        Ok(Some(format!(".twaco/backups/{stamp}")))
    }
    fn fetch(&self, key: &EntityKey) -> Result<Vec<u8>, ServerError> {
        self.calls.borrow_mut().push(format!("FETCH {key}"));
        if let Some(xml) = self.template_xml.get(key.name()) {
            return Ok(xml.as_bytes().to_vec());
        }
        if key.collection() == "Projects" {
            let projects = if self.cleared.borrow().contains(key.name()) {
                String::new()
            } else {
                self.depends_on.get(key.name()).cloned().unwrap_or_default()
            };
            return Ok(format!("<Entities><Projects><Project name=\"{}\" dependsOn=\"{{&quot;projects&quot;:&quot;{projects}&quot;}}\"/></Projects></Entities>", key.name()).into_bytes());
        }
        let template = if self.gateways.contains(key.name()) {
            "IndustrialGateway"
        } else if self.repository_things.contains(key.name()) {
            "FileRepository"
        } else {
            "GenericThing"
        };
        Ok(format!("<Entities><Things><Thing name=\"{}\" thingTemplate=\"{template}\"/></Things></Entities>", key.name()).into_bytes())
    }
    fn export(&self, key: &EntityKey) -> Result<Option<Vec<u8>>, ServerError> {
        self.calls.borrow_mut().push(format!("EXPORT {key}"));
        Ok(self
            .exports
            .get(key.name())
            .map(|xml| xml.clone().into_bytes()))
    }
    fn import(&self, file_name: &str, xml: &[u8]) -> Result<(), ServerError> {
        self.calls.borrow_mut().push(format!(
            "IMPORT {file_name} {}",
            String::from_utf8_lossy(xml)
        ));
        if String::from_utf8_lossy(xml).contains(r#"{"extensions":"","projects":""}"#) {
            self.cleared
                .borrow_mut()
                .insert(file_name.trim_end_matches(".xml").to_string());
        }
        Ok(())
    }
    fn delete_service(&self, service: &str, name: &str) -> Result<(), ServerError> {
        self.calls
            .borrow_mut()
            .push(format!("SERVICE {service} {name}"));
        if service == "DeleteProject" {
            let refuse = |body: String| ServerError::Http {
                method: crate::core::server::Method::Post,
                status: 406,
                url: format!("Resources/EntityServices/Services/{service}"),
                body,
            };
            let mut refusals = self.refuse_projects.borrow_mut();
            if *refusals > 0 {
                *refusals -= 1;
                return Err(refuse(format!(
                    "The project [{name}] contains 1 other entities"
                )));
            }
            if self.enforce_project_dependents {
                let cleared = self.cleared.borrow();
                let needs = |other: &str| {
                    !cleared.contains(other)
                        && self.depends_on.get(other).is_some_and(|names| {
                            names.split(',').any(|n| n.split(':').next() == Some(name))
                        })
                };
                if self.held.borrow().iter().any(|(collection, other)| {
                    collection == "Projects" && other != name && needs(other)
                }) {
                    return Err(refuse(format!(
                        "The project [{name}] has other projects depending on it - Cannot Delete"
                    )));
                }
            }
        }
        let key = self
            .held
            .borrow()
            .iter()
            .find(|(_, held_name)| held_name == name)
            .cloned();
        if let Some(key) = key {
            if !self.keep_after_delete.contains(&key) {
                self.held.borrow_mut().remove(&key);
            }
        }
        Ok(())
    }
    fn delete_rest(&self, key: &EntityKey) -> Result<(), ServerError> {
        self.calls.borrow_mut().push(format!("DELETE {key}"));
        let held_key = (key.collection().to_string(), key.name().to_string());
        if !self.keep_after_delete.contains(&held_key) {
            self.held.borrow_mut().remove(&held_key);
        }
        Ok(())
    }
}

fn solution() -> (tempfile::TempDir, PathBuf, Solution) {
    let root_guard = tempfile::Builder::new()
        .prefix("twaco-delete-")
        .tempdir()
        .unwrap();
    let root = root_guard.path().to_path_buf();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("twaco.toml"),
        "[[project]]\nname = \"P\"\nroot = \".\"\n",
    )
    .unwrap();
    let solution = Solution::load(&root.join("twaco.toml")).unwrap();
    (root_guard, root, solution)
}

fn execute(fake: &Fake, solution: &Solution, names: &[&str], apply: bool, force: bool) -> Report {
    execute_ack(
        fake,
        solution,
        names,
        apply,
        ack(false, false, false).with_force(force).0,
    )
}

fn execute_ack(
    fake: &Fake,
    solution: &Solution,
    names: &[&str],
    apply: bool,
    acknowledged: Acknowledged,
) -> Report {
    let names = names
        .iter()
        .map(|name| (*name).to_string())
        .collect::<Vec<_>>();
    let prepared = prepare(solution, &names, false).unwrap();
    run(fake, solution, prepared, apply, acknowledged, "2026-10-02").unwrap()
}

#[test]
fn a_plan_sends_only_reads_and_reports_absent_entities() {
    let (_dir, _, solution) = solution();
    let fake = Fake::new(&[("Things", "T")]);
    let report = execute(
        &fake,
        &solution,
        &["Things/T", "Mashups/Missing"],
        false,
        false,
    );
    assert_eq!(
        report
            .entities
            .iter()
            .map(|e| &e.status)
            .collect::<Vec<_>>(),
        [&Status::Absent, &Status::Ready]
    );
    assert!(!fake
        .calls
        .borrow()
        .iter()
        .any(|call| call.starts_with("DELETE") || call.starts_with("SERVICE")));
}

#[test]
fn reverse_collection_order_deletes_dependents_first_and_uses_both_methods() {
    let (_dir, _, solution) = solution();
    let fake = Fake::new(&[("DataShapes", "D"), ("ThingShapes", "S"), ("Things", "T")]);
    let report = execute(
        &fake,
        &solution,
        &["DataShapes/D", "Things/T", "ThingShapes/S"],
        true,
        false,
    );
    assert!(report.entities.iter().all(|e| e.status == Status::Deleted));
    let deletes: Vec<String> = fake
        .calls
        .borrow()
        .iter()
        .filter(|call| call.starts_with("DELETE") || call.starts_with("SERVICE"))
        .cloned()
        .collect();
    assert_eq!(
        deletes,
        [
            "SERVICE DeleteThing T",
            "SERVICE DeleteThingShape S",
            "DELETE DataShapes/D"
        ]
    );
}

#[test]
fn a_project_another_in_the_set_depends_on_is_deleted_after_it() {
    let (_dir, _, solution) = solution();
    let mut fake = Fake::new(&[("Projects", "A"), ("Projects", "B")]);
    fake.depends_on.insert("B".into(), "A:1.0.0".into());
    let report = execute(&fake, &solution, &["Projects/A", "Projects/B"], true, false);
    assert!(report.entities.iter().all(|e| e.status == Status::Deleted));
    let deletes: Vec<String> = fake
        .calls
        .borrow()
        .iter()
        .filter(|call| call.starts_with("SERVICE"))
        .cloned()
        .collect();
    assert_eq!(
        deletes,
        ["SERVICE DeleteProject B", "SERVICE DeleteProject A"]
    );
}

#[test]
fn an_unreadable_project_dependency_refuses_before_anything_is_deleted() {
    let (_dir, _, solution) = solution();
    let mut fake = Fake::new(&[("Projects", "A"), ("Projects", "B")]);
    // Not JSON once decoded: `{"projects":"A""}`.
    fake.depends_on.insert("B".into(), "A&quot;".into());
    let names = ["Projects/A".to_string(), "Projects/B".to_string()];
    let prepared = prepare(&solution, &names, false).unwrap();
    let error = run(
        &fake,
        &solution,
        prepared,
        true,
        ack(false, false, false),
        "2026-10-02",
    )
    .unwrap_err();
    assert!(error.to_string().contains("dependsOn"), "{error}");
    assert!(!fake
        .calls
        .borrow()
        .iter()
        .any(|call| call.starts_with("SERVICE") || call.starts_with("DELETE")));
}

#[test]
fn outside_dependents_and_repository_definitions_refuse_unless_forced() {
    let (_dir, root, solution) = solution();
    std::fs::create_dir_all(root.join("Things")).unwrap();
    std::fs::write(
        root.join("Things/T.xml"),
        "<Entities><Things><Thing name=\"T\" projectName=\"P\"/></Things></Entities>",
    )
    .unwrap();
    let mut fake = Fake::new(&[("Things", "T")]);
    fake.dependencies.insert(
        ("Things".into(), "T".into()),
        vec![Dependent {
            collection: "Mashups".into(),
            name: "M".into(),
        }],
    );
    let refused = execute(&fake, &solution, &["Things/T"], true, false);
    assert_eq!(refused.entities[0].status, Status::Refused);
    assert_eq!(refused.entities[0].refusals().count(), 2);
    let forced = execute(&fake, &solution, &["Things/T"], true, true);
    assert_eq!(forced.entities[0].status, Status::Deleted);
}

#[test]
fn a_disabled_thing_has_unknown_dependents_that_need_acknowledging() {
    let (_dir, _root, solution) = solution();
    let mut fake = Fake::new(&[("Things", "Off"), ("ThingShapes", "Off_TS")]);
    fake.disabled.insert("Off".into());
    let refused = execute(&fake, &solution, &["Things/Off"], true, false);
    let entity = &refused.entities[0];
    assert_eq!(entity.status, Status::Refused);
    assert_eq!(
        entity.refusal_codes().collect::<Vec<_>>(),
        vec![GuardCode::OutsideDependents]
    );
    assert!(entity.refusals().next().unwrap().contains("disabled"));
    let acknowledged = execute_ack(
        &fake,
        &solution,
        &["Things/Off"],
        true,
        Acknowledged {
            outside_dependents: true,
            ..Acknowledged::default()
        },
    );
    assert_eq!(acknowledged.entities[0].status, Status::Deleted);
    assert_eq!(acknowledged.entities[0].warnings.len(), 1);
    // Only a Thing answers this way; the same error from anything else is still an error.
    fake.disabled.insert("Off_TS".into());
    let names = vec!["ThingShapes/Off_TS".to_string()];
    let prepared = prepare(&solution, &names, false).unwrap();
    assert!(run(
        &fake,
        &solution,
        prepared,
        false,
        Acknowledged::default(),
        "2026-10-16"
    )
    .is_err());
}

#[test]
fn acknowledgements_independently_guard_repository_dependents_and_file_data() {
    let (_dir, root, solution) = solution();
    std::fs::create_dir_all(root.join("Things")).unwrap();
    std::fs::write(
        root.join("Things/Repo.xml"),
        "<Entities><Things><Thing name=\"Repo\" projectName=\"P\"/></Things></Entities>",
    )
    .unwrap();
    let mut fake = Fake::new(&[("Things", "Repo")]);
    fake.repository_things.insert("Repo".into());
    fake.dependencies.insert(
        ("Things".into(), "Repo".into()),
        vec![Dependent {
            collection: "Mashups".into(),
            name: "Outside".into(),
        }],
    );
    for repository_defined in [false, true] {
        for outside_dependents in [false, true] {
            for file_repository_data_loss in [false, true] {
                let report = execute_ack(
                    &fake,
                    &solution,
                    &["Things/Repo"],
                    false,
                    Acknowledged {
                        repository_defined,
                        outside_dependents,
                        file_repository_data_loss,
                    },
                );
                let entity = &report.entities[0];
                let expected = [
                    (!repository_defined).then_some(GuardCode::RepositoryDefined),
                    (!outside_dependents).then_some(GuardCode::OutsideDependents),
                    (!file_repository_data_loss).then_some(GuardCode::FileRepositoryDataLoss),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>();
                assert_eq!(entity.refusal_codes().collect::<Vec<_>>(), expected);
                assert_eq!(
                    entity.status,
                    if expected.is_empty() {
                        Status::Ready
                    } else {
                        Status::Refused
                    }
                );
                assert_eq!(
                    entity.warnings.len(),
                    usize::from(file_repository_data_loss)
                );
            }
        }
    }
}

fn ack(repository_defined: bool, outside_dependents: bool, data_loss: bool) -> Acknowledged {
    Acknowledged {
        repository_defined,
        outside_dependents,
        file_repository_data_loss: data_loss,
    }
}

#[test]
fn legacy_force_acknowledges_only_its_two_original_guards() {
    assert_eq!(
        ack(false, false, false).with_force(false),
        (Acknowledged::default(), false)
    );
    assert_eq!(
        ack(false, false, false).with_force(true),
        (
            Acknowledged {
                repository_defined: true,
                outside_dependents: true,
                file_repository_data_loss: false,
            },
            true,
        )
    );
    assert_eq!(
        ack(false, false, true).with_force(true),
        (
            Acknowledged {
                repository_defined: true,
                outside_dependents: true,
                file_repository_data_loss: true,
            },
            true,
        )
    );
    assert_eq!(
        ack(true, false, true).with_force(false),
        (
            Acknowledged {
                repository_defined: true,
                outside_dependents: false,
                file_repository_data_loss: true,
            },
            false,
        )
    );
    assert_eq!(
        ack(false, true, false).with_force(false),
        (
            Acknowledged {
                repository_defined: false,
                outside_dependents: true,
                file_repository_data_loss: false,
            },
            false,
        )
    );
}

#[test]
fn refusals_serialize_as_parallel_messages_and_codes() {
    let (_dir, _, solution) = solution();
    let fake = Fake::new(&[("Unknowns", "T")]);
    let prepared = prepare(&solution, &["Unknowns/T".into()], false).unwrap();
    let refused = run(
        &fake,
        &solution,
        prepared,
        false,
        Acknowledged::default(),
        "2026-10-02",
    )
    .unwrap();
    let value = serde_json::to_value(&refused.entities[0]).unwrap();
    assert_eq!(
        value["refusals"],
        serde_json::json!([
            "twaco has no delete method for this collection; delete it in Composer"
        ])
    );
    assert_eq!(
        value["refusal_codes"],
        serde_json::json!(["no_delete_method"])
    );

    let prepared = prepare(&solution, &["Unknowns/T".into()], false).unwrap();
    let still_refused = run(
        &fake,
        &solution,
        prepared,
        false,
        Acknowledged {
            repository_defined: true,
            outside_dependents: true,
            file_repository_data_loss: true,
        },
        "2026-10-02",
    )
    .unwrap();
    assert_eq!(still_refused.entities[0].status, Status::Refused);
    assert_eq!(
        still_refused.entities[0]
            .refusal_codes()
            .collect::<Vec<_>>(),
        [GuardCode::NoDeleteMethod]
    );

    let absent = execute(&fake, &solution, &["Things/Missing"], false, false);
    let value = serde_json::to_value(&absent.entities[0]).unwrap();
    assert!(value.get("refusals").is_none());
    assert!(value.get("refusal_codes").is_none());
}

#[test]
fn invalid_qualified_names_keep_the_target_error() {
    let (_dir, _, solution) = solution();
    let fake = Fake::new(&[]);
    for requested in ["Things/..", "Things/A/B", "/X"] {
        let prepared = prepare(&solution, &[requested.to_string()], false).unwrap();
        let error = run(
            &fake,
            &solution,
            prepared,
            false,
            Acknowledged::default(),
            "2026-10-02",
        )
        .unwrap_err()
        .to_string();
        assert_eq!(
            error,
            format!("{requested:?} must be Collection/Name or a bare server entity name")
        );
    }
    assert!(fake.calls.borrow().is_empty());
}

#[test]
fn an_invalid_ledger_entity_key_is_reported_without_a_request() {
    let (_dir, root, solution) = solution();
    std::fs::create_dir_all(root.join(".twaco")).unwrap();
    std::fs::write(
            root.join(".twaco/renames.json"),
            r#"[{"date":"2026-10-01","kind":"entity","old":"Bad","new":"New","entities":[{"collection":"Things","old":"..","new":"New"}]}]"#,
        )
        .unwrap();
    let fake = Fake::new(&[]);
    let prepared = prepare(&solution, &[], true).unwrap();
    let error = run(
        &fake,
        &solution,
        prepared,
        false,
        Acknowledged::default(),
        "2026-10-02",
    )
    .unwrap_err()
    .to_string();
    assert_eq!(
        error,
        format!(
            "{}: invalid rename ledger: Things/.. is not a valid entity key",
            root.join(".twaco/renames.json").display()
        )
    );
    assert!(fake.calls.borrow().is_empty());
}

#[test]
fn an_invalid_dependent_key_is_outside_the_delete_set() {
    let (_dir, _, solution) = solution();
    let mut fake = Fake::new(&[("Things", "T")]);
    fake.dependencies.insert(
        ("Things".into(), "T".into()),
        vec![Dependent {
            collection: "Mashups".into(),
            name: "..".into(),
        }],
    );
    let report = execute(&fake, &solution, &["Things/T"], false, false);
    let entity = &report.entities[0];
    assert_eq!(entity.status, Status::Refused);
    assert_eq!(
        entity.refusal_codes().collect::<Vec<_>>(),
        [GuardCode::OutsideDependents]
    );
    assert_eq!(
            entity.refusals().collect::<Vec<_>>(),
            ["incoming dependents outside this delete set: Mashups/.. (pass --allow-outside-dependents)"]
        );
}

#[test]
fn refused_and_deleted_entity_results_keep_their_json_shape() {
    let (_dir, _, solution) = solution();
    let fake = Fake::new(&[("Unknowns", "T"), ("Mashups", "M")]);
    let refused = execute(&fake, &solution, &["Unknowns/T"], false, false);
    assert_eq!(
        serde_json::to_value(&refused.entities[0]).unwrap(),
        serde_json::json!({
            "collection": "Unknowns",
            "name": "T",
            "status": "refused",
            "method": "delete it in Composer",
            "dependents": [],
            "warnings": [],
            "refusals": ["twaco has no delete method for this collection; delete it in Composer"],
            "refusal_codes": ["no_delete_method"]
        })
    );
    let deleted = execute(&fake, &solution, &["Mashups/M"], true, false);
    assert_eq!(
        serde_json::to_value(&deleted.entities[0]).unwrap(),
        serde_json::json!({
            "collection": "Mashups",
            "name": "M",
            "status": "deleted",
            "method": "REST DELETE",
            "dependents": [],
            "warnings": []
        })
    );
}

#[test]
fn a_dependent_inside_the_set_is_allowed_and_repository_files_are_warned() {
    let (_dir, _, solution) = solution();
    let mut fake = Fake::new(&[("ThingTemplates", "Base"), ("Things", "Repo")]);
    fake.dependencies.insert(
        ("ThingTemplates".into(), "Base".into()),
        vec![Dependent {
            collection: "Things".into(),
            name: "Repo".into(),
        }],
    );
    fake.repository_things.insert("Repo".into());
    let report = execute_ack(
        &fake,
        &solution,
        &["ThingTemplates/Base", "Things/Repo"],
        false,
        Acknowledged {
            file_repository_data_loss: true,
            ..Acknowledged::default()
        },
    );
    assert!(report
        .entities
        .iter()
        .all(|entity| entity.status == Status::Ready));
    assert!(report
        .entities
        .iter()
        .find(|entity| entity.name == "Repo")
        .unwrap()
        .warnings[0]
        .contains("deletes all"));
}

#[test]
fn a_success_response_that_did_not_delete_is_a_per_entity_failure_and_the_run_continues() {
    let (_dir, _, solution) = solution();
    let mut fake = Fake::new(&[("Mashups", "A"), ("Mashups", "B")]);
    fake.keep_after_delete
        .insert(("Mashups".into(), "A".into()));
    let report = execute(&fake, &solution, &["Mashups/A", "Mashups/B"], true, false);
    assert!(report.failed());
    assert_eq!(
        report
            .entities
            .iter()
            .find(|e| e.name == "A")
            .unwrap()
            .status,
        Status::Failed
    );
    assert_eq!(
        report
            .entities
            .iter()
            .find(|e| e.name == "B")
            .unwrap()
            .status,
        Status::Deleted
    );
}

#[test]
fn renamed_marks_deleted_and_absent_entries_and_skips_already_marked_and_member_records() {
    let (_dir, root, solution) = solution();
    std::fs::create_dir_all(root.join(".twaco")).unwrap();
    let ledger = serde_json::json!([
        {"date":"2026-10-01","kind":"entity","old":"Old","new":"New","entities":[
            {"collection":"Things","old":"Old","new":"New"},
            {"collection":"Mashups","old":"Gone","new":"NewMashup","deleted":"2026-10-01"}
        ]},
        {"date":"2026-10-01","kind":"field","old":"a","new":"b","entities":[
            {"collection":"DataShapes","old":"D","new":"D"}
        ]}
    ]);
    std::fs::write(
        root.join(".twaco/renames.json"),
        serde_json::to_vec_pretty(&ledger).unwrap(),
    )
    .unwrap();
    let fake = Fake::new(&[("Things", "Old")]);
    let prepared = prepare(&solution, &[], true).unwrap();
    let report = run(
        &fake,
        &solution,
        prepared,
        true,
        Acknowledged::default(),
        "2026-10-02",
    )
    .unwrap();
    assert_eq!(report.entities.len(), 1);
    assert!(report.ledger_changed);
    let updated: Value =
        serde_json::from_slice(&std::fs::read(root.join(".twaco/renames.json")).unwrap()).unwrap();
    assert_eq!(updated[0]["entities"][0]["deleted"], "2026-10-02");
    assert_eq!(updated[0]["entities"][1]["deleted"], "2026-10-01");
    assert!(updated[1]["entities"][0].get("deleted").is_none());
}

#[test]
fn the_delete_set_is_backed_up_before_the_first_delete_and_a_failed_backup_deletes_nothing() {
    let (_dir, _, solution) = solution();
    let fake = Fake::new(&[("Things", "A"), ("Things", "B")]);
    let names = vec![
        "Things/A".to_string(),
        "Things/B".to_string(),
        "Things/Absent".to_string(),
    ];
    let prepared = prepare(&solution, &names, false)
        .unwrap()
        .with_backup("20261002-1");
    let report = run(
        &fake,
        &solution,
        prepared,
        true,
        Acknowledged::default(),
        "2026-10-02",
    )
    .unwrap();
    assert_eq!(report.backup.as_deref(), Some(".twaco/backups/20261002-1"));
    let calls = fake.calls.borrow();
    let backup_at = calls
        .iter()
        .position(|call| call.starts_with("BACKUP"))
        .unwrap();
    let first_delete = calls
        .iter()
        .position(|call| call.starts_with("SERVICE"))
        .unwrap();
    assert!(backup_at < first_delete, "{calls:?}");
    assert_eq!(
        calls[backup_at], "BACKUP 20261002-1 A,B",
        "only what will be deleted is saved"
    );
    drop(calls);
    // A plan takes no backup, and --no-backup (no stamp) takes none.
    let plan_fake = Fake::new(&[("Things", "A")]);
    let planned = prepare(&solution, &["Things/A".to_string()], false)
        .unwrap()
        .with_backup("s");
    run(
        &plan_fake,
        &solution,
        planned,
        false,
        Acknowledged::default(),
        "d",
    )
    .unwrap();
    let unbacked = Fake::new(&[("Things", "A")]);
    execute(&unbacked, &solution, &["Things/A"], true, false);
    assert!(plan_fake
        .calls
        .borrow()
        .iter()
        .chain(unbacked.calls.borrow().iter())
        .all(|call| !call.starts_with("BACKUP")));
    // A backup that fails stops everything before any delete.
    let mut failing = Fake::new(&[("Things", "A")]);
    failing.backup_fails = true;
    let prepared = prepare(&solution, &["Things/A".to_string()], false)
        .unwrap()
        .with_backup("s");
    let error = run(
        &failing,
        &solution,
        prepared,
        true,
        Acknowledged::default(),
        "d",
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("nothing was deleted") && error.contains("--no-backup"),
        "{error}"
    );
    assert!(failing
        .calls
        .borrow()
        .iter()
        .all(|call| !call.starts_with("SERVICE") && !call.starts_with("DELETE")));
}

#[test]
fn an_entity_is_deleted_after_the_entities_of_the_set_that_depend_on_it() {
    let (_dir, _, solution) = solution();
    let mut fake = Fake::new(&[
        ("ThingTemplates", "A_TT"),
        ("ThingTemplates", "B_TT"),
        ("ThingTemplates", "C_TT"),
    ]);
    // B and C inherit from A: both must go first, though A sorts before them by name.
    let dependent = |name: &str| Dependent {
        collection: "ThingTemplates".to_string(),
        name: name.to_string(),
    };
    fake.dependencies.insert(
        ("ThingTemplates".to_string(), "A_TT".to_string()),
        vec![dependent("B_TT"), dependent("C_TT")],
    );
    let report = execute(
        &fake,
        &solution,
        &[
            "ThingTemplates/A_TT",
            "ThingTemplates/B_TT",
            "ThingTemplates/C_TT",
        ],
        true,
        false,
    );
    let order: Vec<&str> = report
        .entities
        .iter()
        .map(|entity| entity.name.as_str())
        .collect();
    assert_eq!(order, ["B_TT", "C_TT", "A_TT"]);
    assert!(
        report
            .entities
            .iter()
            .all(|entity| entity.status == Status::Deleted),
        "{:?}",
        report
            .entities
            .iter()
            .map(|e| (&e.name, &e.status))
            .collect::<Vec<_>>()
    );
}

#[test]
fn corrupt_ledger_and_unknown_collection_refuse_before_any_request() {
    let (_dir, root, solution) = solution();
    std::fs::create_dir_all(root.join(".twaco")).unwrap();
    std::fs::write(root.join(".twaco/renames.json"), "not json").unwrap();
    let fake = Fake::new(&[]);
    assert!(prepare(&solution, &["Things/T".into()], false).is_err());
    assert!(fake.calls.borrow().is_empty());
    std::fs::write(root.join(".twaco/renames.json"), "[]").unwrap();
    let prepared = prepare(&solution, &["Unknowns/T".into()], false).unwrap();
    let report = run(
        &fake,
        &solution,
        prepared,
        false,
        Acknowledged::default(),
        "2026-10-02",
    )
    .unwrap();
    assert_eq!(report.entities[0].status, Status::Refused);
    assert_eq!(report.entities[0].method, Method::Composer);
    assert!(fake.calls.borrow().is_empty());
}

#[test]
fn a_collection_without_a_delete_method_is_refused_whatever_is_acknowledged() {
    let (_dir, _, solution) = solution();
    let fake = Fake::new(&[]);
    let everything = Acknowledged {
        repository_defined: true,
        outside_dependents: true,
        file_repository_data_loss: true,
    };
    let report = execute_ack(&fake, &solution, &["Unknowns/T"], true, everything);
    let entity = &report.entities[0];
    assert_eq!(entity.status, Status::Refused);
    assert_eq!(
        entity.refusal_codes().collect::<Vec<_>>(),
        [GuardCode::NoDeleteMethod]
    );
    assert!(
        fake.calls.borrow().is_empty(),
        "nothing is asked of the server for it"
    );
}

#[test]
fn a_bare_name_resolves_on_the_server_and_ambiguity_lists_its_collections() {
    let (_dir, _, solution) = solution();
    let one = Fake::new(&[("Mashups", "Shared")]);
    let report = execute(&one, &solution, &["Shared"], false, false);
    assert_eq!(
        (
            report.entities[0].collection.as_str(),
            report.entities[0].name.as_str()
        ),
        ("Mashups", "Shared")
    );

    let several = Fake::new(&[("Mashups", "Shared"), ("Things", "Shared")]);
    let prepared = prepare(&solution, &["Shared".into()], false).unwrap();
    let error = run(
        &several,
        &solution,
        prepared,
        false,
        Acknowledged::default(),
        "2026-10-02",
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("ambiguous") && error.contains("Mashups") && error.contains("Things"),
        "{error}"
    );
    assert!(!several
        .calls
        .borrow()
        .iter()
        .any(|call| call.starts_with("DELETE") || call.starts_with("SERVICE")));
}

#[test]
fn a_thingname_default_cycle_is_broken_by_an_import_before_the_deletes() {
    let (_dir, _, solution) = solution();
    let mut fake = Fake::new(&[("ThingTemplates", "C_TT"), ("Things", "C")]);
    // C implements C_TT, and C_TT's `me` default names C: each is referenced by the other.
    fake.dependencies.insert(
        ("ThingTemplates".to_string(), "C_TT".to_string()),
        vec![Dependent {
            collection: "Things".to_string(),
            name: "C".to_string(),
        }],
    );
    fake.dependencies.insert(
        ("Things".to_string(), "C".to_string()),
        vec![Dependent {
            collection: "ThingTemplates".to_string(),
            name: "C_TT".to_string(),
        }],
    );
    fake.exports.insert(
        "C_TT".to_string(),
        r#"<Entities><ThingTemplates><ThingTemplate name="C_TT"><PropertyDefinitions><PropertyDefinition aspect.defaultValue="C" baseType="THINGNAME" name="me"/></PropertyDefinitions></ThingTemplate></ThingTemplates></Entities>"#.to_string(),
    );
    let plan = execute(
        &fake,
        &solution,
        &["ThingTemplates/C_TT", "Things/C"],
        false,
        false,
    );
    let template = plan.entities.iter().find(|e| e.name == "C_TT").unwrap();
    assert!(
        template.warnings.iter().any(|w| w.contains("property me")),
        "{:?}",
        template.warnings
    );
    assert!(fake
        .calls
        .borrow()
        .iter()
        .all(|call| !call.starts_with("IMPORT")));

    let report = execute(
        &fake,
        &solution,
        &["ThingTemplates/C_TT", "Things/C"],
        true,
        false,
    );
    let order: Vec<&str> = report.entities.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(order, ["C", "C_TT"]);
    let calls = fake.calls.borrow();
    let import = calls
        .iter()
        .position(|c| c.starts_with("IMPORT C_TT.xml"))
        .unwrap();
    assert!(calls[import].contains(r#"aspect.defaultValue="" baseType="THINGNAME""#));
    let first_delete = calls.iter().position(|c| c.starts_with("SERVICE")).unwrap();
    assert!(import < first_delete, "{calls:?}");
    assert!(report.entities.iter().all(|e| e.status == Status::Deleted));
}

#[test]
fn a_cycle_entity_left_after_a_failed_delete_gets_its_defaults_back() {
    let (_dir, _, solution) = solution();
    let mut fake = Fake::new(&[("ThingTemplates", "C_TT"), ("Things", "C")]);
    let dependent = |collection: &str, name: &str| Dependent {
        collection: collection.to_string(),
        name: name.to_string(),
    };
    fake.dependencies.insert(
        ("ThingTemplates".to_string(), "C_TT".to_string()),
        vec![dependent("Things", "C")],
    );
    fake.dependencies.insert(
        ("Things".to_string(), "C".to_string()),
        vec![dependent("ThingTemplates", "C_TT")],
    );
    let original = r#"<Entities><ThingTemplates><ThingTemplate name="C_TT"><PropertyDefinitions><PropertyDefinition aspect.defaultValue="C" baseType="THINGNAME" name="me"/></PropertyDefinitions></ThingTemplate></ThingTemplates></Entities>"#;
    fake.exports
        .insert("C_TT".to_string(), original.to_string());
    // The Thing answers success but stays, so the template cannot go either.
    fake.keep_after_delete
        .insert(("Things".to_string(), "C".to_string()));
    fake.keep_after_delete
        .insert(("ThingTemplates".to_string(), "C_TT".to_string()));
    let report = execute(
        &fake,
        &solution,
        &["ThingTemplates/C_TT", "Things/C"],
        true,
        false,
    );
    let template = report.entities.iter().find(|e| e.name == "C_TT").unwrap();
    assert_eq!(template.status, Status::Failed);
    assert!(
        template
            .error
            .as_deref()
            .unwrap_or_default()
            .contains("put back"),
        "{:?}",
        template.error
    );
    let calls = fake.calls.borrow();
    let imports: Vec<&String> = calls.iter().filter(|c| c.starts_with("IMPORT")).collect();
    assert_eq!(imports.len(), 2, "{calls:?}");
    assert!(imports[1].contains(original), "{calls:?}");
}

#[test]
fn industrial_things_delete_before_gateway_with_no_incoming_dependencies() {
    let (_dir, _, solution) = solution();
    let mut fake = Fake::new(&[("Things", "Acme.A Gateway"), ("Things", "Acme.ZIndustrial")]);
    fake.gateways.insert("Acme.A Gateway".into());
    fake.industrial
        .push(("Acme.ZIndustrial".into(), "Acme.A Gateway".into()));
    let report = execute(
        &fake,
        &solution,
        &["Things/Acme.A Gateway", "Things/Acme.ZIndustrial"],
        true,
        false,
    );
    assert!(report
        .entities
        .iter()
        .all(|entity| entity.status == Status::Deleted));
    let calls = fake.calls.borrow();
    let industrial = calls
        .iter()
        .position(|call| call == "SERVICE DeleteThing Acme.ZIndustrial")
        .unwrap();
    let gateway = calls
        .iter()
        .position(|call| call == "SERVICE DeleteThing Acme.A Gateway")
        .unwrap();
    assert!(industrial < gateway, "{calls:?}");
    assert_eq!(
        calls
            .iter()
            .filter(|call| *call == "QueryImplementingThingsWithData")
            .count(),
        1
    );
}

#[test]
fn outside_industrial_reference_refuses_the_whole_delete_even_with_force() {
    let (_dir, _, solution) = solution();
    for apply in [false, true] {
        let mut fake = Fake::new(&[("Things", "Acme.Gateway"), ("Things", "Acme.Other")]);
        fake.gateways.insert("Acme.Gateway".into());
        fake.industrial
            .push(("Acme.Outside".into(), "Acme.Gateway".into()));
        let report = execute(
            &fake,
            &solution,
            &["Things/Acme.Gateway", "Things/Acme.Other"],
            apply,
            true,
        );
        assert!(report
            .entities
            .iter()
            .all(|entity| entity.status == Status::Refused));
        let message = &report.entities[0].refusals[0].message;
        assert!(
            message.contains("Acme.Gateway")
                && message.contains("Acme.Outside")
                && message.contains("delete or rebind them first"),
            "{message}"
        );
        assert!(!fake
            .calls
            .borrow()
            .iter()
            .any(|call| call.starts_with("SERVICE")
                || call.starts_with("DELETE")
                || call.starts_with("IMPORT")
                || call.starts_with("BACKUP")));
    }
}

#[test]
fn delete_without_gateway_never_queries_industrial_things() {
    let (_dir, _, solution) = solution();
    let fake = Fake::new(&[("Things", "Acme.Other")]);
    execute(&fake, &solution, &["Things/Acme.Other"], true, false);
    assert!(!fake
        .calls
        .borrow()
        .iter()
        .any(|call| call == "QueryImplementingThingsWithData"));
}

#[test]
fn gateway_detection_follows_the_server_template_chain_in_bare_entity_responses() {
    let (_dir, _, solution) = solution();
    let mut fake = Fake::new(&[("Things", "Acme.Gateway")]);
    fake.template_xml.insert(
        "Acme.Gateway".into(),
        r#"<Thing name="Acme.Gateway" thingTemplate="Acme.Gateway_TT"/>"#.into(),
    );
    fake.template_xml.insert(
        "Acme.Gateway_TT".into(),
        r#"<ThingTemplate name="Acme.Gateway_TT" baseThingTemplate="IndustrialGateway"/>"#.into(),
    );
    fake.industrial
        .push(("Acme.Outside".into(), "Acme.Gateway".into()));
    let report = execute(&fake, &solution, &["Things/Acme.Gateway"], false, false);
    assert_eq!(report.entities[0].status, Status::Refused);
    assert!(fake
        .calls
        .borrow()
        .iter()
        .any(|call| call == "QueryImplementingThingsWithData"));
}

#[test]
fn directory_delete_plans_backs_up_checks_absence_and_keeps_dependency_guards() {
    let (_dir, _, solution) = solution();
    let mut blocked = Fake::new(&[("DirectoryServices", "Acme.Directory")]);
    blocked.dependencies.insert(
        ("DirectoryServices".into(), "Acme.Directory".into()),
        vec![Dependent {
            collection: "Things".into(),
            name: "Acme.Consumer".into(),
        }],
    );
    let report = execute(
        &blocked,
        &solution,
        &["DirectoryServices/Acme.Directory"],
        true,
        false,
    );
    assert_eq!(report.entities[0].status, Status::Refused);
    assert!(blocked
        .calls
        .borrow()
        .iter()
        .all(|call| !call.starts_with("DELETE")));

    let key = (
        "DirectoryServices".to_string(),
        "Acme.Directory".to_string(),
    );
    for keep in [false, true] {
        let mut fake = Fake::new(&[("DirectoryServices", "Acme.Directory")]);
        if keep {
            fake.keep_after_delete.insert(key.clone());
        }
        let names = vec!["DirectoryServices/Acme.Directory".to_string()];
        let prepared = prepare(&solution, &names, false)
            .unwrap()
            .with_backup("test");
        run(
            &fake,
            &solution,
            prepared,
            false,
            Acknowledged::default(),
            "d",
        )
        .unwrap();
        assert!(fake
            .calls
            .borrow()
            .iter()
            .all(|call| !call.starts_with("BACKUP") && !call.starts_with("DELETE")));
        fake.calls.borrow_mut().clear();
        let prepared = prepare(&solution, &names, false)
            .unwrap()
            .with_backup("test");
        let report = run(
            &fake,
            &solution,
            prepared,
            true,
            Acknowledged::default(),
            "d",
        )
        .unwrap();
        let calls = fake.calls.borrow();
        let backup = calls
            .iter()
            .position(|call| call.starts_with("BACKUP"))
            .unwrap();
        let delete = calls
            .iter()
            .position(|call| call == "DELETE DirectoryServices/Acme.Directory")
            .unwrap();
        assert!(backup < delete);
        assert!(calls[delete + 1..]
            .iter()
            .any(|call| call == "GET DirectoryServices/Acme.Directory"));
        assert_eq!(
            report.entities[0].status,
            if keep {
                Status::Failed
            } else {
                Status::Deleted
            }
        );
    }
}

#[test]
fn a_project_delete_refused_for_other_entities_is_retried_at_the_end_of_the_batch() {
    let (_dir, _, solution) = solution();
    let fake = Fake::new(&[("Things", "T"), ("Projects", "P")]);
    *fake.refuse_projects.borrow_mut() = 1;
    let report = execute(&fake, &solution, &["Projects/P", "Things/T"], true, false);
    assert!(report.entities.iter().all(|e| e.status == Status::Deleted));
    let deletes: Vec<String> = fake
        .calls
        .borrow()
        .iter()
        .filter(|call| call.starts_with("SERVICE"))
        .cloned()
        .collect();
    assert_eq!(
        deletes,
        [
            "SERVICE DeleteThing T",
            "SERVICE DeleteProject P",
            "SERVICE DeleteProject P"
        ]
    );
}

#[test]
fn a_project_delete_that_keeps_failing_is_reported_after_a_bounded_number_of_retries() {
    let (_dir, _, solution) = solution();
    let fake = Fake::new(&[("Projects", "P")]);
    *fake.refuse_projects.borrow_mut() = 100;
    let report = execute(&fake, &solution, &["Projects/P"], true, false);
    assert_eq!(report.entities[0].status, Status::Failed);
    let error = report.entities[0].error.as_deref().unwrap();
    assert!(error.contains("contains 1 other entities"), "{error}");
    assert!(error.contains("retried 3 time(s)"), "{error}");
    let attempts = fake
        .calls
        .borrow()
        .iter()
        .filter(|call| *call == "SERVICE DeleteProject P")
        .count();
    assert_eq!(attempts, 4);
}

#[test]
fn projects_that_depend_on_each_other_have_their_dependson_cleared_before_the_deletes() {
    let (_dir, _, solution) = solution();
    let mut fake = Fake::new(&[("Projects", "A"), ("Projects", "B")]);
    fake.enforce_project_dependents = true;
    fake.depends_on.insert("A".into(), "B:1.0.0".into());
    fake.depends_on.insert("B".into(), "A:1.0.0".into());
    for name in ["A", "B"] {
        fake.exports.insert(
            name.to_string(),
            format!(
                r#"<Entities><Projects><Project name="{name}" dependsOn='{{"extensions":"X:1.0.0","projects":"Z:1.0.0"}}'/></Projects></Entities>"#
            ),
        );
    }
    let plan = execute(
        &fake,
        &solution,
        &["Projects/A", "Projects/B"],
        false,
        false,
    );
    assert!(plan
        .entities
        .iter()
        .any(|e| e.warnings.iter().any(|w| w.contains(
            "clears the dependsOn of A, B before deleting them, because they depend on each other"
        ))));
    assert!(fake.calls.borrow().iter().all(|c| !c.starts_with("IMPORT")));

    let report = execute(&fake, &solution, &["Projects/A", "Projects/B"], true, false);
    assert!(
        report.entities.iter().all(|e| e.status == Status::Deleted),
        "{report:?}"
    );
    let calls = fake.calls.borrow();
    let last_import = calls.iter().rposition(|c| c.starts_with("IMPORT")).unwrap();
    let first_delete = calls.iter().position(|c| c.starts_with("SERVICE")).unwrap();
    assert!(last_import < first_delete, "{calls:?}");
    assert_eq!(calls.iter().filter(|c| c.starts_with("IMPORT")).count(), 2);
}

#[test]
fn a_chain_of_projects_is_only_ordered_and_a_dependent_outside_the_set_is_reported() {
    let (_dir, _, solution) = solution();
    let mut fake = Fake::new(&[("Projects", "A"), ("Projects", "B")]);
    fake.enforce_project_dependents = true;
    fake.depends_on.insert("B".into(), "A:1.0.0".into());
    let report = execute(&fake, &solution, &["Projects/A", "Projects/B"], true, false);
    assert!(report.entities.iter().all(|e| e.status == Status::Deleted));
    assert!(fake.calls.borrow().iter().all(|c| !c.starts_with("IMPORT")));

    // C is outside the set and still depends on A: the server's refusal is reported.
    let mut fake = Fake::new(&[("Projects", "A"), ("Projects", "C")]);
    fake.enforce_project_dependents = true;
    fake.depends_on.insert("C".into(), "A:1.0.0".into());
    let report = execute(&fake, &solution, &["Projects/A"], true, false);
    assert_eq!(report.entities[0].status, Status::Failed);
    assert!(report.entities[0]
        .error
        .as_deref()
        .unwrap()
        .contains("other projects depending on it"));
}

#[test]
fn a_tag_vocabulary_is_deleted_by_its_entity_service() {
    let (_dir, _, solution) = solution();
    let fake = Fake::new(&[("DataTags", "Acme.Data"), ("ModelTags", "Acme.Model")]);
    let report = execute(
        &fake,
        &solution,
        &["DataTags/Acme.Data", "ModelTags/Acme.Model"],
        true,
        false,
    );
    assert!(
        report.entities.iter().all(|e| e.status == Status::Deleted),
        "{report:?}"
    );
    let calls = fake.calls.borrow();
    assert!(calls.contains(&"SERVICE DeleteDataTagVocabulary Acme.Data".to_string()));
    assert!(calls.contains(&"SERVICE DeleteModelTagVocabulary Acme.Model".to_string()));
}

#[test]
fn file_repository_guard_follows_the_template_chain() {
    let (_dir, _, solution) = solution();
    let mut fake = Fake::new(&[("Things", "Acme.Files")]);
    fake.template_xml.insert(
        "Acme.Files".into(),
        r#"<Thing name="Acme.Files" thingTemplate="Acme.Files_TT"/>"#.into(),
    );
    fake.template_xml.insert(
        "Acme.Files_TT".into(),
        r#"<ThingTemplate name="Acme.Files_TT" baseThingTemplate="FileRepository"/>"#.into(),
    );
    let report = execute(&fake, &solution, &["Things/Acme.Files"], true, false);
    assert_eq!(report.entities[0].status, Status::Refused);
    assert!(report.entities[0]
        .refusals
        .iter()
        .any(|refusal| refusal.code == GuardCode::FileRepositoryDataLoss));
}

#[test]
fn delete_refuses_when_the_template_chain_cannot_be_read() {
    let (_dir, _, solution) = solution();
    let mut fake = Fake::new(&[("Things", "Acme.Files")]);
    fake.template_xml.insert(
        "Acme.Files".into(),
        r#"<Thing name="Acme.Files" thingTemplate="Acme.Files_TT"/>"#.into(),
    );
    fake.template_xml
        .insert("Acme.Files_TT".into(), "<not xml".into());
    let prepared = prepare(&solution, &["Things/Acme.Files".to_string()], false).unwrap();
    let result = run(
        &fake,
        &solution,
        prepared,
        true,
        ack(false, false, false),
        "2026-10-02",
    );
    assert!(matches!(result, Err(DeleteError::Remote { .. })));
    assert!(fake
        .calls
        .borrow()
        .iter()
        .all(|call| !call.starts_with("DELETE")));
}
