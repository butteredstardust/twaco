//! Create the common ThingWorx entities as repository files.
//!
//! The skeletons are the 10.1 exports with volatile server metadata removed.  This module only
//! creates new files; subsequent changes are made by the scanners and sidecar synchronisers.

use crate::core::accumulated::accumulated_json;
use crate::core::codes::{Coded, ErrorCode};
use crate::core::config::{Project, Solution, CONFIG_FILE};
use crate::core::datashape::{self, Aspect, Field};
use crate::core::datatable;
use crate::core::lock::WorkspaceLock;
use crate::core::mashup::authoring::parse_visibility;
use crate::core::mashup::templates::Visibility;
use crate::core::refs;
use crate::core::scan::{self, escape_attribute as escape, IllegalXmlChar};
use crate::core::transaction::{Transaction, TransactionError};
use crate::core::types;
use crate::core::workspace;
use base64::Engine;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub(crate) mod ai;
mod directory;
mod notification;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Project,
    Group,
    Role,
    PermissionGroup,
    ThingGroup,
    Notification,
    NotificationContent,
    DirectoryService,
    Thing,
    ThingTemplate,
    ThingShape,
    DataShape,
    Timer,
    Scheduler,
    DataTable,
    Stream,
    ValueStream,
    Media,
    Style,
    State,
    Menu,
    Theme,
    Network,
    McpNamespace,
    AiAgent,
}

impl Kind {
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "project" => Self::Project,
            "group" => Self::Group,
            "role" => Self::Role,
            "permission-group" => Self::PermissionGroup,
            "thing-group" => Self::ThingGroup,
            "notification" => Self::Notification,
            "notification-content" => Self::NotificationContent,
            "directory-service" => Self::DirectoryService,
            "thing" => Self::Thing,
            "thing-template" => Self::ThingTemplate,
            "thing-shape" => Self::ThingShape,
            "data-shape" => Self::DataShape,
            "timer" => Self::Timer,
            "scheduler" => Self::Scheduler,
            "data-table" => Self::DataTable,
            "stream" => Self::Stream,
            "value-stream" => Self::ValueStream,
            "media" => Self::Media,
            "style" => Self::Style,
            "state" => Self::State,
            "menu" => Self::Menu,
            "theme" => Self::Theme,
            "network" => Self::Network,
            "mcp-namespace" => Self::McpNamespace,
            "ai-agent" => Self::AiAgent,
            _ => return None,
        })
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Group => "group",
            Self::Role => "role",
            Self::PermissionGroup => "permission-group",
            Self::ThingGroup => "thing-group",
            Self::Notification => "notification",
            Self::NotificationContent => "notification-content",
            Self::DirectoryService => "directory-service",
            Self::Thing => "thing",
            Self::ThingTemplate => "thing-template",
            Self::ThingShape => "thing-shape",
            Self::DataShape => "data-shape",
            Self::Timer => "timer",
            Self::Scheduler => "scheduler",
            Self::DataTable => "data-table",
            Self::Stream => "stream",
            Self::ValueStream => "value-stream",
            Self::Media => "media",
            Self::Style => "style",
            Self::State => "state",
            Self::Menu => "menu",
            Self::Theme => "theme",
            Self::Network => "network",
            Self::McpNamespace => "mcp-namespace",
            Self::AiAgent => "ai-agent",
        }
    }

    /// Whether the CLI grammar accepts this option for this entity kind.
    pub(crate) fn accepts_option(self, option: &str) -> bool {
        if matches!(option, "description" | "name" | "kind" | "dry_run") {
            return true;
        }
        if option == "project" {
            return self != Self::Project;
        }
        let options: &[&str] = match self {
            Self::Project => &["depends_on"],
            Self::ThingGroup => &["member"],
            Self::Notification => &["content", "event", "recipient"],
            Self::NotificationContent => &["handler", "handler_id", "field", "set"],
            Self::DirectoryService => &["type", "host", "port", "priority"],
            Self::Thing => &["visibility", "template", "shape", "value_stream"],
            Self::ThingTemplate => &["visibility", "base", "shape"],
            Self::ThingShape => &["visibility"],
            Self::DataShape => &["visibility", "base", "field"],
            Self::Timer => &[
                "visibility",
                "every",
                "run_as",
                "disabled",
                "then",
                "script",
            ],
            Self::Scheduler => &["visibility", "cron", "run_as", "disabled", "then", "script"],
            Self::DataTable => &["data_shape", "index"],
            Self::Stream => &["data_shape"],
            Self::Media => &["file"],
            Self::Style => &[
                "background",
                "foreground",
                "secondary_background",
                "line_color",
                "line_style",
                "line_thickness",
                "bold",
                "italic",
                "underline",
                "text_size",
                "image",
                "display_string",
            ],
            Self::State => &["type", "state"],
            Self::Menu => &["icon", "item", "default", "label"],
            Self::Theme => &["from", "tokens", "prop"],
            Self::McpNamespace => &[
                "tool",
                "service_resource",
                "file_resource",
                "prompt",
                "describe",
            ],
            Self::AiAgent => &[
                "namespace",
                "skill",
                "resolver",
                "taxonomy",
                "instructions",
                "instructions_file",
                "agent_description",
                "display_name",
            ],
            _ => &[],
        };
        options.contains(&option)
    }

    pub(crate) fn collection(self) -> &'static str {
        match self {
            Self::Project => "Projects",
            Self::Group => "Groups",
            Self::Role => "Roles",
            Self::PermissionGroup => "PermissionGroups",
            Self::ThingGroup => "ThingGroups",
            Self::Notification => "NotificationDefinitions",
            Self::NotificationContent => "NotificationContents",
            Self::DirectoryService => "DirectoryServices",
            Self::Thing
            | Self::Timer
            | Self::Scheduler
            | Self::DataTable
            | Self::Stream
            | Self::ValueStream => "Things",
            Self::ThingTemplate => "ThingTemplates",
            Self::ThingShape => "ThingShapes",
            Self::DataShape => "DataShapes",
            Self::Media => "MediaEntities",
            Self::Style => "StyleDefinitions",
            Self::State => "StateDefinitions",
            Self::Menu => "Menus",
            Self::Theme => "StyleThemes",
            Self::Network => "Networks",
            Self::McpNamespace => "MCPNamespaces",
            Self::AiAgent => "AIAgents",
        }
    }
}

#[derive(Clone, Debug)]
pub struct NewRequest {
    pub kind: Kind,
    pub name: String,
    pub project: Option<String>,
    pub description: String,
    pub visibility: Vec<String>,
    pub template: Option<String>,
    pub shapes: Vec<String>,
    pub value_stream: Option<String>,
    pub base: Option<String>,
    pub fields: Vec<String>,
    pub members: Vec<String>,
    pub contents: Vec<String>,
    pub events: Vec<String>,
    pub recipients: Vec<String>,
    pub handler: Option<String>,
    pub handler_id: Option<String>,
    pub sets: Vec<String>,
    pub directory_type: Option<String>,
    pub server: Option<String>,
    pub port: Option<String>,
    pub priority: Option<String>,
    pub every: Option<String>,
    pub cron: Option<String>,
    pub run_as: Option<String>,
    pub disabled: bool,
    pub then: Option<String>,
    pub script: Option<PathBuf>,
    pub data_shape: Option<String>,
    pub indexes: Vec<String>,
    pub file: Option<PathBuf>,
    pub background: Option<String>,
    pub foreground: Option<String>,
    pub secondary_background: Option<String>,
    pub line_color: Option<String>,
    pub line_style: Option<String>,
    pub line_thickness: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub text_size: Option<String>,
    pub image: Option<String>,
    pub display_string: Option<String>,
    pub state_type: Option<String>,
    pub states: Vec<String>,
    pub items: Vec<String>,
    pub default: bool,
    pub label: Option<String>,
    pub from: Option<String>,
    pub props: Vec<String>,
    pub tokens: Option<String>,
    pub depends_on: Vec<String>,
    /// mcp-namespace: `name=Provider.Service` tools, service and file resources, `name=text` prompts.
    pub tools: Vec<String>,
    pub service_resources: Vec<String>,
    pub file_resources: Vec<String>,
    pub prompts: Vec<String>,
    /// mcp-namespace: `name=text` descriptions for its tools, resources and prompts.
    pub describe: Vec<String>,
    /// ai-agent: `Namespace[=item,...]`, `Repository:/path` skills, the hierarchy resolver,
    /// `TemplateOrShape[=aliases]` taxonomy rows and the system prompt.
    pub namespaces: Vec<String>,
    pub skills: Vec<String>,
    pub resolver: Option<String>,
    pub taxonomy: Vec<String>,
    pub instructions: Option<String>,
    pub instructions_file: Option<PathBuf>,
    pub agent_description: Option<String>,
    pub display_name: Option<String>,
    pub(crate) theme_content: Option<String>,
    /// Base64 media content read once during planning, so rendering never touches the file.
    pub(crate) media_encoded: Option<String>,
}

impl NewRequest {
    /// A request for `kind` named `name` with nothing else set.
    pub fn blank(kind: Kind, name: &str) -> Self {
        NewRequest {
            kind,
            name: name.into(),
            project: None,
            description: String::new(),
            visibility: Vec::new(),
            template: None,
            shapes: Vec::new(),
            value_stream: None,
            base: None,
            fields: Vec::new(),
            members: Vec::new(),
            contents: Vec::new(),
            events: Vec::new(),
            recipients: Vec::new(),
            handler: None,
            handler_id: None,
            sets: Vec::new(),
            directory_type: None,
            server: None,
            port: None,
            priority: None,
            every: None,
            cron: None,
            run_as: None,
            disabled: false,
            then: None,
            script: None,
            data_shape: None,
            indexes: Vec::new(),
            file: None,
            background: None,
            foreground: None,
            secondary_background: None,
            line_color: None,
            line_style: None,
            line_thickness: None,
            bold: false,
            italic: false,
            underline: false,
            text_size: None,
            image: None,
            display_string: None,
            state_type: None,
            states: Vec::new(),
            items: Vec::new(),
            default: false,
            label: None,
            from: None,
            props: Vec::new(),
            tokens: None,
            depends_on: Vec::new(),
            tools: Vec::new(),
            service_resources: Vec::new(),
            file_resources: Vec::new(),
            prompts: Vec::new(),
            describe: Vec::new(),
            namespaces: Vec::new(),
            skills: Vec::new(),
            resolver: None,
            taxonomy: Vec::new(),
            instructions: None,
            instructions_file: None,
            agent_description: None,
            display_name: None,
            theme_content: None,
            media_encoded: None,
        }
    }
}

#[derive(Debug)]
pub struct Plan {
    pub request: NewRequest,
    pub project: String,
    pub(crate) theme_props: Option<Vec<Value>>,
    pub(crate) entity_path: PathBuf,
    pub(crate) entity: Vec<u8>,
    pub(crate) sidecars: Vec<(PathBuf, Vec<u8>)>,
    pub(crate) duration_ms: Option<u64>,
    pub cron: Option<String>,
    pub script: Option<String>,
    pub(crate) config_before: Option<String>,
    pub(crate) config_after: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum NewError {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Unknown(String),
    #[error("{0}")]
    Exists(String),
    #[error("{0}")]
    Write(TransactionError),
}

impl From<IllegalXmlChar> for NewError {
    fn from(error: IllegalXmlChar) -> Self {
        Self::Invalid(error.to_string())
    }
}

impl Coded for NewError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Invalid(_) => ErrorCode::InvalidArguments,
            Self::Unknown(_) => ErrorCode::UnknownEntity,
            Self::Exists(_) => ErrorCode::AlreadyExists,
            Self::Write(error) => error.code(),
        }
    }
}

pub(crate) fn project<'a>(
    solution: &'a Solution,
    requested: &Option<String>,
    kind: Kind,
) -> Result<&'a Project, NewError> {
    let project = match requested {
        Some(name) => solution
            .project(name)
            .ok_or_else(|| NewError::Unknown(format!("twaco.toml declares no project {name}")))?,
        None => match solution.projects.as_slice() {
            [only] => only,
            _ => return Err(NewError::Invalid("name the project with --project".into())),
        },
    };
    if !project.collections.is_empty()
        && !project.collections.iter().any(|c| c == kind.collection())
    {
        return Err(NewError::Invalid(format!(
            "project {} keeps only {}; add {} to its collections first",
            project.name,
            project.collections.join(", "),
            kind.collection()
        )));
    }
    Ok(project)
}

fn entity_exists(solution: &Solution, collection: &str, name: &str) -> bool {
    workspace::entities(solution)
        .iter()
        .any(|entry| entry.info.collection == collection && entry.info.name == name)
}

fn project_version(solution: &Solution, name: &str) -> String {
    let Some(file) = entity_file(solution, "Projects", name) else {
        return "1.0.0".into();
    };
    let Ok(source) = std::fs::read_to_string(file.path) else {
        return "1.0.0".into();
    };
    source
        .find("packageVersion=\"")
        .and_then(|start| {
            let value = &source[start + "packageVersion=\"".len()..];
            value.find('"').map(|end| value[..end].to_string())
        })
        .filter(|version| !version.is_empty())
        .unwrap_or_else(|| "1.0.0".into())
}

fn platform_has(solution: &Solution, kind: &str, name: &str) -> bool {
    types::cached_platform(solution).is_some_and(|platform| match kind {
        "ThingTemplates" => platform.templates.contains_key(name),
        "ThingShapes" => platform.shapes.contains_key(name),
        _ => false,
    })
}

fn known_entity(solution: &Solution, collection: &str, name: &str) -> bool {
    // GenericThing is the root of every platform Thing chain and is available even before a
    // repository has fetched its optional platform cache.
    (collection == "ThingTemplates" && name == "GenericThing")
        || entity_exists(solution, collection, name)
        || platform_has(solution, collection, name)
        || collection == "ThingTemplates"
            && crate::core::extension_source::templates(solution).contains_key(name)
}

fn entity_file(solution: &Solution, collection: &str, name: &str) -> Option<workspace::EntityFile> {
    workspace::entities(solution)
        .into_iter()
        .find(|entry| entry.info.collection == collection && entry.info.name == name)
}

fn entity_content(path: &Path) -> Result<String, NewError> {
    let source = std::fs::read_to_string(path)
        .map_err(|error| NewError::Invalid(format!("{}: {error}", path.display())))?;
    let start = source
        .find("<content>")
        .ok_or_else(|| NewError::Invalid(format!("{} has no content", path.display())))?
        + "<content>".len();
    let end = source[start..]
        .find("</content>")
        .map(|end| start + end)
        .ok_or_else(|| NewError::Invalid(format!("{} has unclosed content", path.display())))?;
    let content = &source[start..end];
    Ok(crate::core::scan::content_text(content.as_bytes())
        .unwrap_or_else(|| content.trim().to_string())
        .trim()
        .to_string())
}

fn refuse_file_on_the_way(root: &Path, path: &Path) -> Result<(), NewError> {
    for folder in path.ancestors().skip(1) {
        if folder == root {
            break;
        }
        if folder
            .symlink_metadata()
            .is_ok_and(|metadata| !metadata.is_dir())
        {
            return Err(NewError::Exists(format!(
                "{} is a file where the new entity needs a folder",
                folder.display()
            )));
        }
    }
    Ok(())
}

/// A timer's `--every` as milliseconds: a duration (`500ms`, `30s`, `5m`, `1h30m`), or a bare
/// whole number of milliseconds, which is how ThingWorx stores it.
pub(crate) fn parse_duration(text: &str) -> Result<u64, NewError> {
    let bare = text.trim().parse::<u64>().ok().filter(|ms| *ms > 0);
    bare.or_else(|| crate::core::duration::positive_ms(text))
        .ok_or_else(|| {
            NewError::Invalid(format!(
                "--every must be a positive duration such as 500ms, 30s, 5m, 1h or 1h30m, not {:?}",
                text.trim()
            ))
        })
}

pub(crate) fn validate_cron(text: &str) -> Result<String, NewError> {
    let fields = text.split_whitespace().count();
    if !(fields == 6 || fields == 7) {
        return Err(NewError::Invalid(
            "--cron must have six or seven Quartz fields".into(),
        ));
    }
    Ok(text.to_string())
}

pub(super) fn parse_fields(values: &[String]) -> Result<Vec<Field>, NewError> {
    if values.is_empty() {
        return Err(NewError::Invalid(
            "a data-shape needs at least one --field name:TYPE[:primary] (name:INFOTABLE:DataShape for a nested table)".into(),
        ));
    }
    let mut names = BTreeSet::new();
    let known: BTreeSet<&str> = super::edit::BASE_TYPES.into_iter().collect();
    values.iter().enumerate().map(|(index, value)| {
        let mut parts: Vec<&str> = value.split(':').collect();
        let primary = parts.len() > 2 && parts.last() == Some(&"primary");
        if primary {
            parts.pop();
        }
        // An INFOTABLE field may name its DataShape: `rows:INFOTABLE:Row_DS[:primary]`.
        let shape = match parts.as_slice() {
            [_, "INFOTABLE", shape] if !shape.is_empty() => Some(*shape),
            [_, _] => None,
            _ => return Err(NewError::Invalid(format!("--field {value:?} must be name:TYPE[:primary], or name:INFOTABLE:DataShape[:primary], using a known base type"))),
        };
        if parts[0].is_empty() || !known.contains(parts[1]) {
            return Err(NewError::Invalid(format!("--field {value:?} must be name:TYPE[:primary], or name:INFOTABLE:DataShape[:primary], using a known base type")));
        }
        if !names.insert(parts[0].to_string()) { return Err(NewError::Invalid(format!("data-shape field {} is listed more than once", parts[0]))); }
        let mut aspects = BTreeMap::new();
        if let Some(shape) = shape {
            aspects.insert("dataShape".into(), Aspect::Text(shape.into()));
        }
        aspects.insert("isPrimaryKey".into(), Aspect::Bool(primary));
        Ok(Field { name: parts[0].into(), base_type: parts[1].into(), ordinal: (index + 1).to_string(), description: String::new(), aspects })
    }).collect()
}

pub(super) fn field_xml(field: &Field) -> Result<String, IllegalXmlChar> {
    Ok(format!("                <FieldDefinition\n{}                 aspect.isPrimaryKey=\"{}\"\n                 baseType=\"{}\"\n                 description=\"{}\"\n                 name=\"{}\"\n                 ordinal=\"{}\"></FieldDefinition>\n", match field.aspects.get("dataShape") { Some(Aspect::Text(shape)) => format!("                 aspect.dataShape=\"{}\"\n", escape(shape)?), _ => String::new() }, if field.aspects.get("isPrimaryKey") == Some(&Aspect::Bool(true)) { "true" } else { "false" }, field.base_type, escape(&field.description)?, escape(&field.name)?, field.ordinal))
}

fn permissions(visibility: &[Visibility]) -> Result<String, IllegalXmlChar> {
    let mut out = String::from("            <VisibilityPermissions>\n                <Visibility>");
    for visibility in visibility {
        out.push_str(&format!("\n                    <Principal\n                     isPermitted=\"true\"\n                     name=\"{}\"\n                     type=\"{}\"></Principal>", escape(&visibility.name)?, visibility.kind));
    }
    if visibility.is_empty() {
        out.push_str("</Visibility>\n            </VisibilityPermissions>");
    } else {
        out.push_str("\n                </Visibility>\n            </VisibilityPermissions>");
    }
    Ok(out)
}

fn common_tail(visibility: &[Visibility]) -> Result<String, IllegalXmlChar> {
    Ok(format!("            <avatar></avatar>\n            <DesignTimePermissions>\n                <Create></Create>\n                <Read></Read>\n                <Update></Update>\n                <Delete></Delete>\n                <Metadata></Metadata>\n            </DesignTimePermissions>\n            <RunTimePermissions></RunTimePermissions>\n{}\n            <ConfigurationTableDefinitions></ConfigurationTableDefinitions>\n            <ConfigurationTables></ConfigurationTables>", permissions(visibility)?))
}

/// The source-control envelope that opens a new entity file.
pub(crate) fn header(collection: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Entities\n majorVersion=\"10\"\n minorVersion=\"1\"\n universal=\"password\">\n    <{collection}>\n")
}
pub(crate) fn footer(collection: &str) -> String {
    format!("    </{collection}>\n</Entities>\n")
}

/// A new entity's file: the envelope `entity new` writes around the entity, already laid out.
pub(crate) fn document(collection: &str, laid_out: &[u8]) -> Vec<u8> {
    // The envelope takes the entity's line endings: a server export is CRLF throughout.
    let crlf = laid_out.windows(2).any(|pair| pair == b"\r\n");
    let lines = |text: String| {
        if crlf {
            text.replace('\n', "\r\n")
        } else {
            text
        }
    };
    [
        lines(header(collection)).as_bytes(),
        b"        ",
        laid_out,
        lines("\n".to_string()).as_bytes(),
        lines(footer(collection)).as_bytes(),
    ]
    .concat()
}

/// One `<ImplementedShape>`, as written at 16 spaces.
pub(crate) fn implemented_shape_xml(shape: &str) -> Result<String, IllegalXmlChar> {
    Ok(format!(
        "                <ImplementedShape\n                 name=\"{}\"\n                 type=\"ThingShape\"></ImplementedShape>",
        escape(shape)?
    ))
}

fn shapes(shapes: &[String]) -> Result<String, IllegalXmlChar> {
    let mut out = String::from("            <ImplementedShapes>");
    for shape in shapes {
        out.push('\n');
        out.push_str(&implemented_shape_xml(shape)?);
    }
    out.push_str("\n            </ImplementedShapes>");
    Ok(out)
}

/// One script `<Subscription>`, as written at 20 spaces. `source` empty is the entity itself.
pub(crate) fn subscription_xml(
    name: &str,
    event: &str,
    source: &str,
    source_property: &str,
    code: &str,
) -> Result<String, IllegalXmlChar> {
    let (name, event) = (escape(name)?, escape(event)?);
    let (source, source_property) = (escape(source)?, escape(source_property)?);
    Ok(format!("                    <Subscription\n                     description=\"\"\n                     enabled=\"true\"\n                     eventName=\"{event}\"\n                     name=\"{name}\"\n                     source=\"{source}\"\n                     sourceProperty=\"{source_property}\"\n                     sourceType=\"Thing\">\n{}\n                    </Subscription>", subscription_implementation(&name, code)))
}

pub(crate) fn subscription_v2_xml(
    name: &str,
    events: &[(String, &str, &str, &str)],
    stateful: bool,
    distributed: bool,
    code: &str,
) -> Result<String, IllegalXmlChar> {
    let name = escape(name)?;
    let mut out = format!("                    <Subscription\n                     aspect.isDistributed=\"{distributed}\"\n                     aspect.isStateful=\"{stateful}\"\n                     description=\"\"\n                     enabled=\"true\"\n                     name=\"{name}\"\n                     version=\"2\">\n{}\n                        <Events>", subscription_implementation(&name, code));
    for (alias, event, source, property) in events {
        out.push_str(&format!("\n                            <Event alias=\"{}\" eventName=\"{}\" source=\"{}\" sourceProperty=\"{}\" sourceType=\"Thing\"/>", escape(alias)?, escape(event)?, escape(source)?, escape(property)?));
    }
    out.push_str("\n                        </Events>\n                    </Subscription>");
    Ok(out)
}

fn subscription_implementation(name: &str, code: &str) -> String {
    format!("                        <ServiceImplementation\n                         description=\"\"\n                         handlerName=\"Script\"\n                         name=\"{name}\">\n                            <ConfigurationTables>\n                                <ConfigurationTable\n                                 dataShapeName=\"\"\n                                 description=\"\"\n                                 isMultiRow=\"false\"\n                                 name=\"Script\"\n                                 ordinal=\"0\">\n                                    <DataShape>\n                                        <FieldDefinitions>\n                                            <FieldDefinition\n                                             baseType=\"STRING\"\n                                             description=\"code\"\n                                             name=\"code\"\n                                             ordinal=\"0\"></FieldDefinition>\n                                        </FieldDefinitions>\n                                    </DataShape>\n                                    <Rows>\n                                        <Row>\n                                            <code>{}</code>\n                                        </Row>\n                                    </Rows>\n                                </ConfigurationTable>\n                            </ConfigurationTables>\n                        </ServiceImplementation>", cdata(code))
}

fn local_shape(subscription: Option<(&str, &str, &str)>) -> Result<String, IllegalXmlChar> {
    let mut out = String::from("            <ThingShape>\n                <PropertyDefinitions></PropertyDefinitions>\n                <ServiceDefinitions></ServiceDefinitions>\n                <EventDefinitions></EventDefinitions>\n                <ServiceMappings></ServiceMappings>\n                <ServiceImplementations></ServiceImplementations>\n                <Subscriptions>");
    if let Some((event, name, code)) = subscription {
        out.push('\n');
        out.push_str(&subscription_xml(name, event, "", "", code)?);
    }
    out.push_str("\n                </Subscriptions>\n            </ThingShape>");
    Ok(out)
}

fn scheduler_settings(kind: Kind, enabled: bool, run_as: &str, value: &str) -> String {
    let (field, description, default, element) = match kind {
        Kind::Timer => ("updateRate", "Update rate", "60000.0", "NUMBER"),
        Kind::Scheduler => (
            "schedule",
            "Execution Schedule (Cron String)",
            "0 0/1 * * * ?",
            "SCHEDULE",
        ),
        _ => unreachable!(),
    };
    let value = if kind == Kind::Scheduler {
        cdata(value)
    } else {
        value.into()
    };
    format!("            <ConfigurationTables>\n                <ConfigurationTable\n                 dataShapeName=\"\"\n                 description=\"General Settings\"\n                 isHidden=\"true\"\n                 isMultiRow=\"false\"\n                 name=\"Settings\"\n                 ordinal=\"0\">\n                    <DataShape>\n                        <FieldDefinitions>\n                            <FieldDefinition\n                             aspect.defaultValue=\"true\"\n                             baseType=\"BOOLEAN\"\n                             description=\"Automatically enable {} on startup\"\n                             name=\"enabled\"\n                             ordinal=\"0\"></FieldDefinition>\n                            <FieldDefinition\n                             baseType=\"USERNAME\"\n                             description=\"User context in which to run event handlers\"\n                             name=\"runAsUser\"\n                             ordinal=\"0\"></FieldDefinition>\n                            <FieldDefinition\n                             aspect.defaultValue=\"{}\"\n                             baseType=\"{}\"\n                             description=\"{}\"\n                             name=\"{}\"\n                             ordinal=\"0\"></FieldDefinition>\n                        </FieldDefinitions>\n                    </DataShape>\n                    <Rows>\n                        <Row>\n                            <enabled>{enabled}</enabled>\n                            <runAsUser>{}</runAsUser>\n                            <{}>{value}</{}>\n                        </Row>\n                    </Rows>\n                </ConfigurationTable>\n            </ConfigurationTables>", kind.word(), default, element, description, field, cdata(run_as), field, field)
}

pub(crate) fn cdata(value: &str) -> String {
    String::from_utf8(scan::render_cdata(value.as_bytes())).expect("CDATA framing is UTF-8")
}

fn plain_entity(
    kind: &str,
    tag: &str,
    request: &NewRequest,
    project: &str,
    body: &str,
) -> Result<String, IllegalXmlChar> {
    Ok(format!("{}        <{tag}\n         description=\"{}\"\n         documentationContent=\"\"\n         homeMashup=\"\"\n         name=\"{}\"\n         projectName=\"{project}\"\n         tags=\"\">\n{}\n{body}\n        </{tag}>\n{}", header(kind), escape(&request.description)?, escape(&request.name)?, common_tail(&[])?, footer(kind)))
}

fn data_thing_settings(
    provider: &str,
    data_shape: Option<&str>,
    fields: &[Field],
    indexes: &[(String, String)],
) -> String {
    let settings = data_shape.map(|shape| format!("\n                <ConfigurationTable\n                 dataShapeName=\"\"\n                 description=\"Data Shape Configuration\"\n                 isMultiRow=\"false\"\n                 name=\"Settings\"\n                 ordinal=\"0\">\n                    <DataShape><FieldDefinitions><FieldDefinition\n                     aspect.friendlyName=\"Data Shape\"\n                     baseType=\"DATASHAPENAME\"\n                     description=\"Data shape\"\n                     name=\"dataShape\"\n                     ordinal=\"0\"></FieldDefinition></FieldDefinitions></DataShape>\n                    <Rows><Row><accumulatedDataShape><json>{}</json></accumulatedDataShape><dataShape>{}</dataShape></Row></Rows>\n                </ConfigurationTable>", cdata(&accumulated_json(fields)), cdata(shape))).unwrap_or_default();
    let index_table = if provider == "DataTable" {
        let rows: String = indexes.iter().map(|(name, fields)| format!("\n                        <Row><fieldNames>{}</fieldNames><name>{}</name></Row>", cdata(fields), cdata(name))).collect();
        format!("\n                <ConfigurationTable\n                 dataShapeName=\"\"\n                 description=\"Index Settings\"\n                 isMultiRow=\"true\"\n                 name=\"Indexes\"\n                 ordinal=\"1\">\n                    <DataShape><FieldDefinitions><FieldDefinition\n                     aspect.friendlyName=\"Index Field Names\"\n                     baseType=\"STRING\"\n                     description=\"Index fields\"\n                     name=\"fieldNames\"\n                     ordinal=\"1\"></FieldDefinition><FieldDefinition\n                     aspect.friendlyName=\"Index Name\"\n                     baseType=\"STRING\"\n                     description=\"Index name\"\n                     name=\"name\"\n                     ordinal=\"0\"></FieldDefinition></FieldDefinitions></DataShape>\n                    <Rows>{rows}\n                    </Rows>\n                </ConfigurationTable>")
    } else {
        String::new()
    };
    let performance = match provider {
        "DataTable" => "Data Table",
        "Stream" => "Stream",
        _ => "Value Stream",
    };
    format!("            <ConfigurationTables>\n                <ConfigurationTable\n                 dataShapeName=\"\"\n                 description=\"Data Thing Configuration\"\n                 isMultiRow=\"false\"\n                 name=\"DataThingSettings\"\n                 ordinal=\"0\">\n                    <DataShape><FieldDefinitions><FieldDefinition\n                     baseType=\"STRING\"\n                     description=\"Persistence Provider Name\"\n                     name=\"persistenceProvider\"\n                     ordinal=\"0\"></FieldDefinition></FieldDefinitions></DataShape>\n                    <Rows><Row><persistenceProvider><![CDATA[ThingworxPersistenceProvider]]></persistenceProvider></Row></Rows>\n                </ConfigurationTable>{settings}{index_table}\n                <ConfigurationTable\n                 dataShapeName=\"\"\n                 description=\"Configurable options to tune {performance} performance\"\n                 isMultiRow=\"false\"\n                 name=\"PersistenceProviderCustomSettings\"\n                 ordinal=\"2\">\n                    <DataShape><FieldDefinitions><FieldDefinition\n                     aspect.friendlyName=\"Persistence Provider Custom Settings Table\"\n                     baseType=\"INFOTABLE\"\n                     description=\"Persistence Provider Custom Config Table\"\n                     name=\"customConfigTable\"\n                     ordinal=\"0\"></FieldDefinition></FieldDefinitions></DataShape>\n                    <Rows><Row><customConfigTable><infoTable><DataShape><FieldDefinitions></FieldDefinitions></DataShape><Rows></Rows></infoTable></customConfigTable></Row></Rows>\n                </ConfigurationTable>\n            </ConfigurationTables>")
}

fn shape_fields(solution: &Solution, shape: &str) -> Result<Vec<Field>, NewError> {
    let file = entity_file(solution, "DataShapes", shape)
        .ok_or_else(|| NewError::Unknown(format!("no DataShape {shape} in the solution")))?;
    let src = std::fs::read(&file.path)
        .map_err(|error| NewError::Invalid(format!("{}: {error}", file.path.display())))?;
    datashape::extract(&src).map_err(|error| NewError::Invalid(error.to_string()))
}

fn data_thing(
    request: &NewRequest,
    project: &str,
    template: &str,
    settings: String,
) -> Result<String, IllegalXmlChar> {
    Ok(format!("{}        <Thing\n         aspect.isSystemObject=\"false\"\n         description=\"{}\"\n         documentationContent=\"\"\n         effectiveThingPackage=\"{}Thing\"\n         enabled=\"true\"\n         homeMashup=\"\"\n         identifier=\"\"\n         inheritedValueStream=\"\"\n         name=\"{}\"\n         projectName=\"{project}\"\n         published=\"false\"\n         tags=\"\"\n         thingTemplate=\"{template}\"\n         valueStream=\"\">\n{}\n{settings}\n{}\n            <PropertyBindings></PropertyBindings>\n            <RemotePropertyBindings></RemotePropertyBindings>\n            <RemoteServiceBindings></RemoteServiceBindings>\n            <RemoteEventBindings></RemoteEventBindings>\n            <AlertConfigurations></AlertConfigurations>\n            <ImplementedShapes></ImplementedShapes>\n            <ThingProperties></ThingProperties>\n        </Thing>\n{}", header("Things"), escape(&request.description)?, template, escape(&request.name)?, common_tail(&[])?.strip_suffix("\n            <ConfigurationTables></ConfigurationTables>").unwrap(), local_shape(None)?, footer("Things")))
}

fn media_xml(
    request: &NewRequest,
    project: &str,
    media_encoded: &str,
) -> Result<String, IllegalXmlChar> {
    let tables = "            <ConfigurationTables>\n                <ConfigurationTable dataShapeName=\"\" description=\"Use Existing Flow Configuration\" isMultiRow=\"false\" name=\"UseExistingFlowConfiguration\" ordinal=\"0\"><DataShape><FieldDefinitions><FieldDefinition aspect.friendlyName=\"Connector Name\" baseType=\"STRING\" description=\"Connector Name\" name=\"connectorName\" ordinal=\"0\"></FieldDefinition><FieldDefinition aspect.friendlyName=\"Ignore SSL Errors\" baseType=\"BOOLEAN\" description=\"Ignore SSL errors\" name=\"ignoreSSLErrors\" ordinal=\"1\"></FieldDefinition></FieldDefinitions></DataShape><Rows><Row><connectorName></connectorName><ignoreSSLErrors>false</ignoreSSLErrors></Row></Rows></ConfigurationTable>\n                <ConfigurationTable dataShapeName=\"\" description=\"Content Source Connection information\" isMultiRow=\"false\" name=\"ContentSourceConnectionInformation\" ordinal=\"1\"><DataShape><FieldDefinitions><FieldDefinition aspect.defaultValue=\"none\" aspect.friendlyName=\"AuthenticationType\" aspect.selectOptions=\"none:none|basic:basic|SSO:SSO|OAuthM2M:OAuthM2M|SessionUser:SessionUser\" baseType=\"STRING\" description=\"Authentication type\" name=\"authenticationType\" ordinal=\"4\"></FieldDefinition><FieldDefinition aspect.friendlyName=\"AuthorizationServerID\" baseType=\"STRING\" description=\"Authorization Server ID\" name=\"authorizationServerId\" ordinal=\"7\"></FieldDefinition><FieldDefinition aspect.friendlyName=\"Dynamic Content\" baseType=\"BOOLEAN\" description=\"Display dynamic content from external URL\" name=\"dynamicContent\" ordinal=\"0\"></FieldDefinition><FieldDefinition aspect.friendlyName=\"Headers To Forward on POSTs\" baseType=\"STRING\" description=\"Headers to forward on dynamic content using POST\" name=\"HeadersToForward\" ordinal=\"9\"></FieldDefinition><FieldDefinition aspect.friendlyName=\"Ignore SSL Errors\" baseType=\"BOOLEAN\" description=\"Ignore SSL errors\" name=\"ignoreSSLErrors\" ordinal=\"2\"></FieldDefinition><FieldDefinition aspect.friendlyName=\"DoNotCache-CacheControl-ResponseHeader\" baseType=\"BOOLEAN\" description=\"enable No-Cache Header to initiate a clean load dynamic content\" name=\"noCacheHeaderCheckbox\" ordinal=\"10\"></FieldDefinition><FieldDefinition aspect.friendlyName=\"AuthPassword\" baseType=\"PASSWORD\" description=\"Password for basic authentication\" name=\"password\" ordinal=\"6\"></FieldDefinition><FieldDefinition aspect.friendlyName=\"TestConnectionURL\" baseType=\"STRING\" description=\"The URL to test the connection\" name=\"testUrl\" ordinal=\"8\"></FieldDefinition><FieldDefinition aspect.defaultValue=\"60.0\" aspect.friendlyName=\"Timeout\" baseType=\"NUMBER\" description=\"Timeout\" name=\"timeout\" ordinal=\"3\"></FieldDefinition><FieldDefinition aspect.friendlyName=\"URL\" baseType=\"STRING\" description=\"The URL to the content source\" name=\"url\" ordinal=\"1\"></FieldDefinition><FieldDefinition aspect.friendlyName=\"AuthUsername\" baseType=\"STRING\" description=\"Username for basic authentication\" name=\"userId\" ordinal=\"5\"></FieldDefinition></FieldDefinitions></DataShape><Rows><Row><HeadersToForward></HeadersToForward><authenticationType><![CDATA[none]]></authenticationType><authorizationServerId></authorizationServerId><dynamicContent>false</dynamicContent><ignoreSSLErrors>false</ignoreSSLErrors><noCacheHeaderCheckbox>false</noCacheHeaderCheckbox><password></password><testUrl></testUrl><timeout>60.0</timeout><url></url><userId></userId></Row></Rows></ConfigurationTable>\n                <ConfigurationTable dataShapeName=\"\" description=\"List of authorization server scopes\" isMultiRow=\"true\" name=\"AuthorizationServerScopesSettings\" ordinal=\"2\"><DataShape><FieldDefinitions><FieldDefinition baseType=\"STRING\" description=\"A single scope for the authorization server.\" name=\"scope\" ordinal=\"0\"></FieldDefinition></FieldDefinitions></DataShape><Rows></Rows></ConfigurationTable>\n                <ConfigurationTable dataShapeName=\"\" description=\"SSL Connection Configuration\" isMultiRow=\"false\" name=\"SSLConnectionConfiguration\" ordinal=\"3\"><DataShape><FieldDefinitions><FieldDefinition aspect.friendlyName=\"SSLKeyStorePassword\" baseType=\"PASSWORD\" description=\"SSL Keystore Password\" name=\"SSLKeyStorePassword\" ordinal=\"2\"></FieldDefinition><FieldDefinition aspect.friendlyName=\"SSLKeyStorePath\" baseType=\"STRING\" description=\"Absolute path to the client SSL keystore\" name=\"SSLKeyStorePath\" ordinal=\"1\"></FieldDefinition><FieldDefinition aspect.friendlyName=\"SSLTrustStorePassword\" baseType=\"PASSWORD\" description=\"SSL Truststore Password\" name=\"SSLTrustStorePassword\" ordinal=\"4\"></FieldDefinition><FieldDefinition aspect.friendlyName=\"SSLTrustStorePath\" baseType=\"STRING\" description=\"Absolute path to the SSL client truststore\" name=\"SSLTrustStorePath\" ordinal=\"3\"></FieldDefinition></FieldDefinitions></DataShape><Rows><Row><SSLKeyStorePassword></SSLKeyStorePassword><SSLKeyStorePath></SSLKeyStorePath><SSLTrustStorePassword></SSLTrustStorePassword><SSLTrustStorePath></SSLTrustStorePath></Row></Rows></ConfigurationTable>\n                <ConfigurationTable dataShapeName=\"\" description=\"Session User Configuration\" isMultiRow=\"false\" name=\"SessionUserConfigurationTable\" ordinal=\"4\"><DataShape><FieldDefinitions><FieldDefinition aspect.friendlyName=\"SessionUserQueryParameter\" baseType=\"STRING\" description=\"Session User Query Parameter\" name=\"SessionUserQueryParameter\" ordinal=\"1\"></FieldDefinition></FieldDefinitions></DataShape><Rows><Row><SessionUserQueryParameter></SessionUserQueryParameter></Row></Rows></ConfigurationTable>\n            </ConfigurationTables>";
    let common_tail = common_tail(&[])?;
    let common = common_tail
        .strip_suffix("\n            <ConfigurationTables></ConfigurationTables>")
        .unwrap();
    let content = cdata(media_encoded);
    Ok(format!("{}        <MediaEntity description=\"{}\" documentationContent=\"\" homeMashup=\"\" name=\"{}\" projectName=\"{project}\" tags=\"\">\n{common}\n{tables}\n            <content>{content}</content>\n        </MediaEntity>\n{}", header("MediaEntities"), escape(&request.description)?, escape(&request.name)?, footer("MediaEntities")))
}

fn style_content(request: &NewRequest) -> String {
    jackson_pretty(&style_value(request))
}

fn style_value(request: &NewRequest) -> Value {
    let value = |option: &Option<String>| {
        option
            .as_deref()
            .map(|item| color(item).expect("validated color"))
            .unwrap_or_default()
    };
    json!({
        "backgroundColor": value(&request.background),
        "displayString": request.display_string.as_deref().unwrap_or(""),
        "fontEmphasisBold": request.bold,
        "fontEmphasisItalic": request.italic,
        "fontEmphasisUnderline": request.underline,
        "foregroundColor": value(&request.foreground),
        "image": request.image.as_deref().unwrap_or(""),
        "lineColor": value(&request.line_color),
        "lineStyle": request.line_style.as_deref().unwrap_or("solid"),
        "lineThickness": serde_json::from_str::<Value>(
            request.line_thickness.as_deref().unwrap_or("1"),
        )
        .expect("validated line thickness"),
        "secondaryBackgroundColor": value(&request.secondary_background),
        "textSize": request.text_size.as_deref().unwrap_or("normal"),
    })
}

/// Render JSON as the layout written by ThingWorx's Jackson exporter.
///
/// `serde_json` preserves object insertion order here, retaining a source theme's custom keys.
pub(crate) fn jackson_pretty(value: &Value) -> String {
    fn write(value: &Value, level: usize, out: &mut String) {
        match value {
            Value::Object(object) => {
                out.push('{');
                if !object.is_empty() {
                    out.push('\n');
                    for (index, (key, value)) in object.iter().enumerate() {
                        out.push_str(&"  ".repeat(level + 1));
                        out.push_str(&serde_json::to_string(key).unwrap());
                        out.push_str(" : ");
                        write(value, level + 1, out);
                        if index + 1 != object.len() {
                            out.push(',');
                        }
                        out.push('\n');
                    }
                    out.push_str(&"  ".repeat(level));
                }
                out.push('}');
            }
            Value::Array(array) if array.is_empty() => out.push_str("[ ]"),
            Value::Array(array) => {
                out.push_str("[ ");
                for (index, value) in array.iter().enumerate() {
                    write(value, level, out);
                    if index + 1 != array.len() {
                        out.push_str(", ");
                    }
                }
                out.push_str(" ]");
            }
            value => out.push_str(&serde_json::to_string(value).unwrap()),
        }
    }

    let mut out = String::new();
    write(value, 0, &mut out);
    out
}

pub(crate) fn color(value: &str) -> Result<String, NewError> {
    if let Some(hex) = value.strip_prefix('#') {
        if hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Ok(format!(
                "rgba({},{},{},1)",
                u8::from_str_radix(&hex[0..2], 16).unwrap(),
                u8::from_str_radix(&hex[2..4], 16).unwrap(),
                u8::from_str_radix(&hex[4..6], 16).unwrap()
            ));
        }
    }
    let parts: Vec<_> = value
        .strip_prefix("rgba(")
        .and_then(|v| v.strip_suffix(')'))
        .map(|v| v.split(',').collect())
        .unwrap_or_default();
    if parts.len() == 4 && parts.iter().all(|v| v.trim().parse::<f64>().is_ok()) {
        return Ok(value.to_string());
    }
    Err(NewError::Invalid(format!(
        "{value:?} is not a #rrggbb or rgba(r,g,b,a) color"
    )))
}

#[cfg(test)]
thread_local! {
    /// How many times this thread read a media file. Lets a test prove planning reads it once.
    static MEDIA_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) fn media_content(path: &Path) -> Result<String, NewError> {
    #[cfg(test)]
    MEDIA_READS.with(|reads| reads.set(reads.get() + 1));
    let bytes = std::fs::read(path)
        .map_err(|error| NewError::Invalid(format!("{}: {error}", path.display())))?;
    if bytes.len() > 10 * 1024 * 1024 {
        return Err(NewError::Invalid(
            "--file is over the 10 MB media limit".into(),
        ));
    }
    let svg = bytes
        .iter()
        .skip_while(|b| b.is_ascii_whitespace())
        .copied()
        .collect::<Vec<_>>()
        .starts_with(b"<svg");
    let image = bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"\xff\xd8\xff")
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
        || svg;
    if !image {
        return Err(NewError::Invalid(
            "--file must contain a PNG, JPEG, GIF, or SVG image".into(),
        ));
    }
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// The style flags of `request`: colours, line style and thickness, text size and image.
pub(crate) fn validate_style(solution: &Solution, request: &NewRequest) -> Result<(), NewError> {
    for value in [
        &request.background,
        &request.foreground,
        &request.secondary_background,
        &request.line_color,
    ]
    .into_iter()
    .flatten()
    {
        color(value)?;
    }
    if let Some(value) = &request.line_style {
        if !["solid", "dashed", "dotted", "none"].contains(&value.as_str()) {
            return Err(NewError::Invalid(
                "--line-style must be solid, dashed, dotted, or none".into(),
            ));
        }
    }
    if let Some(value) = &request.line_thickness {
        value
            .parse::<f64>()
            .ok()
            .filter(|value| *value >= 0.0)
            .ok_or_else(|| {
                NewError::Invalid("--line-thickness must be a non-negative number".into())
            })?;
    }
    if let Some(value) = &request.text_size {
        if !["xsmall", "small", "normal", "large", "xlarge", "xxlarge"].contains(&value.as_str()) {
            return Err(NewError::Invalid(
                "--text-size must be xsmall, small, normal, large, xlarge, or xxlarge".into(),
            ));
        }
    }
    if let Some(image) = &request.image {
        if !entity_exists(solution, "MediaEntities", image) {
            return Err(NewError::Unknown(format!(
                "no MediaEntity {image} in the solution or platform cache"
            )));
        }
    }
    Ok(())
}

pub(crate) fn validate_state_request(request: &NewRequest) -> Result<(), NewError> {
    let state_type = request
        .state_type
        .as_deref()
        .ok_or_else(|| NewError::Invalid("state needs --type numeric|string".into()))?;
    if !["numeric", "string"].contains(&state_type) {
        return Err(NewError::Invalid("--type must be numeric or string".into()));
    }
    if request.states.is_empty() {
        return Err(NewError::Invalid(
            "a state definition needs one or more --state".into(),
        ));
    }
    let mut catch_all = false;
    for spec in &request.states {
        let head = spec.split(';').next().unwrap();
        let comparator = ["<=", ">=", "==", "<", ">", "*"]
            .into_iter()
            .find(|prefix| head.starts_with(prefix))
            .ok_or_else(|| NewError::Invalid(format!("--state {spec:?} has no comparator; write <op><value>=<label>[;<style>:<value>]..., e.g. \"<=10=Low;background:#00ff00\", or *=<label>")))?;
        if state_type == "string" && !["==", "*"].contains(&comparator) {
            return Err(NewError::Invalid(format!(
                "{comparator} is not allowed for string states"
            )));
        }
        if comparator == "*" {
            if catch_all {
                return Err(NewError::Invalid(
                    "a state definition has more than one catch-all".into(),
                ));
            }
            catch_all = true;
            if !head.starts_with("*=") {
                return Err(NewError::Invalid(
                    "a catch-all state must be *=label".into(),
                ));
            }
        } else {
            let (value, label) = head[comparator.len()..]
                .split_once('=')
                .ok_or_else(|| NewError::Invalid(format!("--state {spec:?} must have =label; write <op><value>=<label>[;<style>:<value>]..., e.g. \"<=10=Low;background:#00ff00\", or *=<label>")))?;
            if value.is_empty() || label.is_empty() {
                return Err(NewError::Invalid(format!(
                    "--state {spec:?} must have a value and label; write <op><value>=<label>[;<style>:<value>]..., e.g. \"<=10=Low;background:#00ff00\", or *=<label>"
                )));
            }
            if state_type == "numeric" && value.parse::<f64>().is_err() {
                return Err(NewError::Invalid(format!(
                    "numeric state value {value:?} is not a number"
                )));
            }
        }
        for style in spec.split(';').skip(1) {
            let (key, value) = style.split_once(':').ok_or_else(|| {
                NewError::Invalid(format!("state style {style:?} must be key:value"))
            })?;
            match key {
                "background" | "foreground" | "secondary-background" | "line-color" => {
                    color(value)?;
                }
                "line-style" => {
                    if !["solid", "dashed", "dotted", "none"].contains(&value) {
                        return Err(NewError::Invalid(
                            "state line-style must be solid, dashed, dotted, or none".into(),
                        ));
                    }
                }
                "line-thickness" => {
                    value.parse::<f64>().map_err(|_| {
                        NewError::Invalid("state line-thickness must be a number".into())
                    })?;
                }
                "bold" | "italic" | "underline" => {
                    if !["true", "false"].contains(&value) {
                        return Err(NewError::Invalid(format!(
                            "state {key} must be true or false"
                        )));
                    }
                }
                "text-size" => {
                    if !["xsmall", "small", "normal", "large", "xlarge", "xxlarge"].contains(&value)
                    {
                        return Err(NewError::Invalid("state text-size is not known".into()));
                    }
                }
                "image" => {}
                _ => return Err(NewError::Invalid(format!("unknown state style {key}; styles: background, foreground, secondary-background, line-color, line-style, line-thickness, bold, italic, underline, text-size, image"))),
            }
        }
    }
    Ok(())
}

fn state_comparator(head: &str) -> (&str, &str) {
    for comparator in ["<=", ">=", "==", "<", ">"] {
        if let Some(rest) = head.strip_prefix(comparator) {
            return (comparator, rest);
        }
    }
    ("*", "")
}

fn apply_state_style(style: &mut NewRequest, key: &str, value: &str) {
    match key {
        "background" => style.background = Some(value.into()),
        "foreground" => style.foreground = Some(value.into()),
        "secondary-background" => style.secondary_background = Some(value.into()),
        "line-color" => style.line_color = Some(value.into()),
        "line-style" => style.line_style = Some(value.into()),
        "line-thickness" => style.line_thickness = Some(value.into()),
        "bold" => style.bold = value == "true",
        "italic" => style.italic = value == "true",
        "underline" => style.underline = value == "true",
        "text-size" => style.text_size = Some(value.into()),
        "image" => style.image = Some(value.into()),
        _ => unreachable!("state styles are validated before rendering"),
    }
}

pub(crate) fn render_state_content(request: &NewRequest) -> String {
    let definitions: Vec<Value> = request
        .states
        .iter()
        .map(|spec| {
            let (head, styles) = spec.split_once(';').unwrap_or((spec, ""));
            let (comparator, rest) = state_comparator(head);
            let (value, label) = if comparator == "*" {
                (
                    "",
                    head.strip_prefix("*=").expect("validated catch-all state"),
                )
            } else {
                rest.split_once('=').expect("validated state")
            };
            let mut style = request.clone();
            for item in styles.split(';').filter(|item| !item.is_empty()) {
                let (key, value) = item.split_once(':').expect("validated state style");
                apply_state_style(&mut style, key, value);
            }
            let mut definition = serde_json::Map::new();
            if request.state_type.as_deref() == Some("numeric") && comparator != "*" {
                definition.insert("comparator".into(), Value::String(comparator.into()));
            }
            definition.insert("defaultStyleDefinition".into(), style_value(&style));
            definition.insert("defaultValue".into(), Value::String(value.into()));
            definition.insert("description".into(), Value::String(String::new()));
            definition.insert("displayString".into(), Value::String(label.into()));
            definition.insert("name".into(), Value::String(label.into()));
            Value::Object(definition)
        })
        .collect();
    jackson_pretty(&json!({
        "stateDefinitions": definitions,
        "stateType": request.state_type.as_deref().unwrap(),
    }))
}

/// One `<MenuItem>`, preceded by its newline, as written at 16 spaces.
pub(crate) fn menu_item_xml(
    title: &str,
    target: &str,
    is_default: bool,
) -> Result<String, IllegalXmlChar> {
    let (target, title) = (escape(target)?, escape(title)?);
    Ok(format!("\n                <MenuItem description=\"\" imageURL=\"\" isDefault=\"{is_default}\" linkDestination=\"{target}\" linkTarget=\"Self\" linkType=\"Mashup\" title=\"{title}\">\n                    <GroupReferences><Members></Members></GroupReferences>\n                </MenuItem>"))
}

/// One effectiveMenu `<Row>` for item `index` of `menu`, preceded by its newline, at 20 spaces.
/// What an effectiveMenu row repeats of its menu item.
pub(crate) struct MenuRow<'a> {
    pub(crate) title: &'a str,
    pub(crate) target: &'a str,
    pub(crate) is_default: bool,
    pub(crate) description: &'a str,
    pub(crate) image_url: &'a str,
    pub(crate) link_target: &'a str,
}

pub(crate) fn menu_row_xml(menu: &str, index: usize, row: &MenuRow<'_>) -> String {
    // An empty string is an empty element; any other is CDATA, as exports write them.
    let text = |value: &str| {
        if value.is_empty() {
            String::new()
        } else {
            cdata(value)
        }
    };
    let (target, title) = (cdata(row.target), cdata(row.title));
    let (description, image) = (text(row.description), text(row.image_url));
    let (is_default, link_target) = (row.is_default, cdata(row.link_target));
    format!("\n                    <Row>\n                        <description>{description}</description>\n                        <imageURL>{image}</imageURL>\n                        <isDefault>{is_default}</isDefault>\n                        <linkDestination>{target}</linkDestination>\n                        <linkTarget>{link_target}</linkTarget>\n                        <linkType><![CDATA[Mashup]]></linkType>\n                        <menuId><![CDATA[{menu}_{index}]]></menuId>\n                        <parentMenuId><![CDATA[{menu}]]></parentMenuId>\n                        <title>{title}</title>\n                    </Row>")
}

/// One item of a Menu as it is written: a Mashup it opens, or a sub-Menu it links to.
pub(crate) struct MenuEntry {
    pub(crate) title: String,
    pub(crate) target: String,
    pub(crate) sub_menu: bool,
    pub(crate) image: String,
    pub(crate) is_default: bool,
}

/// The Menu a `new menu` request describes.
fn menu_xml(request: &NewRequest, project: &str) -> Result<String, IllegalXmlChar> {
    let entries: Vec<MenuEntry> = request
        .items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let (title, target) = item.split_once('=').expect("validated menu item");
            MenuEntry {
                title: title.into(),
                target: target.into(),
                sub_menu: false,
                image: String::new(),
                is_default: request.default && index == 0,
            }
        })
        .collect();
    menu_entity_xml(
        &request.name,
        project,
        &request.description,
        request.label.as_deref().unwrap_or(""),
        request.image.as_deref().unwrap_or(""),
        &entries,
    )
}

/// A whole Menu entity file for `entries`, in the shape the server exports.
pub(crate) fn menu_entity_xml(
    name: &str,
    project: &str,
    description: &str,
    label: &str,
    image: &str,
    entries: &[MenuEntry],
) -> Result<String, IllegalXmlChar> {
    let root_image = if image.is_empty() {
        String::new()
    } else {
        cdata(image)
    };
    let image = escape(image)?;
    let root_description = if description.is_empty() {
        String::new()
    } else {
        cdata(description)
    };
    let root_title = if label.is_empty() {
        String::new()
    } else {
        cdata(label)
    };
    let items: String = entries
        .iter()
        .map(|entry| {
            let mut xml = menu_item_xml(&entry.title, &entry.target, entry.is_default)?;
            if entry.sub_menu {
                xml = xml
                    .replace("linkType=\"Mashup\"", "linkType=\"Menu\"")
                    .replace(
                        "linkTarget=\"Self\"",
                        &format!("linkTarget=\"{}\"", escape(&entry.target)?),
                    );
            }
            if !entry.image.is_empty() {
                xml = xml.replace(
                    "imageURL=\"\"",
                    &format!("imageURL=\"{}\"", escape(&entry.image)?),
                );
            }
            Ok(xml)
        })
        .collect::<Result<_, IllegalXmlChar>>()?;
    let rows: String = entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let row = MenuRow {
                title: &entry.title,
                target: &entry.target,
                is_default: entry.is_default,
                description: "",
                image_url: &entry.image,
                link_target: if entry.sub_menu {
                    &entry.target
                } else {
                    "Self"
                },
            };
            let xml = menu_row_xml(name, index, &row);
            if entry.sub_menu {
                xml.replace(
                    "<linkType><![CDATA[Mashup]]></linkType>",
                    "<linkType><![CDATA[Menu]]></linkType>",
                )
            } else {
                xml
            }
        })
        .collect();
    Ok(format!("{}        <Menu\n         description=\"{}\"\n         documentationContent=\"\"\n         homeMashup=\"\"\n         imageURL=\"{image}\"\n         menuLabel=\"{}\"\n         name=\"{}\"\n         projectName=\"{project}\"\n         tags=\"\">\n{}\n            <MenuItems>{items}\n            </MenuItems>\n            <GroupReferences><Members></Members></GroupReferences>\n            <effectiveMenu>\n                <DataShape>\n                    <FieldDefinitions>\n                        <FieldDefinition baseType=\"STRING\" description=\"Description for tooltip\" name=\"description\" ordinal=\"0\"></FieldDefinition>\n                        <FieldDefinition baseType=\"IMAGELINK\" description=\"Optional image URL\" name=\"imageURL\" ordinal=\"0\"></FieldDefinition>\n                        <FieldDefinition aspect.defaultValue=\"false\" baseType=\"BOOLEAN\" description=\"Is a default menu item\" name=\"isDefault\" ordinal=\"0\"></FieldDefinition>
                        <FieldDefinition aspect.defaultValue=\"false\" baseType=\"BOOLEAN\" description=\"Is disabled\" name=\"isDisabled\" ordinal=\"0\"></FieldDefinition>
                        <FieldDefinition aspect.defaultValue=\"false\" baseType=\"BOOLEAN\" description=\"Is hidden\" name=\"isHidden\" ordinal=\"0\"></FieldDefinition>\n                        <FieldDefinition aspect.isPrimaryKey=\"true\" baseType=\"STRING\" description=\"Link destination\" name=\"linkDestination\" ordinal=\"0\"></FieldDefinition>\n                        <FieldDefinition baseType=\"STRING\" description=\"Link target (Popup, Mashup, New)\" name=\"linkTarget\" ordinal=\"0\"></FieldDefinition>\n                        <FieldDefinition aspect.isPrimaryKey=\"true\" baseType=\"STRING\" description=\"Link type (Mashup, Hyperlink, Logout, or Menu)\" name=\"linkType\" ordinal=\"0\"></FieldDefinition>\n                        <FieldDefinition baseType=\"STRING\" description=\"Menu entry id\" name=\"menuId\" ordinal=\"0\"></FieldDefinition>\n                        <FieldDefinition baseType=\"STRING\" description=\"Menu entry parent id\" name=\"parentMenuId\" ordinal=\"0\"></FieldDefinition>\n                        <FieldDefinition baseType=\"STRING\" description=\"Menu entry title\" name=\"title\" ordinal=\"0\"></FieldDefinition>
                        <FieldDefinition baseType=\"STRING\" description=\"An optional field that specifies the tooltip text for the menu item\" name=\"tooltip\" ordinal=\"0\"></FieldDefinition>
                        <FieldDefinition baseType=\"IMAGELINK\" description=\"An optional field that specifies the tooltip icon for the menu item\" name=\"tooltipIcon\" ordinal=\"0\"></FieldDefinition>\n                    </FieldDefinitions>\n                </DataShape>\n                <Rows>\n                    <Row>\n                        <description>{root_description}</description>\n                        <imageURL>{root_image}</imageURL>\n                        <linkPriority>0.0</linkPriority>\n                        <linkType><![CDATA[Menu]]></linkType>\n                        <menuId><![CDATA[{}]]></menuId>\n                        <parentMenuId></parentMenuId>\n                        <title>{}</title>\n                    </Row>{rows}\n                </Rows>\n            </effectiveMenu>\n        </Menu>\n{}", header("Menus"), escape(description)?, escape(label)?, escape(name)?, common_tail(&[])?, name, root_title, footer("Menus")))
}

fn theme_content(request: &NewRequest) -> String {
    let content = request
        .theme_content
        .clone()
        .unwrap_or_else(|| "{\"CustomCss\": \"\", \"props\": [], \"version\": \"0.1\"}".into());
    let mut value: Value = serde_json::from_str(&content).expect("validated theme JSON");
    let props = value["props"].as_array_mut().expect("theme props");
    for prop in &request.props {
        let (name, value) = prop.split_once('=').expect("validated theme property");
        if let Some(existing) = props
            .iter_mut()
            .find(|item| item.get("name").and_then(Value::as_str) == Some(name))
        {
            existing["value"] = Value::String(value.into());
        } else {
            props.push(json!({"name": name, "value": value}));
        }
    }
    jackson_pretty(&value)
}

#[allow(
    clippy::too_many_arguments,
    reason = "the renderer shares parsed values across all entity skeletons"
)]
fn make_xml(
    solution: &Solution,
    request: &NewRequest,
    project: &str,
    visibility: &[Visibility],
    fields: &[Field],
    duration: Option<u64>,
    cron: Option<&str>,
    script: Option<&str>,
) -> Result<String, NewError> {
    let desc = escape(&request.description)?;
    let name = escape(&request.name)?;
    let common = common_tail(visibility)?;
    Ok(match request.kind {
        Kind::DirectoryService => unreachable!("written by entity::new::directory"),
        Kind::Project => {
            let dependencies = request
                .depends_on
                .iter()
                .map(|dependency| format!("{dependency}:{}", project_version(solution, dependency)))
                .collect::<Vec<_>>()
                .join(",");
            let depends_on = escape(&format!(
                "{{\"extensions\":\"\",\"projects\":\"{dependencies}\"}}"
            ))?;
            format!("{}        <Project\n         artifactId=\"\"\n         aspect.projectType=\"Component\"\n         dependsOn=\"{depends_on}\"\n         description=\"{desc}\"\n         documentationContent=\"\"\n         groupId=\"\"\n         homeMashup=\"\"\n         minPlatformVersion=\"\"\n         name=\"{name}\"\n         packageVersion=\"1.0.0\"\n         projectName=\"{project}\"\n         publishResult=\"\"\n         state=\"DRAFT\"\n         tags=\"\">\n            <avatar></avatar>\n            <DesignTimePermissions>\n                <Create></Create>\n                <Read></Read>\n                <Update></Update>\n                <Delete></Delete>\n                <Metadata></Metadata>\n            </DesignTimePermissions>\n            <RunTimePermissions></RunTimePermissions>\n            <VisibilityPermissions>\n                <Visibility></Visibility>\n            </VisibilityPermissions>\n            <ConfigurationTableDefinitions></ConfigurationTableDefinitions>\n            <ConfigurationTables></ConfigurationTables>\n        </Project>\n{}", header("Projects"), footer("Projects"))
        }
        Kind::Role | Kind::PermissionGroup => {
            let (tag, collection) = if request.kind == Kind::Role { ("Role", "Roles") } else { ("PermissionGroup", "PermissionGroups") };
            let permissions = if request.kind == Kind::PermissionGroup { "\n            <EntityPermissions></EntityPermissions>" } else { "" };
            format!("{}        <{tag} description=\"{desc}\" documentationContent=\"\" homeMashup=\"\" name=\"{name}\" projectName=\"{project}\" tags=\"\">\n{common}\n            <Members></Members>{permissions}\n        </{tag}>\n{}", header(collection), footer(collection))
        }
        Kind::Group => format!("{}        <Group\n         description=\"{desc}\"\n         documentationContent=\"\"\n         homeMashup=\"\"\n         name=\"{name}\"\n         projectName=\"{project}\"\n         scimDisplayName=\"\"\n         scimExternalId=\"\"\n         scimId=\"\"\n         tags=\"\">\n{common}\n            <Members>\n                <Members></Members>\n            </Members>\n        </Group>\n{}", header("Groups"), footer("Groups")),
        Kind::DataTable => data_thing(
            request,
            project,
            "DataTable",
            data_thing_settings(
                "DataTable",
                request.data_shape.as_deref(),
                fields,
                &request
                    .indexes
                    .iter()
                    .map(|value| {
                        let (name, fields) = value.split_once('=').expect("validated index");
                        (name.to_string(), fields.replace(',', ";"))
                    })
                    .collect::<Vec<_>>(),
            ),
        )?,
        Kind::Stream => data_thing(
            request,
            project,
            "Stream",
            data_thing_settings("Stream", request.data_shape.as_deref(), fields, &[]),
        )?,
        Kind::ValueStream => data_thing(
            request,
            project,
            "ValueStream",
            data_thing_settings("ValueStream", None, &[], &[]),
        )?,
        Kind::Media => media_xml(
            request,
            project,
            request.media_encoded.as_deref().ok_or_else(|| {
                NewError::Invalid("media content was not read; plan the media entity again".into())
            })?,
        )?,
        Kind::Style => plain_entity(
            "StyleDefinitions",
            "StyleDefinition",
            request,
            project,
            &format!("            <content>{}</content>", cdata(&style_content(request))),
        )?,
        Kind::State => plain_entity(
            "StateDefinitions",
            "StateDefinition",
            request,
            project,
            &format!("            <content>{}</content>", cdata(&render_state_content(request))),
        )?,
        Kind::Menu => menu_xml(request, project)?,
        Kind::ThingGroup | Kind::Notification | Kind::NotificationContent => unreachable!("written by entity::new::notification"),
        Kind::McpNamespace | Kind::AiAgent => unreachable!("written by entity::new::ai"),
        Kind::Theme => plain_entity(
            "StyleThemes",
            "StyleTheme",
            request,
            project,
            &format!("            <content>{}</content>\n            <preview></preview>", cdata(&theme_content(request))),
        )?,
        // The server's own export of a new Network, so its first deploy reads back as kept.
        Kind::Network => plain_entity(
            "Networks",
            "Network",
            request,
            project,
            "            <Connections></Connections>",
        )?,
        Kind::ThingShape => format!("{}        <ThingShape\n         aspect.isSystemObject=\"false\"\n         className=\"\"\n         description=\"{desc}\"\n         documentationContent=\"\"\n         homeMashup=\"\"\n         name=\"{name}\"\n         projectName=\"{project}\"\n         tags=\"\">\n            <PropertyDefinitions></PropertyDefinitions>\n            <ServiceDefinitions></ServiceDefinitions>\n            <EventDefinitions></EventDefinitions>\n            <ServiceMappings></ServiceMappings>\n            <ServiceImplementations></ServiceImplementations>\n            <Subscriptions></Subscriptions>\n{common}\n            <PropertyBindings></PropertyBindings>\n            <RemotePropertyBindings></RemotePropertyBindings>\n            <RemoteServiceBindings></RemoteServiceBindings>\n            <RemoteEventBindings></RemoteEventBindings>\n            <AlertConfigurations></AlertConfigurations>\n            <InstanceRunTimePermissions></InstanceRunTimePermissions>\n        </ThingShape>\n{}", header("ThingShapes"), footer("ThingShapes")),
        Kind::DataShape => {
            let field_xml: String = fields.iter().map(field_xml).collect::<Result<_, _>>()?;
            format!("{}        <DataShape\n         baseDataShape=\"{}\"\n         description=\"{desc}\"\n         documentationContent=\"\"\n         homeMashup=\"\"\n         name=\"{name}\"\n         projectName=\"{project}\"\n         tags=\"\">\n{common}\n            <FieldDefinitions>\n{field_xml}            </FieldDefinitions>\n        </DataShape>\n{}", header("DataShapes"), escape(request.base.as_deref().unwrap_or(""))?, footer("DataShapes"))
        }
        Kind::ThingTemplate => format!("{}        <ThingTemplate\n         aspect.isSystemObject=\"false\"\n         baseThingTemplate=\"{}\"\n         description=\"{desc}\"\n         documentationContent=\"\"\n         effectiveThingPackage=\"ConfiguredThing\"\n         homeMashup=\"\"\n         inheritedValueStream=\"\"\n         name=\"{name}\"\n         projectName=\"{project}\"\n         tags=\"\"\n         thingPackage=\"\"\n         valueStream=\"\">\n{common}\n            <PropertyBindings></PropertyBindings>\n            <RemotePropertyBindings></RemotePropertyBindings>\n            <RemoteServiceBindings></RemoteServiceBindings>\n            <RemoteEventBindings></RemoteEventBindings>\n            <AlertConfigurations></AlertConfigurations>\n{}\n{}\n            <SharedConfigurationTables></SharedConfigurationTables>\n            <InstanceDesignTimePermissions>\n                <Create></Create>\n                <Read></Read>\n                <Update></Update>\n                <Delete></Delete>\n                <Metadata></Metadata>\n            </InstanceDesignTimePermissions>\n            <InstanceRunTimePermissions></InstanceRunTimePermissions>\n            <InstanceVisibilityPermissions>\n                <Visibility></Visibility>\n            </InstanceVisibilityPermissions>\n        </ThingTemplate>\n{}", header("ThingTemplates"), escape(request.base.as_deref().unwrap_or("GenericThing"))?, local_shape(None)?, shapes(&request.shapes)?, footer("ThingTemplates")),
        Kind::Thing | Kind::Timer | Kind::Scheduler => {
            let (template, builtin_package) = match request.kind { Kind::Timer => ("Timer", "TimerThing"), Kind::Scheduler => ("Scheduler", "SchedulerThing"), _ => (request.template.as_deref().unwrap_or("GenericThing"), "ConfiguredThing") };
            let package = if request.kind == Kind::Thing {
                template_package(solution, template).or_else(|| (template == "GenericThing").then(|| "ConfiguredThing".into()))
            } else { Some(builtin_package.into()) };
            let package_attribute = package.map(|p| escape(&p).map(|p| format!("         effectiveThingPackage=\"{p}\"\n"))).transpose()?.unwrap_or_default();
            let setting = match request.kind { Kind::Timer => scheduler_settings(Kind::Timer, !request.disabled, request.run_as.as_deref().unwrap_or(""), &crate::core::number::java_text("NUMBER", &duration.unwrap().to_string()).expect("duration is a finite number")), Kind::Scheduler => scheduler_settings(Kind::Scheduler, !request.disabled, request.run_as.as_deref().unwrap_or(""), cron.unwrap()), _ => template_tables(solution, template)?.unwrap_or_else(|| "            <ConfigurationTables></ConfigurationTables>".into()) };
            // A Thing writes its own configuration tables (a timer's or scheduler's settings): one
            // element, not the shared empty one as well.
            let common = common
                .strip_suffix("\n            <ConfigurationTables></ConfigurationTables>")
                .unwrap_or(&common)
                .to_string();
            let subscription = match request.kind { Kind::Timer => script.map(|code| ("Timer", "TimerSubscription", code)), Kind::Scheduler => script.map(|code| ("ScheduledEvent", "SchedulerSubscription", code)), _ => None };
            format!("{}        <Thing\n         aspect.isSystemObject=\"false\"\n         description=\"{desc}\"\n         documentationContent=\"\"\n{package_attribute}         enabled=\"true\"\n         homeMashup=\"\"\n         identifier=\"\"\n         inheritedValueStream=\"\"\n         name=\"{name}\"\n         projectName=\"{project}\"\n         published=\"false\"\n         tags=\"\"\n         thingTemplate=\"{}\"\n         valueStream=\"{}\">\n{common}\n{setting}\n{}\n            <PropertyBindings></PropertyBindings>\n            <RemotePropertyBindings></RemotePropertyBindings>\n            <RemoteServiceBindings></RemoteServiceBindings>\n            <RemoteEventBindings></RemoteEventBindings>\n            <AlertConfigurations></AlertConfigurations>\n{}\n            <ThingProperties></ThingProperties>\n        </Thing>\n{}", header("Things"), escape(template)?, escape(request.value_stream.as_deref().unwrap_or(""))?, local_shape(subscription)?, shapes(&request.shapes)?, footer("Things"))
        }
    })
}

/// Find the Thing package of a template. Discover the repository once, then follow the
/// `baseThingTemplate` chain in a loop. A cycle in the chain returns `None`.
fn template_package(solution: &Solution, template: &str) -> Option<String> {
    let mut files = std::collections::BTreeMap::new();
    for file in workspace::entities(solution) {
        if file.info.collection == "ThingTemplates" {
            files.entry(file.info.name).or_insert(file.path);
        }
    }
    let mut seen = BTreeSet::new();
    let mut template = template.to_string();
    while let Some(path) = files.get(&template) {
        if !seen.insert(template.clone()) {
            return None;
        }
        let bytes = std::fs::read(path).ok()?;
        let tokens = scan::scan(&bytes).ok()?;
        let token = tokens.tokens.iter().find(|token| {
            matches!(token.kind, scan::Kind::Start | scan::Kind::Empty)
                && token.name.of(&bytes) == b"ThingTemplate"
        })?;
        let attr = |name| {
            scan::attribute(&bytes, token, name)
                .ok()
                .flatten()
                .and_then(|span| {
                    std::str::from_utf8(span.of(&bytes))
                        .ok()
                        .map(scan::decode_entities)
                })
        };
        for name in ["thingPackage", "effectiveThingPackage"] {
            if let Some(value) = attr(name).filter(|s| !s.is_empty()) {
                return Some(value);
            }
        }
        template = attr("baseThingTemplate")?;
    }
    let template = template.as_str();
    types::cached_platform(solution)
        .and_then(|p| {
            p.templates
                .get(template)
                .and_then(|m| m.thing_package.clone())
        })
        .or_else(|| {
            crate::core::extension_source::templates(solution)
                .get(template)
                .filter(|p| !p.is_empty())
                .cloned()
        })
}

fn template_tables(solution: &Solution, template: &str) -> Result<Option<String>, IllegalXmlChar> {
    let Some(meta) =
        types::cached_platform(solution).and_then(|p| p.templates.get(template).cloned())
    else {
        return Ok(None);
    };
    if meta.configuration_tables.is_empty() {
        return Ok(None);
    }
    let mut xml = String::from("            <ConfigurationTables>\n");
    for (name, definition) in meta.configuration_tables {
        let Some(multi) = definition["isMultiRow"].as_bool() else {
            return Ok(None);
        };
        xml.push_str(&format!("                <ConfigurationTable name=\"{}\" isMultiRow=\"{multi}\" dataShapeName=\"{}\" description=\"{}\" ordinal=\"{}\"><DataShape><FieldDefinitions>", escape(&name)?, escape(definition["dataShapeName"].as_str().unwrap_or(""))?, escape(definition["description"].as_str().unwrap_or(""))?, definition["ordinal"].as_u64().unwrap_or(0)));
        let fields = definition
            .pointer("/dataShape/fieldDefinitions")
            .or_else(|| definition.pointer("/DataShape/fieldDefinitions"))
            .or_else(|| definition.get("fieldDefinitions"))
            .and_then(Value::as_object);
        let Some(fields) = fields else {
            return Ok(None);
        };
        let mut defaults = String::new();
        for (field, raw) in fields {
            let Some(base) = raw["baseType"].as_str() else {
                return Ok(None);
            };
            xml.push_str(&format!(
                "<FieldDefinition name=\"{}\" baseType=\"{}\" description=\"{}\" ordinal=\"{}\"",
                escape(field)?,
                escape(base)?,
                escape(raw["description"].as_str().unwrap_or(""))?,
                raw["ordinal"].as_u64().unwrap_or(0)
            ));
            if let Some(aspects) = raw["aspects"].as_object() {
                for (key, value) in aspects {
                    let text = value
                        .as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| value.to_string());
                    xml.push_str(&format!(" aspect.{}=\"{}\"", escape(key)?, escape(&text)?));
                }
            }
            xml.push_str("></FieldDefinition>");
            // Defaults are metadata, never values fetched from a configured Thing.
            if let Some(value) = raw
                .pointer("/aspects/defaultValue")
                .filter(|v| !v.is_null())
            {
                if base != "PASSWORD" {
                    let text = value
                        .as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| value.to_string());
                    // The platform reads a JSON cell only from a `<json>` child.
                    let (open, close) = if base == "JSON" {
                        ("<json>", "</json>")
                    } else {
                        ("", "")
                    };
                    defaults.push_str(&format!(
                        "<{}>{open}{}{close}</{}>",
                        escape(field)?,
                        escape(&text)?,
                        escape(field)?
                    ));
                }
            }
        }
        xml.push_str("</FieldDefinitions></DataShape><Rows>");
        if !multi {
            xml.push_str(&format!("<Row>{defaults}</Row>"));
        }
        xml.push_str("</Rows></ConfigurationTable>\n");
    }
    xml.push_str("            </ConfigurationTables>");
    Ok(Some(xml))
}

pub(crate) fn plan(solution: &Solution, request: &NewRequest) -> Result<Plan, NewError> {
    refs::validate_new_name(&request.name).map_err(NewError::Invalid)?;
    if request.description.contains(['\n', '\r']) {
        return Err(NewError::Invalid("--description must be one line".into()));
    }
    if request.then.is_some() && request.script.is_some() {
        return Err(NewError::Invalid(
            "give --then or --script, not both".into(),
        ));
    }
    if request.kind == Kind::Project && request.project.is_some() {
        return Err(NewError::Invalid(
            "new project does not take --project".into(),
        ));
    }
    let declared_project = solution.project(&request.name);
    let project = if request.kind == Kind::Project {
        declared_project
    } else {
        Some(project(solution, &request.project, request.kind)?)
    };
    let project_name = project
        .map(|project| project.name.clone())
        .unwrap_or_else(|| request.name.clone());
    let project_root = project
        .map(|project| solution.project_root(project))
        .unwrap_or_else(|| solution.root.join(&request.name));
    let visibility = request
        .visibility
        .iter()
        .map(|value| parse_visibility(value).map_err(|error| NewError::Invalid(error.to_string())))
        .collect::<Result<Vec<_>, _>>()?;
    let path = project_root
        .join(request.kind.collection())
        .join(format!("{}.xml", request.name));
    if path.exists() || entity_exists(solution, request.kind.collection(), &request.name) {
        return Err(NewError::Exists(format!(
            "{} {} already exists",
            request.kind.word(),
            request.name
        )));
    }
    crate::core::transaction::check_inside(&solution.root, &path).map_err(NewError::Invalid)?;
    refuse_file_on_the_way(&solution.root, &path)?;
    let template = request.template.as_deref().unwrap_or("GenericThing");
    if request.kind == Kind::Thing && !known_entity(solution, "ThingTemplates", template) {
        return Err(NewError::Unknown(format!(
            "no ThingTemplate {template} in the solution or platform cache"
        )));
    }
    if request.kind == Kind::ThingTemplate {
        let base = request.base.as_deref().unwrap_or("GenericThing");
        if !known_entity(solution, "ThingTemplates", base) {
            return Err(NewError::Unknown(format!(
                "no ThingTemplate {base} in the solution or platform cache"
            )));
        }
    }
    if request.kind == Kind::DataShape {
        if let Some(base) = request.base.as_deref() {
            if !base.is_empty() && !known_entity(solution, "DataShapes", base) {
                return Err(NewError::Unknown(format!(
                    "no DataShape {base} in the solution"
                )));
            }
        }
    }
    for shape in &request.shapes {
        if !known_entity(solution, "ThingShapes", shape) {
            return Err(NewError::Unknown(format!(
                "no ThingShape {shape} in the solution or platform cache"
            )));
        }
    }
    if matches!(request.kind, Kind::DataTable | Kind::Stream) {
        let shape = request
            .data_shape
            .as_deref()
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                NewError::Invalid(format!("{} needs --data-shape", request.kind.word()))
            })?;
        let shape_file = entity_file(solution, "DataShapes", shape)
            .ok_or_else(|| NewError::Unknown(format!("no DataShape {shape} in the solution")))?;
        let fields = datashape::extract(&std::fs::read(&shape_file.path).map_err(|error| {
            NewError::Invalid(format!("{}: {error}", shape_file.path.display()))
        })?)
        .map_err(|error| NewError::Invalid(error.to_string()))?;
        let names: BTreeSet<_> = fields.iter().map(|field| field.name.as_str()).collect();
        let mut index_names = BTreeSet::new();
        for index in &request.indexes {
            let (name, values) = index
                .split_once('=')
                .filter(|(name, values)| !name.is_empty() && !values.is_empty())
                .ok_or_else(|| {
                    NewError::Invalid(format!("--index {index:?} must be name=field1,field2"))
                })?;
            if !index_names.insert(name) {
                return Err(NewError::Invalid(format!(
                    "index {name} is listed more than once"
                )));
            }
            for field in values.split([',', ';']) {
                if !names.contains(field) {
                    return Err(NewError::Unknown(format!(
                        "DataShape {shape} has no field {field} for index {name}"
                    )));
                }
            }
        }
    } else if !request.indexes.is_empty() {
        return Err(NewError::Invalid("--index is only for data-table".into()));
    }
    let mut media_encoded = None;
    if request.kind == Kind::Media {
        let path = request
            .file
            .as_deref()
            .ok_or_else(|| NewError::Invalid("media needs --file".into()))?;
        media_encoded = Some(media_content(path)?);
    }
    if matches!(request.kind, Kind::Style | Kind::State) {
        validate_style(solution, request)?;
    }
    if request.kind == Kind::State {
        validate_state_request(request)?;
    }
    if request.kind == Kind::Menu {
        if let Some(image) = &request.image {
            crate::core::cds_icons::check(image).map_err(NewError::Invalid)?;
        }
    }
    if request.kind == Kind::Menu && request.items.is_empty() {
        return Err(NewError::Invalid(
            "menu needs at least one --item Title=Mashup".into(),
        ));
    }
    for item in &request.items {
        if item
            .split_once('=')
            .is_none_or(|(title, target)| title.is_empty() || target.is_empty())
        {
            return Err(NewError::Invalid(format!(
                "--item {item:?} must be Title=Mashup"
            )));
        }
    }
    if request.kind == Kind::Theme {
        for prop in &request.props {
            if prop.split_once('=').is_none_or(|(name, _)| name.is_empty()) {
                return Err(NewError::Invalid(format!(
                    "--prop {prop:?} must be name=value"
                )));
            }
            crate::core::mashup::tokens::validate_variable(prop.split_once('=').unwrap().0)
                .map_err(NewError::Invalid)?;
        }
    }
    let fields = match request.kind {
        Kind::DataShape => parse_fields(&request.fields)?,
        // A data table or stream carries its DataShape's own fields; the server leaves out
        // inherited ones, and so does its primary-key check.
        Kind::DataTable | Kind::Stream => {
            let shape = request.data_shape.as_deref().unwrap_or("");
            let fields = shape_fields(solution, shape)?;
            if request.kind == Kind::DataTable
                && !fields
                    .iter()
                    .any(|field| field.aspects.get("isPrimaryKey") == Some(&Aspect::Bool(true)))
            {
                return Err(NewError::Invalid(format!(
                    "DataShape {shape} has no primary key of its own, which a data table needs (an inherited one does not count)"
                )));
            }
            fields
        }
        _ => Vec::new(),
    };
    let duration = if request.kind == Kind::Timer {
        Some(parse_duration(request.every.as_deref().unwrap_or("60s"))?)
    } else {
        None
    };
    let cron = if request.kind == Kind::Scheduler {
        Some(validate_cron(
            request.cron.as_deref().unwrap_or("0 0/1 * * * ?"),
        )?)
    } else {
        None
    };
    if matches!(request.kind, Kind::Timer | Kind::Scheduler)
        && request.run_as.as_deref().is_none_or(str::is_empty)
    {
        return Err(NewError::Invalid(format!(
            "{} needs --run-as; an empty runAsUser runs events as nobody",
            request.kind.word()
        )));
    }
    let script = match (&request.then, &request.script) {
        (Some(code), None) => Some(code.clone()),
        (None, Some(path)) => Some(
            std::fs::read_to_string(path)
                .map_err(|error| NewError::Invalid(format!("{}: {error}", path.display())))?,
        ),
        _ => None,
    };
    let mut rendered = request.clone();
    rendered.media_encoded = media_encoded;
    if request.kind == Kind::Theme {
        if let Some(from) = &request.from {
            let source = entity_file(solution, "StyleThemes", from).ok_or_else(|| {
                NewError::Unknown(format!("no StyleTheme {from} in the solution"))
            })?;
            rendered.theme_content = Some(entity_content(&source.path)?);
            let content = serde_json::from_str::<Value>(rendered.theme_content.as_deref().unwrap())
                .map_err(|error| {
                    NewError::Invalid(format!("StyleTheme {from} content is not JSON: {error}"))
                })?;
            if !content.get("props").is_some_and(Value::is_array) {
                return Err(NewError::Invalid(format!("StyleTheme {from} content needs a props array; repair its content before using --from")));
            }
        }
    }
    if let Some(source) = &request.tokens {
        if request.kind != Kind::Theme {
            return Err(NewError::Invalid("--tokens belongs to new theme".into()));
        }
        let tokens = crate::core::mashup::tokens::Tokens::load(source, &solution.root)
            .map_err(NewError::Invalid)?;
        rendered.props = tokens
            .props()
            .iter()
            .map(|prop| {
                format!(
                    "{}={}",
                    prop["name"].as_str().unwrap(),
                    prop["value"].as_str().unwrap()
                )
            })
            .collect();
        rendered.props.extend(request.props.clone());
    }
    let entity = match request.kind {
        Kind::DirectoryService => directory::xml(&rendered, &project_name)?,
        Kind::ThingGroup | Kind::Notification | Kind::NotificationContent => {
            notification::xml(solution, &rendered, &project_name)?
        }
        Kind::McpNamespace => ai::namespace_xml(solution, &rendered, &project_name)?,
        Kind::AiAgent => ai::agent_xml(solution, &rendered, &project_name)?,
        _ => make_xml(
            solution,
            &rendered,
            &project_name,
            &visibility,
            &fields,
            duration,
            cron.as_deref(),
            script.as_deref(),
        )?,
    }
    .into_bytes();
    // The server adds a stored value for each persistent property the Thing inherits.
    let entity = if request.kind == Kind::Thing {
        let file = workspace::EntityFile {
            path: path.clone(),
            info: crate::core::entity::EntityInfo {
                collection: "Things".to_string(),
                name: request.name.clone(),
                project: project_name.clone(),
            },
            found_under: project_name.clone(),
        };
        super::edit::with_inherited_stored_values(solution, file, entity, template, &request.shapes)
            .map_err(|error| NewError::Invalid(error.to_string()))?
    } else {
        entity
    };
    let sidecars = if request.kind == Kind::DataShape {
        vec![(
            solution.src_root().join(&request.name).join("fields.json"),
            datashape::to_sidecar(&fields).into_bytes(),
        )]
    } else if request.kind == Kind::DataTable {
        vec![(
            solution
                .src_root()
                .join(&request.name)
                .join("datatable.json"),
            datatable::to_sidecar(
                &datatable::extract(&entity)
                    .map_err(|error| NewError::Invalid(error.to_string()))?,
            )
            .map_err(|error| NewError::Invalid(error.to_string()))?
            .into_bytes(),
        )]
    } else {
        Vec::new()
    };
    for (sidecar, _) in &sidecars {
        if sidecar.exists() {
            return Err(NewError::Exists(format!(
                "{} already exists",
                sidecar.display()
            )));
        }
        crate::core::transaction::check_inside(&solution.root, sidecar)
            .map_err(NewError::Invalid)?;
        refuse_file_on_the_way(&solution.root, sidecar)?;
    }
    if request.kind == Kind::Project {
        // twaco.toml would not load with a dependency it does not declare, or on itself.
        for dependency in &request.depends_on {
            if *dependency == request.name {
                return Err(NewError::Invalid(format!(
                    "project {} cannot depend on itself",
                    request.name
                )));
            }
            if solution.project(dependency).is_none() {
                return Err(NewError::Invalid(format!(
                    "--depends-on {dependency} is not a project of this solution; create it first"
                )));
            }
        }
    }
    let (config_before, config_after) =
        if request.kind == Kind::Project && declared_project.is_none() {
            let path = solution.root.join(CONFIG_FILE);
            // A bare solution has no twaco.toml yet: the project's entry is its first content.
            let before = if solution.projects.is_empty() && !path.exists() {
                String::new()
            } else {
                std::fs::read_to_string(&path)
                    .map_err(|error| NewError::Invalid(format!("{}: {error}", path.display())))?
            };
            let eol = workspace::line_ending(&before);
            let separator = if before.is_empty() || before.ends_with('\n') {
                ""
            } else {
                eol
            };
            let dependencies = if request.depends_on.is_empty() {
                String::new()
            } else {
                format!(
                    "depends_on = [{}]\n",
                    request
                        .depends_on
                        .iter()
                        .map(|dependency| format!("\"{}\"", dependency.replace('"', "\\\"")))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };
            let addition = format!(
                "{}[[project]]\nname = \"{}\"\nroot = \"{}\"\n{dependencies}",
                if before.is_empty() { "" } else { "\n" },
                request.name.replace('"', "\\\""),
                request.name.replace('"', "\\\"")
            );
            (
                Some(before.clone()),
                Some(format!(
                    "{before}{separator}{}",
                    addition.replace('\n', eol)
                )),
            )
        } else {
            (None, None)
        };
    let theme_props = request.tokens.as_ref().map(|_| {
        serde_json::from_str::<Value>(&theme_content(&rendered)).expect("rendered theme")["props"]
            .as_array()
            .unwrap()
            .clone()
    });
    Ok(Plan {
        theme_props,
        request: request.clone(),
        project: project_name,
        entity_path: path,
        entity,
        sidecars,
        duration_ms: duration,
        cron,
        script,
        config_before,
        config_after,
    })
}

pub(crate) fn apply(
    solution: &Solution,
    plan: &Plan,
    lock: &WorkspaceLock,
) -> Result<(), NewError> {
    let mut transaction = Transaction::new(&solution.root, "new entity");
    transaction
        .create_file(&plan.entity_path, plan.entity.clone())
        .map_err(NewError::Write)?;
    for (path, bytes) in &plan.sidecars {
        transaction
            .create_file(path, bytes.clone())
            .map_err(NewError::Write)?;
    }
    if let (Some(before), Some(after)) = (&plan.config_before, &plan.config_after) {
        let config = solution.root.join(CONFIG_FILE);
        if solution.projects.is_empty() && before.is_empty() && !config.exists() {
            transaction
                .create_file(&config, after.as_bytes().to_vec())
                .map_err(NewError::Write)?;
        } else {
            transaction
                .replace_file(&config, before.as_bytes(), after.as_bytes().to_vec())
                .map_err(NewError::Write)?;
        }
    }
    transaction.apply(lock).map_err(NewError::Write)?;
    Ok(())
}

pub fn plan_json(solution: &Solution, plan: &Plan, applied: bool) -> Value {
    let relative = |path: &Path| solution.relative(path);
    let mut warnings = notification::warnings(solution, &plan.request);
    if plan.request.kind == Kind::Theme {
        for prop in &plan.request.props {
            if let Some((name, _)) = prop.split_once('=') {
                if !crate::core::mashup::tokens::mapped(name) {
                    warnings.push(format!("{name}: not in twaco's mapping"));
                }
            }
        }
    }
    if let Some(props) = &plan.theme_props {
        for prop in props {
            let name = prop["name"].as_str().unwrap();
            if !crate::core::mashup::tokens::mapped(name)
                && !warnings.iter().any(|w| w.starts_with(&format!("{name}:")))
            {
                warnings.push(format!("{name}: not in twaco's mapping"));
            }
        }
    }
    let mut report = json!({ "warnings": warnings, "scope": "repository", "deploy_command": format!("twaco deploy --only-projects {} --apply", plan.project), "note": "Repository only; deploy imports it on the server. The server adds template configuration tables absent from the repository; after the first deploy read-back use twaco entity pull to take them.", "applied": applied, "kind": plan.request.kind.word(), "name": plan.request.name, "project": plan.project, "files": std::iter::once(relative(&plan.entity_path)).chain(plan.sidecars.iter().map(|(path, _)| relative(path))).collect::<Vec<_>>(), "twaco_toml": plan.config_after.as_ref().map(|_| if plan.config_before.as_deref() == Some("") { "created" } else { "project appended" }), "every_ms": plan.duration_ms, "cron": plan.cron, "runs": plan.script.as_ref().map(|code| code.lines().next().unwrap_or_default()) });
    if let Some(props) = &plan.theme_props {
        report["theme_props"] = json!(props);
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::commands::{self, Mode, Notices};

    #[test]
    fn directory_services_preserve_export_defaults_and_have_goldens() {
        let (_dir, solution) = fixture();
        for (kind, class, tables) in [
            (
                "ldap",
                "LDAPDirectoryService",
                vec!["LDAPProxyConfiguration"],
            ),
            (
                "active-directory",
                "ActiveDirectoryDirectoryService",
                vec![
                    "Connection",
                    "SchemaMappings",
                    "GroupMappings",
                    "UserProvisioning",
                    "UserDefaults",
                    "UserProvisioningExclusionList",
                    "UserExtensionPropertyMapping",
                    "GroupComparisonExclusionList",
                ],
            ),
        ] {
            let mut request = request(Kind::DirectoryService, "Acme.Orders.Directory");
            request.directory_type = Some(kind.into());
            let planned = plan(&solution, &request).unwrap();
            assert_golden(&format!("directory-{kind}"), &planned.entity);
            let xml = String::from_utf8(planned.entity.clone()).unwrap();
            assert!(xml.contains(&format!(
                "className=\"com.thingworx.security.directoryservices.{class}\""
            )));
            assert!(xml.contains("enabled=\"false\""));
            assert!(xml.contains("priority=\"1\""));
            assert_eq!(xml.matches("<ConfigurationTables>").count(), 1);
            assert_eq!(xml.matches("<ConfigurationTableDefinitions").count(), 1);
            assert_eq!(xml.matches("<ConfigurationTable ").count(), tables.len());
            assert_eq!(xml.matches("<adminPassword/>").count(), 1);
            for table in tables {
                assert!(xml.contains(&format!("name=\"{table}\"")));
            }
            let warning = plan_json(&solution, &planned, false)["warnings"].to_string();
            assert!(warning.contains("disabled") && warning.contains("Composer"));
            assert!(!planned.entity_path.exists());
            request.server = Some("directory.example.invalid".into());
            request.port = Some("636".into());
            request.priority = Some("3".into());
            let changed = String::from_utf8(plan(&solution, &request).unwrap().entity).unwrap();
            let default_port = if kind == "ldap" { "10389.0" } else { "389" };
            let port = if kind == "ldap" { "636.0" } else { "636" };
            assert_eq!(
                changed,
                xml.replace("priority=\"1\"", "priority=\"3\"")
                    .replace(
                        "<server><![CDATA[localhost]]></server>",
                        "<server><![CDATA[directory.example.invalid]]></server>"
                    )
                    .replace(
                        &format!("<port>{default_port}</port>"),
                        &format!("<port>{port}</port>")
                    )
            );
            apply(&solution, planned.request.clone());
            std::fs::remove_file(planned.entity_path).unwrap();
        }
    }

    #[test]
    fn directory_service_requires_type_and_valid_connection_numbers() {
        let (_dir, solution) = fixture();
        let mut request = request(Kind::DirectoryService, "Acme.Orders.Directory");
        for kind in [None, Some("other")] {
            request.directory_type = kind.map(str::to_string);
            assert!(plan(&solution, &request)
                .unwrap_err()
                .to_string()
                .contains("--type"));
        }
        request.directory_type = Some("ldap".into());
        for port in ["0", "65536", "abc", "-1"] {
            request.port = Some(port.into());
            assert!(plan(&solution, &request)
                .unwrap_err()
                .to_string()
                .contains("--port"));
        }
        request.port = None;
        request.priority = Some("abc".into());
        assert!(plan(&solution, &request)
            .unwrap_err()
            .to_string()
            .contains("--priority"));
        request.priority = None;
        for host in ["", "a b", "x<y", "user@host", "a]]>b"] {
            request.server = Some(host.into());
            assert!(plan(&solution, &request)
                .unwrap_err()
                .to_string()
                .contains("--host"));
        }
        // The server keeps the host as CDATA; writing it the same way keeps the read-back equal.
        request.server = Some("ldap.example.invalid".into());
        let planned = plan(&solution, &request).unwrap();
        assert!(String::from_utf8_lossy(&planned.entity)
            .contains("<server><![CDATA[ldap.example.invalid]]></server>"));
    }

    const HANDLER_ID: &str = "11111111-2222-4333-8444-555555555555";

    #[test]
    fn notification_kinds_refuse_repeated_entries() {
        let (_dir, solution) = fixture();
        let mut group = request(Kind::ThingGroup, "Acme.Orders.Site");
        group.members = vec!["Acme.Orders.Pump".into(), "Acme.Orders.Pump".into()];
        assert!(plan(&solution, &group)
            .unwrap_err()
            .to_string()
            .contains("--member Acme.Orders.Pump is given twice"));
        let mut definition = request(Kind::Notification, "Acme.Orders.Started");
        definition.events = vec!["Thing:Acme.Orders.Pump:ThingStart".into(); 2];
        assert!(plan(&solution, &definition)
            .unwrap_err()
            .to_string()
            .contains("--event"));
    }

    #[test]
    fn notification_kinds_match_export_structure_and_have_goldens() {
        let (_dir, solution) = fixture();
        let mut group = request(Kind::ThingGroup, "Acme.Orders.Site");
        group.members = vec!["Acme.Orders.Pump".into()];
        let mut definition = request(Kind::Notification, "Acme.Orders.Started");
        definition.contents = vec!["Acme.Orders.Email".into()];
        definition.events = vec!["Thing:Acme.Orders.Pump:ThingStart".into()];
        definition.recipients = vec![format!(
            "{}={HANDLER_ID}:User:Acme.Operator",
            definition.events[0]
        )];
        let mut content = request(Kind::NotificationContent, "Acme.Orders.Email");
        content.handler = Some("Acme.Orders.Mail".into());
        content.handler_id = Some(HANDLER_ID.into());
        content.fields = vec!["subject:STRING".into(), "body:TEXT".into()];
        content.sets = vec!["subject=Started & ready".into(), "body=Pump <ready>".into()];
        for (request, golden, tag) in [
            (&group, "thing-group", "ThingGroup"),
            (&definition, "notification", "NotificationDefinition"),
            (&content, "notification-content", "NotificationContent"),
        ] {
            let plan = plan(&solution, request).unwrap();
            assert_golden(golden, &plan.entity);
            let tokens = scan::tokenize(&plan.entity).unwrap();
            let at = crate::core::sidecar::entity_element(&tokens, &plan.entity).unwrap();
            assert_eq!(tokens[at].name.of(&plan.entity), tag.as_bytes());
            for child in [
                "avatar",
                "DesignTimePermissions",
                "RunTimePermissions",
                "VisibilityPermissions",
                "ConfigurationTableDefinitions",
                "ConfigurationTables",
            ] {
                assert_eq!(
                    scan::child_tags(&tokens, &plan.entity, child, at).len(),
                    1,
                    "{child}"
                );
            }
            assert!(!plan.entity.contains(&b'\r'));
        }
        let xml = String::from_utf8(plan(&solution, &group).unwrap().entity).unwrap();
        assert!(xml.contains("<Member name=\"Acme.Orders.Pump\" type=\"Thing\"/>"));
        let xml = String::from_utf8(plan(&solution, &definition).unwrap().entity).unwrap();
        assert!(xml.contains("<Contents><Member name=\"Acme.Orders.Email\"/></Contents>"));
        assert!(xml.contains(&format!("<Recipients><Event eventName=\"ThingStart\" source=\"Acme.Orders.Pump\" sourceType=\"Thing\"><Handler id=\"{HANDLER_ID}\"><Member name=\"Acme.Operator\" type=\"User\"/>")));
        let planned = plan(&solution, &content).unwrap();
        let rows = crate::core::config_table::repository_rows(&planned.entity, "Content").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["body"], "Pump <ready>");
        assert_eq!(rows[0]["subject"], "Started & ready");
        let xml = String::from_utf8(planned.entity).unwrap();
        assert!(xml.contains("isMultiRow=\"false\" name=\"Content\""));
        assert!(xml.contains("<HandlerEntity name=\"Acme.Orders.Mail\" type=\"Thing\"/>"));
        assert!(xml.contains(&format!("handlerID=\"{HANDLER_ID}\"")));
        assert_eq!(
            plan_json(&solution, &plan(&solution, &definition).unwrap(), false)["warnings"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        group.members = vec!["Acme.Pump & <unit>".into()];
        definition.contents = vec!["Acme.Email & <unit>".into()];
        content.handler = Some("Acme.Mail & <unit>".into());
        for request in [&group, &definition, &content] {
            let planned = plan(&solution, request).unwrap();
            let xml = String::from_utf8(planned.entity).unwrap();
            assert!(xml.contains("&amp; &lt;unit&gt;"));
        }
        for kind in [Kind::ThingGroup, Kind::Notification] {
            let blank = request(kind, "Acme.Orders.Empty");
            let xml = String::from_utf8(plan(&solution, &blank).unwrap().entity).unwrap();
            assert!(xml.contains(if kind == Kind::ThingGroup {
                "<Members></Members>"
            } else {
                "<Contents></Contents>"
            }));
        }
    }

    #[test]
    fn notification_refusals_do_not_disclose_cells_and_obey_project_and_collision_rules() {
        let (_dir, mut solution) = fixture();
        let mut content = request(Kind::NotificationContent, "Acme.Orders.Email");
        assert!(plan(&solution, &content)
            .unwrap_err()
            .to_string()
            .contains("--handler"));
        content.handler = Some("Acme.Mail".into());
        content.handler_id = Some("bad".into());
        assert!(plan(&solution, &content)
            .unwrap_err()
            .to_string()
            .contains("GUID"));
        content.handler_id = Some(HANDLER_ID.into());
        assert!(plan(&solution, &content)
            .unwrap_err()
            .to_string()
            .contains("NotificationHandler alone is not a handler"));
        content.fields = vec!["subject:STRING".into(), "password:PASSWORD".into()];
        for cell in [
            "missing=private-value",
            "password=private-value",
            "private-value",
        ] {
            content.sets = vec![cell.into()];
            let error = plan(&solution, &content).unwrap_err().to_string();
            assert!(!error.contains("private-value"));
        }
        for (base, value) in [
            ("BOOLEAN", "yes"),
            ("INTEGER", "1.5"),
            ("LONG", "large"),
            ("NUMBER", "NaN"),
            ("GUID", "bad"),
            ("JSON", "broken"),
            ("INFOTABLE", "{}"),
            ("STRING", "duplicate"),
        ] {
            content.fields = vec![format!("value:{base}")];
            content.sets = vec![format!("value={value}")];
            if value == "duplicate" {
                content.sets.push("value=second".into());
            }
            assert!(plan(&solution, &content).is_err(), "{base}");
        }
        content.fields = vec!["subject:STRING".into()];
        let mut definition = request(Kind::Notification, "Acme.Orders.Started");
        definition.recipients = vec![format!(
            "Thing:Acme.Pump:ThingStart={HANDLER_ID}:User:Acme.Operator"
        )];
        assert!(plan(&solution, &definition)
            .unwrap_err()
            .to_string()
            .contains("also be listed"));
        definition.recipients.clear();
        definition.events = vec!["malformed".into()];
        assert!(plan(&solution, &definition).is_err());
        for kind in [
            Kind::ThingGroup,
            Kind::Notification,
            Kind::NotificationContent,
        ] {
            let mut request = if kind == Kind::NotificationContent {
                content.clone()
            } else {
                request(kind, "Acme.Orders.New")
            };
            request.sets.clear();
            request.description = "quotes \" & <ready>".into();
            let planned = plan(&solution, &request).unwrap();
            assert!(String::from_utf8_lossy(&planned.entity)
                .contains("quotes &quot; &amp; &lt;ready&gt;"));
            std::fs::create_dir_all(planned.entity_path.parent().unwrap()).unwrap();
            std::fs::write(&planned.entity_path, &planned.entity).unwrap();
            assert!(matches!(
                plan(&solution, &request),
                Err(NewError::Exists(_))
            ));
            std::fs::remove_file(&planned.entity_path).unwrap();
            solution.projects[0].collections = vec!["Things".into()];
            assert!(plan(&solution, &request)
                .unwrap_err()
                .to_string()
                .contains("collections"));
            solution.projects[0].collections.clear();
        }
    }

    #[test]
    fn handler_fields_resolve_from_extension_metadata_through_a_template_chain() {
        let (_dir, solution) = fixture();
        let root = &solution.root;
        std::fs::create_dir_all(root.join("extension/configfiles")).unwrap();
        std::fs::write(
            root.join("extension/configfiles/metadata.xml"),
            include_str!("new/fixtures/handler-metadata.xml"),
        )
        .unwrap();
        let mut config = std::fs::read_to_string(root.join("twaco.toml")).unwrap();
        config.push_str("\n[[extension]]\nroot = 'extension'\nname = 'Acme.Mail'\n");
        std::fs::write(root.join("twaco.toml"), config).unwrap();
        std::fs::write(root.join("app/Things/Acme.Mail.xml"), "<Entities><Things><Thing name='Acme.Mail' projectName='Acme.Orders' thingTemplate='Acme.MailChild'/></Things></Entities>").unwrap();
        std::fs::write(root.join("app/ThingTemplates/Acme.MailChild.xml"), "<Entities><ThingTemplates><ThingTemplate name='Acme.MailChild' projectName='Acme.Orders' baseThingTemplate='Acme.MailTemplate'/></ThingTemplates></Entities>").unwrap();
        let solution = Solution::load(&root.join("twaco.toml")).unwrap();
        let mut content = request(Kind::NotificationContent, "Acme.Orders.Email");
        content.handler = Some("Acme.Mail".into());
        content.handler_id = Some(HANDLER_ID.into());
        content.sets = vec!["subject=Ready".into(), "body=Mail body".into()];
        let plan = plan(&solution, &content).unwrap();
        let xml = String::from_utf8(plan.entity).unwrap();
        assert!(xml.contains("name=\"subject\" baseType=\"STRING\""));
        assert!(xml.contains("name=\"body\" baseType=\"TEXT\""));
        assert!(xml.contains("aspect.friendlyName=\"Subject\""));
        assert!(xml.contains("<subject>Ready</subject>"));
    }

    #[test]
    fn the_envelope_takes_the_entity_line_endings() {
        let entity = b"<Thing\r\n         name=\"Acme.Orders.T\"></Thing>";
        let crlf = document("Things", entity);
        let text = String::from_utf8(crlf).unwrap();
        assert_eq!(text.matches('\n').count(), text.matches("\r\n").count());
        let lf = String::from_utf8(document("Things", b"<Thing name=\"Acme.Orders.T\"/>")).unwrap();
        assert!(!lf.contains('\r'));
    }

    fn fixture() -> (tempfile::TempDir, Solution) {
        let dir = tempfile::Builder::new()
            .prefix("twaco-entity-new-")
            .tempdir()
            .unwrap();
        std::fs::write(
            dir.path().join("twaco.toml"),
            "[solution]\nsrc = \"src\"\n[[project]]\nname = \"Acme.Orders\"\nroot = \"app\"\n",
        )
        .unwrap();
        for collection in [
            "Things",
            "ThingTemplates",
            "ThingShapes",
            "DataShapes",
            "Projects",
        ] {
            std::fs::create_dir_all(dir.path().join("app").join(collection)).unwrap();
        }
        std::fs::write(
            dir.path().join("app/Projects/Acme.Orders.xml"),
            "<Entities><Projects><Project name=\"Acme.Orders\" projectName=\"Acme.Orders\"/></Projects></Entities>",
        )
        .unwrap();
        std::fs::write(dir.path().join("app/ThingTemplates/GenericThing.xml"), "<Entities><ThingTemplates><ThingTemplate name=\"GenericThing\" projectName=\"Acme.Orders\"/></ThingTemplates></Entities>").unwrap();
        let solution = Solution::load(&dir.path().join("twaco.toml")).unwrap();
        (dir, solution)
    }

    fn request(kind: Kind, name: &str) -> NewRequest {
        NewRequest {
            kind,
            name: name.into(),
            project: None,
            description: String::new(),
            visibility: Vec::new(),
            template: None,
            shapes: Vec::new(),
            value_stream: None,
            base: None,
            fields: Vec::new(),
            members: Vec::new(),
            contents: Vec::new(),
            events: Vec::new(),
            recipients: Vec::new(),
            handler: None,
            handler_id: None,
            sets: Vec::new(),
            directory_type: None,
            server: None,
            port: None,
            priority: None,
            every: None,
            cron: None,
            run_as: None,
            disabled: false,
            then: None,
            script: None,
            data_shape: None,
            indexes: Vec::new(),
            file: None,
            background: None,
            foreground: None,
            secondary_background: None,
            line_color: None,
            line_style: None,
            line_thickness: None,
            bold: false,
            italic: false,
            underline: false,
            text_size: None,
            image: None,
            display_string: None,
            state_type: None,
            states: Vec::new(),
            items: Vec::new(),
            default: false,
            label: None,
            from: None,
            props: Vec::new(),
            tokens: None,
            depends_on: Vec::new(),
            tools: Vec::new(),
            service_resources: Vec::new(),
            file_resources: Vec::new(),
            prompts: Vec::new(),
            describe: Vec::new(),
            namespaces: Vec::new(),
            skills: Vec::new(),
            resolver: None,
            taxonomy: Vec::new(),
            instructions: None,
            instructions_file: None,
            agent_description: None,
            display_name: None,
            theme_content: None,
            media_encoded: None,
        }
    }

    fn apply(solution: &Solution, request: NewRequest) -> Plan {
        let command = commands::entity_new::Request {
            request,
            mode: Mode::Apply,
            lock_label: "test new entity",
            fetch_profile: None,
        };
        commands::entity_new::execute(solution, &command, &mut Notices::default())
            .unwrap()
            .plan
    }

    #[test]
    fn a_data_shape_infotable_field_can_name_its_data_shape() {
        let (_dir, solution) = fixture();
        let mut shape = request(Kind::DataShape, "Acme.Orders.Batch_DS");
        shape.fields = vec![
            "id:STRING:primary".into(),
            "rows:INFOTABLE:Acme.Orders.Row_DS".into(),
            "keyed:INFOTABLE:Acme.Orders.Row_DS:primary".into(),
        ];
        let planned = plan(&solution, &shape).unwrap();
        let xml = std::str::from_utf8(&planned.entity).unwrap();
        assert_eq!(
            xml.matches("aspect.dataShape=\"Acme.Orders.Row_DS\"")
                .count(),
            2,
            "{xml}"
        );
        assert_eq!(
            xml.matches("aspect.isPrimaryKey=\"true\"").count(),
            2,
            "{xml}"
        );
        let sidecar = String::from_utf8(planned.sidecars[0].1.clone()).unwrap();
        assert!(
            sidecar.contains("\"dataShape\": \"Acme.Orders.Row_DS\""),
            "{sidecar}"
        );
        for bad in [
            "rows:STRING:Acme.Orders.Row_DS",
            "rows:INFOTABLE:",
            "a:INFOTABLE:B:C",
        ] {
            let mut shape = request(Kind::DataShape, "Acme.Orders.Bad_DS");
            shape.fields = vec![bad.into()];
            assert!(plan(&solution, &shape).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_plan_that_must_fetch_a_platform_template_takes_the_workspace_lock() {
        let (_dir, solution) = fixture();
        let plan = |template: &str| {
            let mut thing = request(Kind::Thing, "Acme.Orders.Store");
            thing.template = Some(template.into());
            commands::entity_new::execute(
                &solution,
                &commands::entity_new::Request {
                    request: thing,
                    mode: Mode::Plan,
                    lock_label: "test new entity",
                    fetch_profile: Some("default".into()),
                },
                &mut Notices::default(),
            )
        };
        let held = crate::core::lock::acquire_for(&solution, "another command").unwrap();
        // The cache is the workspace's: filling it waits for the lock another command holds.
        assert!(matches!(
            plan("FileRepository"),
            Err(commands::entity_new::CommandError::Lock(_))
        ));
        // Nothing to fetch (the solution defines GenericThing): a plan takes no lock.
        assert!(plan("GenericThing").is_ok());
        drop(held);
    }

    fn assert_golden(name: &str, actual: &[u8]) {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/core/entity/new/golden")
            .join(format!("{name}.xml"));
        if std::env::var_os("TWACO_BLESS").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, actual).unwrap();
        }
        assert_eq!(
            std::fs::read(&path).unwrap_or_else(|error| panic!(
                "{}: set TWACO_BLESS=1 to create it ({error})",
                path.display()
            )),
            actual,
            "{name} differs from its 10.1 golden export"
        );
    }

    #[test]
    fn a_new_thing_has_the_stored_values_of_the_persistent_properties_it_inherits() {
        let (_dir, solution) = fixture();
        let template = |name: &str, base: &str, properties: &str| {
            format!("<Entities><ThingTemplates><ThingTemplate name=\"{name}\" baseThingTemplate=\"{base}\" projectName=\"Acme.Orders\"><ThingShape><PropertyDefinitions>{properties}</PropertyDefinitions></ThingShape></ThingTemplate></ThingTemplates></Entities>")
        };
        let property = |name: &str, base_type: &str, persistent: bool, default: &str| {
            format!("<PropertyDefinition name=\"{name}\" baseType=\"{base_type}\" aspect.isPersistent=\"{persistent}\" aspect.defaultValue=\"{default}\"/>")
        };
        std::fs::write(
            solution
                .root
                .join("app/ThingTemplates/Acme.Orders.Base_TT.xml"),
            template(
                "Acme.Orders.Base_TT",
                "GenericThing",
                &property("count", "INTEGER", true, "3"),
            ),
        )
        .unwrap();
        std::fs::write(
            solution
                .root
                .join("app/ThingTemplates/Acme.Orders.Pump_TT.xml"),
            template(
                "Acme.Orders.Pump_TT",
                "Acme.Orders.Base_TT",
                &(property("note", "TEXT", true, "a]]&gt;b")
                    + property("speed", "NUMBER", false, "1").as_str()),
            ),
        )
        .unwrap();
        let mut thing = request(Kind::Thing, "Acme.Orders.Pump01");
        thing.template = Some("Acme.Orders.Pump_TT".into());
        let planned = plan(&solution, &thing).unwrap();
        let xml = std::str::from_utf8(&planned.entity).unwrap();
        assert!(
            xml.contains("<count><Value>3</Value><Timestamp>1970-01-01T00:00:00.000Z</Timestamp><Quality>UNKNOWN</Quality></count>"),
            "{xml}"
        );
        assert!(
            xml.contains("<note><Value><![CDATA[a]]]]><![CDATA[>b]]></Value>"),
            "{xml}"
        );
        assert!(!xml.contains("<speed>"), "{xml}");
    }

    #[test]
    fn a_timer_script_holding_the_cdata_terminator_is_split_cdata() {
        let (_dir, solution) = fixture();
        let mut timer = request(Kind::Timer, "Acme.Orders.Split_TM");
        timer.run_as = Some("Administrator".into());
        timer.then = Some("var s = \"]]>\";".into());
        let planned = plan(&solution, &timer).unwrap();
        let xml = std::str::from_utf8(&planned.entity).unwrap();
        assert!(
            xml.contains("<code><![CDATA[var s = \"]]]]><![CDATA[>\";]]></code>"),
            "{xml}"
        );
        let mut scheduler = request(Kind::Scheduler, "Acme.Orders.Split_SC");
        scheduler.run_as = Some("Administrator".into());
        scheduler.cron = Some("0 0 0 ? * ]]>".into());
        let planned = plan(&solution, &scheduler).unwrap();
        let xml = std::str::from_utf8(&planned.entity).unwrap();
        assert!(
            xml.contains("<schedule><![CDATA[0 0 0 ? * ]]]]><![CDATA[>]]></schedule>"),
            "{xml}"
        );
    }

    #[test]
    fn each_kind_plan_has_the_101_export_skeleton() {
        let (_dir, solution) = fixture();
        let mut thing = request(Kind::Thing, "Acme.Orders.Manager");
        thing.shapes.push("Acme.Orders.Audit_TS".into());
        std::fs::write(solution.root.join("app/ThingShapes/Acme.Orders.Audit_TS.xml"), "<Entities><ThingShapes><ThingShape name=\"Acme.Orders.Audit_TS\" projectName=\"Acme.Orders\"/></ThingShapes></Entities>").unwrap();
        let mut template = request(Kind::ThingTemplate, "Acme.Orders.Manager_TT");
        template.base = Some("GenericThing".into());
        let shape = request(Kind::ThingShape, "Acme.Orders.Audit2_TS");
        let mut data = request(Kind::DataShape, "Acme.Orders.Order_DS");
        data.fields = vec!["id:STRING:primary".into(), "created:DATETIME".into()];
        let mut timer = request(Kind::Timer, "Acme.Orders.Refresh_TM");
        timer.every = Some("30s".into());
        timer.run_as = Some("Administrator".into());
        timer.then = Some("me.Refresh();".into());
        let mut scheduler = request(Kind::Scheduler, "Acme.Orders.Nightly_SC");
        scheduler.run_as = Some("Administrator".into());
        scheduler.cron = Some("0 0 2 * * ?".into());
        let plans = [thing, template, shape, data, timer, scheduler]
            .map(|request| plan(&solution, &request).unwrap());
        for (name, plan) in [
            "thing",
            "thing-template",
            "thing-shape",
            "data-shape",
            "timer",
            "scheduler",
        ]
        .iter()
        .zip(&plans)
        {
            assert_golden(name, &plan.entity);
        }
        for plan in &plans {
            let xml = std::str::from_utf8(&plan.entity).unwrap();
            assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
            assert!(xml.contains("majorVersion=\"10\""));
            assert!(xml.contains("minorVersion=\"1\""));
        }
        assert!(std::str::from_utf8(&plans[0].entity)
            .unwrap()
            .contains("enabled=\"true\""));
        assert!(std::str::from_utf8(&plans[1].entity)
            .unwrap()
            .contains("SharedConfigurationTables"));
        assert!(std::str::from_utf8(&plans[3].entity)
            .unwrap()
            .contains("aspect.isPrimaryKey=\"true\""));
        assert_eq!(String::from_utf8(plans[3].sidecars[0].1.clone()).unwrap(), "[\n  {\n    \"name\": \"id\",\n    \"baseType\": \"STRING\",\n    \"ordinal\": \"1\",\n    \"description\": \"\",\n    \"aspects\": {\n      \"isPrimaryKey\": true\n    }\n  },\n  {\n    \"name\": \"created\",\n    \"baseType\": \"DATETIME\",\n    \"ordinal\": \"2\",\n    \"description\": \"\",\n    \"aspects\": {\n      \"isPrimaryKey\": false\n    }\n  }\n]\n");
        assert!(std::str::from_utf8(&plans[4].entity)
            .unwrap()
            .contains("<updateRate>30000.0</updateRate>"));
        assert!(std::str::from_utf8(&plans[4].entity)
            .unwrap()
            .contains("eventName=\"Timer\""));
        assert!(std::str::from_utf8(&plans[5].entity)
            .unwrap()
            .contains("<![CDATA[0 0 2 * * ?]]>"));
    }

    /// Planning reads the media file once. Removing it afterwards cannot panic or change the
    /// planned content, and a request that skipped planning returns an error.
    #[test]
    fn media_is_read_once_and_rendering_never_reads_the_file() {
        let (_dir, solution) = fixture();
        let image = solution.root.join("pixel.png");
        let png = base64::engine::general_purpose::STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNg+A8AAAEBAQBcDQotAAAAAElFTkSuQmCC")
            .unwrap();
        std::fs::write(&image, &png).unwrap();
        let mut media = request(Kind::Media, "Acme.Orders.Pixel_MD");
        media.file = Some(image.clone());
        MEDIA_READS.with(|reads| reads.set(0));
        let plan = plan(&solution, &media).unwrap();
        assert_eq!(
            MEDIA_READS.with(std::cell::Cell::get),
            1,
            "planning must read the media file exactly once"
        );
        std::fs::remove_file(&image).unwrap();
        let xml = String::from_utf8(plan.entity).unwrap();
        let encoded = base64::engine::general_purpose::STANDARD.encode(&png);
        assert!(
            xml.contains(&format!("<content><![CDATA[{encoded}]]></content>")),
            "{xml}"
        );

        let error = make_xml(&solution, &media, "app", &[], &[], None, None, None).unwrap_err();
        assert!(
            error.to_string().contains("plan the media entity again"),
            "{error}"
        );
    }

    #[test]
    fn new_menu_root_description_matches_menu_attribute() {
        let mut request = request(Kind::Menu, "Acme.Main");
        request.description = "Main navigation & tools ]]>".into();
        request.label = Some("Main".into());
        let xml = menu_xml(&request, "Acme").unwrap();
        assert!(
            xml.contains(
                "<description><![CDATA[Main navigation & tools ]]]]><![CDATA[>]]></description>"
            ),
            "{xml}"
        );
        assert!(xml.contains("<title><![CDATA[Main]]></title>"));
    }

    #[test]
    fn new_kind_plans_have_101_export_goldens() {
        let (_dir, solution) = fixture();
        std::fs::write(solution.root.join("app/DataShapes/Acme.Orders.Row_DS.xml"), "<Entities><DataShapes><DataShape name=\"Acme.Orders.Row_DS\"><FieldDefinitions><FieldDefinition aspect.isPrimaryKey=\"true\" name=\"id\" baseType=\"STRING\"/></FieldDefinitions></DataShape></DataShapes></Entities>").unwrap();
        let image = solution.root.join("pixel.png");
        std::fs::write(
            &image,
            base64::engine::general_purpose::STANDARD
                .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNg+A8AAAEBAQBcDQotAAAAAElFTkSuQmCC")
                .unwrap(),
        )
        .unwrap();
        let encoded = media_content(&image).unwrap();
        assert!(base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .unwrap()
            .starts_with(b"\x89PNG\r\n\x1a\n"));
        let mut table = request(Kind::DataTable, "Acme.Orders.Rows_DT");
        table.data_shape = Some("Acme.Orders.Row_DS".into());
        table.indexes.push("byId=id".into());
        let mut stream = request(Kind::Stream, "Acme.Orders.Events_ST");
        stream.data_shape = Some("Acme.Orders.Row_DS".into());
        let value_stream = request(Kind::ValueStream, "Acme.Orders.Values_VS");
        let mut media = request(Kind::Media, "Acme.Orders.Pixel_MD");
        media.file = Some(image);
        let mut style = request(Kind::Style, "Acme.Orders.Good_SD");
        style.background = Some("#66cc33".into());
        style.foreground = Some("#000000".into());
        style.bold = true;
        let mut state = request(Kind::State, "Acme.Orders.Speed_SD");
        state.state_type = Some("numeric".into());
        state.states = vec![
            "<2000=Normal;background:#66cc33".into(),
            "<3000=Fast;background:#f9ef6b".into(),
            "*=Overload;background:#ff0000".into(),
        ];
        let mut menu = request(Kind::Menu, "Acme.Orders.Main_MN");
        menu.items = vec![
            "Home=Acme.Orders.Home_MU".into(),
            "Orders=Acme.Orders.Orders_MU".into(),
        ];
        menu.default = true;
        let mut theme = request(Kind::Theme, "Acme.Orders.Theme_TH");
        theme
            .props
            .push("e-button-primary-fontcolor=#ffffff".into());
        // Verified live: deployed as written, a new Network reads back as kept.
        let network = request(Kind::Network, "Acme.Orders.Plant_NW");
        for (name, request) in [
            ("data-table", table),
            ("stream", stream),
            ("value-stream", value_stream),
            ("media", media),
            ("style", style),
            ("state", state),
            ("menu", menu),
            ("theme", theme),
            ("network", network),
        ] {
            assert_golden(name, &plan(&solution, &request).unwrap().entity);
        }
    }

    #[test]
    fn rbac_kinds_have_1021_export_goldens() {
        let (_dir, solution) = fixture();
        for (kind, tag, name) in [
            (Kind::Role, "Role", "role"),
            (Kind::PermissionGroup, "PermissionGroup", "permission-group"),
        ] {
            let request = request(kind, "Acme.Orders.Access");
            let planned = plan(&solution, &request).unwrap();
            assert_golden(name, &planned.entity);
            let tokens = scan::tokenize(&planned.entity).unwrap();
            let entity = crate::core::sidecar::entity_element(&tokens, &planned.entity).unwrap();
            assert_eq!(tokens[entity].name.of(&planned.entity), tag.as_bytes());
            let members = scan::child_tags(&tokens, &planned.entity, "Members", entity);
            assert_eq!(members.len(), 1);
            assert!(scan::child_tags(&tokens, &planned.entity, "Members", members[0]).is_empty());
            assert_eq!(
                scan::child_tags(&tokens, &planned.entity, "EntityPermissions", entity).len(),
                usize::from(kind == Kind::PermissionGroup)
            );
        }
    }

    #[test]
    fn ai_kinds_have_goldens_the_ai_gate_accepts_and_refuse_what_the_server_would() {
        let (_dir, solution) = fixture();
        std::fs::write(
            solution.root.join("app/Things/Acme.Orders.Manager.xml"),
            "<Entities><Things><Thing name=\"Acme.Orders.Manager\" projectName=\"Acme.Orders\" thingTemplate=\"GenericThing\"><ThingShape><ServiceDefinitions><ServiceDefinition name=\"GetOrders\" description=\"Lists the open orders\"><ResultType baseType=\"STRING\" name=\"result\"/></ServiceDefinition><ServiceDefinition name=\"Silent\"><ResultType baseType=\"STRING\" name=\"result\"/></ServiceDefinition></ServiceDefinitions></ThingShape></Thing></Things></Entities>",
        )
        .unwrap();
        std::fs::write(
            solution.root.join("app/Things/Acme.Orders.Resolver.xml"),
            "<Entities><Things><Thing name=\"Acme.Orders.Resolver\" projectName=\"Acme.Orders\" thingTemplate=\"GenericThing\"><ImplementedShapes><ImplementedShape name=\"HierarchyResolver\" type=\"ThingShape\"/></ImplementedShapes></Thing></Things></Entities>",
        )
        .unwrap();
        std::fs::write(
            solution.root.join("app/ThingTemplates/Acme.Orders.Order_TT.xml"),
            "<Entities><ThingTemplates><ThingTemplate name=\"Acme.Orders.Order_TT\" projectName=\"Acme.Orders\" baseThingTemplate=\"GenericThing\"/></ThingTemplates></Entities>",
        )
        .unwrap();

        let mut namespace = request(Kind::McpNamespace, "Acme.Orders.Tools_NS");
        namespace.description = "Order tools".into();
        namespace.tools = vec!["open_orders=Acme.Orders.Manager.GetOrders".into()];
        namespace.service_resources = vec!["orders=Thing:Acme.Orders.Manager.GetOrders".into()];
        namespace.file_resources = vec!["manual=Acme.Orders.Files:/Manuals/orders.md".into()];
        namespace.prompts = vec!["status=Summarise order {{order}} for {{customer}}".into()];
        namespace.describe = vec!["manual=The order handling manual".into()];
        let planned = plan(&solution, &namespace).unwrap();
        assert_golden("mcp-namespace", &planned.entity);
        let parsed = crate::core::agents::namespace(&planned.entity).unwrap();
        assert_eq!(parsed.tools[0].service, "GetOrders");
        assert_eq!(parsed.resources.len(), 2);
        std::fs::create_dir_all(planned.entity_path.parent().unwrap()).unwrap();
        std::fs::write(&planned.entity_path, &planned.entity).unwrap();

        let mut agent = request(Kind::AiAgent, "Acme.Orders.Agent");
        agent.namespaces = vec![
            "Acme.Orders.Tools_NS=open_orders,manual,status".into(),
            "AgentUtilities=resolve_entity".into(),
        ];
        agent.skills = vec!["SharedSkillsRepository:/orders".into()];
        agent.resolver = Some("Acme.Orders.Resolver".into());
        agent.taxonomy = vec!["Acme.Orders.Order_TT=order, orders".into()];
        agent.agent_description = Some("Answers questions about orders".into());
        agent.instructions = Some("Use the order tools.".into());
        let planned = plan(&solution, &agent).unwrap();
        assert_golden("ai-agent", &planned.entity);
        std::fs::create_dir_all(planned.entity_path.parent().unwrap()).unwrap();
        std::fs::write(&planned.entity_path, &planned.entity).unwrap();
        let discovered = workspace::discover(&solution);
        let (model, _) = types::load_model_from(&discovered);
        let report = crate::core::agents_check::run_in(&solution, &discovered, &model);
        assert!(report.problems.is_empty(), "{:?}", report.problems);

        let refused = |mut request: NewRequest, change: &dyn Fn(&mut NewRequest), wanted: &str| {
            change(&mut request);
            let error = plan(&solution, &request).unwrap_err().to_string();
            assert!(error.contains(wanted), "{wanted}: {error}");
        };
        let blank_namespace = request(Kind::McpNamespace, "Acme.Orders.Other_NS");
        refused(
            blank_namespace.clone(),
            &|_| {},
            "needs at least one --tool",
        );
        refused(
            blank_namespace.clone(),
            &|r| r.tools = vec!["x=Acme.Orders.Manager.Nope".into()],
            "has no service Nope",
        );
        refused(
            blank_namespace.clone(),
            &|r| r.tools = vec!["x=Acme.Orders.Missing.Run".into()],
            "write Thing:Acme.Orders.Missing.Run",
        );
        refused(
            blank_namespace.clone(),
            &|r| r.tools = vec!["x=Acme.Orders.Manager.Silent".into()],
            "give --describe x=text",
        );
        refused(
            blank_namespace.clone(),
            &|r| {
                r.tools = vec!["x=Acme.Orders.Manager.GetOrders".into()];
                r.describe = vec!["y=text".into()];
            },
            "--describe y names no tool",
        );
        refused(
            blank_namespace.clone(),
            &|r| r.tools = vec!["x=ThingShape:Acme.Orders.Manager.GetOrders".into()],
            "is a Thing in the repository, not a ThingShape",
        );
        for escape in [
            "x=Files:/../outside.md",
            "x=..:/a.md",
            "x=Files:\\Windows\\a",
            "x=Files:/a//b",
        ] {
            refused(
                blank_namespace.clone(),
                &|r| r.file_resources = vec![escape.into()],
                "must be name=Repository:/path",
            );
        }
        refused(
            blank_namespace,
            &|r| {
                r.tools = vec!["x=Acme.Orders.Manager.GetOrders".into()];
                r.prompts = vec!["x=Say hello".into()];
            },
            "x is listed more than once",
        );
        let blank_agent = request(Kind::AiAgent, "Acme.Orders.Other_Agent");
        refused(
            blank_agent.clone(),
            &|_| {},
            "needs at least one --namespace",
        );
        refused(
            blank_agent.clone(),
            &|r| r.namespaces = vec!["Acme.Orders.Tools_NS=nope".into()],
            "has no tool, resource or prompt nope",
        );
        refused(
            blank_agent.clone(),
            &|r| r.namespaces = vec!["Elsewhere_NS".into()],
            "no MCPNamespace Elsewhere_NS",
        );
        refused(
            blank_agent.clone(),
            &|r| r.namespaces = vec!["Acme.Orders.Tools_NS=open_orders,,status".into()],
            "has an empty item",
        );
        refused(
            blank_agent.clone(),
            &|r| {
                r.namespaces = vec!["AgentUtilities".into()];
                r.skills = vec!["SharedSkillsRepository:/../escape".into()];
            },
            "inside the repository",
        );
        refused(
            blank_agent,
            &|r| {
                r.namespaces = vec!["AgentUtilities".into()];
                r.resolver = Some("Acme.Orders.Manager".into());
            },
            "does not implement the HierarchyResolver",
        );
    }

    #[test]
    fn state_and_theme_content_use_the_exporter_layout() {
        let mut state = request(Kind::State, "Acme.Orders.Status_SD");
        state.state_type = Some("string".into());
        state.states = vec!["==Open=Open".into(), "*=Other".into()];
        let content = render_state_content(&state);
        let definitions = serde_json::from_str::<Value>(&content).unwrap();
        assert_eq!(definitions["stateDefinitions"][0]["defaultValue"], "Open");
        assert!(definitions["stateDefinitions"][0]
            .get("comparator")
            .is_none());
        assert!(definitions["stateDefinitions"][1]
            .get("comparator")
            .is_none());
        assert!(content.contains("\"stateDefinitions\" : [ {"));
        assert!(content.contains("      \"backgroundColor\" : \"\""));

        let (_dir, solution) = fixture();
        std::fs::create_dir_all(solution.root.join("app/StyleThemes")).unwrap();
        std::fs::write(
            solution
                .root
                .join("app/StyleThemes/Acme.Orders.Source_TH.xml"),
            "<Entities><StyleThemes><StyleTheme name=\"Acme.Orders.Source_TH\" projectName=\"Acme.Orders\"><content><![CDATA[{\"CustomCss\":\".acme{}\",\"props\":[],\"version\":\"0.1\"}]]></content></StyleTheme></StyleThemes></Entities>",
        )
        .unwrap();
        let mut theme = request(Kind::Theme, "Acme.Orders.Copy_TH");
        theme.from = Some("Acme.Orders.Source_TH".into());
        let entity = String::from_utf8(plan(&solution, &theme).unwrap().entity).unwrap();
        assert!(entity
            .contains("\"CustomCss\" : \".acme{}\",\n  \"props\" : [ ],\n  \"version\" : \"0.1\""));
    }

    #[test]
    fn new_kind_refusals_have_promised_codes() {
        let (_dir, solution) = fixture();
        let code = |request| plan(&solution, &request).unwrap_err().code();
        assert_eq!(
            code(request(Kind::DataTable, "Acme.Orders.Rows_DT")),
            ErrorCode::InvalidArguments
        );
        let mut unknown = request(Kind::Stream, "Acme.Orders.Events_ST");
        unknown.data_shape = Some("Acme.Orders.Missing_DS".into());
        assert_eq!(code(unknown), ErrorCode::UnknownEntity);
        let mut text = request(Kind::Media, "Acme.Orders.Text_MD");
        let path = solution.root.join("not-image.txt");
        std::fs::write(&path, "text").unwrap();
        text.file = Some(path);
        assert_eq!(code(text), ErrorCode::InvalidArguments);
        let mut style = request(Kind::Style, "Acme.Orders.Bad_SD");
        style.background = Some("green".into());
        assert_eq!(code(style), ErrorCode::InvalidArguments);
        let mut bad_text_size = request(Kind::Style, "Acme.Orders.TextSize_SD");
        bad_text_size.text_size = Some("huge".into());
        assert_eq!(code(bad_text_size), ErrorCode::InvalidArguments);
        let mut unknown_image = request(Kind::Style, "Acme.Orders.Image_SD");
        unknown_image.image = Some("Acme.Orders.Missing_MD".into());
        assert_eq!(code(unknown_image), ErrorCode::UnknownEntity);
        let mut state = request(Kind::State, "Acme.Orders.BadState_SD");
        state.state_type = Some("string".into());
        state.states = vec![">3=bad".into()];
        assert_eq!(code(state), ErrorCode::InvalidArguments);
        let mut stateless = request(Kind::State, "Acme.Orders.Empty_SD");
        stateless.state_type = Some("numeric".into());
        assert_eq!(code(stateless), ErrorCode::InvalidArguments);
        let mut non_numeric = request(Kind::State, "Acme.Orders.NonNumeric_SD");
        non_numeric.state_type = Some("numeric".into());
        non_numeric.states = vec!["<slow=bad".into()];
        assert_eq!(code(non_numeric), ErrorCode::InvalidArguments);
        let mut two_catch_alls = request(Kind::State, "Acme.Orders.CatchAll_SD");
        two_catch_alls.state_type = Some("numeric".into());
        two_catch_alls.states = vec!["*=first".into(), "*=second".into()];
        assert_eq!(code(two_catch_alls), ErrorCode::InvalidArguments);
        let mut numeric_catch_all_value = request(Kind::State, "Acme.Orders.Value_SD");
        numeric_catch_all_value.state_type = Some("numeric".into());
        numeric_catch_all_value.states = vec!["*3=bad".into()];
        assert_eq!(code(numeric_catch_all_value), ErrorCode::InvalidArguments);
        assert_eq!(
            code(request(Kind::Menu, "Acme.Orders.Empty_MN")),
            ErrorCode::InvalidArguments
        );
        let mut theme = request(Kind::Theme, "Acme.Orders.Theme_TH");
        theme.from = Some("Acme.Orders.Missing_TH".into());
        assert_eq!(code(theme), ErrorCode::UnknownEntity);

        let mut keyless = request(Kind::DataShape, "Acme.Orders.Keyless_DS");
        keyless.fields = vec!["id:STRING".into()];
        apply(&solution, keyless);
        let mut keyless_table = request(Kind::DataTable, "Acme.Orders.Keyless_DT");
        keyless_table.data_shape = Some("Acme.Orders.Keyless_DS".into());
        assert_eq!(code(keyless_table), ErrorCode::InvalidArguments);
        let mut keyless_stream = request(Kind::Stream, "Acme.Orders.Keyless_ST");
        keyless_stream.data_shape = Some("Acme.Orders.Keyless_DS".into());
        assert!(
            plan(&solution, &keyless_stream).is_ok(),
            "a stream needs no primary key"
        );

        let mut shape = request(Kind::DataShape, "Acme.Orders.Row_DS");
        shape.fields = vec!["id:STRING:primary".into()];
        apply(&solution, shape);
        let mut missing_index_field = request(Kind::DataTable, "Acme.Orders.Rows_DT");
        missing_index_field.data_shape = Some("Acme.Orders.Row_DS".into());
        missing_index_field.indexes = vec!["byMissing=missing".into()];
        assert_eq!(code(missing_index_field), ErrorCode::UnknownEntity);

        let large_media = solution.root.join("large.png");
        std::fs::write(&large_media, vec![0; 10 * 1024 * 1024 + 1]).unwrap();
        let mut media = request(Kind::Media, "Acme.Orders.Large_MD");
        media.file = Some(large_media);
        assert_eq!(code(media), ErrorCode::InvalidArguments);

        // `]]>` in a value is written as split CDATA, and the entity still reads.
        let split = |request: NewRequest| {
            let entity = plan(&solution, &request).unwrap().entity;
            let xml = std::str::from_utf8(&entity).unwrap();
            assert!(xml.contains("]]]]><![CDATA[>"), "{xml}");
            crate::core::normalise::hash(&entity).unwrap();
        };
        let mut style_cdata = request(Kind::Style, "Acme.Orders.CdataStyle_SD");
        style_cdata.display_string = Some("bad]]>value".into());
        split(style_cdata);
        let mut state_cdata = request(Kind::State, "Acme.Orders.CdataState_SD");
        state_cdata.state_type = Some("numeric".into());
        state_cdata.states = vec!["<3=bad]]>value".into()];
        split(state_cdata);
        let mut theme_cdata = request(Kind::Theme, "Acme.Orders.CdataTheme_TH");
        theme_cdata.props = vec!["color=bad]]>value".into()];
        split(theme_cdata);
        let mut menu_cdata = request(Kind::Menu, "Acme.Orders.CdataMenu_MN");
        menu_cdata.items = vec!["bad]]>value=Acme.Orders.Home_MU".into()];
        split(menu_cdata);
    }

    #[test]
    fn applies_every_new_kind_with_no_drift() {
        let (_dir, solution) = fixture();
        let image = solution.root.join("pixel.png");
        std::fs::write(
            &image,
            base64::engine::general_purpose::STANDARD
                .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNg+A8AAAEBAQBcDQotAAAAAElFTkSuQmCC")
                .unwrap(),
        )
        .unwrap();

        let mut shape = request(Kind::DataShape, "Acme.Orders.Row_DS");
        shape.fields = vec!["id:STRING:primary".into()];
        apply(&solution, shape);

        let mut table = request(Kind::DataTable, "Acme.Orders.Rows_DT");
        table.data_shape = Some("Acme.Orders.Row_DS".into());
        table.indexes = vec!["byId=id".into()];
        let mut stream = request(Kind::Stream, "Acme.Orders.Events_ST");
        stream.data_shape = Some("Acme.Orders.Row_DS".into());
        let mut media = request(Kind::Media, "Acme.Orders.Pixel_MD");
        media.file = Some(image);
        let mut style = request(Kind::Style, "Acme.Orders.Good_SD");
        style.image = Some("Acme.Orders.Pixel_MD".into());
        let mut state = request(Kind::State, "Acme.Orders.Speed_SD");
        state.state_type = Some("numeric".into());
        state.states = vec!["<3=Normal".into(), "*=Overload".into()];
        let mut menu = request(Kind::Menu, "Acme.Orders.Main_MN");
        menu.items = vec!["Home=Acme.Orders.Home_MU".into()];
        menu.default = true;
        let mut theme = request(Kind::Theme, "Acme.Orders.Theme_TH");
        theme.props = vec!["e-button-primary-fontcolor=#ffffff".into()];

        for request in [
            table,
            stream,
            request(Kind::ValueStream, "Acme.Orders.Values_VS"),
            media,
            style,
            state,
            menu,
            theme,
        ] {
            apply(&solution, request);
        }

        let table = workspace::entities(&solution)
            .into_iter()
            .find(|entity| entity.info.name == "Acme.Orders.Rows_DT")
            .expect("the new DataTable is discoverable");
        let xml = std::fs::read(&table.path).unwrap();
        assert_eq!(
            datatable::extract(&xml).unwrap(),
            datatable::from_sidecar(
                &std::fs::read_to_string(workspace::datatable_path(&solution, &table)).unwrap()
            )
            .unwrap()
        );

        let sync = crate::core::commands::sync::execute(
            &solution,
            &crate::core::commands::sync::SyncRequest {
                target: crate::core::commands::sync::SyncTarget {
                    project: None,
                    entities: Vec::new(),
                    all: true,
                    reject_entities_with_all: false,
                    missing_target: "name an entity, or pass --all",
                },
                mode: Mode::Plan,
                allow_structural: false,
                relayout: false,
                lock_label: "test sync",
            },
            &mut Notices::default(),
        )
        .unwrap();
        assert_eq!(sync.report.changed, 0, "{:?}", sync.report.log.lines);
        assert_eq!(sync.report.failed, 0, "{:?}", sync.report.log.lines);
        let failing: Vec<_> = crate::core::check::run(&solution)
            .gates
            .into_iter()
            .filter(|gate| !gate.ok())
            .collect();
        assert!(failing.is_empty(), "{failing:?}");
    }

    #[test]
    fn a_project_depending_on_an_undeclared_project_or_itself_is_refused() {
        let (_dir, solution) = fixture();
        let before = std::fs::read(solution.root.join(CONFIG_FILE)).unwrap();
        for dependency in ["Acme.Missing", "Acme.Inventory"] {
            let mut project = request(Kind::Project, "Acme.Inventory");
            project.depends_on.push(dependency.into());
            let error = commands::entity_new::execute(
                &solution,
                &commands::entity_new::Request {
                    request: project,
                    mode: Mode::Apply,
                    lock_label: "test new entity",
                    fetch_profile: None,
                },
                &mut Notices::default(),
            )
            .unwrap_err();
            assert!(error.to_string().contains(dependency), "{error}");
        }
        assert_eq!(
            std::fs::read(solution.root.join(CONFIG_FILE)).unwrap(),
            before
        );
    }

    #[test]
    fn project_appends_its_config_and_group_has_no_members() {
        let (_dir, solution) = fixture();
        let mut project = request(Kind::Project, "Acme.Inventory");
        project.depends_on.push("Acme.Orders".into());
        apply(&solution, project);
        let config = std::fs::read_to_string(solution.root.join(CONFIG_FILE)).unwrap();
        assert!(config.contains("name = \"Acme.Inventory\""));
        assert!(config.contains("depends_on = [\"Acme.Orders\"]"));
        let project = std::fs::read_to_string(
            solution
                .root
                .join("Acme.Inventory/Projects/Acme.Inventory.xml"),
        )
        .unwrap();
        assert!(project.contains("aspect.projectType=\"Component\""));
        assert!(project.contains("projects&quot;:&quot;Acme.Orders:1.0.0"));

        let mut group = request(Kind::Group, "Acme.Orders.Viewers_UG");
        group.project = Some("Acme.Orders".into());
        apply(&solution, group);
        let group =
            std::fs::read_to_string(solution.root.join("app/Groups/Acme.Orders.Viewers_UG.xml"))
                .unwrap();
        assert!(group.contains("<Members>\n                <Members></Members>"));
    }

    #[test]
    fn applies_every_kind_and_sidecars_are_in_sync() {
        let (_dir, solution) = fixture();
        let mut data = request(Kind::DataShape, "Acme.Orders.Order_DS");
        data.fields = vec!["id:STRING:primary".into()];
        let mut timer = request(Kind::Timer, "Acme.Orders.Refresh_TM");
        timer.run_as = Some("Administrator".into());
        let mut scheduler = request(Kind::Scheduler, "Acme.Orders.Nightly_SC");
        scheduler.run_as = Some("Administrator".into());
        for request in [
            request(Kind::Thing, "Acme.Orders.Manager"),
            request(Kind::ThingTemplate, "Acme.Orders.Manager_TT"),
            request(Kind::ThingShape, "Acme.Orders.Audit_TS"),
            data,
            timer,
            scheduler,
        ] {
            apply(&solution, request);
        }
        let entities = workspace::entities(&solution);
        let data = entities
            .iter()
            .find(|entity| entity.info.name == "Acme.Orders.Order_DS")
            .unwrap();
        assert_eq!(
            datashape::extract(&std::fs::read(&data.path).unwrap()).unwrap(),
            datashape::from_sidecar(
                &std::fs::read_to_string(workspace::fields_path(&solution, data)).unwrap()
            )
            .unwrap()
        );
        let sync = crate::core::commands::sync::execute(
            &solution,
            &crate::core::commands::sync::SyncRequest {
                target: crate::core::commands::sync::SyncTarget {
                    project: None,
                    entities: Vec::new(),
                    all: true,
                    reject_entities_with_all: false,
                    missing_target: "name an entity, or pass --all",
                },
                mode: Mode::Plan,
                allow_structural: false,
                relayout: false,
                lock_label: "test sync",
            },
            &mut Notices::default(),
        )
        .unwrap();
        assert_eq!(sync.report.changed, 0, "{:?}", sync.report.log.lines);
        assert_eq!(sync.report.failed, 0, "{:?}", sync.report.log.lines);
        let failing: Vec<_> = crate::core::check::run(&solution)
            .gates
            .into_iter()
            // Not `structure`: it runs only where an export XSD is installed, so it would judge by machine.
            .filter(|gate| !gate.ok() && !matches!(gate.name.as_str(), "project" | "structure"))
            .collect();
        // This fixture intentionally has no service implementations, which only the project gate reports.
        assert!(failing.is_empty(), "{failing:?}");
    }

    #[test]
    fn durations_render_as_server_numbers_and_bad_values_are_refused() {
        let (_dir, solution) = fixture();
        for (text, expected) in [
            ("500ms", "500.0"),
            ("30s", "30000.0"),
            ("5m", "300000.0"),
            ("1h", "3600000.0"),
            ("2500", "2500.0"),
        ] {
            let mut request = request(Kind::Timer, &format!("Acme.Orders.{expected}_TM"));
            request.every = Some(text.into());
            request.run_as = Some("Administrator".into());
            assert!(
                std::str::from_utf8(&plan(&solution, &request).unwrap().entity)
                    .unwrap()
                    .contains(&format!("<updateRate>{expected}</updateRate>"))
            );
        }
        for value in ["", "5x", "-1s", "0"] {
            assert_eq!(
                parse_duration(value).unwrap_err().code(),
                ErrorCode::InvalidArguments
            );
        }
    }

    #[test]
    fn quartz_cron_accepts_six_or_seven_fields_only() {
        assert!(validate_cron("0 0 2 * * ?").is_ok());
        assert!(validate_cron("0 0 2 * * ? 2027").is_ok());
        for value in ["0 0 2 * *", ""] {
            assert_eq!(
                validate_cron(value).unwrap_err().code(),
                ErrorCode::InvalidArguments
            );
        }
    }

    #[test]
    fn invalid_requests_have_the_promised_codes() {
        let (_dir, solution) = fixture();
        let code = |request| plan(&solution, &request).unwrap_err().code();
        let mut timer = request(Kind::Timer, "Acme.Orders.Timer_TM");
        assert_eq!(code(timer.clone()), ErrorCode::InvalidArguments);
        timer.run_as = Some("Administrator".into());
        timer.then = Some("x".into());
        timer.script = Some("nope.js".into());
        assert_eq!(code(timer.clone()), ErrorCode::InvalidArguments);
        timer.script = None;
        timer.run_as = Some(String::new());
        assert_eq!(code(timer), ErrorCode::InvalidArguments);
        let data = request(Kind::DataShape, "Acme.Orders.Empty_DS");
        assert_eq!(code(data), ErrorCode::InvalidArguments);
        let mut duplicate = request(Kind::DataShape, "Acme.Orders.Duplicate_DS");
        duplicate.fields = vec!["id:STRING".into(), "id:STRING".into()];
        assert_eq!(code(duplicate), ErrorCode::InvalidArguments);
        let mut unknown = request(Kind::Thing, "Acme.Orders.Unknown");
        unknown.template = Some("No.Template".into());
        assert_eq!(code(unknown), ErrorCode::UnknownEntity);
        let mut shape = request(Kind::Thing, "Acme.Orders.UnknownShape");
        shape.shapes.push("No.Shape".into());
        assert_eq!(code(shape), ErrorCode::UnknownEntity);
        let mut base = request(Kind::DataShape, "Acme.Orders.UnknownBase_DS");
        base.fields.push("id:STRING".into());
        base.base = Some("No.Shape".into());
        assert_eq!(code(base), ErrorCode::UnknownEntity);
        assert_eq!(
            code(request(Kind::ThingShape, "bad name!")),
            ErrorCode::InvalidArguments
        );
    }

    #[test]
    fn existing_entity_or_file_is_never_replaced_for_each_kind() {
        let (_dir, solution) = fixture();
        for kind in [
            Kind::Thing,
            Kind::ThingTemplate,
            Kind::ThingShape,
            Kind::DataShape,
            Kind::Timer,
            Kind::Scheduler,
        ] {
            let mut request = request(kind, &format!("Acme.Orders.{}_Existing", kind.word()));
            if kind == Kind::DataShape {
                request.fields.push("id:STRING".into());
            }
            if matches!(kind, Kind::Timer | Kind::Scheduler) {
                request.run_as = Some("Administrator".into());
            }
            let path = solution
                .project_root(solution.project("Acme.Orders").unwrap())
                .join(kind.collection())
                .join(format!("{}.xml", request.name));
            std::fs::write(path, "in the way").unwrap();
            assert_eq!(
                plan(&solution, &request).unwrap_err().code(),
                ErrorCode::AlreadyExists
            );
        }
    }

    #[test]
    fn an_existing_entity_name_is_refused_for_each_kind() {
        let (_dir, solution) = fixture();
        for kind in [
            Kind::Thing,
            Kind::ThingTemplate,
            Kind::ThingShape,
            Kind::DataShape,
            Kind::Timer,
            Kind::Scheduler,
        ] {
            let mut request = request(kind, &format!("Acme.Orders.{}_Created", kind.word()));
            if kind == Kind::DataShape {
                request.fields.push("id:STRING".into());
            }
            if matches!(kind, Kind::Timer | Kind::Scheduler) {
                request.run_as = Some("Administrator".into());
            }
            apply(&solution, request.clone());
            assert_eq!(
                plan(&solution, &request).unwrap_err().code(),
                ErrorCode::AlreadyExists
            );
        }
    }

    #[test]
    fn accumulated_data_shape_json_is_in_java_hash_map_order() {
        let field = |name: &str, base_type: &str, aspects: &[(&str, Aspect)]| Field {
            name: name.into(),
            base_type: base_type.into(),
            ordinal: "9".into(),
            description: String::new(),
            aspects: aspects
                .iter()
                .map(|(key, value)| ((*key).to_string(), value.clone()))
                .collect(),
        };
        // Orders read back from real exports: keys by bucket, ordinals by name ignoring case.
        let json = accumulated_json(&[
            field("xdata", "NUMBER", &[]),
            field("guid", "STRING", &[]),
            field("zdata", "NUMBER", &[]),
            field("ydata", "NUMBER", &[]),
        ]);
        let value: Value = serde_json::from_str(&json).unwrap();
        let keys: Vec<(&String, i64)> = value["fieldDefinitions"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(key, field)| (key, field["ordinal"].as_i64().unwrap()))
            .collect();
        let expected = [("zdata", 3), ("guid", 0), ("xdata", 1), ("ydata", 2)];
        assert_eq!(
            keys.iter()
                .map(|(k, o)| (k.as_str(), *o))
                .collect::<Vec<_>>(),
            expected
        );
        let steps = accumulated_json(&[
            field("stepNumber", "INTEGER", &[]),
            field("stepName", "STRING", &[]),
            field("stepInstruction", "STRING", &[]),
            field("jobOrder", "INTEGER", &[]),
        ]);
        assert!(steps.starts_with("{\"fieldDefinitions\":{\"stepName\":"));
        assert!(steps.contains("\"jobOrder\":{\"name\":\"jobOrder\",\"aspects\":{},\"description\":\"\",\"baseType\":\"INTEGER\",\"ordinal\":0}"));
        // As the live server wrote it for a two-field shape; a default is typed by base type.
        let live = accumulated_json(&[
            field("id", "STRING", &[("isPrimaryKey", Aspect::Bool(true))]),
            field("n", "INTEGER", &[("isPrimaryKey", Aspect::Bool(false))]),
        ]);
        assert_eq!(live, "{\"fieldDefinitions\":{\"id\":{\"name\":\"id\",\"aspects\":{\"isPrimaryKey\":true},\"description\":\"\",\"baseType\":\"STRING\",\"ordinal\":0},\"n\":{\"name\":\"n\",\"aspects\":{\"isPrimaryKey\":false},\"description\":\"\",\"baseType\":\"INTEGER\",\"ordinal\":1}}}");
        let rate = accumulated_json(&[field(
            "rate",
            "NUMBER",
            &[
                ("defaultValue", Aspect::Text("500".into())),
                ("isPrimaryKey", Aspect::Bool(false)),
            ],
        )]);
        assert!(rate.contains("\"aspects\":{\"defaultValue\":500.0,\"isPrimaryKey\":false}"));
    }

    #[test]
    fn thing_creation_uses_template_package_and_cached_tables_and_reports_repository_scope() {
        let (_dir, solution) = fixture();
        std::fs::write(solution.root.join("app/ThingTemplates/Acme.Template.xml"),r#"<Entities><ThingTemplates><ThingTemplate name="Acme.Template" projectName="Acme.Orders" thingPackage="Acme.Package"/></ThingTemplates></Entities>"#).unwrap();
        std::fs::create_dir_all(solution.root.join(".twaco")).unwrap();
        std::fs::write(solution.root.join(".twaco/platform.json"),r#"{"templates":{"Acme.Template":{"thing_package":"Acme.CachedPackage","configuration_tables":{"Settings":{"isMultiRow":false,"dataShapeName":"Acme.Settings_DS","ordinal":2,"dataShape":{"fieldDefinitions":{"Enabled":{"baseType":"BOOLEAN","aspects":{"defaultValue":true}},"Payload":{"baseType":"JSON","aspects":{"defaultValue":"{\"a\":1}"}}}}}}}}}"#).unwrap();
        let mut request = NewRequest::blank(Kind::Thing, "Acme.Orders.Broker");
        request.template = Some("Acme.Template".into());
        let planned = plan(&solution, &request).unwrap();
        let xml = String::from_utf8(planned.entity.clone()).unwrap();
        assert!(xml.contains("effectiveThingPackage=\"Acme.Package\""));
        assert!(xml.contains("<Enabled>true</Enabled>"));
        assert!(xml.contains("<Payload><json>") && xml.contains("</json></Payload>"));
        assert!(xml.contains("dataShapeName=\"Acme.Settings_DS\""));
        assert!(xml.contains("ordinal=\"2\""));
        let report = plan_json(&solution, &planned, true);
        assert_eq!(report["scope"], "repository");
        assert!(report["deploy_command"]
            .as_str()
            .unwrap()
            .contains("twaco deploy"));
        std::fs::remove_file(solution.root.join("app/ThingTemplates/Acme.Template.xml")).unwrap();
        assert_eq!(
            template_package(&solution, "Acme.Template").as_deref(),
            Some("Acme.CachedPackage")
        );
        std::fs::remove_file(solution.root.join(".twaco/platform.json")).unwrap();
        assert!(template_package(&solution, "Acme.Template").is_none());
        std::fs::write(solution.root.join("app/ThingTemplates/Acme.Template.xml"),r#"<Entities><ThingTemplates><ThingTemplate name="Acme.Template" projectName="Acme.Orders"/></ThingTemplates></Entities>"#).unwrap();
        let unknown = plan(&solution, &request).unwrap();
        assert!(!String::from_utf8(unknown.entity)
            .unwrap()
            .contains("effectiveThingPackage"));
        std::fs::write(solution.root.join("app/ThingTemplates/Acme.Template.xml"),r#"<Entities><ThingTemplates><ThingTemplate name="Acme.Template" projectName="Acme.Orders" effectiveThingPackage="Acme.Effective"/></ThingTemplates></Entities>"#).unwrap();
        assert_eq!(
            template_package(&solution, "Acme.Template").as_deref(),
            Some("Acme.Effective")
        );
    }

    fn write_template(solution: &Solution, name: &str, attributes: &str) {
        std::fs::write(
            solution
                .root
                .join(format!("app/ThingTemplates/{name}.xml")),
            format!(
                "<Entities><ThingTemplates><ThingTemplate name=\"{name}\" projectName=\"Acme.Orders\" {attributes}/></ThingTemplates></Entities>"
            ),
        )
        .unwrap();
    }

    #[test]
    fn template_package_follows_a_long_chain_without_recursion() {
        let (_dir, solution) = fixture();
        let length = 2000;
        for index in 0..length {
            let attributes = if index + 1 == length {
                "thingPackage=\"Acme.Deep\"".to_string()
            } else {
                format!("baseThingTemplate=\"T{}\"", index + 1)
            };
            write_template(&solution, &format!("T{index}"), &attributes);
        }
        let started = std::time::Instant::now();
        assert_eq!(
            template_package(&solution, "T0").as_deref(),
            Some("Acme.Deep")
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
    }

    #[test]
    fn template_package_stops_on_a_template_cycle() {
        let (_dir, solution) = fixture();
        write_template(&solution, "A", "baseThingTemplate=\"B\"");
        write_template(&solution, "B", "baseThingTemplate=\"A\"");
        assert!(template_package(&solution, "A").is_none());
    }

    #[test]
    fn every_golden_entity_has_each_section_once() {
        // The goldens are blessed from twaco's own output, so check their structure independently:
        // a section written twice (two ConfigurationTables) would lose one on import.
        let sections = [
            "avatar",
            "DesignTimePermissions",
            "RunTimePermissions",
            "VisibilityPermissions",
            "ConfigurationTableDefinitions",
            "ConfigurationTables",
            "GroupReferences",
            "ThingShape",
            "ImplementedShapes",
            "FieldDefinitions",
            "PropertyBindings",
            "SharedConfigurationTables",
        ];
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/core/entity/new/golden");
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let src = std::fs::read(&path).unwrap();
            let tokens = crate::core::scan::tokenize(&src).unwrap();
            let entity = crate::core::sidecar::entity_element(&tokens, &src).unwrap();
            for section in sections {
                let count = crate::core::scan::child_tags(&tokens, &src, section, entity).len();
                assert!(
                    count <= 1,
                    "{} has {count} {section} sections",
                    path.display()
                );
            }
        }
    }
    #[test]
    fn tokens_theme_plan_and_overlay_order() {
        let (_dir, solution) = fixture();
        let mut request = request(Kind::Theme, "Acme.Orders.Tokens_TH");
        request.tokens = Some("brutalist".into());
        let planned = plan(&solution, &request).unwrap();
        let props = crate::core::mashup::tokens::Tokens::load("brutalist", &solution.root)
            .unwrap()
            .props();
        assert_eq!(
            entity_content_bytes(&planned.entity),
            json!({"CustomCss":"", "version":"0.1", "props":props})
        );
        let golden = format!(
            "{}\n",
            serde_json::to_string_pretty(&plan_json(&solution, &planned, false)).unwrap()
        );
        let file =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/theme_tokens_plan.json");
        if std::env::var("TWACO_BLESS").as_deref() == Ok("1") {
            std::fs::write(&file, &golden).unwrap();
        }
        assert_eq!(std::fs::read_to_string(file).unwrap(), golden);
        apply(&solution, request.clone());
        request.name = "Acme.Orders.Overlay_TH".into();
        request.from = Some("Acme.Orders.Tokens_TH".into());
        request.tokens = Some("clean".into());
        request.props = vec![
            "global-color-core-primary=#ABCDEF".into(),
            "acme-future-variable=1px".into(),
        ];
        let overlay = plan(&solution, &request).unwrap();
        let content = entity_content_bytes(&overlay.entity);
        assert!(content["props"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p == &json!({"name":"global-color-core-primary","value":"#ABCDEF"})));
        assert!(plan_json(&solution, &overlay, false)["warnings"]
            .to_string()
            .contains("not in twaco's mapping"));
        request.props = vec!["backgroundColor=#ABCDEF".into()];
        assert!(plan(&solution, &request)
            .unwrap_err()
            .to_string()
            .contains("global-color-bg-primary"));
    }

    fn entity_content_bytes(bytes: &[u8]) -> Value {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("theme.xml");
        std::fs::write(&path, bytes).unwrap();
        serde_json::from_str(&entity_content(&path).unwrap()).unwrap()
    }
}
