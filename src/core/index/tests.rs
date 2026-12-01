use super::*;
use crate::core::catalog;
use crate::core::config::Solution;
use petgraph::visit::EdgeRef;
use std::path::{Path, PathBuf};

fn key(collection: &str, name: &str) -> EntityKey {
    EntityKey::new(collection, name).unwrap()
}

fn scratch(label: &str) -> (tempfile::TempDir, PathBuf) {
    let root_guard = tempfile::Builder::new()
        .prefix(&format!("twaco-index-{label}-"))
        .tempdir()
        .unwrap();
    let root = root_guard.path().to_path_buf();
    std::fs::create_dir_all(&root).unwrap();
    (root_guard, root)
}

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn entity(
    collection: &str,
    tag: &str,
    name: &str,
    project: &str,
    attributes: &str,
    body: &str,
) -> String {
    format!(
        "<Entities><{collection}><{tag} name=\"{name}\" projectName=\"{project}\"{attributes}>{body}</{tag}></{collection}></Entities>"
    )
}

fn service(name: &str, parameter_shape: Option<&str>, result_shape: Option<&str>) -> String {
    let parameter = parameter_shape
        .map(|shape| {
            format!(
                "<ParameterDefinitions><FieldDefinition name=\"rows\" baseType=\"INFOTABLE\" aspect.dataShape=\"{shape}\"/></ParameterDefinitions>"
            )
        })
        .unwrap_or_default();
    let result = result_shape
        .map(|shape| format!("<ResultType baseType=\"INFOTABLE\" aspect.dataShape=\"{shape}\"/>"))
        .unwrap_or_else(|| "<ResultType baseType=\"STRING\"/>".to_string());
    format!("<ServiceDefinition name=\"{name}\">{parameter}{result}</ServiceDefinition>")
}

fn data_shape(name: &str, base: &str, fields: &[(&str, Option<&str>)]) -> String {
    let fields: String = fields
        .iter()
        .enumerate()
        .map(|(at, (field, shape))| match shape {
            Some(shape) => format!(
                "<FieldDefinition name=\"{field}\" baseType=\"INFOTABLE\" aspect.dataShape=\"{shape}\" ordinal=\"{at}\"/>"
            ),
            None => format!("<FieldDefinition name=\"{field}\" baseType=\"STRING\" ordinal=\"{at}\"/>"),
        })
        .collect();
    let base = if base.is_empty() {
        String::new()
    } else {
        format!(" baseDataShape=\"{base}\"")
    };
    entity(
        "DataShapes",
        "DataShape",
        name,
        "P",
        &base,
        &format!("<FieldDefinitions>{fields}</FieldDefinitions>"),
    )
}

#[test]
fn agents_and_namespaces_link_their_declared_references() {
    let (_dir, root) = scratch("agents");
    write(&root, "twaco.toml", "[[project]]\nname = \"P\"\n");
    write(
        &root,
        "Things/P.Provider.xml",
        &entity(
            "Things",
            "Thing",
            "P.Provider",
            "P",
            "",
            &format!(
                "<ThingShape><ServiceDefinitions>{}</ServiceDefinitions></ThingShape>",
                service("Run", None, None)
            ),
        ),
    );
    write(
        &root,
        "Things/P.Files.xml",
        &entity("Things", "Thing", "P.Files", "P", "", ""),
    );
    write(
        &root,
        "Things/P.Resolver.xml",
        &entity("Things", "Thing", "P.Resolver", "P", "", ""),
    );
    write(
        &root,
        "ThingTemplates/P.Template.xml",
        &entity(
            "ThingTemplates",
            "ThingTemplate",
            "P.Template",
            "P",
            "",
            &format!(
                "<ServiceDefinitions>{}</ServiceDefinitions>",
                service("TemplateRun", None, None)
            ),
        ),
    );
    write(
        &root,
        "ThingShapes/P.Shape.xml",
        &entity("ThingShapes", "ThingShape", "P.Shape", "P", "", ""),
    );
    write(
        &root,
        "MCPNamespaces/P.Tools.xml",
        &entity(
            "MCPNamespaces",
            "MCPNamespace",
            "P.Tools",
            "P",
            "",
            r#"<MCPTools><MCPTool name="run" serviceName="Run" serviceProvider="P.Provider" serviceProviderType="Thing"/><MCPTool name="template" serviceName="TemplateRun" serviceProvider="P.Template" serviceProviderType="ThingTemplate"/></MCPTools><MCPResources><MCPResource name="resource" type="Service"><ServiceDefinition serviceName="Run" serviceProvider="P.Provider" serviceProviderType="Thing"/></MCPResource><MCPResource name="manual" type="File"><FileDefinition filePath="/manual.md" fileRepository="P.Files"/></MCPResource></MCPResources>"#,
        ),
    );
    write(
        &root,
        "AIAgents/P.Agent.xml",
        &entity(
            "AIAgents",
            "AIAgent",
            "P.Agent",
            "P",
            "",
            r#"<ConfigurationTables><ConfigurationTable name="TaxonomyConfiguration"><Rows><Row><entityType><![CDATA[ThingShape]]></entityType><entityTypeName><![CDATA[P.Shape]]></entityTypeName></Row></Rows></ConfigurationTable><ConfigurationTable name="HierarchyConfiguration"><Rows><Row><resolverThingName><![CDATA[P.Resolver]]></resolverThingName></Row></Rows></ConfigurationTable></ConfigurationTables><SkillReferences><SkillReference repositoryName="P.Files" skillPath="/skill"/></SkillReferences><MCPNamespaceReferences><MCPNamespaceReference name="P.Tools"/></MCPNamespaceReferences>"#,
        ),
    );
    let solution = Solution::load(&root.join("twaco.toml")).unwrap();
    let index = Index::build(&solution);
    let has = |from: &str,
               to: &str,
               kind: EdgeKind,
               from_member: Option<&str>,
               to_member: Option<&str>| {
        index.graph.edge_references().any(|edge| {
            index.graph[edge.source()].label() == from
                && index.graph[edge.target()].label() == to
                && edge.weight().kind == kind
                && edge.weight().from_member.as_deref() == from_member
                && edge.weight().to_member.as_deref() == to_member
        })
    };
    assert!(has(
        "MCPNamespaces/P.Tools",
        "Things/P.Provider",
        EdgeKind::McpTool,
        Some("run"),
        Some("Run")
    ));
    assert!(has(
        "MCPNamespaces/P.Tools",
        "ThingTemplates/P.Template",
        EdgeKind::McpTool,
        Some("template"),
        Some("TemplateRun")
    ));
    assert!(has(
        "MCPNamespaces/P.Tools",
        "Things/P.Provider",
        EdgeKind::McpTool,
        Some("resource"),
        Some("Run")
    ));
    assert!(has(
        "MCPNamespaces/P.Tools",
        "Things/P.Files",
        EdgeKind::McpFile,
        Some("manual"),
        None
    ));
    assert!(has(
        "AIAgents/P.Agent",
        "MCPNamespaces/P.Tools",
        EdgeKind::AgentNamespace,
        None,
        None
    ));
    assert!(has(
        "AIAgents/P.Agent",
        "ThingShapes/P.Shape",
        EdgeKind::AgentConfig,
        Some("taxonomy"),
        None
    ));
    assert!(has(
        "AIAgents/P.Agent",
        "Things/P.Resolver",
        EdgeKind::AgentConfig,
        Some("resolver"),
        None
    ));
    assert!(has(
        "AIAgents/P.Agent",
        "Things/P.Files",
        EdgeKind::AgentConfig,
        Some("skill"),
        None
    ));
    let dependent = index.dependents(
        &key("Things", "P.Provider"),
        &DependentOptions {
            member: Some("Run".to_string()),
            min: Confidence::Structural,
            max_depth: Some(2),
        },
    );
    assert_eq!(
        dependent
            .iter()
            .map(|item| (item.label.as_str(), item.depth))
            .collect::<Vec<_>>(),
        [("MCPNamespaces/P.Tools", 1), ("AIAgents/P.Agent", 2)]
    );
}

/// One project `P` with a template chain, a shape, DataShapes that type services and a base, and
/// a template cycle.
fn structure() -> (tempfile::TempDir, PathBuf, Solution) {
    let (_dir, root) = scratch("structure");
    write(&root, "twaco.toml", "[[project]]\nname = \"P\"\n");
    write(
        &root,
        "ThingShapes/P.Shape.xml",
        &entity(
            "ThingShapes",
            "ThingShape",
            "P.Shape",
            "P",
            "",
            &format!(
                "<ServiceDefinitions>{}</ServiceDefinitions>",
                service("ShapeService", Some("P.Row"), None)
            ),
        ),
    );
    write(
        &root,
        "DataShapes/P.Row.xml",
        &data_shape(
            "P.Row",
            "P.Base",
            &[("id", None), ("child", Some("P.Leaf"))],
        ),
    );
    write(
        &root,
        "DataShapes/P.Base.xml",
        &data_shape("P.Base", "", &[("kind", None)]),
    );
    write(
        &root,
        "DataShapes/P.Leaf.xml",
        &data_shape("P.Leaf", "", &[("value", None)]),
    );
    write(
        &root,
        "ThingTemplates/P.T1.xml",
        &entity(
            "ThingTemplates",
            "ThingTemplate",
            "P.T1",
            "P",
            " baseThingTemplate=\"GenericThing\"",
            &format!(
                "<ThingShape><ServiceDefinitions>{}</ServiceDefinitions></ThingShape>",
                service("Describe", None, Some("P.Row"))
            ),
        ),
    );
    write(
        &root,
        "ThingTemplates/P.T2.xml",
        &entity(
            "ThingTemplates",
            "ThingTemplate",
            "P.T2",
            "P",
            " baseThingTemplate=\"P.T1\"",
            "<ImplementedShapes><ImplementedShape name=\"P.Shape\"/></ImplementedShapes>",
        ),
    );
    write(
        &root,
        "Things/P.A.xml",
        &entity("Things", "Thing", "P.A", "P", " thingTemplate=\"P.T2\"", ""),
    );
    write(
        &root,
        "Things/P.Platform.xml",
        &entity(
            "Things",
            "Thing",
            "P.Platform",
            "P",
            " thingTemplate=\"GenericThing\"",
            "",
        ),
    );
    write(
        &root,
        "ThingTemplates/P.C1.xml",
        &entity(
            "ThingTemplates",
            "ThingTemplate",
            "P.C1",
            "P",
            " baseThingTemplate=\"P.C2\"",
            "",
        ),
    );
    write(
        &root,
        "ThingTemplates/P.C2.xml",
        &entity(
            "ThingTemplates",
            "ThingTemplate",
            "P.C2",
            "P",
            " baseThingTemplate=\"P.C1\"",
            "",
        ),
    );
    let solution = Solution::load(&root.join("twaco.toml")).unwrap();
    (_dir, root, solution)
}

fn bundled() -> (PathBuf, Solution) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/corpus/acme-orders");
    let solution = Solution::load(&root.join("twaco.toml")).unwrap();
    (root, solution)
}

fn kinds(index: &Index, from: &str, to: &str) -> Vec<EdgeKind> {
    index
        .edges()
        .into_iter()
        .filter(|(a, b, _)| a == from && b == to)
        .map(|(_, _, edge)| edge.kind)
        .collect()
}

#[test]
fn templates_shapes_and_typed_members_are_edges_and_platform_names_are_not() {
    let (_dir, _, solution) = structure();
    let index = Index::build(&solution);
    assert!(index.is_complete(), "{:?}", index.unreadable());
    assert_eq!(
        kinds(&index, "Things/P.A", "ThingTemplates/P.T2"),
        [EdgeKind::Template]
    );
    assert_eq!(
        kinds(&index, "ThingTemplates/P.T2", "ThingTemplates/P.T1"),
        [EdgeKind::Template]
    );
    assert_eq!(
        kinds(&index, "ThingTemplates/P.T2", "ThingShapes/P.Shape"),
        [EdgeKind::ImplementedShape]
    );
    // A service typed by a DataShape: from the service that holds it.
    let typed: Vec<(String, Option<String>)> = index
        .edges()
        .into_iter()
        .filter(|(a, b, e)| {
            a == "ThingShapes/P.Shape" && b == "DataShapes/P.Row" && e.kind == EdgeKind::DataShape
        })
        .map(|(_, _, e)| (e.kind.word().to_string(), e.from_member.clone()))
        .collect();
    assert_eq!(
        typed,
        [("data_shape".to_string(), Some("ShapeService".to_string()))]
    );
    assert_eq!(
        kinds(&index, "ThingTemplates/P.T1", "DataShapes/P.Row"),
        [EdgeKind::DataShape]
    );
    assert_eq!(
        kinds(&index, "DataShapes/P.Row", "DataShapes/P.Base"),
        [EdgeKind::BaseDataShape]
    );
    assert_eq!(
        kinds(&index, "DataShapes/P.Row", "DataShapes/P.Leaf"),
        [EdgeKind::DataShape],
        "a field typed by a DataShape"
    );
    // GenericThing is the platform's, not the repository's: nothing to point at.
    assert!(index
        .edges()
        .iter()
        .all(|(a, b, _)| !(a == "Things/P.Platform") && !b.contains("GenericThing")));
}

#[test]
fn every_edge_has_the_confidence_of_its_kind() {
    let (_dir, _, solution) = structure();
    let index = Index::build(&solution);
    assert!(index
        .edges()
        .iter()
        .all(|(_, _, edge)| edge.confidence() == Confidence::Structural));
    assert!(
        Confidence::Review < Confidence::Resolved && Confidence::Resolved < Confidence::Structural
    );
    assert_eq!(EdgeKind::ScriptReference.confidence(), Confidence::Resolved);
    assert_eq!(EdgeKind::ScriptMention.confidence(), Confidence::Review);
    assert_eq!(Confidence::parse("resolved"), Some(Confidence::Resolved));
    assert_eq!(Confidence::parse("sure"), None);
}

#[test]
fn inheritance_is_walked_nearest_first_and_shapes_are_implemented_through_templates() {
    let (_dir, _, solution) = structure();
    let index = Index::build(&solution);
    assert_eq!(
        index.inheritance_names(&key("Things", "P.A")),
        ["P.T2", "P.Shape", "P.T1", "GenericThing"]
    );
    assert!(index
        .inheritance_names(&key("ThingShapes", "P.Shape"))
        .is_empty());
    assert_eq!(
        index.implementers(&key("ThingShapes", "P.Shape"), None),
        ["P.A", "P.T2"]
    );
    assert!(index
        .implementers(&key("ThingShapes", "P.Shape"), Some("Elsewhere"))
        .is_empty());
}

#[test]
fn the_index_agrees_with_the_model_walk_the_refactors_still_use_for_every_entity() {
    // `catalog::inheritance_names` and `implementers` walk model entities (the retemplate and
    // field-rename code holds those); the index walks its own nodes. Both call one function, so
    // this holds the two representations to the same facts about every entity.
    let (_dir, structure_root, structure_solution) = structure();
    for (root, solution) in [(structure_root, structure_solution), bundled()] {
        let index = Index::build(&solution);
        let (model, skipped) = crate::core::types::load_model(&solution);
        assert!(
            skipped.is_empty() || root.ends_with("acme-orders"),
            "{skipped:?}"
        );
        assert!(!model.entities.is_empty());
        for entity in &model.entities {
            let key = key(&entity.collection, &entity.name);
            assert_eq!(
                index.inheritance_names(&key),
                catalog::inheritance_names(entity, &model.entities),
                "{key}"
            );
            if entity.collection == "ThingShapes" {
                assert_eq!(
                    index.implementers(&key, None),
                    catalog::implementers(entity, &model.entities, None),
                    "{key}"
                );
            }
        }
        let (catalogued, _) = catalog::inheritance(&solution);
        // The model also holds Networks (a data source can call their services); the catalogue
        // lists only what inherits.
        let inheriting = model
            .entities
            .iter()
            .filter(|e| {
                matches!(
                    e.collection.as_str(),
                    "Things" | "ThingTemplates" | "ThingShapes"
                )
            })
            .count();
        assert_eq!(catalogued.len(), inheriting);
        if !root.ends_with("acme-orders") {}
    }
}

#[test]
fn a_circle_of_inheritance_is_reported_and_a_tree_is_not() {
    let (_dir, _, solution) = structure();
    let index = Index::build(&solution);
    assert_eq!(
        index.inheritance_cycles(),
        [vec![
            "ThingTemplates/P.C1".to_string(),
            "ThingTemplates/P.C2".to_string()
        ]]
    );
    // The walk still ends: a cycle is visited once.
    assert_eq!(
        index.inheritance_names(&key("ThingTemplates", "P.C1")),
        ["P.C2", "P.C1"]
    );
}

#[test]
fn dependents_are_found_through_inheritance_with_the_members_involved() {
    let (_dir, _, solution) = structure();
    let index = Index::build(&solution);
    let who = index.dependents(&key("ThingTemplates", "P.T1"), &DependentOptions::default());
    let labels: Vec<&str> = who.iter().map(|d| d.label.as_str()).collect();
    assert_eq!(
        labels,
        ["ThingTemplates/P.T2", "Things/P.A"],
        "nearest first"
    );
    assert_eq!((who[0].depth, who[1].depth), (1, 2));
    assert!(who.iter().all(|d| d.confidence == Confidence::Structural));
    assert_eq!(who[1].path.len(), 2);
    assert_eq!(
        who[1].path[0].to, "ThingTemplates/P.T1",
        "the chain starts at the thing asked about"
    );

    // Who is affected if the DataShape P.Leaf changes: the shape that has a field of it, and everything typed by that shape.
    let leaf = index.dependents(&key("DataShapes", "P.Leaf"), &DependentOptions::default());
    let leaf: Vec<&str> = leaf.iter().map(|d| d.label.as_str()).collect();
    assert_eq!(
        leaf,
        [
            "DataShapes/P.Row",
            "ThingShapes/P.Shape",
            "ThingTemplates/P.T1",
            "ThingTemplates/P.T2",
            "Things/P.A"
        ]
    );

    // Asking about one member narrows what is followed: nothing names Describe, but inheritance carries it.
    let describe = index.dependents(
        &key("ThingTemplates", "P.T1"),
        &DependentOptions {
            member: Some("Describe".into()),
            ..Default::default()
        },
    );
    assert_eq!(
        describe
            .iter()
            .map(|d| d.label.as_str())
            .collect::<Vec<_>>(),
        ["ThingTemplates/P.T2", "Things/P.A"]
    );
    let limited = index.dependents(
        &key("ThingTemplates", "P.T1"),
        &DependentOptions {
            max_depth: Some(1),
            ..Default::default()
        },
    );
    assert_eq!(limited.len(), 1);
    assert!(index
        .dependents(&key("Things", "P.Nope"), &DependentOptions::default())
        .is_empty());
}

#[test]
fn references_from_an_entity_come_strongest_first() {
    let (_dir, _, solution) = structure();
    let index = Index::build(&solution);
    let from: Vec<(String, EdgeKind)> = index
        .references_from(&key("ThingTemplates", "P.T2"))
        .into_iter()
        .map(|step| (step.to, step.kind))
        .collect();
    assert!(from.contains(&("ThingTemplates/P.T1".to_string(), EdgeKind::Template)));
    assert!(from.contains(&(
        "ThingShapes/P.Shape".to_string(),
        EdgeKind::ImplementedShape
    )));
    let reach = index.reachable_from(&[key("Things", "P.A")], Confidence::Review);
    assert!(reach.contains(&key("DataShapes", "P.Leaf")), "{reach:?}");
    assert!(!reach.contains(&key("Things", "P.Platform")));
}

#[test]
fn projects_are_nodes_with_their_dependencies_and_a_deploy_order() {
    let (_dir, root) = scratch("projects");
    write(
        &root,
        "twaco.toml",
        "[[project]]\nname = \"Base\"\nroot = \"base\"\n\n[[project]]\nname = \"App\"\nroot = \"app\"\ndepends_on = [\"Base\"]\n",
    );
    write(
        &root,
        "base/ThingTemplates/Base.T.xml",
        &entity("ThingTemplates", "ThingTemplate", "Base.T", "Base", "", ""),
    );
    write(
        &root,
        "app/Things/App.A.xml",
        &entity(
            "Things",
            "Thing",
            "App.A",
            "App",
            " thingTemplate=\"Base.T\"",
            "",
        ),
    );
    let solution = Solution::load(&root.join("twaco.toml")).unwrap();
    let index = Index::build(&solution);
    assert_eq!(index.deploy_order(), ["Base", "App"]);
    assert_eq!(
        kinds(&index, "project App", "project Base"),
        [EdgeKind::ProjectDependency]
    );
    assert_eq!(
        kinds(&index, "Things/App.A", "ThingTemplates/Base.T"),
        [EdgeKind::Template]
    );
    let affected = index.projects_of(&["Things/App.A".to_string(), "project Base".to_string()]);
    assert_eq!(affected, [(0, "Base".to_string()), (1, "App".to_string())]);
    assert_eq!(index.node(&key("Things", "App.A")).unwrap().project, "App");
}

#[test]
fn a_document_that_cannot_be_read_is_listed_and_does_not_stop_the_build() {
    let (_dir, root, solution) = structure();
    write(
        &root,
        "Things/P.Broken.xml",
        "<Entities><Things><Thing name=\"P.Broken\" projectName=\"P\"",
    );
    let index = Index::build(&solution);
    assert!(!index.is_complete());
    assert!(
        index
            .unreadable()
            .iter()
            .any(|entry| entry.what.contains("P.Broken")),
        "{:?}",
        index.unreadable()
    );
    // Everything else is still there.
    assert!(index.contains(&key("Things", "P.A")));
}

#[cfg(unix)]
#[test]
fn an_unreadable_file_whose_path_holds_a_colon_is_listed_once_with_its_whole_path() {
    let (_dir, root, solution) = structure();
    write(
        &root,
        "Things/P: Broken.xml",
        "<Entities><Things><Thing name=\"P.Broken\" projectName=\"P\"",
    );
    // A mashup whose content is not JSON reaches the index through its own reader.
    write(
        &root,
        "Mashups/P: View.xml",
        r#"<Entities><Mashups><Mashup name="P.View" projectName="P"><mashupContent><![CDATA[{not json]]></mashupContent></Mashup></Mashups></Entities>"#,
    );
    let index = Index::build(&solution);
    let broken: Vec<_> = index
        .unreadable()
        .iter()
        .filter(|entry| entry.what.ends_with("P: Broken.xml"))
        .collect();
    assert_eq!(broken.len(), 1, "{:?}", index.unreadable());
    assert!(
        !index
            .unreadable()
            .iter()
            .any(|entry| entry.what.ends_with("/P") || entry.what == "P"),
        "no entry is cut at the colon: {:?}",
        index.unreadable()
    );
    let view: Vec<_> = index
        .unreadable()
        .iter()
        .filter(|entry| entry.what.ends_with("P: View.xml"))
        .collect();
    assert_eq!(view.len(), 1, "{:?}", index.unreadable());
}

#[test]
fn an_entity_defined_twice_keeps_the_first_and_says_so() {
    let (_dir, root, solution) = structure();
    // The same Thing filed in a second place under the same project.
    write(
        &root,
        "Things/Copy/P.A.xml",
        &entity("Things", "Thing", "P.A", "P", " thingTemplate=\"P.T1\"", ""),
    );
    let index = Index::build(&solution);
    assert!(
        index
            .unreadable()
            .iter()
            .any(|entry| entry.why.contains("is also defined in")),
        "{:?}",
        index.unreadable()
    );
}

#[test]
fn the_bundled_repository_has_the_structure_its_files_declare() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/corpus/acme-orders");
    let solution = Solution::load(&root.join("twaco.toml")).unwrap();
    let index = Index::build(&solution);
    assert!(index.is_complete(), "{:?}", index.unreadable());
    assert_eq!(index.deploy_order(), ["Acme.Orders"]);
    assert_eq!(
        kinds(
            &index,
            "Things/Acme.Orders.Manager",
            "ThingTemplates/Acme.Orders.Base_TT"
        ),
        [EdgeKind::Template]
    );
    assert_eq!(
        kinds(
            &index,
            "Things/Acme.Orders.Audit",
            "ThingShapes/Acme.Orders.Audit_TS"
        ),
        [EdgeKind::ImplementedShape]
    );
    let users = index.dependents(
        &key("DataShapes", "Acme.Orders.OrderLine_DS"),
        &DependentOptions::default(),
    );
    let manager = users
        .iter()
        .find(|d| d.label == "Things/Acme.Orders.Manager")
        .expect("the manager's services return order lines");
    assert!(
        manager.members.contains(&"GetOrder".to_string())
            && manager.members.contains(&"LoadLines".to_string()),
        "{manager:?}"
    );
}

fn edge(index: &Index, from: &str, to: &str, kind: EdgeKind) -> Vec<Edge> {
    index
        .edges()
        .into_iter()
        .filter(|(a, b, e)| a == from && b == to && e.kind == kind)
        .map(|(_, _, e)| e.clone())
        .collect()
}

#[test]
fn subscription_impact_names_local_and_external_listeners_for_each_member() {
    let (_dir, root) = scratch("subscriptions");
    write(&root, "twaco.toml", "[[project]]\nname='Acme'\n");
    let source = r#"<ThingShape><Subscriptions><Subscription name="Local" eventName="DataChange" source="" sourceProperty="Speed" sourceType="Thing"/></Subscriptions></ThingShape>"#;
    let watcher = r#"<ThingShape><Subscriptions><Subscription name="Remote" version="2"><Events><Event alias="Speed" eventName="DataChange" source="Acme.Source" sourceProperty="Speed" sourceType="Thing"/><Event alias="Temperature" eventName="DataChange" source="Acme.Source" sourceProperty="Temperature" sourceType="Thing"/></Events></Subscription></Subscriptions></ThingShape>"#;
    for (name, body) in [("Acme.Source", source), ("Acme.Watcher", watcher)] {
        write(
            &root,
            &format!("Things/{name}.xml"),
            &entity("Things", "Thing", name, "Acme", "", body),
        );
    }
    let index = Index::build(&Solution::load(&root.join("twaco.toml")).unwrap());
    let source = key("Things", "Acme.Source");
    let dependents = |member: &str| {
        index
            .dependents(
                &source,
                &DependentOptions {
                    member: Some(member.into()),
                    ..Default::default()
                },
            )
            .into_iter()
            .map(|dependent| {
                assert_eq!(dependent.path[0].kind, EdgeKind::SubscriptionEvent);
                (dependent.label, dependent.members)
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        dependents("Speed"),
        [
            ("Things/Acme.Source".to_string(), vec!["Local".to_string()]),
            (
                "Things/Acme.Watcher".to_string(),
                vec!["Remote".to_string()]
            )
        ]
    );
    assert_eq!(
        dependents("Temperature"),
        [(
            "Things/Acme.Watcher".to_string(),
            vec!["Remote".to_string()]
        )]
    );
}

fn implementation(name: &str, script: &str) -> String {
    format!(
        r#"<ServiceImplementation name="{name}" handlerName="Script"><ConfigurationTables><ConfigurationTable name="Script"><Rows><Row><code><![CDATA[{script}]]></code></Row></Rows></ConfigurationTable></ConfigurationTables></ServiceImplementation>"#
    )
}

fn thing_with(name: &str, scripts: &[(&str, &str)]) -> String {
    let definitions: String = scripts
        .iter()
        .map(|(service, _)| {
            format!(
                r#"<ServiceDefinition name="{service}"><ResultType baseType="STRING"/></ServiceDefinition>"#
            )
        })
        .collect();
    let implementations: String = scripts
        .iter()
        .map(|(service, script)| implementation(service, script))
        .collect();
    entity(
        "Things",
        "Thing",
        name,
        "P",
        "",
        &format!(
            "<ThingShape><ServiceDefinitions>{definitions}</ServiceDefinitions><ServiceImplementations>{implementations}</ServiceImplementations></ThingShape>"
        ),
    )
}

/// Things that call each other, a script the parser refuses, a mashup, and a deploy configuration.
fn wiring() -> (tempfile::TempDir, PathBuf, Solution) {
    let (_dir, root) = scratch("wiring");
    write(
        &root,
        "twaco.toml",
        "[[project]]\nname = \"P\"\n\n[project.deploy]\nentry_point_thing = \"P.Entry\"\ndeploy_service = \"Deploy\"\n\n[[project.deploy.post_import]]\nthing = \"P.Data\"\nservice = \"Seed\"\n",
    );
    write(
        &root,
        "Things/P.Entry.xml",
        &thing_with("P.Entry", &[("Deploy", "var result = 1;")]),
    );
    write(
        &root,
        "Things/P.Data.xml",
        &thing_with("P.Data", &[("Seed", "var result = 1;")]),
    );
    write(
        &root,
        "Things/P.Target.xml",
        &thing_with(
            "P.Target",
            &[("Run", "var result = 1;"), ("Other", "var result = 2;")],
        ),
    );
    write(
        &root,
        "Things/P.Caller.xml",
        &thing_with(
            "P.Caller",
            &[
                ("Direct", r#"var result = Things["P.Target"].Run();"#),
                (
                    "ViaVariable",
                    r#"var t = Things["P.Target"]; var result = t.Other();"#,
                ),
                ("Bare", r#"var held = Things["P.Data"]; var result = 1;"#),
                (
                    "Unknown",
                    r#"var result = Things["Elsewhere.Thing"].Run();"#,
                ),
                ("Mention", r#"var name = "P.Data"; var short = "Run";"#),
            ],
        ),
    );
    // E4X: Rhino accepts it, the parser does not.
    write(
        &root,
        "Things/P.Legacy.xml",
        &thing_with(
            "P.Legacy",
            &[(
                "Old",
                r#"for each (x in list) { var y = 1; } var name = "P.Target";"#,
            )],
        ),
    );
    write(
        &root,
        "Mashups/P.View.xml",
        r#"<Entities><Mashups><Mashup name="P.View" projectName="P"><mashupContent><![CDATA[{"UI":{"Id":"View"},"Data":{"Load":{"EntityName":"P.Target","EntityType":"Things","Service":"Run"}},"Note":"P.Data"}]]></mashupContent></Mashup></Mashups></Entities>"#,
    );
    write(
        &root,
        "Mashups/P.Broken.xml",
        r#"<Entities><Mashups><Mashup name="P.Broken" projectName="P"><mashupContent><![CDATA[{not json]]></mashupContent></Mashup></Mashups></Entities>"#,
    );
    let solution = Solution::load(&root.join("twaco.toml")).unwrap();
    (_dir, root, solution)
}

#[test]
fn a_static_call_between_things_is_a_resolved_edge_naming_the_service() {
    let (_dir, _, solution) = wiring();
    let index = Index::build(&solution);
    let direct = edge(
        &index,
        "Things/P.Caller",
        "Things/P.Target",
        EdgeKind::ScriptReference,
    );
    let members: Vec<(Option<&str>, Option<&str>)> = direct
        .iter()
        .map(|e| (e.from_member.as_deref(), e.to_member.as_deref()))
        .collect();
    assert!(
        members.contains(&(Some("Direct"), Some("Run"))),
        "{members:?}"
    );
    // A Thing held in a variable is still followed, and names the member reached.
    assert!(
        members.contains(&(Some("ViaVariable"), Some("Other"))),
        "{members:?}"
    );
    assert!(direct
        .iter()
        .all(|e| e.confidence() == Confidence::Resolved));
}

#[test]
fn a_thing_that_is_only_held_is_an_entity_level_reference_and_an_unknown_thing_is_nothing() {
    let (_dir, _, solution) = wiring();
    let index = Index::build(&solution);
    let bare = edge(
        &index,
        "Things/P.Caller",
        "Things/P.Data",
        EdgeKind::ScriptReference,
    );
    assert_eq!(bare.len(), 1, "{bare:?}");
    assert_eq!(
        (bare[0].from_member.as_deref(), bare[0].to_member.as_deref()),
        (Some("Bare"), None)
    );
    // `Things["Elsewhere.Thing"]` is not in the repository: nothing to point at.
    assert!(index
        .edges()
        .iter()
        .all(|(_, to, _)| !to.contains("Elsewhere")));
    // The member-level reference does not also leave an entity-level one behind.
    assert!(edge(
        &index,
        "Things/P.Caller",
        "Things/P.Target",
        EdgeKind::ScriptReference
    )
    .iter()
    .all(|e| e.to_member.is_some()));
}

#[test]
fn a_string_that_equals_a_qualified_name_is_a_review_mention_and_a_short_one_is_not() {
    let (_dir, _, solution) = wiring();
    let index = Index::build(&solution);
    let mention = edge(
        &index,
        "Things/P.Caller",
        "Things/P.Data",
        EdgeKind::ScriptMention,
    );
    assert_eq!(mention.len(), 1, "{mention:?}");
    assert_eq!(mention[0].from_member.as_deref(), Some("Mention"));
    assert_eq!(mention[0].confidence(), Confidence::Review);
    // "Run" is a service name, not a qualified entity name: not a mention of anything.
    assert!(index
        .edges()
        .iter()
        .all(|(_, to, e)| !(e.kind == EdgeKind::ScriptMention
            && e.from_member.as_deref() == Some("Mention")
            && to != "Things/P.Data")));
    // Where a real reference to the same entity exists from the same service, the mention adds nothing.
    assert!(edge(
        &index,
        "Things/P.Caller",
        "Things/P.Target",
        EdgeKind::ScriptMention
    )
    .is_empty());
}

#[test]
fn a_script_the_parser_refuses_is_listed_and_searched_for_names() {
    let (_dir, _, solution) = wiring();
    let index = Index::build(&solution);
    assert_eq!(index.unparsed_scripts(), ["Things/P.Legacy/Old"]);
    let found = edge(
        &index,
        "Things/P.Legacy",
        "Things/P.Target",
        EdgeKind::ScriptMention,
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].confidence(), Confidence::Review);
    // Nothing here claims more than a review: the parser never saw this script.
    assert!(edge(
        &index,
        "Things/P.Legacy",
        "Things/P.Target",
        EdgeKind::ScriptReference
    )
    .is_empty());
}

#[test]
fn a_mashup_binding_names_the_service_and_other_names_in_it_are_mentions() {
    let (_dir, _, solution) = wiring();
    let index = Index::build(&solution);
    let binding = edge(
        &index,
        "Mashups/P.View",
        "Things/P.Target",
        EdgeKind::MashupBinding,
    );
    assert_eq!(binding.len(), 1);
    assert_eq!(binding[0].to_member.as_deref(), Some("Run"));
    assert_eq!(binding[0].confidence(), Confidence::Resolved);
    let note = edge(
        &index,
        "Mashups/P.View",
        "Things/P.Data",
        EdgeKind::MashupMention,
    );
    assert_eq!(note.len(), 1);
    assert_eq!(note[0].confidence(), Confidence::Review);
    // The binding's own EntityName string does not also count as a mention.
    assert!(edge(
        &index,
        "Mashups/P.View",
        "Things/P.Target",
        EdgeKind::MashupMention
    )
    .is_empty());
    // A mashup whose content is not JSON is listed, and the rest is unaffected.
    assert!(
        index
            .unreadable()
            .iter()
            .any(|u| u.what.contains("P.Broken")),
        "{:?}",
        index.unreadable()
    );
}

#[test]
fn the_deploy_configuration_points_a_project_at_the_things_it_runs() {
    let (_dir, _, solution) = wiring();
    let index = Index::build(&solution);
    let entry = edge(&index, "project P", "Things/P.Entry", EdgeKind::Deploy);
    assert_eq!(
        (
            entry.len(),
            entry[0].to_member.as_deref(),
            entry[0].at.as_deref()
        ),
        (1, Some("Deploy"), Some("twaco.toml"))
    );
    let seed = edge(&index, "project P", "Things/P.Data", EdgeKind::Deploy);
    assert_eq!(seed[0].to_member.as_deref(), Some("Seed"));
    assert!(
        index.is_deployed(&key("Things", "P.Entry"))
            && !index.is_deployed(&key("Things", "P.Target"))
    );
}

#[test]
fn dependents_follow_calls_with_the_weakest_link_as_confidence() {
    let (_dir, _, solution) = wiring();
    let index = Index::build(&solution);
    // Who is affected if P.Target.Run changes: the service that calls it, and the mashup that
    // binds it, each at its own depth.
    let who = index.dependents(
        &key("Things", "P.Target"),
        &DependentOptions {
            member: Some("Run".into()),
            min: Confidence::Resolved,
            ..Default::default()
        },
    );
    let labels: Vec<(&str, usize, Confidence)> = who
        .iter()
        .map(|d| (d.label.as_str(), d.depth, d.confidence))
        .collect();
    assert!(
        labels.contains(&("Things/P.Caller", 1, Confidence::Resolved)),
        "{labels:?}"
    );
    assert!(
        labels.contains(&("Mashups/P.View", 1, Confidence::Resolved)),
        "{labels:?}"
    );
    let caller = who.iter().find(|d| d.label == "Things/P.Caller").unwrap();
    assert_eq!(
        caller.members,
        ["Direct"],
        "only the service that calls Run, not ViaVariable which calls Other"
    );
    // `Other` is reached only by ViaVariable.
    let other = index.dependents(
        &key("Things", "P.Target"),
        &DependentOptions {
            member: Some("Other".into()),
            min: Confidence::Resolved,
            ..Default::default()
        },
    );
    assert_eq!(
        other.iter().map(|d| d.members.clone()).collect::<Vec<_>>(),
        [vec!["ViaVariable".to_string()]]
    );
    // At review level the script the parser refused is found too, and said to be only a review.
    let all = index.dependents(&key("Things", "P.Target"), &DependentOptions::default());
    let legacy = all
        .iter()
        .find(|d| d.label == "Things/P.Legacy")
        .expect("a mention in an unparsed script");
    assert_eq!(legacy.confidence, Confidence::Review);
    assert!(
        who.iter().all(|d| d.label != "Things/P.Legacy"),
        "resolved and stronger leaves review out"
    );
}

#[test]
fn a_deploy_call_is_a_dependent_of_the_thing_it_runs() {
    let (_dir, _, solution) = wiring();
    let index = Index::build(&solution);
    let who = index.dependents(
        &key("Things", "P.Data"),
        &DependentOptions {
            min: Confidence::Structural,
            ..Default::default()
        },
    );
    assert_eq!(
        who.iter().map(|d| d.label.as_str()).collect::<Vec<_>>(),
        ["project P"]
    );
    assert_eq!(
        index.projects_of(&who.iter().map(|d| d.label.clone()).collect::<Vec<_>>()),
        [(0, "P".to_string())]
    );
}

#[test]
fn the_bundled_repository_wires_its_things_together() {
    let (_, solution) = bundled();
    let index = Index::build(&solution);
    let record = edge(
        &index,
        "Things/Acme.Orders.Manager",
        "Things/Acme.Orders.Audit",
        EdgeKind::ScriptReference,
    );
    assert!(
        record
            .iter()
            .any(|e| e.from_member.as_deref() == Some("GetOrder")
                && e.to_member.as_deref() == Some("Record")),
        "{record:?}"
    );
    let lines = edge(
        &index,
        "Things/Acme.Orders.Manager",
        "Things/Acme.Orders.Lines_DT",
        EdgeKind::ScriptReference,
    );
    assert!(
        lines
            .iter()
            .any(|e| e.to_member.as_deref() == Some("GetDataTableEntries")),
        "{lines:?}"
    );
    let binding = edge(
        &index,
        "Mashups/Acme.Orders.Dashboard",
        "Things/Acme.Orders.Manager",
        EdgeKind::MashupBinding,
    );
    assert_eq!(binding[0].to_member.as_deref(), Some("GetOrder"));
    let database = edge(
        &index,
        "Things/Acme.Orders.Database",
        "DataShapes/Acme.Orders.OrderLine_DS",
        EdgeKind::ScriptMention,
    );
    assert_eq!(database[0].from_member.as_deref(), Some("GetDBInfo"));
    assert!(
        index.unparsed_scripts().is_empty(),
        "{:?}",
        index.unparsed_scripts()
    );
    // A change to Audit.Record reaches the mashup through GetOrder: two links, both resolved.
    let who = index.dependents(
        &key("Things", "Acme.Orders.Audit"),
        &DependentOptions {
            member: Some("Record".into()),
            min: Confidence::Resolved,
            ..Default::default()
        },
    );
    let chain: Vec<(&str, usize)> = who.iter().map(|d| (d.label.as_str(), d.depth)).collect();
    assert_eq!(
        chain,
        [
            ("Things/Acme.Orders.Manager", 1),
            ("Mashups/Acme.Orders.Dashboard", 2)
        ]
    );
    assert_eq!(who[1].path.len(), 2);
    assert!(index.is_complete(), "{:?}", index.unreadable());
}

#[test]
fn a_thing_that_subscribes_runs_on_events_and_so_does_what_inherits_it() {
    let (_dir, root) = scratch("subscribes");
    write(
        &root,
        "twaco.toml",
        "[[project]]
name = \"P\"
",
    );
    let subscription =
        r#"<Subscriptions><Subscription name="OnChange" enabled="true"/></Subscriptions>"#;
    write(
        &root,
        "ThingTemplates/P.Watching.xml",
        &entity(
            "ThingTemplates",
            "ThingTemplate",
            "P.Watching",
            "P",
            " baseThingTemplate=\"GenericThing\"",
            &format!("<ThingShape>{subscription}</ThingShape>"),
        ),
    );
    write(
        &root,
        "ThingTemplates/P.Quiet.xml",
        &entity(
            "ThingTemplates",
            "ThingTemplate",
            "P.Quiet",
            "P",
            " baseThingTemplate=\"GenericThing\"",
            "<ThingShape><Subscriptions></Subscriptions></ThingShape>",
        ),
    );
    write(
        &root,
        "Things/P.Inheriting.xml",
        &entity(
            "Things",
            "Thing",
            "P.Inheriting",
            "P",
            " thingTemplate=\"P.Watching\"",
            "",
        ),
    );
    write(
        &root,
        "Things/P.Own.xml",
        &entity(
            "Things",
            "Thing",
            "P.Own",
            "P",
            " thingTemplate=\"P.Quiet\"",
            &format!("<ThingShape>{subscription}</ThingShape>"),
        ),
    );
    write(
        &root,
        "Things/P.Idle.xml",
        &entity(
            "Things",
            "Thing",
            "P.Idle",
            "P",
            " thingTemplate=\"P.Quiet\"",
            "",
        ),
    );
    write(
        &root,
        "Things/P.Ticker.xml",
        &entity(
            "Things",
            "Thing",
            "P.Ticker",
            "P",
            " thingTemplate=\"Timer\"",
            "",
        ),
    );
    let solution = Solution::load(&root.join("twaco.toml")).unwrap();
    let index = Index::build(&solution);
    let runs = |collection: &str, name: &str| index.runs_on_events(&key(collection, name));
    assert!(runs("ThingTemplates", "P.Watching"));
    assert!(
        runs("Things", "P.Inheriting"),
        "inherits a template that subscribes"
    );
    assert!(runs("Things", "P.Own"), "declares its own subscription");
    assert!(runs("Things", "P.Ticker"), "a Timer runs by itself");
    assert!(
        !runs("ThingTemplates", "P.Quiet"),
        "an empty Subscriptions element is not a subscription"
    );
    assert!(!runs("Things", "P.Idle"));
    assert!(!runs("Things", "P.Nope"));
}

#[test]
fn a_thing_passed_along_beside_a_call_on_it_still_concerns_every_member() {
    let (_dir, root) = scratch("occurrence");
    write(&root, "twaco.toml", "[[project]]\nname = \"P\"\n");
    write(
        &root,
        "Things/P.Target.xml",
        &thing_with(
            "P.Target",
            &[("Run", "var r = 1;"), ("Other", "var r = 2;")],
        ),
    );
    write(
        &root,
        "Things/P.Both.xml",
        &thing_with(
            "P.Both",
            &[(
                "Use",
                r#"Things["P.Target"].Run(); consume(Things["P.Target"]);"#,
            )],
        ),
    );
    write(
        &root,
        "Things/P.CallOnly.xml",
        &thing_with("P.CallOnly", &[("Use", r#"Things["P.Target"].Run();"#)]),
    );
    let solution = Solution::load(&root.join("twaco.toml")).unwrap();
    let index = Index::build(&solution);
    let asking_other = index.dependents(
        &key("Things", "P.Target"),
        &DependentOptions {
            member: Some("Other".to_string()),
            ..DependentOptions::default()
        },
    );
    let names: Vec<&str> = asking_other.iter().map(|d| d.label.as_str()).collect();
    assert_eq!(
        names,
        ["Things/P.Both"],
        "the passed Thing may use Other; the caller of Run alone may not"
    );
}

#[test]
fn a_template_that_inherits_itself_is_a_cycle() {
    let (_dir, root) = scratch("self-cycle");
    write(&root, "twaco.toml", "[[project]]\nname = \"P\"\n");
    write(
        &root,
        "ThingTemplates/P.Self.xml",
        &entity(
            "ThingTemplates",
            "ThingTemplate",
            "P.Self",
            "P",
            " baseThingTemplate=\"P.Self\"",
            "",
        ),
    );
    write(
        &root,
        "DataShapes/P.Loop.xml",
        &data_shape("P.Loop", "P.Loop", &[]),
    );
    let solution = Solution::load(&root.join("twaco.toml")).unwrap();
    let index = Index::build(&solution);
    assert_eq!(
        index.inheritance_cycles(),
        [
            vec!["DataShapes/P.Loop".to_string()],
            vec!["ThingTemplates/P.Self".to_string()]
        ]
    );
}

#[test]
fn an_exported_data_section_binds_each_service_it_lists_and_only_those() {
    let (_dir, root) = scratch("data-section");
    write(&root, "twaco.toml", "[[project]]\nname = \"P\"\n");
    write(
        &root,
        "ThingShapes/P.Shape.xml",
        &entity(
            "ThingShapes",
            "ThingShape",
            "P.Shape",
            "P",
            "",
            &format!(
                "<ServiceDefinitions>{}{}</ServiceDefinitions>",
                service("Run", None, None),
                service("Other", None, None)
            ),
        ),
    );
    // As Composer exports it: `Name` is the mashup's alias, `Target` the service.
    write(
        &root,
        "Mashups/P.Panel.xml",
        r#"<Entities><Mashups><Mashup name="P.Panel" projectName="P"><mashupContent><![CDATA[{"UI":{"Id":"Panel"},"Data":{"DynamicThingShapes_P.Shape":{"DataName":"DynamicThingShapes_P.Shape","EntityName":"P.Shape","EntityType":"DynamicThingShapes","Services":[{"Name":"RunAgain","Target":"Run","Parameters":{}}]}}}]]></mashupContent></Mashup></Mashups></Entities>"#,
    );
    let solution = Solution::load(&root.join("twaco.toml")).unwrap();
    let index = Index::build(&solution);
    let binding = edge(
        &index,
        "Mashups/P.Panel",
        "ThingShapes/P.Shape",
        EdgeKind::MashupBinding,
    );
    assert_eq!(binding.len(), 1, "{binding:?}");
    assert_eq!(binding[0].to_member.as_deref(), Some("Run"));
    let asked = |member: &str| {
        index
            .dependents(
                &key("ThingShapes", "P.Shape"),
                &DependentOptions {
                    member: Some(member.into()),
                    min: Confidence::Resolved,
                    ..Default::default()
                },
            )
            .into_iter()
            .map(|d| d.label)
            .collect::<Vec<_>>()
    };
    assert_eq!(asked("Run"), ["Mashups/P.Panel"]);
    assert!(asked("Other").is_empty(), "{:?}", asked("Other"));
}

#[test]
fn value_streams_data_things_networks_menus_masters_and_members_are_structural() {
    let (_dir, root) = scratch("links");
    write(&root, "twaco.toml", "[[project]]\nname = \"P\"\n");
    let thing = |name: &str, attributes: &str, body: &str| {
        entity("Things", "Thing", name, "P", attributes, body)
    };
    write(
        &root,
        "Things/P.Log.xml",
        &thing("P.Log", " thingTemplate=\"ValueStream\"", ""),
    );
    write(
        &root,
        "Things/P.Asset.xml",
        &thing("P.Asset", " valueStream=\"P.Log\"", ""),
    );
    write(
        &root,
        "ThingTemplates/P.Asset_TT.xml",
        &entity(
            "ThingTemplates",
            "ThingTemplate",
            "P.Asset_TT",
            "P",
            " valueStream=\"P.Log\"",
            "",
        ),
    );
    write(
        &root,
        "DataShapes/P.Row.xml",
        &entity("DataShapes", "DataShape", "P.Row", "P", "", ""),
    );
    write(
        &root,
        "Things/P.Rows.xml",
        &thing(
            "P.Rows",
            " thingTemplate=\"DataTable\"",
            r#"<ConfigurationTables><ConfigurationTable name="Settings"><Rows><Row><dataShape><![CDATA[P.Row]]></dataShape></Row></Rows></ConfigurationTable></ConfigurationTables>"#,
        ),
    );
    write(
        &root,
        "Networks/P.Plant.xml",
        &entity(
            "Networks",
            "Network",
            "P.Plant",
            "P",
            "",
            r#"<Connections><Connection from="" to="P.Asset" type="Child"/><Connection from="P.Asset" to="P.Rows" type="Child"/></Connections>"#,
        ),
    );
    write(
        &root,
        "Mashups/P.Home.xml",
        &entity(
            "Mashups",
            "Mashup",
            "P.Home",
            "P",
            "",
            r#"<mashupContent><![CDATA[{"UI":{"Properties":{"Master":"P.Frame"}}}]]></mashupContent>"#,
        ),
    );
    write(
        &root,
        "Mashups/P.Frame.xml",
        &entity(
            "Mashups",
            "Mashup",
            "P.Frame",
            "P",
            "",
            r#"<mashupContent><![CDATA[{"UI":{"Properties":{}}}]]></mashupContent>"#,
        ),
    );
    write(
        &root,
        "Menus/P.Main.xml",
        &entity(
            "Menus",
            "Menu",
            "P.Main",
            "P",
            "",
            r#"<MenuItems><MenuItem linkType="Mashup" linkDestination="P.Home" title="Home"/><MenuItem linkType="Hyperlink" linkDestination="P.Frame" title="Web"/></MenuItems>"#,
        ),
    );
    write(
        &root,
        "Users/P.Ann.xml",
        &entity("Users", "User", "P.Ann", "P", "", ""),
    );
    write(
        &root,
        "Groups/P.Viewers.xml",
        &entity(
            "Groups",
            "Group",
            "P.Viewers",
            "P",
            "",
            r#"<Members><Members><Member name="P.Ann" type="User"/></Members></Members>"#,
        ),
    );
    write(
        &root,
        "Organizations/P.Org.xml",
        &entity(
            "Organizations",
            "Organization",
            "P.Org",
            "P",
            "",
            r#"<OrganizationalUnits><OrganizationalUnit name="Root"><Members><Members><Member name="P.Viewers" type="Group"/></Members></Members></OrganizationalUnit></OrganizationalUnits>"#,
        ),
    );
    write(
        &root,
        "ThingGroups/P.Site.xml",
        &entity(
            "ThingGroups",
            "ThingGroup",
            "P.Site",
            "P",
            "",
            r#"<Members><Member name="P.Asset" type="Thing"/><Member name="P.Line" type="ThingGroup"/></Members>"#,
        ),
    );
    write(
        &root,
        "ThingGroups/P.Line.xml",
        &entity("ThingGroups", "ThingGroup", "P.Line", "P", "", ""),
    );
    let solution = Solution::load(&root.join("twaco.toml")).unwrap();
    let index = Index::build(&solution);
    let has = |from: &str, to: &str, kind: EdgeKind| {
        index.graph.edge_references().any(|edge| {
            index.graph[edge.source()].label() == from
                && index.graph[edge.target()].label() == to
                && edge.weight().kind == kind
        })
    };
    for (from, to, kind) in [
        ("Things/P.Asset", "Things/P.Log", EdgeKind::ValueStream),
        (
            "ThingTemplates/P.Asset_TT",
            "Things/P.Log",
            EdgeKind::ValueStream,
        ),
        ("Things/P.Rows", "DataShapes/P.Row", EdgeKind::DataShape),
        ("Networks/P.Plant", "Things/P.Asset", EdgeKind::NetworkNode),
        ("Networks/P.Plant", "Things/P.Rows", EdgeKind::NetworkNode),
        ("Menus/P.Main", "Mashups/P.Home", EdgeKind::MenuItem),
        ("Mashups/P.Home", "Mashups/P.Frame", EdgeKind::MasterMashup),
        ("Groups/P.Viewers", "Users/P.Ann", EdgeKind::Member),
        ("Organizations/P.Org", "Groups/P.Viewers", EdgeKind::Member),
        ("ThingGroups/P.Site", "Things/P.Asset", EdgeKind::Member),
        ("ThingGroups/P.Site", "ThingGroups/P.Line", EdgeKind::Member),
    ] {
        assert!(has(from, to, kind), "{from} -> {to} ({kind:?})");
        assert_eq!(kind.confidence(), Confidence::Structural);
    }
    // A hyperlink item opens a URL, not the mashup it happens to name.
    assert!(!has("Menus/P.Main", "Mashups/P.Frame", EdgeKind::MenuItem));
}

#[test]
fn a_project_cycle_leaves_the_index_complete_with_no_deploy_order() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        root.join("twaco.toml"),
        "[[project]]\nname = \"B\"\nroot = \"b\"\ndepends_on = [\"A\"]\n\n[[project]]\nname = \"A\"\nroot = \"a\"\ndepends_on = [\"B\"]\n",
    )
    .unwrap();
    let solution = Solution::load(&root.join("twaco.toml")).unwrap();
    let index = Index::build(&solution);
    assert!(index.is_complete(), "{:?}", index.unreadable());
    assert!(index.deploy_order().is_empty());
}

#[test]
fn rbac_members_are_typed_structural_references() {
    let (_dir, root) = scratch("rbac-members");
    write(&root, "twaco.toml", "[[project]]\nname='Acme'\n");
    for (collection, kind, name, body) in [
        ("Users", "User", "Acme.Same", ""),
        ("Groups", "Group", "Acme.Same", ""),
        ("PermissionGroups", "PermissionGroup", "Acme.Access", "<Members><Member name='Acme.Same' type='Group'/></Members>"),
        ("Roles", "Role", "Acme.Operator", "<Members><Member name='Acme.Same' type='User'/><Member name='Acme.Same' type='Group'/><Member name='Acme.Access' type='PermissionGroup'/></Members>"),
    ] {
        write(&root,&format!("{collection}/{name}.xml"),&entity(collection,kind,name,"Acme","",body));
    }
    let solution = Solution::load(&root.join("twaco.toml")).unwrap();
    let index = Index::build(&solution);
    for target in [
        "Users/Acme.Same",
        "Groups/Acme.Same",
        "PermissionGroups/Acme.Access",
    ] {
        let found = edge(&index, "Roles/Acme.Operator", target, EdgeKind::Member);
        assert_eq!(found.len(), 1, "{target}");
        assert_eq!(found[0].confidence(), Confidence::Structural);
    }
    assert_eq!(
        edge(
            &index,
            "PermissionGroups/Acme.Access",
            "Groups/Acme.Same",
            EdgeKind::Member
        )
        .len(),
        1
    );
}

#[test]
fn notification_content_and_handler_are_structural_dependencies() {
    let (_dir, root) = scratch("notifications");
    write(&root, "twaco.toml", "[[project]]\nname = 'Acme'\n");
    for (collection, tag, name, body) in [
        ("Things", "Thing", "Acme.Mail", ""),
        (
            "NotificationContents",
            "NotificationContent",
            "Acme.Email",
            "<HandlerEntity name='Acme.Mail' type='Thing'/>",
        ),
        (
            "NotificationDefinitions",
            "NotificationDefinition",
            "Acme.Started",
            "<Contents><Member name='Acme.Email'/></Contents>",
        ),
        (
            "ThingGroups",
            "ThingGroup",
            "Acme.Site",
            "<Members><Member name='Acme.Mail' type='Thing'/></Members>",
        ),
    ] {
        write(
            &root,
            &format!("{collection}/{name}.xml"),
            &entity(collection, tag, name, "Acme", "", body),
        );
    }
    let solution = Solution::load(&root.join("twaco.toml")).unwrap();
    let index = Index::build(&solution);
    for (from, to, kind) in [
        (
            "NotificationDefinitions/Acme.Started",
            "NotificationContents/Acme.Email",
            EdgeKind::NotificationContent,
        ),
        (
            "NotificationContents/Acme.Email",
            "Things/Acme.Mail",
            EdgeKind::NotificationHandler,
        ),
        (
            "ThingGroups/Acme.Site",
            "Things/Acme.Mail",
            EdgeKind::Member,
        ),
    ] {
        assert!(!edge(&index, from, to, kind).is_empty());
        assert!(kind.names_whole_entity());
        assert_eq!(kind.confidence(), Confidence::Structural);
    }
}
