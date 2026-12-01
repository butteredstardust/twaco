use super::common::{default_true, free_object, Absent};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AdoptReportRequest {
    /// A designer's or backend collaborator's export, a path inside the solution, relative to its root.
    pub(crate) export: String,
    /// The collaborator's starting export, recorded handoff, or git revision.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) base: Absent<String>,
    /// Limit comparison to designer-owned UI or backend collections.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) only: Absent<AdoptKind>,
    /// Only entities whose name contains one of these.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) entity: Absent<Vec<String>>,
    /// Return everything instead of the summary.
    #[serde(default)]
    pub(crate) detail: bool,
    /// List recorded handoffs ranked for this export, then return without a report.
    #[serde(default)]
    pub(crate) suggest_base: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AdoptApplyRequest {
    /// A designer's or backend collaborator's export, a path inside the solution, relative to its root.
    pub(crate) export: String,
    /// The collaborator's starting export, recorded handoff, or git revision.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) base: Absent<String>,
    /// Limit comparison to designer-owned UI or backend collections.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) only: Absent<AdoptKind>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) entity: Absent<Vec<String>>,
    /// Resolve named conflicts by taking the collaborator's or repository's version.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) take: Absent<Vec<AdoptTakeRequest>>,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
pub(crate) enum AdoptKind {
    #[serde(rename = "ui")]
    Ui,
    #[serde(rename = "backend")]
    Backend,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AdoptTakeRequest {
    pub(crate) side: AdoptTakeSide,
    /// An entity or Entity.Service; `ui` with theirs takes every UI conflict and unknown.
    pub(crate) target: String,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
pub(crate) enum AdoptTakeSide {
    #[serde(rename = "theirs")]
    Theirs,
    #[serde(rename = "ours")]
    Ours,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
pub(crate) enum HandoffAction {
    #[serde(rename = "list")]
    List,
    #[serde(rename = "record")]
    Record,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HandoffRequest {
    pub(crate) action: HandoffAction,
    /// Required for action record.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) name: Absent<String>,
    /// Export paths required for action record, a path inside the solution, relative to its root.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) files: Absent<Vec<String>>,
    /// Record only when false; record plans by default.
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
pub(crate) enum RenameKind {
    #[serde(rename = "entity")]
    Entity,
    #[serde(rename = "prefix")]
    Prefix,
    #[serde(rename = "field")]
    Field,
    #[serde(rename = "service")]
    Service,
    #[serde(rename = "param")]
    Param,
    #[serde(rename = "table")]
    Table,
    #[serde(rename = "property")]
    Property,
}

impl From<RenameKind> for crate::core::rename::Kind {
    fn from(value: RenameKind) -> Self {
        match value {
            RenameKind::Entity => Self::Entity,
            RenameKind::Prefix => Self::Prefix,
            RenameKind::Field => Self::Field,
            RenameKind::Service => Self::Service,
            RenameKind::Param => Self::Param,
            RenameKind::Table => Self::Table,
            RenameKind::Property => Self::Property,
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RenameRequest {
    pub(crate) kind: RenameKind,
    /// Entity full name; required for kind field, service or table.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) scope: Absent<String>,
    /// Service name; required for kind param and refused otherwise.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) service: Absent<String>,
    pub(crate) old: String,
    pub(crate) new: String,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
    #[serde(default)]
    pub(crate) include_outside: bool,
    /// Write the database migration script when the rename touches DBConnection tables (into sql/ or sql_dir). Such a rename is refused unless sql or no_sql is given.
    #[serde(default)]
    pub(crate) sql: bool,
    /// Folder for the migration script, relative to the solution; implies sql.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) sql_dir: Absent<String>,
    /// The DBConnection tables are not in use: write no script.
    #[serde(default)]
    pub(crate) no_sql: bool,
    #[serde(default)]
    pub(crate) skip_checks: bool,
    /// The plan_digest a dry run returned. With dry_run false, the rename is refused (nothing written) unless the plan is still exactly that one.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) plan_digest: Absent<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
pub(crate) enum MoveMemberAction {
    #[serde(rename = "move")]
    Move,
    #[serde(rename = "copy")]
    Copy,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
pub(crate) enum MoveMemberKind {
    #[serde(rename = "service")]
    Service,
    #[serde(rename = "property")]
    Property,
}

impl From<MoveMemberKind> for crate::core::relocate::Member {
    fn from(value: MoveMemberKind) -> Self {
        match value {
            MoveMemberKind::Service => Self::Service,
            MoveMemberKind::Property => Self::Property,
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MoveMemberRequest {
    pub(crate) action: MoveMemberAction,
    pub(crate) kind: MoveMemberKind,
    /// The entity the member is on.
    pub(crate) from: String,
    /// The entity it goes to.
    pub(crate) to: String,
    pub(crate) name: String,
    /// A new name on the target.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) new_name: Absent<String>,
    #[serde(default)]
    pub(crate) leave_delegate: bool,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
pub(crate) enum NewBuildingBlockType {
    #[serde(rename = "standard")]
    Standard,
    #[serde(rename = "abstract")]
    Abstract,
    #[serde(rename = "implementation")]
    Implementation,
}

impl From<NewBuildingBlockType> for crate::core::newblock::BlockType {
    fn from(value: NewBuildingBlockType) -> Self {
        match value {
            NewBuildingBlockType::Standard => Self::Standard,
            NewBuildingBlockType::Abstract => Self::Abstract,
            NewBuildingBlockType::Implementation => Self::Implementation,
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NewBuildingBlockRequest {
    /// The block's name with its namespace, such as Acme.Orders.
    pub(crate) name: String,
    #[serde(default = "default_new_building_block_type")]
    pub(crate) r#type: NewBuildingBlockType,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) display_name: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) description: Absent<String>,
    /// The abstract block an implementation implements.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) parent: Absent<String>,
    #[serde(default)]
    pub(crate) model_logic: bool,
    /// An implementation may leave out its Management_TS.
    #[serde(default = "default_true")]
    pub(crate) management_shape: bool,
    /// The project's folder, relative to the solution; default the block's name.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) root: Absent<String>,
    /// PTC.Base:<version>; default what another project of the solution declares.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) base_extension: Absent<String>,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

fn default_new_building_block_type() -> NewBuildingBlockType {
    NewBuildingBlockType::Standard
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ReprojectRequest {
    /// The entities to move: `Name`, or `Collection/Name` when a name is in two collections.
    pub(crate) entities: Vec<String>,
    /// The project they move to.
    pub(crate) to: String,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupDescribeRequest {
    #[serde(default)]
    pub(crate) detail: bool,
    /// The mashup's name.
    pub(crate) mashup: String,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupWhyRequest {
    /// The mashup's name.
    pub(crate) mashup: String,
    /// The widget: its id, or a display name or type that names exactly one.
    pub(crate) widget: String,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupDiffRequest {
    /// The left repository mashup name.
    pub(crate) mashup_a: String,
    /// The right repository mashup name.
    pub(crate) mashup_b: String,
    /// `executable`, `layout`, `visual` or `all`; defaults to all.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) tier: Absent<String>,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupValidateRequest {
    /// One mashup's name; omit it with all.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) mashup: Absent<String>,
    /// Every mashup of the solution.
    #[serde(default)]
    pub(crate) all: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WidgetsRequest {
    /// One widget type or alias; omit to list the catalogue.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) widget: Absent<String>,
    /// Narrow the list by type, Composer label or alias.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) search: Absent<String>,
    /// Refresh the local widget cache from the profile's server using GET only.
    #[serde(default)]
    pub(crate) platform: bool,
    /// Refresh from a local Thingworx webapp folder instead of the server.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) webapp: Absent<String>,
    /// Server profile; requires platform.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) profile: Absent<String>,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupTemplatesRequest {
    /// One template name or alias; omit to list every embedded template.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) name: Absent<String>,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupNewRequest {
    /// Create from a page spec file; exclusive with other creation options except project.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) spec: Absent<String>,
    /// Create a fixed-size dashboard gadget; layout defaults to 1x1 (columns x rows).
    #[serde(default)]
    pub(crate) gadget: bool,
    /// The new mashup's name.
    pub(crate) name: String,
    /// The project it belongs to; may be left out when the solution has one project.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) project: Absent<String>,
    /// An embedded layout template name or alias; default `blank`.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) template: Absent<String>,
    /// Layout rules for a new ordinary mashup: v1 (default) or legacy to opt out.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    #[schemars(extend("enum" = ["legacy", "v1"], "default" = "v1"))]
    pub(crate) rules: Absent<String>,
    /// A repository mashup to copy. It is exclusive with template, layout, menus, theme, master, params and tabs.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) from: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) replacements: Absent<Vec<String>>,
    /// Gadget size: 1x1, 2x1, 4x1, 1x2, 2x2, 4x2, 1x4, 2x4, 4x4; otherwise an alias for template.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) layout: Absent<String>,
    /// The INFOTABLE service result used as a sidebar's primary menu.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) primary_menu: Absent<String>,
    /// A Menu entity in the solution as a sidebar's primary menu, instead of primary_menu.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) menu_entity: Absent<String>,
    /// The INFOTABLE service result used as a sidebar's secondary menu.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) secondary_menu: Absent<String>,
    /// A StyleTheme in the solution; default PTC Convergence Theme.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) theme: Absent<String>,
    /// A master mashup, with a page container filling the center.
    #[serde(default)]
    pub(crate) master: bool,
    /// `Organization/<name>` or `OrganizationalUnit/<organization>:<unit>`; none unless given.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) visibility: Absent<Vec<String>>,
    /// Parameter declarations as `name:TYPE[:DIRECTION]`, or `name:INFOTABLE:DataShape[:DIRECTION]`.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) params: Absent<Vec<String>>,
    /// For template tabs: `Label=Mashup` (or `Label`) per tab.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) tabs: Absent<Vec<String>>,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
pub(crate) enum EntityNewKind {
    #[serde(rename = "project")]
    Project,
    #[serde(rename = "group")]
    Group,
    #[serde(rename = "thing-group")]
    ThingGroup,
    #[serde(rename = "notification")]
    Notification,
    #[serde(rename = "notification-content")]
    NotificationContent,
    #[serde(rename = "directory-service")]
    DirectoryService,
    #[serde(rename = "role")]
    Role,
    #[serde(rename = "permission-group")]
    PermissionGroup,
    #[serde(rename = "thing")]
    Thing,
    #[serde(rename = "thing-template")]
    ThingTemplate,
    #[serde(rename = "thing-shape")]
    ThingShape,
    #[serde(rename = "data-shape")]
    DataShape,
    #[serde(rename = "timer")]
    Timer,
    #[serde(rename = "scheduler")]
    Scheduler,
    #[serde(rename = "data-table")]
    DataTable,
    #[serde(rename = "stream")]
    Stream,
    #[serde(rename = "value-stream")]
    ValueStream,
    #[serde(rename = "media")]
    Media,
    #[serde(rename = "style")]
    Style,
    #[serde(rename = "state")]
    State,
    #[serde(rename = "menu")]
    Menu,
    #[serde(rename = "theme")]
    Theme,
    #[serde(rename = "network")]
    Network,
    #[serde(rename = "mcp-namespace")]
    McpNamespace,
    #[serde(rename = "ai-agent")]
    AiAgent,
}

impl From<EntityNewKind> for crate::core::entity::new::Kind {
    fn from(value: EntityNewKind) -> Self {
        match value {
            EntityNewKind::Project => Self::Project,
            EntityNewKind::Group => Self::Group,
            EntityNewKind::ThingGroup => Self::ThingGroup,
            EntityNewKind::Notification => Self::Notification,
            EntityNewKind::NotificationContent => Self::NotificationContent,
            EntityNewKind::DirectoryService => Self::DirectoryService,
            EntityNewKind::Role => Self::Role,
            EntityNewKind::PermissionGroup => Self::PermissionGroup,
            EntityNewKind::Thing => Self::Thing,
            EntityNewKind::ThingTemplate => Self::ThingTemplate,
            EntityNewKind::ThingShape => Self::ThingShape,
            EntityNewKind::DataShape => Self::DataShape,
            EntityNewKind::Timer => Self::Timer,
            EntityNewKind::Scheduler => Self::Scheduler,
            EntityNewKind::DataTable => Self::DataTable,
            EntityNewKind::Stream => Self::Stream,
            EntityNewKind::ValueStream => Self::ValueStream,
            EntityNewKind::Media => Self::Media,
            EntityNewKind::Style => Self::Style,
            EntityNewKind::State => Self::State,
            EntityNewKind::Menu => Self::Menu,
            EntityNewKind::Theme => Self::Theme,
            EntityNewKind::Network => Self::Network,
            EntityNewKind::McpNamespace => Self::McpNamespace,
            EntityNewKind::AiAgent => Self::AiAgent,
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EntityNewRequest {
    /// `project`, `group`, `thing-group`, `notification`, `notification-content`, `directory-service`, `role`, `permission-group`, `thing`, `thing-template`, `thing-shape`, `data-shape`, `timer`, `scheduler`, `data-table`, `stream`, `value-stream`, `media`, `style`, `state`, `menu`, `theme`, `network`, `mcp-namespace` or `ai-agent`.
    pub(crate) kind: EntityNewKind,
    /// The entity name.
    pub(crate) name: String,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) project: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) description: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) depends_on: Absent<Vec<String>>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) visibility: Absent<Vec<String>>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) template: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) shape: Absent<Vec<String>>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) value_stream: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) base: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) field: Absent<Vec<String>>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) member: Absent<Vec<String>>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) content: Absent<Vec<String>>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) event: Absent<Vec<String>>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) recipient: Absent<Vec<String>>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) set: Absent<Vec<String>>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) handler: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) handler_id: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) every: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) cron: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) run_as: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) disabled: Absent<bool>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) then: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) script: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) data_shape: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) index: Absent<Vec<String>>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) file: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) background: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) foreground: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) secondary_background: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) line_color: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) line_style: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) line_thickness: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) bold: Absent<bool>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) italic: Absent<bool>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) underline: Absent<bool>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) text_size: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) image: Absent<String>,
    /// Menu-level image URL or MediaEntity.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) icon: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) display_string: Absent<String>,
    #[serde(default, rename = "type", skip_serializing_if = "Absent::is_absent")]
    pub(crate) state_type: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) host: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) port: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) priority: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) state: Absent<Vec<String>>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) item: Absent<Vec<String>>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) default: Absent<bool>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) label: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) from: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) prop: Absent<Vec<String>>,
    /// Theme preset or token YAML file; overlays from, before prop.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) tokens: Absent<String>,
    /// mcp-namespace: `name=Provider.Service` tools; prefix the provider `Thing:`,
    /// `ThingTemplate:` or `ThingShape:` to name one outside the solution.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) tool: Absent<Vec<String>>,
    /// mcp-namespace: `name=Provider.Service` service resources.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) service_resource: Absent<Vec<String>>,
    /// mcp-namespace: `name=Repository:/path` file resources.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) file_resource: Absent<Vec<String>>,
    /// mcp-namespace: `name=text` prompts; `{{argument}}` placeholders become arguments.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) prompt: Absent<Vec<String>>,
    /// mcp-namespace: `name=text` descriptions; a tool or service resource defaults to its
    /// service's description, a prompt to its text. ThingWorx refuses an empty one.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) describe: Absent<Vec<String>>,
    /// ai-agent: `Namespace` (everything it defines) or `Namespace=item,item`.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) namespace: Absent<Vec<String>>,
    /// ai-agent: `Repository:/path` skill folders holding a SKILL.md.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) skill: Absent<Vec<String>>,
    /// ai-agent: the Thing implementing HierarchyResolver.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) resolver: Absent<String>,
    /// ai-agent: `TemplateOrShape` or `TemplateOrShape=alias, alias` taxonomy rows.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) taxonomy: Absent<Vec<String>>,
    /// ai-agent: the system prompt's instructions.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) instructions: Absent<String>,
    /// ai-agent: a file holding the instructions.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) instructions_file: Absent<String>,
    /// ai-agent: the description the assistant routes questions by.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) agent_description: Absent<String>,
    /// ai-agent: the name the assistant shows (default: the entity name).
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) display_name: Absent<String>,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

/// One local entity edit. `property_add` and its sibling actions share one schema so agents can
/// plan and apply all Composer-style changes through one dry-run-by-default tool.
#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
pub(crate) enum EntityEditAction {
    #[serde(rename = "member_add")]
    MemberAdd,
    #[serde(rename = "member_remove")]
    MemberRemove,
    #[serde(rename = "entity_set")]
    EntitySet,
    #[serde(rename = "menu_item_set")]
    MenuItemSet,
    #[serde(rename = "menu_nest")]
    MenuNest,
    #[serde(rename = "property_add")]
    PropertyAdd,
    #[serde(rename = "property_remove")]
    PropertyRemove,
    #[serde(rename = "property_set")]
    PropertySet,
    #[serde(rename = "subscription_add")]
    SubscriptionAdd,
    #[serde(rename = "subscription_remove")]
    SubscriptionRemove,
    #[serde(rename = "service_add")]
    ServiceAdd,
    #[serde(rename = "service_remove")]
    ServiceRemove,
    #[serde(rename = "service_set")]
    ServiceSet,
    #[serde(rename = "service_override")]
    ServiceOverride,
    #[serde(rename = "service_revert")]
    ServiceRevert,
    #[serde(rename = "shape_add")]
    ShapeAdd,
    #[serde(rename = "shape_remove")]
    ShapeRemove,
    #[serde(rename = "timer_set")]
    TimerSet,
    #[serde(rename = "scheduler_set")]
    SchedulerSet,
    #[serde(rename = "style_set")]
    StyleSet,
    #[serde(rename = "media_set")]
    MediaSet,
    #[serde(rename = "menu_item_add")]
    MenuItemAdd,
    #[serde(rename = "menu_item_remove")]
    MenuItemRemove,
    #[serde(rename = "state_set")]
    StateSet,
    #[serde(rename = "mcp_add")]
    McpAdd,
    #[serde(rename = "mcp_remove")]
    McpRemove,
    #[serde(rename = "agent_allow")]
    AgentAllow,
    #[serde(rename = "agent_disallow")]
    AgentDisallow,
    #[serde(rename = "agent_taxonomy_add")]
    AgentTaxonomyAdd,
    #[serde(rename = "agent_taxonomy_remove")]
    AgentTaxonomyRemove,
    #[serde(rename = "agent_skill_add")]
    AgentSkillAdd,
    #[serde(rename = "agent_skill_remove")]
    AgentSkillRemove,
    #[serde(rename = "agent_set")]
    AgentSet,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DataShapeFieldAction {
    Add,
    Remove,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DataShapeFieldRequest {
    pub(crate) action: DataShapeFieldAction,
    /// The DataShape to edit, by name or DataShapes/Name.
    pub(crate) entity: String,
    /// name:TYPE[:primary] for add, or the exact field name for remove.
    pub(crate) field: String,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) description: Absent<String>,
    /// The row shape for an INFOTABLE field.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) data_shape: Absent<String>,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EntityEditRequest {
    /// What to change.
    pub(crate) action: EntityEditAction,
    /// The entity to change: its name, or Collection/Name.
    pub(crate) entity: String,
    /// The property, subscription or service name.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) name: Absent<String>,
    /// Property base type, or member_add/member_remove: User, Group or PermissionGroup.
    #[serde(default, rename = "type", skip_serializing_if = "Absent::is_absent")]
    pub(crate) base_type: Absent<String>,
    /// The property default value.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) default: Absent<String>,
    /// property_set: drop the default value.
    #[serde(default)]
    pub(crate) no_default: bool,
    /// property_add/property_set: ALWAYS, VALUE, ON, OFF or NEVER.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) data_change_type: Absent<String>,
    /// property_add/property_set: threshold for NUMBER, INTEGER and LONG properties.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) data_change_threshold: Absent<f64>,
    /// property_set: remove the threshold.
    #[serde(default)]
    pub(crate) no_data_change_threshold: bool,
    /// Whether the property is persistent; absent leaves it (property_set).
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) persistent: Absent<bool>,
    /// Whether value changes are logged.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) logged: Absent<bool>,
    /// Whether the property is read-only.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) read_only: Absent<bool>,
    /// The property category.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) category: Absent<String>,
    /// The property units; empty clears them.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) units: Absent<String>,
    /// The DataShape of an INFOTABLE property.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) data_shape: Absent<String>,
    /// The property description.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) description: Absent<String>,
    /// Remove or retype a property something still uses; what uses it comes back as warnings.
    #[serde(default)]
    pub(crate) force: bool,
    /// subscription_add: the event, such as DataChange, ThingStart, Timer or an event the source defines.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) event: Absent<String>,
    /// subscription_add: event names or Source:Event[:property], optionally followed by =alias.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) events: Absent<Vec<String>>,
    /// subscription_add: execute events sequentially.
    #[serde(default)]
    pub(crate) stateful: bool,
    /// subscription_add: distribute across cluster nodes.
    #[serde(default)]
    pub(crate) distributed: bool,
    /// subscription_add: the Thing subscribed to; absent is the entity itself.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) source: Absent<String>,
    /// subscription_add: the property a DataChange subscription watches.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) source_property: Absent<String>,
    /// subscription_add / service_add / service_set / service_override: the script (service_add: absent means an empty body).
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) then: Absent<String>,
    /// service_override: copy the script of the implementation the entity inherits, from the repository; not with then.
    #[serde(default)]
    pub(crate) from_parent: bool,
    /// service_add: parameters in declaration order, each `name:TYPE[:DataShape]`.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) params: Absent<Vec<String>>,
    /// service_add: the result `TYPE[:DataShape]`; absent means NOTHING.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) returns: Absent<String>,
    /// service_add: whether Composer hides the service from normal callers.
    #[serde(default)]
    pub(crate) private: bool,
    /// shape_add / shape_remove: the ThingShape.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) shape: Absent<String>,
    /// timer_set: the update rate, as milliseconds or with ms, s, m or h.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) every: Absent<String>,
    /// scheduler_set: a six- or seven-field Quartz cron string.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) cron: Absent<String>,
    /// timer_set / scheduler_set: the user its events run as.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) run_as: Absent<String>,
    /// timer_set / scheduler_set: enable or disable it on startup.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) enabled: Absent<bool>,
    /// style_set: a #rrggbb or rgba() color; empty clears it.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) background: Absent<String>,
    /// style_set: the text color.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) foreground: Absent<String>,
    /// style_set: the secondary background color.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) secondary_background: Absent<String>,
    /// style_set: the line color.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) line_color: Absent<String>,
    /// style_set: solid, dashed, dotted or none.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) line_style: Absent<String>,
    /// style_set: a non-negative number.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) line_thickness: Absent<String>,
    /// style_set: bold text on or off.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) bold: Absent<bool>,
    /// style_set: italic text on or off.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) italic: Absent<bool>,
    /// style_set: underline text on or off.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) underline: Absent<bool>,
    /// style_set: xsmall, small, normal, large, xlarge or xxlarge.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) text_size: Absent<String>,
    /// style_set: a MediaEntity; empty clears it.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) image: Absent<String>,
    /// style_set: the display string.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) display_string: Absent<String>,
    /// media_set: the PNG, JPEG, GIF or SVG file.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) file: Absent<String>,
    /// menu_item_add / menu_item_remove: the item title.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) title: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) new_title: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) submenu: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) icon: Absent<String>,
    /// menu_item_add: the mashup the item opens.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) mashup: Absent<String>,
    /// menu_nest: the groups, each `Label=<icon>:Title=Mashup,Title=Mashup` (icon a `cds:icon_<name>`, a MediaEntity or empty).
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) groups: Absent<Vec<String>>,
    /// menu_nest: the project a new Menu goes in, when the solution has several.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) project: Absent<String>,
    /// menu_item_add: put the item before this title; absent is last.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) before: Absent<String>,
    /// state_set: numeric or string.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) state_type: Absent<String>,
    /// menu_item_add: make it the default item.
    #[serde(default)]
    pub(crate) is_default: bool,
    /// state_set: the states in order, each `<comparator><value>=<label>[;style key:value...]`; the last may be `*=<label>`.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) state: Absent<Vec<String>>,
    /// mcp_add: tool, service-resource, file-resource or prompt.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) item_kind: Absent<String>,
    /// mcp_add: `name=Provider.Service`, `name=Repository:/path` or `name=text`; agent_allow and
    /// agent_disallow: `Namespace` or `Namespace=item,item`; agent_taxonomy_add:
    /// `TemplateOrShape[=alias, alias]`; agent_skill_add and agent_skill_remove:
    /// `Repository:/path`. mcp_remove and agent_taxonomy_remove take `name`; mcp_add takes the
    /// item's `description`.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) spec: Absent<String>,
    /// agent_set: the HierarchyResolver Thing; empty clears it.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) resolver: Absent<String>,
    /// agent_set: the system prompt's instructions.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) instructions: Absent<String>,
    /// agent_set: a file holding the instructions.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) instructions_file: Absent<String>,
    /// agent_set: the description the assistant routes questions by.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) agent_description: Absent<String>,
    /// agent_set: the name the assistant shows.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) display_name: Absent<String>,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupAddRequest {
    /// Names of the tabs on a ptcstabset, in order.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) tabs: Absent<Vec<String>>,
    /// Composer TabStyle for a ptcstabset.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) tab_style: Absent<String>,
    /// Composer TabWidthConfig for a ptcstabset: auto, even or fixed.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) tab_width: Absent<String>,
    /// The existing mashup's name.
    pub(crate) mashup: String,
    /// A catalogue widget type or alias.
    pub(crate) widget: String,
    /// Put the widget in this responsive container.
    #[serde(default, rename = "in", skip_serializing_if = "Absent::is_absent")]
    pub(crate) container: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) right_of: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) left_of: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) above: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) below: Absent<String>,
    /// With right_of: put the widget at the far end of the anchor's row, which splits into a start and an end group (a label and its value, as the kits lay them out).
    #[serde(default)]
    pub(crate) end: bool,
    /// With in: put the widget in a footer row at the bottom of that column (a filter panel's Apply and Clear); later widgets go above it.
    #[serde(default)]
    pub(crate) bottom: bool,
    /// With below: stack within the anchor's column of a split row, keeping the other columns beside it.
    #[serde(default)]
    pub(crate) in_column: bool,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) label: Absent<String>,
    /// Simple catalogue default properties to set by exact property name.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) properties: Absent<BTreeMap<String, String>>,
    /// An expression's or validator's inputs as `name:TYPE` or `name:TYPE=default`.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) inputs: Absent<Vec<String>>,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupCollectionAddRequest {
    /// The mashup that holds the collection.
    pub(crate) mashup: String,
    /// The repository mashup rendered once per row.
    pub(crate) cell_mashup: String,
    /// An existing whole service result address.
    pub(crate) data: String,
    /// Row fields mapped to cell mashup parameters.
    pub(crate) map: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) uid: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) width: Absent<u32>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) height: Absent<u32>,
    /// Size cells so this many fit on one row of a collection `across` pixels wide; not with width.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) columns: Absent<u32>,
    /// The collection's width in pixels that `columns` is worked out for (default 1400, a
    /// full-width collection in a 1440px window).
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) across: Absent<u32>,
    /// `cards`: framed cards spread evenly per row, the last row aligned under the first
    /// columns, without an initial selection.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) preset: Absent<CollectionPresetArg>,
    /// A StateDefinition in the solution whose states are the cell menu's items.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) menu: Absent<String>,
    #[serde(default, rename = "in", skip_serializing_if = "Absent::is_absent")]
    pub(crate) container: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) right_of: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) left_of: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) above: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) below: Absent<String>,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
pub(crate) enum CollectionPresetArg {
    #[serde(rename = "cards")]
    Cards,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupStateFormatSetRequest {
    /// The repository mashup to edit.
    pub(crate) mashup: String,
    /// An exact widget Id, DisplayName, or the one widget of a type.
    pub(crate) widget: String,
    /// The repository StateDefinition to snapshot.
    pub(crate) state: String,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    /// A STATEFORMATTING property; give exactly one of property and column.
    pub(crate) property: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    /// An existing ptcsgrid column field.
    pub(crate) column: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    /// The judged field; defaults to the column field or KPI Value.
    pub(crate) field: Absent<String>,
    #[serde(default)]
    /// Hide the column text; requires column.
    pub(crate) icon_only: bool,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupSetRequest {
    /// Allow a literal widget property value outside Composer's select options.
    #[serde(default)]
    pub(crate) force: bool,
    /// The existing mashup's name.
    pub(crate) mashup: String,
    /// An exact widget Id, DisplayName, or the one widget of a type.
    pub(crate) widget: String,
    /// Exact property names and their JSON values. Strings use the same syntax as CLI --prop. Optional when styles or style_from is given.
    #[serde(default)]
    #[schemars(schema_with = "free_object")]
    pub(crate) properties: BTreeMap<String, serde_json::Value>,
    /// Copy this widget's root StyleProperties.data entry, as `<mashup>:<widget>`.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) style_from: Absent<String>,
    /// Style settings `[<part>[@<state>]:]<property>=<value>` merged into the widget's root style entry after any style_from copy, such as `background=#ffffff` or `cell@hover:border-color=#BEC6CA`; an empty value removes the property.
    #[serde(default)]
    pub(crate) styles: Vec<String>,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupAddContainedRequest {
    /// The mashup that will hold the contained child.
    pub(crate) mashup: String,
    /// The repository mashup the container shows.
    pub(crate) child: String,
    #[serde(default, rename = "in", skip_serializing_if = "Absent::is_absent")]
    pub(crate) container: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) right_of: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) left_of: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) above: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) below: Absent<String>,
    /// Static values for visible IN or BOTH child parameters.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) set: Absent<BTreeMap<String, String>>,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq, Eq, Serialize)]
pub(crate) enum MashupParameterAction {
    #[serde(rename = "add")]
    Add,
    #[serde(rename = "set")]
    Set,
    #[serde(rename = "remove")]
    Remove,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupParameterRequest {
    pub(crate) action: MashupParameterAction,
    pub(crate) mashup: String,
    pub(crate) name: String,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) r#type: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) direction: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) description: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) default: Absent<String>,
    #[serde(default)]
    pub(crate) no_default: bool,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) data_shape: Absent<String>,
    #[serde(default)]
    pub(crate) force: bool,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupRecipeRequest {
    /// Component props as name=value (JSON values or plain strings); include id.
    #[serde(default)]
    pub(crate) settings: Vec<String>,
    /// panel: grey (default) or white bordered card.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) style: Absent<String>,
    /// tracker: initial CurrentStepNumber (default 1); runtime verification required.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) initial_step: Absent<u32>,
    /// tracker: small, medium or large (default).
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) step_size: Absent<String>,
    /// tracker: mashupcontainer with a bindable NUMBER stepNumber parameter; wires round trip before Data.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) host: Absent<String>,

    /// panel: inclusive viewport breakpoint for 12px gutters; 768 or 960.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) compact: Absent<u32>,
    /// panel: fill (default) or content height without growing.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    #[schemars(extend("enum" = ["fill", "content"]))]
    pub(crate) fit: Absent<String>,
    /// chart: stack bar series with SeriesDisplay=auto.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) stacked: Absent<bool>,
    /// toolbar: style a row as a grey band, retaining its controls.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) band: Absent<bool>,
    /// slider-action: the button after the slider named by widget.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) button: Absent<String>,
    /// toolbar: STRING input parameter of the existing call named by then.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) search_param: Absent<String>,
    /// toolbar: search hint (Search... by default).
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) hint: Absent<String>,
    /// toolbar: change, enter or both (default); change/both runs on each keystroke.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    #[schemars(extend("enum" = ["change", "enter", "both"]))]
    pub(crate) run_on: Absent<String>,
    /// toolbar: ordered Label=handler buttons; handlers use mashup on grammar.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) buttons: Absent<Vec<String>>,
    /// label-pairs: ordered field[:Caption] entries; omitted means all DataShape fields.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) fields: Absent<Vec<String>>,
    /// label-pairs: number of columns, one per field by default, above zero.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) label_columns: Absent<u32>,
    /// columns: DATETIME display pattern, e.g. dd-MM-yyyy.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) date_format: Absent<String>,
    /// label-pairs: first or selected; default selected only with a selecting widget on this call.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    #[schemars(extend("enum" = ["first", "selected"]))]
    pub(crate) row: Absent<String>,
    /// label-pairs: inline (default) or stacked caption/value presentation.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    #[schemars(extend("enum" = ["inline", "stacked"]))]
    pub(crate) layout: Absent<String>,
    /// label-pairs: field bound to each status circle (needs status_state); columns: field=StateDefinition for icon plus text.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) status: Absent<String>,
    /// label-pairs: repository StateDefinition mapping status values to colors.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) status_state: Absent<String>,
    /// chart: explicit X-axis label; omitted clears only catalogue placeholders.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) x_title: Absent<String>,
    /// chart: explicit Y-axis label (all combo Y axes); omitted preserves authored names.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) y_title: Absent<String>,

    /// label-pairs: widget inside or beside the destination to remove with its bindings.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) replace: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) toggle: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) add_toggle: Absent<bool>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) in_container: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) tab: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) start: Absent<String>,
    /// panel styles a responsive column; slider-action pairs widget (slider) with button. toolbar uses widget as the empty responsive container, then, search_param, hint, width, run_on and buttons. enable-when, show-when, text, message, confirm, popup, close-after, auto-refresh, validate, chart, sparkline, columns, pagination, picker, side-panel, empty-state, section, card-grid, input-variant, component (kind names the component; settings supplies props including id), tracker, set-on-click, nested-menu, navigate-on-click or collapsible; label-pairs uses widget as the responsive container, data, fields, title, label_columns and replace.
    pub(crate) recipe: String,
    /// The mashup to write it in.
    pub(crate) mashup: String,
    /// The widget it is about, or the one whose click triggers it.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) widget: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) condition: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) expression: Absent<String>,
    /// Destination mashup parameter for set-on-click.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) param: Absent<String>,
    /// Tracker/tree overrides as `Property=field`, using catalogue field-map property names.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) field_maps: Absent<Vec<String>>,
    /// Confirmation action button text.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) action_label: Absent<String>,
    /// Confirmation cancel button text.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) cancel_label: Absent<String>,
    /// `name=address` inputs of the condition or expression.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) inputs: Absent<Vec<String>>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) after: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) say: Absent<String>,
    /// Error status message on Data_Error for message; may be used without say/from.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) on_failure: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) from: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) kind: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) then: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) title: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) on: Absent<String>,
    /// The mashup a popup opens.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) target: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) window: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) size: Absent<String>,
    /// `name=address` values a popup is given.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) pass: Absent<Vec<String>>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) reload: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) every: Absent<u32>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) interval: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) else_say: Absent<String>,
    /// The service result a chart, grid or picker shows.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) data: Absent<String>,
    /// A chart's category (pie: label) field, a picker's display field.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) x: Absent<String>,
    /// A pie's or picker's value field.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) value: Absent<String>,
    /// `field[:Title[:width[:format]]]` grid columns; format overrides date_format for DATETIME.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) columns: Absent<Vec<String>>,
    /// What a picker's selection is bound from.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) selected: Absent<String>,
    /// Grid columns its users may edit, each one of `columns` (recipe columns).
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) editable_columns: Absent<Vec<String>>,
    /// Grid cell editors as `field=editor` (recipe columns); does not imply editability.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) column_editors: Absent<Vec<String>>,
    /// Grid columns that preserve whitespace when shown (recipe columns).
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) preserve_whitespace: Absent<Vec<String>>,
    /// A picker without the "(None)" row.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) no_none_row: Absent<bool>,
    /// A picker or grid that selects its first row.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) auto_select_first: Absent<bool>,
    /// A list that selects several rows (recipe picker).
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) multiple: Absent<bool>,
    /// The tooltip of the help icon after a side panel title (recipe side-panel).
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) info: Absent<String>,
    /// The body alignment of recipe section: start (default) or center.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) align: Absent<String>,
    /// Cells in one row of recipe card-grid.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) per_row: Absent<u32>,
    /// Cells in all of recipe card-grid; the last row is filled with empty cells.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) cells: Absent<u32>,
    /// The text field look of recipe input-variant.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) variant: Absent<String>,
    /// Combo series as field:bar|line[:primary|secondary].
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) series: Absent<Vec<String>>,
    /// The root Menu of recipe nested-menu.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) menu: Absent<String>,
    /// nested-menu: leave several groups open at once.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) no_auto_collapse: Absent<bool>,
    /// nested-menu: column width (300); toolbar: search field width (240), in pixels.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) width: Absent<u32>,
    /// navigate-on-click: the selected row's field that names the mashup to open.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) field: Absent<String>,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupEventRequest {
    /// The mashup that fires the event.
    pub(crate) mashup: String,
    /// The event's name, which becomes a NUMBER parameter.
    pub(crate) name: String,
    /// The event in this mashup that fires it, as mashup_on's event takes it.
    pub(crate) when: String,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupBindRequest {
    /// Allow a literal widget property value outside Composer's select options.
    #[serde(default)]
    pub(crate) force: bool,
    /// The existing mashup's name.
    pub(crate) mashup: String,
    /// A source address as `mashup describe` prints it.
    pub(crate) from: String,
    /// A target address as `mashup describe` prints it.
    pub(crate) to: String,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupSourceAddRequest {
    /// The existing mashup's name.
    pub(crate) mashup: String,
    /// The Thing, ThingTemplate or ThingShape whose service the call runs.
    pub(crate) entity: String,
    /// The service to call.
    pub(crate) service: String,
    /// A ThingTemplate's call that runs on the Thing bound to EntityName; a ThingShape's call
    /// always does.
    #[serde(default)]
    pub(crate) dynamic: bool,
    /// Invoke this call when the mashup finishes loading.
    #[serde(default)]
    pub(crate) on_load: bool,
    /// The call's own name; the service name (then `_2`, ...) when absent.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) alias: Absent<String>,
    /// For a dynamic kind: the THINGNAME or STRING address that names the Thing it runs on.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) entity_from: Absent<String>,
    /// Run the call again every this many seconds; never when absent.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) every: Absent<u32>,
    /// Cache the call's results.
    #[serde(default)]
    pub(crate) cache: bool,
    /// Service parameters the cache is keyed on; needs cache.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) cache_keys: Absent<Vec<String>>,
    /// `INSTANCE`, `SESSION` or `USER`; needs cache.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) cache_strategy: Absent<String>,
    /// How many result sets to cache; needs cache.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) max_result_sets: Absent<u32>,
    /// `name=value` fixed service parameters, typed by each parameter's base type.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) param_values: Absent<Vec<String>>,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}
#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupSourceRetargetRequest {
    /// The existing mashup.
    pub(crate) mashup: String,
    /// The Thing, ThingTemplate or ThingShape currently used by its source sections.
    pub(crate) from: String,
    /// The replacement entity, in the same collection.
    pub(crate) to: String,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}
#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupSourceListRequest {
    /// The existing mashup's name.
    pub(crate) mashup: String,
}
#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupSourceRemoveRequest {
    /// The existing mashup's name.
    pub(crate) mashup: String,
    /// The data call address, as mashup_describe prints it.
    pub(crate) address: String,
    /// Also remove the bindings and events proven to name the call.
    #[serde(default)]
    pub(crate) cascade: bool,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupOnRequest {
    /// The existing mashup's name.
    pub(crate) mashup: String,
    /// A UI, mashup or existing data event address.
    pub(crate) event: String,
    /// A data call or widget service address.
    pub(crate) invoke: String,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupRemoveRequest {
    /// The existing mashup's name.
    pub(crate) mashup: String,
    /// A widget id, display name, or unique catalogue name.
    pub(crate) widget: String,
    /// Also remove bindings and event handlers proven to name the widget subtree.
    #[serde(default)]
    pub(crate) cascade: bool,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupMoveRequest {
    /// The existing mashup's name.
    pub(crate) mashup: String,
    /// The widget to move, by id, display name, or unique catalogue name; its subtree moves with it.
    pub(crate) widget: String,
    /// Put the widget in this responsive container.
    #[serde(default, rename = "in", skip_serializing_if = "Absent::is_absent")]
    pub(crate) container: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) right_of: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) left_of: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) above: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) below: Absent<String>,
    /// With right_of: the far end of the anchor's row, as mashup_add.
    #[serde(default)]
    pub(crate) end: bool,
    /// With in: a footer row at the bottom of that column, as mashup_add.
    #[serde(default)]
    pub(crate) bottom: bool,
    /// With below: stack within the anchor's column of a split row, as mashup_add.
    #[serde(default)]
    pub(crate) in_column: bool,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupUnbindRequest {
    /// The existing mashup's name.
    pub(crate) mashup: String,
    /// The binding source address as mashup_describe prints it.
    pub(crate) from: String,
    /// The binding target address as mashup_describe prints it.
    pub(crate) to: String,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupOffRequest {
    /// The existing mashup's name.
    pub(crate) mashup: String,
    /// The event address as mashup_describe prints it.
    pub(crate) event: String,
    /// The invoked data call or widget service address.
    pub(crate) invoke: String,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RetemplateRequest {
    /// The Thing or template to change.
    pub(crate) entity: String,
    /// The new template (a Thing) or base template (a template).
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) template: Absent<String>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) add_shapes: Absent<Vec<String>>,
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) remove_shapes: Absent<Vec<String>>,
    #[serde(default)]
    pub(crate) accept_loss: bool,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupGapRequest {
    /// The existing mashup's name.
    pub(crate) mashup: String,
    /// A flexcontainer id or unambiguous display name.
    pub(crate) container: String,
    /// Fixed spacer size, 0 to 200 pixels; zero removes spacers.
    pub(crate) px: i32,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupBuildRequest {
    pub(crate) mashup: String,
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupSpecRequest {
    pub(crate) mashup: String,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ComponentsRequest {
    /// Omit to list; supply a name to show its definition.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) name: Absent<String>,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupTokensRequest {
    /// Preset or token YAML file relative to the MCP root; omit to list presets.
    #[serde(default, skip_serializing_if = "Absent::is_absent")]
    pub(crate) source: Absent<String>,
}

#[derive(Debug, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MashupMigrateRequest {
    pub(crate) mashup: String,
    /// Plan without writing; defaults to true.
    #[serde(default = "default_true")]
    pub(crate) dry_run: bool,
}
