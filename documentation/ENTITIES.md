# Entities

Explains how to create and change entities, building blocks, networks, roles and directory services.

## Creating a building block

```sh
twaco new building-block Acme.Orders --description "Order handling" --base-extension PTC.Base:10.1.0
twaco new building-block Acme.Base --type abstract --apply
twaco new building-block Acme.Orders.Plant --type implementation --parent Acme.Base --apply
```

Plans by default. It writes what the building-block framework's Create New Building Block builds on a
server: the project, an `EntryPoint` template and Thing naming the block, a `Management_TS` shape, a
`Manager_TT` template and `Manager` Thing (none for an abstract block), a default and an admin group,
and an organization, in the repository's layout, and appends the project to `twaco.toml`. The text
matches what the framework itself produced (the tests hold it against server exports). Nothing that
exists is overwritten. Not created: the component permission helper (the framework builds it on the
server), and the `ui` and `test` types. Then `twaco check`, commit and `twaco deploy`.

## Building blocks on a server

```sh
twaco block list --server                      # each block beside the framework's version and state
twaco block show Acme.Orders --server          # one block, and the parameters DeployComponent takes
twaco block version Acme.Orders --bump minor   # componentVersion and packageVersion together
twaco block version Acme.Orders 2.0.0 --apply
```

A building block is a project with a `<project>.EntryPoint` Thing that carries the framework's
component properties. `block list` and `block show` read them from the repository: type, version,
display name, entry point, manager, organization and groups, permission helper and the blocks it
depends on. With `--server` they add the Solution Framework's view (`GetBuildingBlockList` and
`PTC.Base.Manager.GetComponentDeploymentOrder`): its version, its state (`Configured`,
`Not Configured`, `Error`) and its place in the deploy order, with a note when the version differs
or the framework has not run the block's deploy step; `show` adds the parameters the entry point's
`GetComponentDeployConfigurationParameters` lists. `block version` writes the entry point's
`componentVersion` and the Project's `packageVersion` and nothing else, both or neither; a bump is
refused while the two disagree, and a version given writes both.

With `[project.deploy] framework = true` ([CONFIGURATION.md](CONFIGURATION.md#project)) a
deploy runs the block's own deploy step as the framework does: its `DeployComponent`, with the
parameters checked first, and then the state `Configured`, so the Solution Framework page shows the
block as deployed. A block already `Configured` is left alone unless `--redeploy-blocks` is given.
A `[project.deploy]` that calls `DeployComponent` itself still works, but leaves the state as it
was.

The entry point's lifecycle state (`componentDeploymentState` and its deploy, upgrade and migrate
status tables) is the server's: deploys keep the server's values and comparisons leave them out, so
a block the framework configured stays configured and its entry point is not reported as changed.

## Creating entities

`twaco new` creates the common 10.1 entity exports in a project and plans unless `--apply` is
given. Every kind accepts `--project`, one-line `--description`, and repeated
`--visibility Organization/name` or `OrganizationalUnit/org:unit`.

All `new` kinds write the repository only, including with `--apply`; the output names
the deploy command that imports them. Things use the template's known package and
cached configuration-table definitions. An unknown effective package is omitted and
ignored in comparisons because the server derives it.
When table metadata is unavailable, the server adds the inherited tables;
after the first deploy read-back, use `twaco entity pull` to take them into source control.

Create a project before deploying entities assigned to it; `new project` also appends its
`[[project]]` entry when it is not already declared. In a folder with no `twaco.toml` above it,
`new project` creates the file with that one entry, so a solution can start from an empty folder. `new group` creates an empty Group in a
named project.

```sh
twaco new project Acme.Orders --depends-on Acme.Base --apply
twaco new group Acme.Orders.Viewers_UG --project Acme.Orders --apply
```

`new thing-group` creates a ThingGroup with empty membership unless repeated `--member Thing`
flags are given. `new notification` creates a NotificationDefinition; repeated `--content`
flags attach NotificationContents and `--event Type:Entity:Event` flags declare applicable
sources. A content absent from the repository produces a warning because it may exist on the
server. Optional `--recipient Type:Entity:Event=GUID:User|Group:name` flags add recipients;
each recipient event must also be listed with `--event`.

```sh
twaco new thing-group Acme.Orders.Site --member Acme.Orders.Pump --apply
twaco new notification-content Acme.Orders.Email --handler Acme.Orders.Mail --handler-id 11111111-2222-4333-8444-555555555555 --field subject:STRING --field body:TEXT --set "subject=Pump started" --apply
twaco new notification Acme.Orders.Started --content Acme.Orders.Email --event Thing:Acme.Orders.Pump:ThingStart --apply
```

Notification content needs a registered extension handler: an extension such as Mail registers
a hidden, multi-row `Handlers` configuration table on its ThingTemplate. The matching
`handlerID` row names the `configuration` DataShape. A Thing on the `NotificationHandler`
template alone is not a handler. twaco resolves these fields offline from the handler Thing,
its template chain, repository DataShapes and configured local extension metadata/XML. When
those are unavailable, declare the fields with repeated `--field name:TYPE`. `--set field=value`
only accepts declared fields and refuses password or credential fields; configure secrets on
the server. Scalar and JSON cells are supported by `--set`; structured cells require exported
content XML. The Mail handler needs the recipient User's `emailAddress` extension property set
(verified on ThingWorx 10.2). Empty `projectName` on the server becomes `PTCDefaultProject`;
these constructors use the selected repository project. NotificationContent's Composer route
is unverified; `twaco url` retains its element-name fallback.

All three commands plan unless `--apply`, support `--json`, and create repository files for
later deployment. MCP uses the same `entity_new` tool, with `dry_run` defaulting to true.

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

Things default to `GenericThing`; `--template`, `--shape`, template `--base`, and DataShape
`--base` must resolve in the solution (or the platform cache for templates and shapes). A Thing
can set `--value-stream`. DataShapes require one or more ordered `--field name:TYPE[:primary]`
arguments and write the matching `fields.json` sidecar; `rows:INFOTABLE:Acme.Row_DS` names the
DataShape of a nested table. Timers accept `--every` as milliseconds,
`ms`, `s`, `m`, or `h` (60 seconds by default); schedulers accept a six- or seven-field Quartz
`--cron`. Both require `--run-as`, accept `--disabled`, and use either `--then <code>` or
`--script <file.js>` to put a Script subscription directly in their entity XML. The entity XML and
all managed sidecars are created together in one transaction.

DataTables and Streams require a DataShape; DataTables write `datatable.json` and validate every
indexed field. Multi-column index `fieldNames` are semicolon-separated in XML and `datatable.json`
(the `new data-table --index name=field1,field2` command spelling remains comma-separated). A
DataTable's DataShape needs a primary key among its own fields: the server ignores
an inherited one, and refuses the import. ValueStreams, Streams, and DataTables always set the persistence provider. Media
accepts PNG, JPEG, GIF, or SVG content up to 10 MB. Styles use `#rrggbb` or `rgba(r,g,b,a)` colors.
States take ordered comparator specifications; menus require one or more `Title=Mashup` items; and
themes may copy a repository StyleTheme with `--from` before applying `--prop name=value` overrides.

On `sync`, a DataTable or Stream's `accumulatedDataShape` follows its DataShape exactly as the
server does on import. DataTables update both their XML and `datatable.json`; Streams update XML.
Do not edit `accumulatedDataShape` by hand.

## Asset hierarchies and networks

ThingWorx joins the Things of an asset hierarchy (enterprise, site, area, line, machine; a fleet of
vehicles) in a Network entity. A Network is a forest: a Thing appears in it once, under one parent,
and a connection whose `from` is empty is a root. The Network XML in the repository is the
declarative truth: deploying it replaces the server's whole connection list.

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

`network show` prints each Thing with its ThingTemplate, or "outside the repository" for a Thing
only the server holds, then how many nodes each template has and anything wrong with the
hierarchy; a Thing name after the Network shows only its subtree, and `--depth` cuts it. `--json`
gives the tree, the flat connection list and the problems. `add` refuses a Thing already in the
network (`move` it instead), a parent that is not in it, and a Thing the repository does not hold
unless `--outside` says it exists on the server. `move` keeps the Thing's subtree and refuses a
parent inside it; `move` with `--type` under the same parent changes only the connection type. No
edit may leave the network with a cycle, a second parent or another problem it did not have. `remove` takes the connection, never the Thing, and refuses a Thing with
children unless `--subtree`. Each edit plans until `--apply` and changes only the connections it
names, in the file's own layout. The `networks` gate of `twaco check` reports a Thing with two
parents, a cycle, a parent that is not itself in the network, and a connection listed twice.

`network show --server` reads `GetNetworkConnectionsWithTemplate`, so the templates are the
ones the server reports. `network diff` lists connections only on either side and Things whose
parent or connection type differs; it exits 1 on drift. `network pull` reads the server's full
connection list and changes only the connections that differ, in the file's own layout, so a
hierarchy built at run time becomes declarative. It says how many server Things remain outside the
repository, and writes only with `--apply`. A Network import replaces the server list, so the
deploy plan says how many connections each import adds, moves and **REMOVES**. A server whose
connections changed since the last deploy is refused like any other server change (`--force`
overrides); pull first to keep them.

`network import` brings an asset export into that same hierarchy. Its `--file` is UTF-8 RFC 4180
CSV (a BOM, CRLF, quoted commas, doubled quotes and quoted newlines are accepted; a header with semicolons and no comma means the file is semicolon-separated, as spreadsheets save it where the decimal mark is a comma), with `name` and
`parent` headers and optional `type`, `template`, `description` and `project`. An empty `parent`
makes a root. Parents are applied before their children even if the CSV puts the child first. A
row without a `type` keeps an existing connection's type (a new one is `Contains`); a row that
gives a different parent or type changes the connection only with `--move`.

```csv
name,parent,type,template,description,project
Acme.Site,,Contains,GenericThing,Acme site,Acme
Acme.Line,Acme.Site,Contains,Acme.Line_TT,"Line, one",Acme
```

```sh
twaco network import Acme.Plant --file assets.csv --create-things
twaco network import Acme.Plant --file assets.csv --create-things --apply
```

An already-correct row is a no-op; an existing Thing under another parent needs `--move`.
`--create-things` requires a template on every missing Thing and creates it from a repository or
platform template (such as `GenericThing`), with the row project or the Network project. Without
it, missing Things need `--outside`. Refusals write nothing; an applied import creates all Things
and changes the Network in one transaction. MCP exposes the same read operations as `network` and
the edits and import as `network_write` (`dry_run` defaults to true).

## AI agents and MCP namespaces

ThingWorx 10.2 agents answer from an MCP namespace's tools (each one a service), resources (a
service or a file in a file repository) and prompts. twaco creates both as repository files,
checks what they name, and reads them into the index, so `impact <Thing> --member <service>`
names the namespace whose tool calls the service and the agent that uses that namespace.

```sh
twaco new mcp-namespace Acme.Orders.Tools_NS --tool open_orders=Acme.Orders.Manager.GetOrders \
  --file-resource manual=Acme.Orders.Files:/Manuals/orders.md --describe "manual=The order manual" \
  --prompt "status=Summarise order {{order}}" --apply
twaco new ai-agent Acme.Orders.Agent --namespace Acme.Orders.Tools_NS --namespace AgentUtilities \
  --taxonomy "Acme.Orders.Order_TT=order, orders" --resolver Acme.Orders.Resolver \
  --skill SharedSkillsRepository:/orders --agent-description "Answers questions about orders" \
  --instructions-file agent.md --apply
```

A tool or service resource must name a service its Thing, template or shape declares or
inherits; prefix the provider `Thing:`, `ThingTemplate:` or `ThingShape:` to name one outside the
solution. ThingWorx refuses a tool, resource, prompt or prompt argument without a description: a
tool takes its service's, a prompt its text and an argument its name, and `--describe name=text`
sets any of them. `--namespace X` allows everything X defines, `X=a,b` only those; the platform's
`AgentUtilities` gives its standard tools. A new agent can run the platform's agent service and is
visible to the AI runtime (`AIBootstrapUsers`, `AIBootstrapOrg`), as Composer's agents are.

Change them later with the same specs; each edit writes what `new` would have written:

```sh
twaco mcp-namespace add Acme.Orders.Tools_NS tool late_orders=Acme.Orders.Manager.GetLate --apply
twaco mcp-namespace remove Acme.Orders.Tools_NS status --apply
twaco agent allow Acme.Orders.Agent Acme.Orders.Tools_NS=late_orders --apply
twaco agent disallow Acme.Orders.Agent AgentUtilities --apply
twaco agent taxonomy add Acme.Orders.Agent "Acme.Orders.Line_TT=line, lines" --apply
twaco agent skill remove Acme.Orders.Agent SharedSkillsRepository:/orders --apply
twaco agent set Acme.Orders.Agent --resolver Acme.Orders.Resolver --instructions-file agent.md --apply
```

The import refuses an MCP File resource whose file the file repository does not hold, an agent
that allows an item its namespace does not define, and a namespace that drops an item an agent on
the server still allows. `mcp-namespace remove` takes the item out of every agent in the
solution that allows it, and `twaco deploy` orders the rest: before the first import it imports
each deployed agent whose server copy allows a dropped item without that allowance, and the plan
says so. Pushing one entity at a time, push the agents first: `twaco entity push <agent> --apply`
before the namespace. An agent on the server outside the deploy that allows a dropped item
refuses the deploy before anything is sent, naming the agent and the items: deploy it too, or
stop it allowing them first. The
`ai references` gate of `twaco check` reports what would break an agent. MCP `entity_edit` takes the same changes as
`mcp_add`, `mcp_remove`, `agent_allow`, `agent_disallow`, `agent_taxonomy_add`,
`agent_taxonomy_remove`, `agent_skill_add`, `agent_skill_remove` and `agent_set`.

## Changing entities

Each command plans until `--apply` and changes only the element it names.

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

A property name must be new to the entity, to what it inherits, and to everything that inherits
it (the server refuses that clash too). A persistent property has a stored value in every Thing
that has it, and the server writes that value into each Thing's export. So adding, removing,
retyping or implementing one also rewrites those Things' `ThingProperties`. Removing or retyping
a property that a mashup binding, another entity's script or a `me.<name>` read still uses is
refused, and so is stopping implementing a shape whose members are still used that way; `--force`
does it anyway and lists the users. A persistent INFOTABLE property stores an empty table of
its DataShape's fields, which needs that DataShape in the repository and without a base DataShape.
MCP: `entity_edit`.

`thing service add` writes the exported service signature and script sidecars, then folds them
into the entity through the same synchronizer as sidecar changes. Parameters are repeated
`--param name:TYPE[:DataShape]`; `--returns` defaults to `NOTHING`. `thing service remove` removes
an own script service, its run-time permission and sidecar folder. Both refuse inherited clashes;
remove also refuses callers unless `--force` lists and accepts them. MCP exposes the same work as
`entity_edit` actions `service_add` and `service_remove`.

`thing service set <Entity> <Name> (--script <file.js> | --then <code>)` replaces the body of an own
service and leaves its definition, so its signature and callers stay. The script gets the JSDoc
header the definition implies when the contract rule is on. It refuses a service the entity does not
define, an override (use `thing service override --revert`, or edit its `script.js` and `sync`), and
a `script.js` that differs from the XML (run `sync` first, or the edit would be lost). MCP:
`entity_edit` action `service_set`.

`thing service override` adds a Script implementation, but no local definition, for a service an
ancestor defines. Its `services/<Service>/` folder therefore has only `script.js`; the script gets
the inherited signature's JSDoc header. It refuses a local definition or implementation, a missing
parent declaration, or a parent that is not available locally or in the platform cache (run
`twaco types --platform`, or add that parent's repository). `--from-parent` (MCP `from_parent`)
starts the script from the implementation the entity inherits: the nearest ancestor in the
repository that implements the service, an ancestor's own implementation before its shapes'. It
refuses a nearest implementation that is not a Script, an ancestor outside the repository that may
implement it, a shape's implementation competing with another ancestor's, and a parent whose
sidecar is out of sync (run `twaco sync`). `--revert` removes only that local
implementation and its sidecar folder, preserving run-time permission grants for the inherited
service. MCP actions are `service_override` and `service_revert`.

## Roles and PermissionGroups

`twaco new role Acme.Operator --project Acme --apply` and
`twaco new permission-group Acme.Operate --project Acme --apply` create repository XML.
`twaco role member add Acme.Operator PermissionGroup/Acme.Operate --apply` adds a typed
member; `remove` removes only that type/name pair. `group member` follows the same grammar.
MCP uses `entity_new` kinds `role` / `permission-group` and `entity_edit` actions
`member_add` / `member_remove` with `name` and `type`.

List only member types assigned at run time. For a Role with repository-defined Group members
(for example Acme.Contractors) and PermissionGroup members, preserve run-time users with:

```toml
[[server_owned]]
entities = ["Roles/Acme.Operator"]
parts = ["members:User"]
```

Use `members:User,Group` only when both types are assigned at run time.
Plain `members` owns all membership. Typed selectors work on Groups, Roles and PermissionGroups;
Organization membership continues to use plain `members`. An unprotected Role deploy names
members its import would remove. Role and PermissionGroup Members compare as sets by type/name;
PermissionGroup EntityPermissions compare by entity, permission category/name and resource.
Changing isPermitted or onInstances remains a real change. `twaco fmt` writes these sets in
comparison order without rewriting the enclosing XML.

## Directory services

`twaco new directory-service Acme.Directory --type ldap --project Acme --apply` creates
repository XML. Use `--type active-directory` for Active Directory. Both start disabled at
priority 1, with the complete 10.2 exported configuration defaults and empty PASSWORD cells.
Set the admin password in Composer before enabling the directory service; there are no
credential flags. `--host <host>` and `--port <n>` override only their row cells, and
`--priority <n>` changes the directory priority. Without `--apply`, creation only plans.
MCP `entity_new` takes kind `directory-service`, `type`, and optional `host`, `port`, `priority`
strings; it plans unless `dry_run` is false. Deploy imports the repository XML.
`entity delete DirectoryServices/Acme.Directory --apply` uses REST DELETE with the usual
dependency guards, backup and absence verification.
