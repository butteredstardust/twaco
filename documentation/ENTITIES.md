# Entities

For a developer who creates and changes entities from the command line. Read this page to create
building blocks and other entities, edit networks, AI agents and MCP namespaces, change properties
and services, manage roles and create directory services.

On this page:

- [Creating a building block](#creating-a-building-block)
- [Show and version building blocks](#show-and-version-building-blocks)
- [Create entities](#create-entities)
- [Create a notification](#create-a-notification)
- [Create the other entity kinds](#create-the-other-entity-kinds)
- [Edit an asset hierarchy in a Network](#edit-an-asset-hierarchy-in-a-network)
- [Create AI agents and MCP namespaces](#create-ai-agents-and-mcp-namespaces)
- [Change entities](#change-entities)
- [Manage Roles and PermissionGroups](#manage-roles-and-permissiongroups)
- [Create a directory service](#create-a-directory-service)

## Creating a building block

Use this task to start a new building block in the repository. The command plans by default.

```sh
twaco new building-block Acme.Orders --description "Order handling" --base-extension PTC.Base:10.1.0
twaco new building-block Acme.Base --type abstract --apply
twaco new building-block Acme.Orders.Plant --type implementation --parent Acme.Base --apply
```

The command writes what the building-block framework's Create New Building Block builds on a
server. It writes these entities, in the repository's layout:

- the project;
- an `EntryPoint` template and Thing that name the block;
- a `Management_TS` shape;
- a `Manager_TT` template and `Manager` Thing (none for an abstract block);
- a default group and an admin group;
- an organization.

It appends the project to `twaco.toml`. The text matches what the framework itself produces. The
tests hold it against server exports. Nothing that exists is overwritten.

The command does not create:

- the component permission helper (the framework builds it on the server);
- the `ui` and `test` types.

Then run `twaco check`, commit and run `twaco deploy`.

## Show and version building blocks

```sh
twaco block list --server                      # each block beside the framework's version and state
twaco block show Acme.Orders --server          # one block, and the parameters DeployComponent takes
twaco block version Acme.Orders --bump minor   # componentVersion and packageVersion together
twaco block version Acme.Orders 2.0.0 --apply
```

A building block is a project with a `<project>.EntryPoint` Thing that carries the framework's
component properties. `block list` and `block show` read these properties from the repository:

- type
- version
- display name
- entry point
- manager
- organization and groups
- permission helper
- the blocks it depends on

With `--server`, they add the Solution Framework's view (`GetBuildingBlockList` and
`PTC.Base.Manager.GetComponentDeploymentOrder`):

- its version;
- its state (`Configured`, `Not Configured`, `Error`);
- its place in the deploy order;
- a note when the version differs or the framework has not run the block's deploy step.

`show` adds the parameters that the entry point's `GetComponentDeployConfigurationParameters` lists.

`block version` writes the entry point's `componentVersion` and the Project's `packageVersion`, and
nothing else. It writes both or neither. It refuses a bump while the two disagree. A version that
you give writes both.

### Deploy a block as the framework does

Set `[project.deploy] framework = true` ([CONFIGURATION.md](CONFIGURATION.md#project)). A deploy
then runs the block's own deploy step as the framework does:

1. It runs the block's `DeployComponent`, with the parameters checked first.
2. It sets the state `Configured`, so the Solution Framework page shows the block as deployed.

A deploy leaves a block that is already `Configured` alone, unless you pass `--redeploy-blocks`. A
`[project.deploy]` that calls `DeployComponent` itself works, but leaves the state as it was.

The entry point's lifecycle state is the server's. It includes `componentDeploymentState` and its
deploy, upgrade and migrate status tables. Deploys keep the server's values, and comparisons leave
them out. A block that the framework configured stays configured, and its entry point is not
reported as changed.

## Create entities

Use `twaco new` to create the common 10.1 entity exports in a project. It plans unless you pass
`--apply`. Every kind accepts these options:

- `--project`
- a one-line `--description`
- repeated `--visibility Organization/name` or `OrganizationalUnit/org:unit`

All `new` kinds write the repository only, including with `--apply`. The output names the deploy
command that imports them.

- Things use the template's known package and cached configuration-table definitions.
- An unknown effective package is omitted and ignored in comparisons, because the server derives it.
- When table metadata is unavailable, the server adds the inherited tables. After the first deploy
  read-back, use `twaco entity pull` to take them into source control.

### Create a project and a group

Create a project before you deploy entities that belong to it. `new project` also appends its
`[[project]]` entry when it is not already declared. In a folder with no `twaco.toml` above it,
`new project` creates the file with that one entry, so a solution can start from an empty folder.
`new group` creates an empty Group in a named project.

```sh
twaco new project Acme.Orders --depends-on Acme.Base --apply
twaco new group Acme.Orders.Viewers_UG --project Acme.Orders --apply
```

### Create a thing group

`new thing-group` creates a ThingGroup with empty membership. Repeat `--member Thing` to add
members.

```sh
twaco new thing-group Acme.Orders.Site --member Acme.Orders.Pump --apply
```

## Create a notification

`new notification` creates a NotificationDefinition.

- Repeat `--content` to attach NotificationContents.
- Repeat `--event Type:Entity:Event` to declare applicable sources.
- A content that is absent from the repository produces a warning, because it may exist on the
  server.
- Optional `--recipient Type:Entity:Event=GUID:User|Group:name` flags add recipients. Each recipient
  event must also be listed with `--event`.

```sh
twaco new notification-content Acme.Orders.Email --handler Acme.Orders.Mail --handler-id 11111111-2222-4333-8444-555555555555 --field subject:STRING --field body:TEXT --set "subject=Pump started" --apply
twaco new notification Acme.Orders.Started --content Acme.Orders.Email --event Thing:Acme.Orders.Pump:ThingStart --apply
```

Notification content needs a registered extension handler. An extension such as Mail registers a
hidden, multi-row `Handlers` configuration table on its ThingTemplate. The matching `handlerID` row
names the `configuration` DataShape. A Thing on the `NotificationHandler` template alone is not a
handler.

- twaco resolves these fields offline from the handler Thing, its template chain, repository
  DataShapes and configured local extension metadata or XML.
- When those are unavailable, declare the fields with repeated `--field name:TYPE`.
- `--set field=value` accepts only declared fields. It refuses password or credential fields.
  Configure secrets on the server.
- `--set` supports scalar and JSON cells. Structured cells need exported content XML.
- The Mail handler needs the recipient User's `emailAddress` extension property set (ThingWorx
  10.2).
- An empty `projectName` on the server becomes `PTCDefaultProject`. These constructors use the
  selected repository project.
- `twaco url` uses its element-name fallback for NotificationContent, because Composer's route for
  NotificationContent is not known.

`new thing-group`, `new notification-content` and `new notification` all plan unless you pass
`--apply`. They support `--json`, and create repository files for later deployment. MCP uses the
same `entity_new` tool, with `dry_run` defaulting to true.

## Create the other entity kinds

```sh
twaco new thing Acme.Orders.Manager --template Acme.Orders.Manager_TT --shape Acme.Orders.Audit_TS
twaco new thing-template Acme.Orders.Manager_TT --base GenericThing --shape Acme.Orders.Audit_TS
twaco new thing-shape Acme.Orders.Audit_TS
twaco new data-shape Acme.Orders.Order_DS --field id:STRING:primary --field created:DATETIME --apply
twaco new timer Acme.Orders.Refresh_TM --every 30s --run-as Administrator --then "me.Refresh();" --apply
twaco new scheduler Acme.Orders.Nightly_SC --cron "0 0 2 * * ?" --run-as Administrator --apply
twaco new data-table Acme.Orders.Rows_DT --data-shape Acme.Orders.Row_DS --index byId=id --apply
twaco new stream Acme.Orders.Events_ST --data-shape Acme.Orders.Event_DS --apply
twaco new value-stream Acme.Orders.Values_VS --apply
twaco new media Acme.Orders.Logo_MD --file logo.svg --apply
twaco new style Acme.Orders.Good_SD --background '#66cc33' --foreground '#000000' --bold --apply
twaco new state Acme.Orders.Speed_SD --type numeric --state '<2000=Normal;background:#66cc33' --state '*=Overload;background:#ff0000' --apply
twaco new menu Acme.Orders.Main_MN --item Home=Acme.Orders.Home_MU --default --apply
twaco new theme Acme.Orders.Theme_TH --prop e-button-primary-fontcolor=#ffffff --apply
```

### Things, templates, DataShapes, timers and schedulers

- Things default to `GenericThing`.
- `--template`, `--shape`, the template `--base` and the DataShape `--base` must resolve in the
  solution, or in the platform cache for templates and shapes.
- A Thing can set `--value-stream`.
- A DataShape needs one or more ordered `--field name:TYPE[:primary]` arguments. It writes the
  matching `fields.json` sidecar. `rows:INFOTABLE:Acme.Row_DS` names the DataShape of a nested
  table.
- Timers accept `--every` as milliseconds, `ms`, `s`, `m` or `h` (60 seconds by default).
- Schedulers accept a six- or seven-field Quartz `--cron`.
- Timers and schedulers both require `--run-as` and accept `--disabled`. They use either
  `--then <code>` or `--script <file.js>` to put a Script subscription directly in their entity XML.

The entity XML and all managed sidecars are created together in one transaction.

### DataTables, Streams, media, styles, states, menus and themes

- DataTables and Streams require a DataShape.
- DataTables write `datatable.json` and validate every indexed field.
- Multi-column index `fieldNames` are semicolon-separated in XML and `datatable.json`. The
  `new data-table --index name=field1,field2` command spelling is comma-separated.
- A DataTable's DataShape needs a primary key among its own fields. The server ignores an inherited
  key, and refuses the import.
- ValueStreams, Streams and DataTables always set the persistence provider.
- Media accepts PNG, JPEG, GIF or SVG content up to 10 MB.
- Styles use `#rrggbb` or `rgba(r,g,b,a)` colors.
- States take ordered comparator specifications.
- Menus require one or more `Title=Mashup` items.
- Themes may copy a repository StyleTheme with `--from` before you apply `--prop name=value`
  overrides.

On `sync`, a DataTable or Stream's `accumulatedDataShape` follows its DataShape exactly as the
server does on import. DataTables update both their XML and `datatable.json`. Streams update XML.

WARNING: Do not edit `accumulatedDataShape` by hand.

## Edit an asset hierarchy in a Network

ThingWorx joins the Things of an asset hierarchy in a Network entity. A hierarchy can be enterprise,
site, area, line and machine, or a fleet of vehicles. A Network is a forest. A Thing appears in it
once, under one parent. A connection whose `from` is empty is a root.

WARNING: The Network XML in the repository is the declarative truth. Deploying it replaces the
server's whole connection list.

```sh
twaco network list
twaco network show Acme.Plant                  # the tree, with each Thing's template
twaco network show Acme.Plant --server         # the hierarchy currently on the server
twaco network show Acme.Plant Acme.Area2 --depth 1
twaco network diff Acme.Plant                  # repository versus server connections
twaco network pull Acme.Plant                  # plan copying the server hierarchy into XML
twaco network pull Acme.Plant --apply
twaco new network Acme.Plant --project Acme --apply
twaco network add Acme.Plant Acme.Site --as-root --apply
twaco network add Acme.Plant Acme.Line7 --under Acme.Site --type Child --apply
twaco network move Acme.Plant Acme.Line7 --under Acme.Area2 --apply
twaco network remove Acme.Plant Acme.Area2 --subtree --apply
```

### Show a Network

`network show` prints each Thing with its ThingTemplate, or "outside the repository" for a Thing that
only the server holds. It then prints how many nodes each template has, and anything wrong with the
hierarchy.

- A Thing name after the Network shows only its subtree. `--depth` cuts it.
- `--json` gives the tree, the flat connection list and the problems.
- `network show --server` reads `GetNetworkConnectionsWithTemplate`, so the templates are the ones
  that the server reports.

### Add, move and remove Things

Each edit plans until `--apply`. It changes only the connections that it names, in the file's own
layout. No edit may leave the network with a cycle, a second parent or another problem that it did
not have.

- `add` refuses a Thing that is already in the network (`move` it instead). It refuses a parent that
  is not in the network. It refuses a Thing that the repository does not hold, unless `--outside`
  says the Thing exists on the server.
- `move` keeps the Thing's subtree. It refuses a parent inside that subtree. `move` with `--type`
  under the same parent changes only the connection type.
- `remove` takes the connection, never the Thing. It refuses a Thing with children unless you pass
  `--subtree`.

The `networks` gate of `twaco check` reports a Thing with two parents, a cycle, a parent that is not
itself in the network, and a connection listed twice.

### Compare and pull a Network

- `network diff` lists connections that are only on either side, and Things whose parent or
  connection type differs. It exits 1 on drift.
- `network pull` reads the server's full connection list. It changes only the connections that
  differ, in the file's own layout, so a hierarchy built at run time becomes declarative. It says how
  many server Things remain outside the repository. It writes only with `--apply`.

WARNING: A Network import replaces the server list. The deploy plan says how many connections each
import adds, moves and **REMOVES**. twaco refuses a server whose connections changed since the last
deploy, like any other server change (`--force` overrides). Pull first to keep them.

### Import a Network from a CSV file

`network import` brings an asset export into the same hierarchy. Its `--file` is UTF-8 RFC 4180 CSV.

- twaco accepts a BOM, CRLF, quoted commas, doubled quotes and quoted newlines.
- A header with semicolons and no comma means that the file is semicolon-separated, as spreadsheets
  save it where the decimal mark is a comma.
- The headers `name` and `parent` are required. The headers `type`, `template`, `description` and
  `project` are optional.
- An empty `parent` makes a root.
- twaco applies parents before their children, even if the CSV puts the child first.
- A row without a `type` keeps an existing connection's type. A new connection gets `Contains`.
- A row that gives a different parent or type changes the connection only with `--move`.

```csv
name,parent,type,template,description,project
Acme.Site,,Contains,GenericThing,Acme site,Acme
Acme.Line,Acme.Site,Contains,Acme.Line_TT,"Line, one",Acme
```

```sh
twaco network import Acme.Plant --file assets.csv --create-things
twaco network import Acme.Plant --file assets.csv --create-things --apply
```

- An already-correct row is a no-op.
- An existing Thing under another parent needs `--move`.
- `--create-things` requires a template on every missing Thing. It creates the Thing from a
  repository or platform template (such as `GenericThing`), with the row project or the Network
  project. Without `--create-things`, missing Things need `--outside`.
- Refusals write nothing. An applied import creates all Things and changes the Network in one
  transaction.
- MCP exposes the same read operations as `network`, and the edits and import as `network_write`
  (`dry_run` defaults to true).

## Create AI agents and MCP namespaces

ThingWorx 10.2 agents answer from an MCP namespace's tools (each one a service), resources (a service
or a file in a file repository) and prompts. twaco creates both as repository files, checks what they
name, and reads them into the index. For that reason, `impact <Thing> --member <service>` names the
namespace whose tool calls the service, and the agent that uses that namespace.

```sh
twaco new mcp-namespace Acme.Orders.Tools_NS --tool open_orders=Acme.Orders.Manager.GetOrders \
  --file-resource manual=Acme.Orders.Files:/Manuals/orders.md --describe "manual=The order manual" \
  --prompt "status=Summarise order {{order}}" --apply
twaco new ai-agent Acme.Orders.Agent --namespace Acme.Orders.Tools_NS --namespace AgentUtilities \
  --taxonomy "Acme.Orders.Order_TT=order, orders" --resolver Acme.Orders.Resolver \
  --skill SharedSkillsRepository:/orders --agent-description "Answers questions about orders" \
  --instructions-file agent.md --apply
```

- A tool or service resource must name a service that its Thing, template or shape declares or
  inherits. Prefix the provider with `Thing:`, `ThingTemplate:` or `ThingShape:` to name one outside
  the solution.
- ThingWorx refuses a tool, resource, prompt or prompt argument without a description. A tool takes
  its service's description, a prompt its text and an argument its name. `--describe name=text` sets
  any of them.
- `--namespace X` allows everything that X defines. `X=a,b` allows only those items.
- The platform's `AgentUtilities` gives its standard tools.
- A new agent can run the platform's agent service, and is visible to the AI runtime
  (`AIBootstrapUsers`, `AIBootstrapOrg`), as Composer's agents are.

### Change a namespace or an agent

Change them later with the same specs. Each edit writes what `new` would write.

```sh
twaco mcp-namespace add Acme.Orders.Tools_NS tool late_orders=Acme.Orders.Manager.GetLate --apply
twaco mcp-namespace remove Acme.Orders.Tools_NS status --apply
twaco agent allow Acme.Orders.Agent Acme.Orders.Tools_NS=late_orders --apply
twaco agent disallow Acme.Orders.Agent AgentUtilities --apply
twaco agent taxonomy add Acme.Orders.Agent "Acme.Orders.Line_TT=line, lines" --apply
twaco agent skill remove Acme.Orders.Agent SharedSkillsRepository:/orders --apply
twaco agent set Acme.Orders.Agent --resolver Acme.Orders.Resolver --instructions-file agent.md --apply
```

The import refuses these cases:

- an MCP File resource whose file the file repository does not hold;
- an agent that allows an item that its namespace does not define;
- a namespace that drops an item that an agent on the server allows.

`mcp-namespace remove` takes the item out of every agent in the solution that allows it. `twaco
deploy` orders the rest. Before the first import, it imports each deployed agent whose server copy
allows a dropped item without that allowance. The plan says so.

- When you push one entity at a time, push the agents first: run `twaco entity push <agent> --apply`
  before the namespace.
- An agent on the server outside the deploy that allows a dropped item refuses the deploy before
  anything is sent. The error names the agent and the items. Deploy that agent too, or stop it from
  allowing them first.
- The `ai references` gate of `twaco check` reports what would break an agent.
- MCP `entity_edit` takes the same changes as `mcp_add`, `mcp_remove`, `agent_allow`,
  `agent_disallow`, `agent_taxonomy_add`, `agent_taxonomy_remove`, `agent_skill_add`,
  `agent_skill_remove` and `agent_set`.

## Change entities

Each command plans until `--apply` and changes only the element that it names. MCP: `entity_edit`.

```sh
twaco thing property add Acme.Orders.Machine_TT Speed:NUMBER --default 12.5 --persistent --apply
twaco thing property set Acme.Orders.Machine_TT Speed --no-logged --category Motion --apply
twaco thing property remove Acme.Orders.Machine_TT Speed --apply
twaco thing service add Acme.Orders.Machine_TT ReadSpeed --returns NUMBER --then "result = me.Speed;" --apply
twaco thing service remove Acme.Orders.Machine_TT ReadSpeed --apply
twaco thing service set Acme.Orders.Machine_TT ReadSpeed --script read-speed.js --apply
twaco thing service override Acme.Orders.Press ReadSpeed --script press-read-speed.js --apply
twaco thing service override --revert Acme.Orders.Press ReadSpeed --apply
twaco thing subscription add Acme.Orders.Press OnSpeed --event DataChange --source-property Speed --then "me.Check();" --apply
twaco thing shape add Acme.Orders.Machine_TT Acme.Orders.Audit_TS --apply
twaco timer set Acme.Orders.Refresh_TM --every 5m --enabled --apply
twaco scheduler set Acme.Orders.Nightly_SC --cron "0 0 3 * * ?" --apply
twaco style set Acme.Orders.Good_SD --foreground '#000000' --bold --apply
twaco media set Acme.Orders.Logo_MD --file logo.svg --apply
twaco menu item add Acme.Orders.Main_MN Orders=Acme.Orders.Orders_MU --before Home --apply
twaco state set Acme.Orders.Speed_SD --type numeric --state '<2000=Normal' --state '*=Overload' --apply
```

### Add, change and remove a property

A property name must be new to the entity, to what it inherits, and to everything that inherits it.
The server refuses that clash too.

A persistent property has a stored value in every Thing that has it. The server writes that value
into each Thing's export. Adding, removing, retyping or implementing a property therefore also
rewrites those Things' `ThingProperties`.

WARNING: The command refuses to remove or retype a property that a mashup binding, another entity's
script or a `me.<name>` read uses. It also refuses to stop implementing a shape whose members are
used that way. `--force` does it anyway and lists the users.

A persistent INFOTABLE property stores an empty table of its DataShape's fields. This needs that
DataShape in the repository, without a base DataShape.

### Add and remove a service

`thing service add` writes the exported service signature and script sidecars. It then folds them
into the entity through the same synchronizer as sidecar changes.

- Parameters are repeated `--param name:TYPE[:DataShape]`.
- `--returns` defaults to `NOTHING`.
- `thing service remove` removes an own script service, its run-time permission and its sidecar
  folder.
- Both commands refuse inherited clashes.
- `remove` also refuses callers, unless `--force` lists and accepts them.
- MCP exposes the same work as `entity_edit` actions `service_add` and `service_remove`.

### Replace a service body

`thing service set <Entity> <Name> (--script <file.js> | --then <code>)` replaces the body of an own
service and leaves its definition. Its signature and callers stay. The script gets the JSDoc header
that the definition implies when the contract rule is on.

The command refuses these cases:

- a service that the entity does not define;
- an override (use `thing service override --revert`, or edit its `script.js` and run `sync`);
- a `script.js` that differs from the XML (run `sync` first, or the edit would be lost).

MCP: `entity_edit` action `service_set`.

### Override an inherited service

`thing service override` adds a Script implementation, but no local definition, for a service that an
ancestor defines. Its `services/<Service>/` folder therefore has only `script.js`. The script gets
the inherited signature's JSDoc header.

The command refuses these cases:

- a local definition or implementation exists;
- the parent declaration is missing;
- the parent is not available locally or in the platform cache. Run `twaco types --platform`, or add
  that parent's repository.

`--from-parent` (MCP `from_parent`) starts the script from the implementation that the entity
inherits. This is the nearest ancestor in the repository that implements the service. An ancestor's
own implementation comes before its shapes'. With `--from-parent`, the command refuses these cases:

- the nearest implementation is not a Script;
- an ancestor outside the repository may implement the service;
- a shape's implementation competes with another ancestor's;
- a parent's sidecar is out of sync (run `twaco sync`).

`--revert` removes only that local implementation and its sidecar folder. It preserves run-time
permission grants for the inherited service. MCP actions are `service_override` and
`service_revert`.

## Manage Roles and PermissionGroups

`twaco new role Acme.Operator --project Acme --apply` and
`twaco new permission-group Acme.Operate --project Acme --apply` create repository XML.

- `twaco role member add Acme.Operator PermissionGroup/Acme.Operate --apply` adds a typed member.
- `remove` removes only that type and name pair.
- `group member` follows the same grammar.
- MCP uses `entity_new` kinds `role` and `permission-group`. It uses `entity_edit` actions
  `member_add` and `member_remove`, with `name` and `type`.

### Keep run-time members

List only member types that you assign at run time. For a Role with repository-defined Group members
(for example Acme.Contractors) and PermissionGroup members, preserve run-time users with:

```toml
[[server_owned]]
entities = ["Roles/Acme.Operator"]
parts = ["members:User"]
```

- Use `members:User,Group` only when both types are assigned at run time.
- Plain `members` owns all membership.
- Typed selectors work on Groups, Roles and PermissionGroups.
- Organization membership uses plain `members`.
- An unprotected Role deploy names the members that its import would remove.

Role and PermissionGroup Members compare as sets by type and name. PermissionGroup EntityPermissions
compare by entity, permission category and name, and resource. Changing `isPermitted` or
`onInstances` is a real change. `twaco fmt` writes these sets in comparison order, without rewriting
the enclosing XML.

## Create a directory service

`twaco new directory-service Acme.Directory --type ldap --project Acme --apply` creates repository
XML. Use `--type active-directory` for Active Directory.

- Both types start disabled at priority 1. They carry the complete 10.2 exported configuration
  defaults and empty PASSWORD cells.
- There are no credential flags. Set the admin password in Composer before you enable the directory
  service.
- `--host <host>` and `--port <n>` override only their row cells.
- `--priority <n>` changes the directory priority.
- Without `--apply`, creation only plans.
- MCP `entity_new` takes kind `directory-service`, `type`, and optional `host`, `port` and
  `priority` strings. It plans unless `dry_run` is false.
- Deploy imports the repository XML.

`entity delete DirectoryServices/Acme.Directory --apply` uses REST DELETE with the usual dependency
guards, backup and absence verification.

## Related

- [Deploy](DEPLOY.md): import the new entities.
- [Refactoring](REFACTORING.md): rename, move and delete entities.
- [Permissions](PERMISSIONS.md): the permission policy.
- [Mashups](MASHUPS.md): create mashups.
