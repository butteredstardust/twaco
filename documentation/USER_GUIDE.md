# User guide

How twaco sees a solution, and how to do each part of the work with it. [Quick
start](QUICK_START.md) gets a repository set up; [Commands](COMMANDS.md) lists every flag.

## Finding the right command

`twaco guide tasks` is the short task-to-command index, also shown near the top of
`twaco --help` and available through MCP `guide` with `topic: "tasks"`.
`twaco <family> --help` lists every subcommand of a family: start with `twaco new --help`
for entity creation or `twaco mashup --help` for mashup authoring.

`twaco init --agents` immediately adds or refreshes twaco guidance in AGENTS.md and
CLAUDE.md and reports each file as created, appended, refreshed or unchanged. Existing
files receive a block between `<!-- twaco:begin -->` and `<!-- twaco:end -->`; later runs
replace only that block. Human text outside the markers, including project context and
lessons learned, stays byte-for-byte intact; existing CRLF files keep CRLF. Doctor gives
an info item when an existing file needs this guidance added or refreshed.

## How twaco works

The repository holds the entity XML that ThingWorx exports, and twaco keeps the parts you
edit beside it as plain files. Every arrow that reaches the server plans until `--apply`.

```mermaid
flowchart LR
    sidecars["Sidecars in src/<br/>script.js, fields.json,<br/>content.json, datatable.json"]
    composer["A designer's<br/>Composer export"]
    xml["Entity XML in the repository<br/>Things/, Mashups/, ..."]
    gates{{"twaco check<br/>every gate, one exit code"}}
    server[("ThingWorx server")]
    xml -- "extract" --> sidecars
    sidecars -- "sync" --> xml
    sidecars -.-> gates
    composer -- "adopt" --> xml
    xml -- "deploy, entity push" --> server
    server -- "init --from-server,<br/>entity pull" --> xml
    server -. "entity status" .-> xml
```

`sync` writes back only the spans it changed, so an untouched entity stays byte for byte the
same. `deploy` runs the gates, bundles each project in dependency order, and refuses before it
imports anything when a script does not parse, or when the server's copy of an entity is not the
one your last deploy left there (changed, deleted, or never recorded) and `--force` is absent:

```mermaid
sequenceDiagram
    actor You
    participant twaco
    participant Server as ThingWorx server
    You->>twaco: twaco deploy [--apply]
    twaco->>twaco: run the gates, bundle each project in dependency order
    twaco->>Server: parse every service script
    twaco->>Server: read each entity the bundles hold
    twaco->>twaco: compare each with the baseline of the last deploy
    alt a script does not parse
        twaco-->>You: refused, naming the entity, service and line
    else the server's copy differs from the baseline, without --force
        twaco-->>You: refused as a conflict, naming each entity
    else without --apply
        twaco-->>You: the plan: what it imports, and what it calls
    else with --apply
        twaco->>Server: import each project's bundle, in order
        twaco->>Server: read each entity back and record the new baseline
        twaco->>Server: run the configured deploy and post-import services
        twaco-->>You: what changed
    end
```

## What twaco does to each part

What twaco can do to each part of a solution, without opening Composer. Repository changes plan
until `--apply`; `sync` and `deploy` take them to the server.

| Part | Create | Read | Change | Delete |
| --- | --- | --- | --- | --- |
| Service | `thing service add` | `catalog <Entity>.<Service> --body`, `trace` | edit `script.js` + `sync`; `rename service`, `rename param`, `move service`, `copy service` | `thing service remove` |
| Property | `thing property add` | `catalog <entity>`, `impact --member` | `thing property set`; `rename property`, `move property`, `copy property` | `thing property remove` |
| Subscription | `thing subscription add` | the entity's XML | remove and add | `thing subscription remove` |
| Thing, ThingTemplate, ThingShape | `new thing`, `new thing-template`, `new thing-shape` | `catalog`, `impact`, `entity get` | `thing shape add\|remove`, `retemplate`, `reproject`, `rename entity` | `entity delete` |
| DataShape | `new data-shape` | `src/<DataShape>/fields.json` | edit `fields.json` + `sync` (its DataTables and Streams follow); `rename field` | `entity delete` |
| DataShape fields | `data-shape field add` | `impact --member`, `fields.json` | `fields.json` + `sync` | `data-shape field remove` |
| DataTable, Stream, ValueStream | `new data-table`, `new stream`, `new value-stream` | `datatable.json`, `db query` | `datatable.json` + `sync`; `datatable copy` for rows | `entity delete` |
| Mashup | `mashup new` (14 templates), `mashup add-contained` | `mashup describe`, `why`, `diff`, `validate` | `mashup add`, `bind`, `on`, `param`, `event`, `recipe` | `entity delete` |
| Timer, Scheduler | `new timer`, `new scheduler` | the entity's XML | `timer set`, `scheduler set` | `entity delete` |
| Style, theme, state, menu, media | `new style`, `new theme`, `new state`, `new menu`, `new media` | the entity's XML | `style set`, `state set`, `menu item add\|remove`, `media set` | `entity delete` |
| Network (asset hierarchy) | `new network`, `network import` | `network list`, `network show` | `network add`, `network move` | `network remove` (connections, never the Things) |
| AI agent, MCP namespace | `new ai-agent`, `new mcp-namespace` | `impact`, `check` (`ai references`) | `mcp-namespace add\|remove`, `agent allow\|disallow`, `agent taxonomy`, `agent skill`, `agent set` | `entity delete` |
| Building block | `new building-block` | `block list`, `block show` (`--server`: the framework's state), `projects`, `docs` | `block version`, `rename prefix`; `deploy` runs its deploy step | `entity delete` of its entities |
| Java extension | `ext new` | `ext check`, `ext list`, `ext show` | `ext add thing-template\|thing-shape\|resource\|widget\|jar`, `ext build`, `ext deploy` | `ext remove` |
| Widget extension | `ext new --widget` | `ext check`, `ext list`, `ext show` | edit `src/`, then `ext build`, `ext deploy` | `ext remove` |
| Permissions | `permissions init` (drafts `permissions.toml` from the entities) | `permissions audit`, `permissions diff` | `permissions apply`, then `permissions push` | drop it from the policy, then `apply` and `push` |
| Localization token | `localization new`, `localization set` | `localization status` | `localization set`, `localization push` | `localization remove` |
| Test user | `users seed` | `users list` | | `users delete` |
| Application key | `appkey create` | `appkey show` | | `appkey delete` |
| File repository | `repo put`, `repo mkdir` | `repo ls`, `repo get`, `repo status` | `repo mv`, `repo push`, `repo pull` | `repo rm` |
| Server entity | `entity push`, `deploy`, `import` | `entity status`, `entity diff`, `entity get`, `search`, `export` | `entity push`, `entity carry` (permissions after a rename) | `entity delete`, then `entity restore` to undo |

## The repository

### Reviewing public contract changes

Run `twaco contract diff --against origin/main` before releasing a solution. It compares
declared services and their signatures, properties, events, DataShape fields and mashup
parameters with that revision's own `twaco.toml`. The solution may live in a repository
subdirectory. No profile or server is needed, and neither git state nor entity files change.

The summary counts breaking and compatible changes, then lists breaking changes with their
first three current callers. `--detail` lists every change and caller; `--json` returns the
complete arrays (`breaking`, `compatible`, `skipped`). `--project <name>` limits both sides.
Exit 1 means a breaking change; compatible changes alone exit 0. Unreadable entities make
the report partial. Ledger records turn matching removals and additions into breaking renames.
Callers outside this repository are invisible; review REST clients and other projects too.

### Entity XML is the source of truth

Each entity is one XML file, exactly as ThingWorx exports it, in a folder named after its
collection: `Things/`, `ThingTemplates/`, `ThingShapes/`, `DataShapes/`, `Mashups/` and so on.
twaco never re-serialises these files. It finds the byte range it needs and replaces only
that, so a sync that changes one script changes those bytes and nothing else: not attribute
order, not whitespace, not CDATA boundaries.

An entity belongs to the project its own `projectName` names. A file filed under another
project's folder is reported by `check`, because it would otherwise import into the wrong
project silently.

### Java extensions used by the solution

When a solution calls services supplied by a Java extension, add an `[[extension]]` entry in
`twaco.toml` naming its source checkout, which may sit beside the solution
(`root = "../Acme_Extension"`). twaco reads the extension metadata and
Java annotations, including inherited members whose superclass is in that checkout. `impact
<template> --member <service>`, `catalog` and mashup binding checks then see those services;
catalog marks them `[extension <name>]`. Extension source is analysis input only: it is never a
workspace entity, so twaco cannot rename, sync, format, deploy or otherwise write it. See
[Configuration](CONFIGURATION.md#extension) for the entry and its failure behaviour.

In the extension's own folder, which needs no `twaco.toml`, `twaco ext check` (MCP `ext_check`)
reads it as the ThingWorx Eclipse plugin's builder did, before Gradle builds it or the server
refuses it:

```sh
twaco ext check                       # this folder
twaco ext check ../Acme_Extension --json
```

It reports a class `metadata.xml` names that the source lacks, a ThingTemplate whose
`thingPackage` is not declared, a JarResources file that is in neither `lib/` nor `twx-lib/` and
is not the jar the build makes, a Widget missing its `ide.js` or `runtime.js`, a `packageVersion`
that `extension.properties` contradicts, two services, properties or events of one name (inherited
ones included) and a base type ThingWorx does not have. Notes say what may be fine but cannot be
proven: a class only in a jar, a DataShape the extension does not ship, a class with ThingWorx
members that nothing declares. It exits non-zero when it finds something.

`twaco ext new` and `twaco ext add` (MCP `ext_new`, `ext_add`) do what the plugin's wizards did,
as a plan until `--apply`:

```sh
twaco ext new Acme_Pumps --vendor Acme --sdk ~/sdk/ThingWorx-Extension-SDK-10-2-0.zip --apply
cd Acme_Pumps
twaco ext add thing-template Acme.Pump_TT --base-template GenericThing --apply
twaco ext add thing-shape Acme.Valve_TS --apply
twaco ext add widget gauge --apply
twaco ext add jar ../vendor/client-1.2.jar --apply
twaco ext build                       # build/distributions/Acme_Pumps.zip, and what it holds
```

`ext new` writes the Gradle build, `extension.properties`, `configfiles/metadata.xml`, a
`.gitignore` that keeps `build/` and `twx-lib/` out of git, the Java package folder and the SDK's
jars in `twx-lib/` (from `--sdk` or `TWACO_SDK`). The package version lives only in metadata.xml,
and the build reads it from there. `ext add` writes the Java class (a template extends `Thing`
under its base template and gets a ThingPackage) or the widget's `ide` and `runtime` JS and CSS,
or copies the jar into `lib/`, and adds the metadata.xml entry without reformatting the file; the
first Java class also lists the jar the build makes. Each applied run ends with `ext check`.
Applied with Gradle installed, `ext new` also adds the Gradle wrapper (`gradle wrapper`), so the
project builds with `gradlew build` where Gradle is not.

A widget project follows the ThingWorx widget template (ptc-iot-sharing/ThingworxDemoWebpackWidget):
package.json is the source of truth and the build writes the package zip under `zip/`.

```sh
twaco ext new AcmeDial --widget --vendor Acme --apply
cd AcmeDial
twaco ext build                       # npm install (the first time), npm run build: zip/AcmeDial-prod-v1.0.0.zip
```

`ext new --widget` writes `package.json` (`packageName` names the package and its widget;
`version`, `author`, `description` and `minimumThingWorxVersion` fill the generated metadata.xml),
TypeScript IDE and runtime widgets in `src/ide/` and `src/runtime/` written with the
`typescriptwebpacksupport` decorators (`@TWWidgetDefinition`, `@property`, `@event`, `@service`),
their CSS, `src/static/` (copied beside the bundles) and `Entities/` (shipped in the package), a
`tsconfig.json`, and `build.mjs`, which bundles `<name>.ide.bundle.js` and `<name>.runtime.bundle.js`
with esbuild (keeping class names, which the decorators register widgets by), writes metadata.xml
and zips it all. `npm run buildDev` builds without minifying, with inline source maps; `npm run
check` type-checks. A project made from the template itself, built by webpack, is read the same way;
an older one on webpack 4 that Node 17 or later refuses (`ERR_OSSL_EVP_UNSUPPORTED`) is built again with
`NODE_OPTIONS=--openssl-legacy-provider`. gulp and webpack are the project's own devDependencies: the
first build installs them. A gulp project that keeps its metadata.xml at the root and copies it into
the zip is one too, since its package.json has a `build` script: `ext check` reports a
`packageVersion` that disagrees with package.json's `version`, and `--bump` writes both.

`twaco ext build [<root>]` (MCP `ext_build`) builds any of these: a package.json project's `build`
script (with npm, yarn or pnpm, as its lock file says, installing its dependencies the first time),
a Java project's Gradle wrapper, Gradle or Ant (Gradle with `--no-daemon`, so no process is left
holding twaco's output), and a project with neither a build nor Java sources it packs itself:
metadata.xml at the root, `ui/`, `Entities/`, `Localization/` and `lib/*.jar` under `lib/common/`.
It then reads the zip back and lists its widgets and entities, and each file metadata.xml names
that the zip lacks; it exits non-zero when there is one.

From the solution, `twaco ext deploy` (MCP `ext_deploy`) sends an `[[extension]]` to the server:

```sh
twaco ext deploy                      # check, build, and have the server validate the package
twaco ext deploy Acme --apply         # install it, then confirm the server lists its entities
twaco ext deploy --bump patch --apply # the server has this version: raise it, build, install
```

It runs `ext check`, then the project's build as `ext build` does (`--no-build` skips it), takes
the newest package zip under `build/` or `zip/` and makes sure it holds the package and version the
project declares and every file its metadata.xml names. The server skips a version it has, so
deploying a change needs `--bump`, which on `--apply` writes the raised version where the project
keeps it (metadata.xml's `packageVersion`, and `extension.properties` when that names one, or a
widget project's package.json `version`) and puts it back if the build
fails, or if the install fails and the server's package list lacks the new version. Upgrading a package with Java code, the server queues it for its next restart
and twaco says so; a removed Java extension cannot be installed again until that restart.

In IntelliJ IDEA, `twaco ext intellij --apply` adds a **ThingWorx** live template group and a
**twaco** External Tools group to the newest IntelliJ configuration (or `--dir <config>`); restart
IntelliJ to load them. The templates write the annotations twaco reads: `twxservice` (definition,
result and method), `twxparam`, `twxprops` and `twxprop`, `twxevents`, `twxsubs`, `twxconfig` and
`twxlog`, with the base type picked from a list. The tools run `ext check` (its findings link to
their lines), `ext add` for each kind (asking for the name; `ext add jar` on the selected jar) and
`ext deploy`, whose working directory you set to the solution that names the extension. The same
files are under `editors/intellij/` for importing by hand.

### Starting from a project that is only on a server

A project built in Composer becomes a repository with one command, run in an empty folder:

```sh
twaco init --from-server Acme.App            # the plan: files, twaco.toml, notes
twaco init --from-server Acme.App --apply    # write it all and record the baseline
twaco localization pull --apply              # the project's tokens, when it has any
twaco requirements init                      # what it needs from a server, to review
twaco check                                  # a script Composer formatted fails `formatting`: twaco fmt
```

It takes the server's export of each named project and writes one file per entity, laid out as
`adopt` lays out a new entity, with `twaco.toml` as `twaco init` would propose it, `AGENTS.md`,
`CLAUDE.md` and the `.gitignore` lines; then the sidecars `twaco extract --all` makes, and the
baseline `entity status --all --record` records. An entity that does not come out in sync is
listed, not recorded, and the command exits 1. Several project names put each project in a folder
of its own, with `depends_on` from the projects' own dependencies. It refuses a folder that already
has a `twaco.toml` or entity files: to add a project to a repository, `twaco export project` it and
`twaco adopt` the export.

When a declared project gains entities on the server, `twaco init --from-server Acme.App --missing`
plans just the entities absent from the repository. It leaves `twaco.toml` unchanged and writes under
that project's declared root; add `--apply` to create the files, sidecars and baselines.

### Sidecars are what you edit

`twaco extract` writes the parts worth editing out of the XML into files under `src/`
(`[solution] src`):

| Sidecar | From | Path |
| --- | --- | --- |
| A service's code | a Thing, ThingTemplate or ThingShape | `src/<Entity>/services/<Service>/script.js` |
| A service's signature | the same | `src/<Entity>/services/<Service>/definition.xml` |
| A DataShape's fields | a DataShape | `src/<DataShape>/fields.json` |
| A mashup's layout and CSS | a Mashup | `src/<Mashup>/mashup/content.json`, `custom.css` |
| A DataTable's configuration | a DataTable Thing | `src/<DataTable>/datatable.json` |

`twaco sync` writes them back into the XML. `sync --apply` explicitly requests the same default
behavior; `--check` plans without writing and cannot be combined with `--apply`. Commit the XML and its sidecars together; the
`sidecars` gate fails when they disagree.

An inherited service that a Thing, ThingTemplate or ThingShape implements locally is an
**override**. `extract` writes its `services/<Service>/script.js`, with no `definition.xml`:
the definition belongs to its ancestor. The next extract after upgrading can therefore make this
visible one-time layout change. A script-only service folder is an override; a folder containing
only `definition.xml` is incomplete. Until then `sync` leaves an override without a folder exactly as it is, even with
`--allow-structural`: an override goes only with `thing service override --revert`.

`check` resolves an override's inherited definition for its JSDoc contract, `lint fix-headers`,
and `types`, including `types --check`; its parameters and `result` are typed as the parent
declares. A strict permissions policy also treats the override as that entity's `ServiceInvoke`
resource. If an ancestor is outside both the repository and `.twaco/platform.json`, those
contract and type checks wait for `twaco types --platform`; `[validate] inherited_overrides` can
only suppress that unresolved case. When the full ancestry is known and nobody defines the
service, `check` says to revert the override or restore the parent definition.

To change a DataShape's fields, edit `src/<DataShape>/fields.json`, then preview and sync:

```sh
twaco sync Acme.Asset_DS --check --allow-add-remove
twaco sync Acme.Asset_DS --allow-add-remove
```

The second command writes immediately. `twaco extract Acme.Asset_DS` adopts the fields
from entity XML into the sidecar; use it when XML is the version to keep.

A service or a DataShape field appearing or disappearing is a bigger change than an edit, so
`sync` refuses it unless given `--allow-add-remove`. With it, a new service folder holding a
`definition.xml` and a `script.js` adds the service, its Script implementation laid out like
the entity's others, and a deleted folder removes the service together with the entity's run-time
permissions for it. The folder's name and the `name` in its `definition.xml` must agree. A
sidecar naming a SQL service, or a service the entity only overrides, is refused: those are not
added from sidecars.

An existing but empty `services/` directory means that the entity deliberately manages zero
services: `sync --allow-add-remove` removes its last script service, and without the flag reports
the removal. An entity with no `services/` directory remains unmanaged. Git does not retain empty
directories, so use `thing service remove` for a durable last-service removal.

## The change loop

```sh
twaco sync <Entity>                         # sidecars into the XML
twaco check                                 # every offline gate
twaco deploy --only <Entity>                # the plan
twaco deploy --only <Entity> --apply        # the import
twaco call <Thing> <Service> '<json>' --apply --with-logs   # a write needs --apply
```

Then commit. `deploy --apply` and `entity push --apply` record what they sent in
`.twaco/baselines/<profile>.json`, one file per server profile; commit those too.

### The gates

Record dependencies the solution does not ship with `twaco requirements init`: it prints a draft
of `requirements.toml`; `--apply` creates the file and refuses to overwrite one. Review and commit
the external entities, extensions, projects and platform minimum. `twaco requirements check`
reports undeclared dependencies and versions below Project declarations as blocking findings;
stale entries are notes. `--detail` includes every finding and its referrers, and `--json` returns
structured counts and findings. References built at run time and script mentions are not inferred.
`twaco requirements check --server --profile staging` also verifies the platform version,
installed extension versions and entity existence using read-only requests; a failed read blocks.
`deploy` runs the same server check against the server it is about to import into, as its
`requirements` gate, so a missing extension or entity stops the deploy before anything is
imported; `--skip-checks` skips it with the other gates.
Both commands work through MCP as `requirements_init` (dry run by default) and `requirements_check`.

`twaco check` runs every gate and exits 0 when no blocking gate fails; a `[[check]]` hook
with `gate = false` reports its findings without failing the run. `--detail` lists every finding;
without it, each gate gives a summary.

### Focused script lint

Plain `twaco fmt` formats only the files changed against git HEAD plus untracked ones (the
whole solution outside git) and ends by counting what it left alone; `twaco fmt --all`
formats everything. `twaco fmt --check` and the `formatting` gate always judge everything.
`twaco fmt` also orders Events directly under a Subscription by alias, preserving their XML bytes and surrounding layout.

`twaco lint` runs the formatting, script-trap, code-order and enabled comment rules, reporting each
finding at the configured rule severity. Narrow it with `--entity <Collection/Name-glob>` or
`--service <glob>`, select a rule or a group (`format`, `traps`, `order`, `comments`) with `--rule`,
and use `--explain` to read the reason for a rule. `--print-config` shows every resolved severity
and where it came from. `--json` writes JSON Lines findings only, so it is suitable as a `[[check]]`
command. Unlike `check`, `[gates].advisory` does not apply: lint reports the configured rule
severity directly. With `house-v1`, comment budget and prose checks use the configured house style;
select all prose rules with `--rule comments.prose`, and tune their thresholds and word lists in
`[lint.rules]`. The comment-header rules also hold the leading JSDoc to `definition.xml`; `twaco
lint fix-headers` shows contract repairs, and `twaco lint fix-headers --apply` writes them to
sidecar `script.js` files, correcting `@function`, moving each existing tag whole and generating
only what is missing (see [Configuration](CONFIGURATION.md#service-headers)), then syncs the
entities it changed so the XML follows. `--entity` takes `Collection/Name` or just the entity name.

#### Adopting house-v1 in an existing solution

`twaco init` (including `--from-server`) writes `[lint] extends = ["platform-v1"]`.
This preset keeps script traps and parse failures, while leaving formatting style, code order
and comments off so adopted code keeps its own style. `format.will-not-parse` stays an error:
a script that does not parse is broken, not unstyled. A solution without `[lint]` keeps today's
gates (`checks-v1`). To take up the full house style from either preset:

1. Set `[lint] extends = ["house-v1"]` in `twaco.toml`. If a `[[check]]` hook is named
   `comment budget`, `comment prose` or `comment header`, remove it first: twaco now runs that
   gate itself, and refuses a hook with its name.
2. Run `twaco fmt --all` to format and order existing scripts. `twaco lint --rule comments` lists
   what the comment rules find, by rule.
3. `twaco lint fix-headers` shows the header repairs; `--apply` writes them and syncs their entities.
4. Fix the rest by hand, or keep a legacy entity out of a rule with `[[lint.override]]`, and set
   a rule you do not want to `warn` or `off` in `[lint.rules]`.
5. Every script the repair or a reworded comment changes differs from the server until deployed.

| Gate | Fails when |
| --- | --- |
| line endings | a file mixes CRLF and LF, which is a tool's half-rewrite; a file entirely in CRLF, or entirely in LF, passes. Files the solution's own `.gitignore` files match are skipped (patterns only: a tracked file that matches one is skipped too), and so is anything a `.ignore` file lists, for tracked files kept verbatim such as raw exports. Ignore files above the solution and global excludes do not count |
| sidecars | a sidecar and its XML disagree, a defined service sidecar lacks its `definition.xml` or `script.js`, an override has a definition mismatch or lacks `script.js`, a fields or DataTable sidecar cannot be read, or a sidecar directory has no entity; an entity without sidecars is simply unmanaged |
| formatting | a script is not as the built-in formatter writes it (`twaco fmt` fixes it) |
| script traps | a script uses something the ThingWorx Rhino engine punishes (see below) |
| code order | a service's main code is below its helper functions |
| project | the entity files disagree with themselves or each other: a file named for another entity, two files for one entity, a misfiled or project-less entity, a service declared without its implementation or the reverse, a mashup whose JSON does not parse, a folder under a project root holding entity documents in no collection folder, which deploy and bundle would leave out, a model tag that is not `Vocabulary:Term` or names a term a fixed vocabulary of the solution lacks, or a multi-row configuration table definition whose own fields mark no primary key (the import fails) or that also names a DataShape (it reads back not kept) |
| project dependencies | a Thing or ThingTemplate uses a ThingTemplate or ThingShape of another of the solution's projects (as its template, base template or an implemented shape) that its Project file's `dependsOn` does not name. The server adds that project to `dependsOn` when it imports the entity, so the Project reads back not kept; the finding gives the `<project>:<version>` entry to add |
| configuration tables | for a multi-row configuration table whose definition names a DataShape and lists no fields of its own (the export form): blocks when the DataShape marks no primary key (the import fails), when the table has rows but no DataShape fields (the import drops every row), or when a row holds a cell the DataShape does not define (the import drops it); gives an informational note when the table's own fields differ from the DataShape's in name, base type, description or key (ordinal-only differences are ignored). This is an offline copy/shape comparison, not proof of server drift: some servers retain differing copies. Check `entity status` before changing a retained copy. A definition with inline fields is the `project` gate's, and a table whose definition is inherited is not checked. Rows without fields are found whatever the DataShape; the key, cell and field comparisons need the DataShape in the repository or a configured extension source, and skip one that derives from another |
| mashup bindings | a repository-resolved mashup service, result field or parameter is not declared, or a grid, chart or field-setting property names a field the result bound to its `Data` does not have; unresolved platform and inherited DataShape details are left unchecked |
| mashup content | errors from `twaco mashup validate` block; its advisories are shown and counted as warnings (exit 0 when there are no errors). Set `[gates] strict = ["mashup content"]` to block on advisories too. Checks include a binding to a property, event or service its widget or data source does not have, a binding in the wrong direction, mixed container layouts. Widgets outside the catalogue (extensions) are not judged |
| contained mashups | a binding to a contained mashup's or navigation function's parameter that its copy of the parameters lacks (the value is dropped) or that the mashup it shows no longer declares; `twaco mashup param set <mashup> <parameter>` refreshes every copy; a stale copy nothing binds is only counted |
| localization tokens | an entity names a `[[token]]` under one of the solution's token prefixes that no Default table file holds (the label would show the raw text), a language table holds a token Default lacks, a token is in one table twice, or a table file cannot be read. Tokens outside the prefixes are the platform's or an extension's and are not checked. Notes, which never fail it: per language table, the solution's tokens it lacks (they show the Default text), and Default tokens no entity names as `[[token]]` or as a bare name |
| result shapes | a service's script builds its result with `CreateInfoTableFromDataShape` from another DataShape than its definition declares, named by a literal or a `const` holding one (a mashup bound to the declared shape finds other fields), or adds a row to the result with `AddRow({...})` setting a field the declared DataShape does not have (ThingWorx drops it). A name computed at run time, a spread or a computed key, and a DataShape deriving from another are not checked |
| requirements | `requirements.toml` exists and a collected dependency is undeclared or its version is declared lower; skipped when absent. Runs offline; list `requirements` in `[gates] advisory` to report without blocking |
| structure | subscription attributes or event rows are invalid, or an entity export disagrees with the XSD selected by `[gates] structure_xsd` or `TWACO_STRUCTURE_XSD`. The gate is offline and advisory. Deploy reports its findings |
| ai references | an MCP namespace tool or service resource calls a service its Thing, template or shape, what they inherit, or (for a platform template or shape) the platform cache does not declare, or names a provider of the wrong kind; an AI agent references an MCP namespace that is neither in the repository nor `AgentUtilities`, allows a tool, resource or prompt its namespace does not define, names a taxonomy type of the wrong kind, or a hierarchy resolver that does not implement `HierarchyResolver`; an MCP File resource or a skill names a file the `[repositories]` mirror of that file repository does not hold (the import refuses such a namespace). A provider, taxonomy type or resolver under one of the solution's projects that the repository lacks is a note, which does not fail the run: another project may share the prefix. Names outside the solution's projects may be another solution's and are not judged |
| your hooks | a `[[check]]` command fails ([Configuration](CONFIGURATION.md#check-your-own-gates)) |
| live parse | with `--live` or `[gates] live`: the server's own parser rejects a script |

The script traps cover platform syntax errors and runtime failures in otherwise valid JavaScript:

- **`for-in`:** `for (x in y)` is a syntax error in the script engine.
- **`const-in-loop`:** on 10.2.1, `const v = rows[k].item + k` in a three-iteration loop
  keeps the first value (`a0, a0, a0`); use `let`. A `const` inside a `forEach` callback is fine.
- **`const-redeclared`:** function-scoped declarations in sibling blocks collide, and the
  caller sees "No service handler defined".
- **`for-of`:** `for (x of y)` does not compile on ThingWorx 10.2.1; use an index loop or `forEach`.
- **`unbounded-loop`:** a `while` loop that can run forever pins a platform thread.
- **`nan-risk`:** a NaN in a result row makes the whole service fail to serialise.
- **`read-before-assign`:** a variable read before it is assigned.
- **`event-data`:** a bare `eventData` in a version 2 subscription script, which compiles and
  throws a ReferenceError when the event fires; the payload is `events["<alias>"].eventData`.
  It reads the subscription from the entity file, and warns unless a `[lint]` table raises it.

`twaco unused --fields` is a separate advisory report: for each service result that mashups bind
field by field, the fields no mashup binds or names. A result some mashup binds whole (a grid
showing every column) is not judged. Only mashups are read, so a field a script, another service
or a REST client reads looks unused: review before removing one.

`twaco types --check` type-checks every service against declarations generated from the
entities, the DataShapes and the server's platform metadata. It prints the TypeScript version and
checks that the compiler reports twaco's known type-error canary before trusting its findings. A
typo in a property name or a wrong parameter is caught before a deploy; a wrong one is suppressed
with `// @ts-ignore` on the line above.

### Status, the baseline and conflicts

`twaco entity status --against export.xml` compares the repository XML with a ThingWorx
export offline, without a profile, server access or reading or writing stored baselines.
It uses adopt's semantic comparison, including server-owned omissions and configured adopt
ignores, without handoff selection, history attribution or merge planning. It reports `same`,
`different`, `only-in-export` and `only-in-repository`; `--detail` lists entities and differing
paths, and `--json` returns counts and attention entries (all statuses with `--detail`).
Repository-only entries are limited to collection/project pairs present in the export:
absence from a partial export does not prove deletion. Differences return the usual drift
exit code. Sidecars behind the XML still produce the sync advisory.

The default scope is the export; an entity name or `--project Acme.Project` can narrow the
comparison. `--all` also selects the export scope. The input supports the same export forms
as adopt, including a single entity XML. `--against` refuses `--record`, `--profile` and `--ancestor`.
`--ancestor` instead supplies the common ancestor for **live** server status; it does not
turn status into an offline comparison.

`twaco entity status --all --record --json` reports live status as JSON, including the
`pruned` count and every removed address in `pruned_entries` when entries were removed.
MCP status includes those addresses without requiring detail. Live JSON also works without
`--record`; `--detail` adds hashes.

`twaco entity status --all` compares each entity three ways: the repository, the server, and
the baseline. The baseline holds two hashes per entity, the repository's and the server's,
recorded at the last deploy or push (or by `--record`, below); each side is compared with its
own.

| State | Meaning |
| --- | --- |
| in-sync | neither side changed since the baseline (the two need not be identical: the server may keep an entity slightly differently) |
| local-changed | you changed it since the baseline |
| server-changed | someone changed it on the server since the baseline |
| both-changed | both did: deploying would lose their change |
| not-on-server | the server does not have it: never deployed, or deleted there |
| no-baseline-same | no baseline yet, and the repository and the server agree |
| no-baseline-differs | no baseline yet, and they differ: twaco cannot tell whose change it is |

The comparison ignores what ThingWorx changes on its own: change history, owners, timestamps
and the like. `entity status --record` records the current state as the baseline when the
two sides already agree, for a repository adopting twaco. It reports how many baselines it
recorded; counts, detail and the exit status reflect the updated baseline.

After upgrading to a release that changes the comparison hash version (this release moves from
v11 to v12), older baselines count as missing: run `twaco entity status --all --record`.
It records baselines only where the repository and server already agree. The same applies
to baselines from another ownership policy: `twaco entity status <entity> --record` or
`twaco entity status --all --record` records matching current hashes. For example, 41
outdated baselines need an explicit `--record`; neither status nor doctor migrates them
automatically. Entities listed as
`no-baseline-differs` need investigation with `entity diff`, pull or adopt; `--record` does
not resolve their differences.
A full `--all --record` also prunes baseline entries of entities that are in neither the
repository nor on the server; `twaco doctor` names incompatible and orphan entries and the command
that fixes each.

When only the server changed an entity, `twaco entity pull Acme.Thing --apply` takes that
server version, preserving the repository file's layout and line endings, rewrites its sidecars,
and records its baseline. `entity pull --all` takes every `server-changed` entity; a
`no-baseline-differs` entity must be named explicitly. Pull refuses `local-changed` and
`both-changed` entities: use `twaco adopt` to merge those changes instead.

### State that belongs to the server

Use `[[server_owned]]` in `twaco.toml` for group membership assigned separately on each server,
an encrypted database password, runtime-filled configuration, or changing simulation values:

```toml
[[server_owned]]
entities = ["Groups/Acme.*_UG"]
parts = ["members", "run-time-permissions"]

[[server_owned]]
entities = ["Things/Acme.Database"]
parts = ["configuration-table:ConnectionInfo.password"]
```

The kinds are `members`, `run-time-permissions`, `visibility-permissions`, `property-values`
(or `property-values:speed,temperature`), and `configuration-table:Table` (or
`configuration-table:Table.column`). Rules combine, and `*` matches within an entity name.
See the [configuration reference](CONFIGURATION.md#server_owned) for their exact scopes.

Status and its `--record` option compare everything outside these parts. Push and deploy
fetch the existing entity's Exporter copy and splice its owned content into the outgoing
import, without changing repository files. Plans name what they keep, status detail names
what it omits, and doctor warns about unmatched rules. Adopt keeps the repository's owned
content. The repository's copy is still what a fresh server gets, so keep useful initial values
there and leave secrets out. An encrypted value (a password) is only left out of the comparison: an import
always clears it, so set it again after the import with a deploy hook, and `entity push` refuses
such an entity without `--force`. Changing applicable parts makes that entity's old baseline absent;
run `entity status --all --record` to record matching entities under the new rules.

Repository entity operands accept a full name (`Acme.App.Manager`), its last dotted segment
(`Manager`), or `Things/Acme.App.Manager`. The collection prefix also scopes short names
(`Things/Manager`) and is case-insensitive; ambiguous names need a collection or full name.

`deploy` and `entity push` refuse an entity whose state is server-changed or both-changed,
one that differs from the server with no baseline (the common ancestor is unknown), and one
the baseline knows but the server no longer has (deleted there).
Look at what differs first: `twaco entity diff <Entity>` lists the element paths where the
repository and the server disagree, compared as status and deploy compare them (inherited and
server-derived members, and the profile's server-owned parts, are left out). It never prints a
value, so a credential set on the server shows only as its cell's text changing. `twaco entity
get <Entity>` prints the server's raw XML. Bring the change into the repository if it matters, and
then deploy, or `--force` to overwrite it on purpose.

### Deploys

`twaco deploy` imports the solution, or the part `--only <entity>` and `--only-projects`
name. Without `--apply` it plans and stops. With it, it:

1. runs the gates, unless `--skip-checks`; with a `requirements.toml`, its `requirements` gate
   reads the server (in a plan too), and a gate that blocks is listed with what it found;
2. builds one bundle per project, projects in `depends_on` order, collections in the order
   the importer needs;
3. plans the localization tables, as `twaco localization push` does, and stops on a table the
   server would refuse (a deploy of the whole solution only);
4. sends every script to the server's parser, and stops on any failure;
5. checks every entity for a conflict with the baseline;
6. imports each bundle, reads each entity back, and fails if the server did not keep it;
7. calls the project's deploy and post-import services, if `[project.deploy]` names them;
8. records the new baseline;
9. imports each localization table that differs from the server, Default first, and reads it
   back. It never prunes: `twaco localization push --prune` deletes server tokens.

With `--only`, the project's deploy service still runs, but its `post_import` calls are
skipped: they are written for a whole project's import.

A deploy stopped by any blocking gate exits 2 and sends nothing. JSON and MCP report `deployed: false`.

With `--only-projects`, what is wrong in the other projects does not stop the deploy. A gate's
finding in a file of a project the deploy leaves out (its entity file, or its sidecar folder
under `src/`) is shown as a warning. A finding twaco cannot place in one project, such as one in
`twaco.toml`, still blocks, and so does a gate that could not run. Projects the deploy leaves out
are taken to be on the server already, so a `depends_on` cycle among them does not stop it.
`--only`, `--changed-since` and `--exclude` narrow the gates the same way, entity by entity: a
finding in an entity the deploy leaves out is a warning, while one in a deployed entity, or one
twaco cannot place in a single entity, still blocks. `--skip-checks` is no longer needed to deploy
one entity past an unrelated finding.

When the Importer refuses an entity, it answers only HTTP 406. twaco then reads the server's
ApplicationLog for that moment and adds the reason it logged, such as a Thing whose template
does not exist. If the response body or log reason names an entity in the import, twaco suggests
`--exclude Collection/Name --with-dependents`, including when logs are unavailable.

The localization tables are shared by every project, so a deploy of some projects or entities
(`--only`, `--only-projects`) or of the backend only leaves them to `twaco localization push`.

`--backend-only` leaves out `[bundle] ui_collections`, so backend work does not overwrite a
designer's mashups. `twaco bundle` builds the document without sending it.

`--changed-since <git rev>` selects entities whose XML or sidecar changed since that revision,
including untracked files; it intersects with project and backend selections. `--exclude` removes
exact `Collection/Name` selectors or the same globs used by `server_owned`. Deleted entities are
reported but never deleted from a server. Both commands note repository references left outside a
selection; nothing is added for them. `--only` and `--changed-since` are refused together.
A deploy's import is all or nothing: when selected entities still reference an excluded entity,
the plan names those referrers (transitively), and `--apply` refuses before importing anything.
`deploy --with-dependents` leaves them out too; MCP deploy follows the same rules.
These are typed structural references, including configuration-table CDATA;
prose and service scripts are ignored, and equal names in different collections stay distinct.
`bundle --out <file>` chooses its target (and `--check` reads it). An explicit `--out` never replaces an existing file unless you add `--force`; the configured dist bundle is always replaced. MCP `bundle` takes `overwrite: true` for the same. `bundle --profile <name>`
applies that profile's mashup patches (without it none apply), but a hand-imported bundle cannot
preserve server-owned parts. `bundle --handoff` records the whole repository, so it is refused
with any of these.

`twaco entity push Things/Acme.Orders` runs the per-entity deploy gates in plans and applies:
lint and script traps, sidecar consistency, validation and the configured structure XSD.
It also parses that entity's service scripts on the server before import. Blocking findings
name their file and line and import nothing; advisories are reported without blocking.
`--force` only overrides server conflicts. `--skip-checks` skips these gates and the script
parse and lists what was skipped (MCP: `skip_checks: true`). A missing referenced entity
names the required order: `twaco entity push DataShapes/Acme.Rows --apply` first, or use
`twaco deploy --apply` for an ordered deployment.
The same conflict check applies.

## Taking in a designer's or another backend developer's work

Give a collaborator the exact package they start from, then keep that package as the comparison
base. A twaco-built package records itself while it is written; a package built another way can
be recorded directly.

```sh
twaco bundle --handoff acme-orders --apply
twaco handoff record backend.xml --name acme-orders --apply
twaco handoff list
twaco adopt returned-export.xml                 # review the three-way plan
twaco adopt returned-export.xml --apply         # take safe collaborator changes
```

`adopt` lays out incoming entity bytes like the destination file (or a peer in its collection
for a new entity), retaining the repository's indentation and CDATA presentation and removing
export-only metadata. A single-line Exporter response therefore keeps a reviewable diff.
`twaco entity get --out` writes that importable Exporter XML as-is. It refuses an existing
file unless you pass `--force`:
`twaco entity get Things/Acme.T --out t.xml`, then
`twaco adopt t.xml --entity Acme.T --take theirs:Acme.T` takes the server's form of that entity.
Pass `--rest` only to inspect the REST read and its runtime data; that representation is not
importable.

`adopt` compares Composer's canonical form, so formatting and platform noise do not count. It
uses the named `--base <file|handoff|git-rev>`, otherwise the most similar recorded handoff; with
no base it uses git history to spot stale content and calls the rest unknown. The first report line
names the selected base, and says when it matched under half of the export. Two handoffs equally
similar are refused, not guessed between: name the one the export answers with `--base`. Handoffs are local derived files under `.twaco/handoffs/`; pass a package
with `--base` on another machine.

When a new mashup shares its short name with a mashup in another project, `adopt` warns with
both full names and projects, including when both mashups are incoming. For example,
`Acme.Billing.Orders_MU` in `Acme.Billing` shares `Orders_MU` with `Acme.Sales.Orders_MU`
in `Acme.Sales`. The short name removes the entity's own project name followed by a dot;
repository layout and `twaco.toml` supply the project when an existing entity has no
`projectName`. An entity with no established project prefix gets no warning. This advice
appears in the plan, with `--detail`, and in `notes` in CLI JSON and MCP adopt results. It
does not change what adopt plans or writes; full-name and case-insensitive collisions are
still refused.

A base type that changed on something both sides have (a mashup parameter, a binding, a service
parameter, a field) is listed under its own heading, with the old and new type, whatever else
changed: whoever passes the old type now sends a value the other side does not expect. `--json`
and MCP `adopt_report` return them as `type_changes`.

When an export changes a service parameter's base type, `adopt` lists the literal arguments
repository scripts pass to it (`me.GetOrder({orderId: "42"})`, or through `Things[...]`) and
whether the new type takes them, and checks the parameter's default. `--apply`, when it adopts
that entity, rewrites each one that maps (`"42"` to `42` for a `LONG`) in the sidecar and the
entity XML alike. One that does not map (`"abc"`) is left as written and named, and apply exits 1;
MCP `adopt_apply` lists them as `unmapped`. Only service and subscription code is read; a
variable or other expression is not a literal, and a script that declares its own `me` is
skipped, since which Thing it calls cannot be told.

| State | Meaning | Apply |
| --- | --- | --- |
| same | both sides already agree | does nothing |
| stale | ours changed after the handoff | keeps ours |
| theirs | only the collaborator changed it | writes theirs |
| conflict | both changed differently | reports it; use `--take` |
| added | it did not exist at the handoff or here | writes theirs |
| we removed | it was removed here | reports it |
| unknown | no base can prove its origin | reports it as a conflict |

Mashups, media, themes and configured UI collections are UI; everything else is backend. Use
`--only ui` or `--only backend` to narrow a run. Backend service and entity changes that are safe
to take are folded into XML and sidecars in the apply transaction. Mashup sidecars alone may need
`twaco sync --all` afterwards. Apply writes every selected UI entity: mashups with their sidecars,
and media, themes and other UI collections as whole entities. Resolve an individual conflict with
`--take theirs:Acme.Orders.Manager.GetOrders` or keep it with
`--take ours:Acme.Orders.Manager`; a take may name an entity or one service, and taking ours for
an entity leaves it whole. `--take theirs:ui` takes every UI conflict and unknown at once, for a
designer's export adopted without a base. `[adopt]` in `twaco.toml` still lists values that differ on every
export by design.

States compare entity XML, so sidecars edited since the last `twaco sync` are protected
separately: a backend entity with such a service is merged service by service rather than
replaced, and a mashup whose sidecars changed is kept until you sync and adopt again (or
`--take theirs:` it).

## Renaming

ThingWorx has no rename: an entity's name is its identity. A rename is therefore three steps,
and twaco does the first and the last:

1. **Repoint the repository.** `twaco rename` rewrites every reference and moves the files.
2. **Create the new names on the server.** `twaco deploy --apply`.
3. **Delete the old ones.** Nothing removes them for you, and an import never does.

```sh
twaco rename entity Acme.App.Manager Acme.App.Director      # one entity
twaco rename prefix Acme.App Acme.Platform                  # a building block: a Project and everything named below it
twaco rename prefix Acme.App Acme.Platform --apply --text   # write it, docs and sql included
```

Like `adopt`, it plans by default. The plan says how many entities move and how many references
change in the entity files, the sidecars, `twaco.toml`, the localization tables and the other text
files, and lists what it left for a person. `--apply` writes. A prefix rename changes the token names
in the localization tables (their name cells only) with the `[[token]]` references to them, always. `--text` also changes the other
text files (docs, `sql/`); without it they are counted and left alone. `--detail` lists every finding.

**What counts as a reference.** A name matches as a whole token: it is not part of a longer
name (`Acme.App-2`, `Acme.App_TS`, and for an entity not `Acme.App.Manager.Child`). In
`twaco.toml` and the other text files, an entity followed by one of its members
(`Acme.App.Manager.GetOrders`, as `[validate] inherited_overrides` writes it) is a reference and
is renamed; followed by anything else that is not an entity, it is left for a person. The same name
is found in an attribute, a text node, a script or a mashup's JSON, a URL
(`/Thingworx/MediaEntities/Acme.App.Icon_MD`), a localization token (`[[Acme.App.Save]]`), and in
the ids a mashup derives from an entity (`DynamicThingShapes_Acme.App.Management_TS`). A **short
name** such as `T` is only rewritten where it is the entire value or a whole quoted
string; the same name inside longer text (`T/T1/A1`) is reported as a
**review** finding and left alone. Nothing is rewritten that the rule does not name.

**What it writes.** Entity files and sidecar folders move to the new name; a file repository's
`filerepository/<name>/` folder moves with its Thing; every profile's baseline in
`.twaco/baselines/` forgets the old entities (the new ones start with no baseline, as new
entities do). It refuses before touching anything if the new name already exists, nests with the
old (`A` to `A.B`), is not a plain name, or if `twaco check` already fails (`--skip-checks` overrides that). The files are written
through temporary files and, if any step fails, restored; a file someone saved after the plan
was made is refused rather than overwritten. Before the first write it applies the rename to a
throwaway copy of the workspace and refuses, writing nothing, if that would leave an entity's
sidecars out of step with its XML (a workspace over 1 GiB is not copied, and the output says the
rename was not verified first). Afterwards it checks that the sidecars still match
the XML and the gates still pass, and exits 2 if they do not.

**The ledger.** `.twaco/renames.json` records every rename: date, old, new, and each entity. It
is the only record of which old entities still exist on a server, so commit it.

**What a rename cannot carry** is server state, and the output says so each time: a Thing's
persisted property values, a Stream's or ValueStream's data, DataTable rows (a renamed DataTable
starts empty), group memberships, files already in a repository, and any row in an external
database that names an entity. Plan these before you delete the old entities.

**Renaming a field.** A configuration table's columns are the fields of its DataShape, so one
command covers both:

```sh
twaco rename field Acme.App.Settings_CT Period PeriodKey --apply
```

It renames the field in the DataShape and its `fields.json` sidecar, and in every configuration
table of that shape on every Thing, ThingTemplate and ThingShape: the inline copy of the shape
and each row's element (`<Period>` becomes `<PeriodKey>`, start and end tag together). Tables of
another shape that happen to have a field of the same name are not touched. The same field is
renamed in the InfoTable values of every property typed by the shape (a Thing's value is typed by
its template's property, so the inheritance chain is followed), and in a DataTable's accumulated
shape and indexes, with `datatable.json` regenerated. Scripts and mashup bindings that read the
field by name are not changed: every remaining whole-word mention is listed as a review finding.
The rows on a server keep their values only if you deploy with `--overwrite-tables`; a DataTable's
rows live on the server and the renamed column starts empty; and a field stored through
DBConnection needs its database column renamed first.

**Renaming a service.** `twaco rename service Acme.App.Management_TS GetPeriods GetTimePeriods`
renames the definition, the implementation and the `services/<name>/` sidecar folder, and
follows the callers: `me.X(`, `this.X(`, `Things["T"].X(` and a variable assigned from
`Things["T"]` in a script; the `Services`, bindings and events of every mashup that calls the
entity; and the `post_import`, `deploy_service` and `inherited_overrides` entries of
`twaco.toml`. The service must be declared on the entity you name: if it is inherited, twaco
says where it lives. Entities that inherit it and override it are renamed too, or the override
would stop overriding. Any other mention (a log message, a call on a receiver twaco cannot
resolve, a bare name in `inherited_overrides`) is listed as a **review** finding, never changed.
Scripts and tools outside the entities (a documentation generator, a test) are not rewritten.

**Renaming a service's input.** `twaco rename param Acme.App.Management_TS GetData cardUid cardId`
renames the input in the definition, as the variable it is inside the service's own script (not
after a dot, not an object key, not inside a string or comment), as a key of an object-literal
argument at the call sites twaco can resolve, and in the mashups that call the service. It refuses
a new name the script already uses (`n = Number(n)` would capture it), a JavaScript keyword, or a
name every ThingWorx script has (`me`, `result`, `logger`, `Things`...). A shorthand property
(`{ cardUid }`) or a redeclared name leaves that whole script as a review finding. Inputs of an
SQL service are named inside the query as `[[name]]` or `<<name>>`; those are listed for you to
change.

**Renaming a property.** `twaco rename property Acme.App.Machine_TS Level Height` renames a
property of a Thing, template or shape where it is declared, and follows it through the entities that
inherit it: the definition, the value element under `ThingProperties` (a Thing's value is typed by
its template's property), alert configurations, property bindings (including a binding elsewhere
that reads it as its source), a subscription's data-change event, a run-time permission keyed by the
name, and the reads and writes in scripts (`me.Level`, `this.Level`, `me["Level"]`,
`Things["T"].Level`, and a variable assigned from `Things["T"]`). `me.Level(` is a service call and is
left alone. A property declared on an ancestor is refused and the declaring entity named. Another
receiver, a quoted string and the mashups that bind the property are listed as review findings. A
server keeps the old property's persisted value and a ValueStream's logged data under the old name.

**Renaming a configuration table.** `twaco rename table Acme.App.Manager_TT Limits_CT Bounds_CT`
renames the table's definition on the entity that declares it and every instance on the Things
and templates that inherit it, and the `tableName: "Limits_CT"` calls in the scripts of that
entity's whole family (itself, what inherits it, and the shapes it implements). Any other mention
of the name, such as `const TABLE = "Limits_CT"`, is a review finding. The table's DataShape is a
separate entity: rename it with `rename entity` if it is named for the table. On a server the new
table's rows come from the entity XML, so deploy with `--overwrite-tables` to load them.

Files and folders whose *name* contains the old name (`docs/Acme.App.notes.md`) are reported,
not renamed. Renaming back (`rename prefix Acme.Platform Acme.App --apply --text`) restores the
repository byte for byte, apart from the ledger, provided the new name did not already
occur in it.

## Renaming with DBConnection tables

A solution that stores data through DBConnection names its tables in the manager's `GetDBInfo`
service. DBConnection makes a table from the lowercased short name of a DataShape and a column
from the lowercased field name, and `DeployComponent` creates tables but never renames one. So a
rename that touches such a DataShape cannot be left to the import: the database must change first.
`rename entity`, `rename prefix` and `rename field` therefore **refuse** while a DBConnection table
is involved until you choose:

```sh
twaco rename field Acme.App.Dashboards UserName OwnerName --sql --apply
twaco db run sql/2026-10-02-rename-field-Dashboards-UserName-to-OwnerName.sql --apply   # before deploying
twaco deploy --apply
```

`--sql` (or `--sql-dir <folder>`) writes the migration into `sql/` and `--no-sql` says the tables
are not in use. A folder outside the solution, such as `--sql-dir ../migrations`, receives the
script after the repository rename commits. If writing that file fails, the result gives the
destination and SQL. The script is one guarded, re-runnable transaction: the column (or table) rename,
the index, key and sequence names DBConnection derived from it, and, for an entity or prefix
rename, a plain substring replace of the old name in every text column of the DBConnection tables,
because rows name entities (a card stores the mashup it renders). A field rename also edits the
field's literals in `GetDBInfo` (its own `fields`, `indexedFields` and foreign keys, and the foreign
keys of other tables that point at it). Run the script before the import, with `twaco db run` or
psql, and back the tables up first; the header says how. SQL files outside the sources, such as a
migration an earlier rename wrote, are listed but never changed by `--text`.

## Deleting old entities

After a rename and a deploy, the old entities are still on the server, and nothing but you removes
them.

```sh
twaco entity delete --renamed                 # a plan: what would go, in what order, why it may not
twaco entity delete --renamed --apply
twaco entity delete Things/Acme.Old.Thing DataShapes/Acme.Old.Shape --apply
```

`--renamed` takes the old names from `.twaco/renames.json`; marks them deleted when done. For
each entity twaco asks the server what depends on it (`GetIncomingDependencies`) and refuses
while something outside the set still does, deletes dependents before what they depend on, and
confirms each entity is gone afterwards. An entity that the repository still defines is refused,
since the next deploy would create it again. Pass `--allow-repository-defined` to accept that
specific condition, or `--allow-outside-dependents` to accept structural dependents outside the
set. A disabled Thing cannot answer the dependency question, so its dependents are unknown: the
plan refuses it until you enable it or pass `--allow-outside-dependents`, and then warns. Deleting a FileRepository Thing deletes all its files and is refused until
`--allow-file-repository-data-loss` acknowledges that loss; when acknowledged, the plan still
warns about it. `--force` is deprecated: it means the first two acknowledgements and never the
FileRepository data-loss acknowledgement. The dependency answer sees structural dependents only,
never a name inside a script or a mashup, which the rename's own review findings cover.

A template, shape or Thing whose THINGNAME property default names a Thing of the set that depends
on it is a cycle: the server refuses to delete either side first. The plan warns about it, and the
apply, after the backup, imports that entity again with those defaults emptied, then deletes the
Thing before it.

## Moving and copying services and properties

Refactoring often means a service or property belongs somewhere else: lifted out of a Thing into
its template, or out of a template into a shape several things implement.

```sh
twaco copy service Acme.Reports_TS Acme.Common_TS Format --apply            # the source keeps it
twaco move service Acme.Manager_TT Acme.Common_TS Format --as FormatValue   # new name on the way
twaco move service Acme.Common_TS Acme.Singleton Format --leave-delegate    # callers keep working
twaco move property Acme.Manager_TT Acme.Common_TS Level
```

It plans by default. The definition (and a service's implementation and sidecar folder) is lifted
out of one entity's XML and put into the other's byte for byte, re-indented to where it lands;
a script inside its CDATA section is never re-indented, and twaco refuses to write if the script
would not arrive unchanged. It refuses a name the target already has, or that anything the target
inherits or anything inheriting it has, and a service that is declared on an ancestor of the source.

**What moving breaks.** Moving up into a template or shape the source inherits changes nothing for
callers: `me.Format` and `Things["X"].Format` still resolve. Moving anywhere else removes the member
from the source's instances, so the plan lists the references that stop resolving (scripts, mashup
bindings, `twaco.toml`: the same findings a rename of the member makes). `--leave-delegate` keeps
the service on the source with a body that calls the moved one on a Thing target, built from the
service's signature. Property values stored on Things are not moved. The next `deploy` makes the
server follow.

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

## Creating mashups

Start new mashups with the [page-spec wireframe tool](PAGE_SPECS.md): YAML layout,
service bindings and token presets compiled by `mashup build`. Derive a spec with
`mashup spec` before restructuring an existing mashup.

```sh
twaco mashup new Acme.App.Orders_MU --project Acme.App                     # plan
twaco mashup new Acme.App.Orders_MU --project Acme.App --apply
twaco mashup new Acme.App.Main_MM --master --visibility Organization/Acme.App.Org --apply
twaco mashup new Acme.App.Navigation_MU --template sidebar --primary-menu data:Acme.App.Nav.Manager.GetPrimaryMenu --apply
```

`new mashup` is an alias for `mashup new`, with identical flags and plan/apply behavior.
Use `twaco mashup new Acme.Gadget --gadget --layout 2x2 --apply` for a fixed dashboard gadget.
The default is 1x1; supported sizes (columns x rows) are 1x1, 2x1, 4x1, 1x2, 2x2, 4x2,
1x4, 2x4 and 4x4: 240px cells with a 10px gap between them (a 2x2 gadget is 490x490, as
Composer makes it). Gadgets accept theme, visibility and parameters;
template, master, copy, menus, tabs and replacements are refused. Gadgets belong under
`Mashups` with a `<Mashups>` wrapper. Check/status diagnose legacy `MashupGadgets`
folders or wrappers; move them explicitly. Dependency extraction remains available.
Authoring requires exact mashup names; missing short names receive suggestions only.

`mashup new` writes a ThingWorx 10.2 responsive mashup the way Composer makes one: the entity file
under the project's `Mashups` folder, and its `content.json` and `custom.css` sidecars, written by the
same sync as every other mashup, so a new mashup is already in sync. `--template` selects a named
layout (and `--layout` remains a compatibility alias); `twaco mashup templates` lists the names,
aliases and slots. Slots are responsive container names usable with `mashup add --in <slot>`.
With `--primary-menu` or `--menu-entity`, the template's menu bar shows icons from the menu
items' `imageURL` (e.g. `cds:icon_*`) and fits its labels when expanded.

| Template | Slots | For |
| --- | --- | --- |
| blank | center | A free-form page |
| sidebar | sidebar, center | Navigation beside content |
| header-footer | header, center, footer | Framed application page |
| header-sidebar | header, body, sidebar, center | Navigation page with a header |
| sidebar-header | sidebar, main, header, center | Application shell: the menu the full height, a header above the page (the shape of the stock ThingWorx master templates) |
| form-dialog | title, fields, actions | Form editing dialog |
| form-2col | title, fields, form-columns, left, right, actions | Full-width fields above two equal form columns |
| confirm-dialog | close, message, actions | Confirmation dialog |
| list-page | title, toolbar, body | List and toolbar page |
| card | header, title, actions, body | Card content |
| master-detail | list, detail | Master and detail panes |
| kpi-tile | title, value | A compact KPI display |
| filter-panel | filter-column, filters, filter-footer, content | Filters beside results |
| tab-content | toolbar, body | Tab child without a title row or gutter |
| tabs | title, tabs | A tab set whose tabs each show a mashup (`--tab Label=Mashup`) |
| dashboard | title, tiles, tile-1..tile-4, panels, side, main | Four KPI tiles above a side panel and a main panel (1:3) |

`filter-panel` draws the kits' look: `filter-column` is a continuous 276px column on `#F7F7F7`.
Inside it, `filters` is a centered 240px controls column with left-aligned labels. It grows
above `filter-footer`, a bottom action slot with a top 1px divider and a 24px gutter.
Add Apply and Reset there; these labels default to primary and tertiary buttons respectively,
with 110px widths and no margins. Explicit `--prop` values win. Older `--in filters --bottom`
footers remain supported. The filter column has the kit's native collapse tab;
`recipe collapsible --add-toggle` reuses it. Date pickers in `filters` or columns capped at
300px default to `DateOnly=true` and `FormatToken=DD-MM-YY`; explicit properties win.

```sh
twaco mashup add Acme.App.Metrics_MU button --in filter-footer --label Apply --apply
twaco mashup add Acme.App.Metrics_MU button --in filter-footer --label Reset --apply
```

Content is white with a 24px margin. `list-page` gives its toolbar the same grey band. Its shared content container (including title, toolbar and body) has a 24px margin on every side, like the kit's content (the kit stores `24 24 24 0` beside a sibling that supplies the left 24px). The colours are ordinary widget styles
in the root's StyleProperties, so `mashup set <mashup> <slot> --style background=...` changes them.
`dashboard` keeps the kits' 24px page margin around everything; `blank` has none, since it also serves
contained mashups and collection cells.

`--template tabs` takes `--tab "Label=Mashup"` once per tab (up to 16; a label may be a `[[token]]`, and a
bare `Label` leaves that tab empty). The host supplies a 24px page gutter. Use
`--template tab-content` for its children: a 48px toolbar and growing body, without a
second gutter or title row. Existing full-page children keep their own layout and receive
a warning; rebuild those as tab-content or remove their title/gutter explicitly. Each tab gets the container Composer gives it, holding the mashup in a
contained mashup with its parameters cached, so `mashup bind` can reach them; without `--tab` the tab set
has Composer's two empty tabs. A tabs page cannot be a master.

`sidebar`, `header-sidebar` and `sidebar-header` require `--primary-menu`; their optional `--secondary-menu` values
are INFOTABLE-returning services. Their menu-bar data bindings and page-loaded service events are
exactly those `mashup bind` and `mashup on` would create. The menu bar shows a tree of `MenuEntry`
rows: one root row (`linkType` `Menu`, a `menuId` such as `topMenu`) and items whose `parentMenuId` is
that id, with `linkType` and `linkTarget` `Mashup` and the mashup in `linkDestination`. Rows without
the root show nothing, and twaco cannot check that from the service definition. `--master` creates a master mashup (a page container fills the center)
for the pages it shows. The theme is ThingWorx's default unless `--theme` names a
StyleTheme in the solution; twaco never creates one. Nothing is granted visibility unless
`--visibility` names an `Organization/<name>` or an `OrganizationalUnit/<organization>:<unit>`.
`--project` may be left out when the solution has one project. A name that is already a mashup, or
files already in the way, are refused.

### Starting from an existing mashup

Keep design kits in the solution: copy a reference page, retarget its calls, then set the dynamic
manager when it has one.

```sh
twaco mashup new Acme.App.Orders_MU --from Mashups/Acme.App.Reference_MU --apply
twaco mashup source retarget Acme.App.Orders_MU --from Acme.App.Reference.Manager --to Acme.App.Orders.Manager --apply
twaco mashup param set Acme.App.Orders_MU Manager --default Acme.App.Orders.Manager --apply
```

The copy preserves layout, styles, CSS, parameters, data sources and wiring; only the mashup's
identity changes. Retarget refuses incompatible collections, missing service contracts, consumed
result fields that are missing or change type, and an existing target section rather than merging
it. Its plan notes when a number or date chart axis receives a STRING field: Runtime can draw it
only when its values read as numbers or dates.

The text plan for a copy is a short summary: the new mashup and its source, counts for widgets,
data calls, bindings, events and parameters, and the files it would write. `--json` keeps the
complete copy plan.

### Contained mashups and parameters

A contained mashup receives only the parameters its container declares. Add one from a mashup in
the repository with `twaco mashup add-contained Acme.App.Board_MU Acme.App.Card_MU --set id=7
--apply`. It uses the same `--in`, `--right-of`, `--left-of`, `--above` and `--below` placement
rules as `mashup add`; without one it goes in `center`. Its visible child parameters become
container properties, so bind them as `ui:mashupcontainer-7.id`. IN parameters are binding
targets, OUT parameters are sources, and BOTH parameters support both directions. `Name` is the
MASHUPNAME target that selects the displayed child. A child cache that lacks a parameter is
refreshed as part of a binding plan and the plan names the refreshed container.

Composer stores one
parameter in four places: the mashup entity's `ParameterDefinitions`, the content root's
`_currentParameterDefs`, the base type on every binding property map that names it, and the
`MashupParameters` cache on every `mashupcontainer` showing that mashup. A missing cache entry
silently drops a binding.

Use `mashup param add`, `mashup param set`, and `mashup param remove` to keep those stores in
step. They plan by default, refresh every parent container in one transaction on `--apply`, and
refuse removals that still have bindings unless `--force` removes those bindings too. New mashups
may declare scalar parameters with repeatable `--param name:TYPE[:IN|OUT|BOTH]`; INFOTABLE
parameters need a DataShape and are added with `mashup param add --data-shape`.

### Adding widgets

Widget searches match all query words in any order and treat alias hyphens as spaces:
`twaco widgets --search "date picker"` and `--search "picker date"` both find `ptcsdatepicker`.

`twaco widgets --platform` (or `--webapp <webapp folder>`) reads the installation's widget files
into `.twaco/widgets.json`: legacy widgets (`tree`, `collection`, `gauge`, ...) and installed
extensions then have contracts, so `twaco widgets tree` lists their properties, events and
services and `mashup validate`, `check` and page specs judge them. The reader handles JavaScript
definitions, compiled TypeScript IDE decorators such as `__decorate` and the widget template's
esbuild bundles, and TypeScript IDE sources in the webapp. It reads literal base types,
binding directions and defaults, plus decorated
events and services. Dynamically computed contracts are listed as unknown with the reason.
The embedded catalogue wins for the widgets it has and stays the default without a cache.

MCP exposes the same refresh through `widgets` with `platform: true` and optional `profile`,
or `webapp: "path/to/Thingworx"`. Refresh takes no `widget` or `search`, writes the local cache
under the workspace lock, and uses the CLI's read-only server operations.

### Migrating legacy widgets

Run `twaco mashup migrate Acme.Orders_MU --json` to plan replacements. Repeat with `--apply` to
write the entity and managed content sidecar in one transaction. Widget IDs and authored layout
are retained. Bindings, events and services follow renamed endpoints. Review warnings for
properties or connections dropped because the target has no compatible mapping.

Composer 10.2 supplies the declarative rules for the plan entries marked `source: "composer"`.
These include collections, numeric inputs, buttons, date pickers, lists, grids, upload controls,
sliders, and pie charts. A container converts only inside a dynamic panel. Migrations that
require Composer to generate or rewire widgets may be kept, and theme style callbacks are omitted.

Plans mark twaco's own alternatives `source: "twaco"`. They replace a numeric gauge with a KPI
dial, an LED display with a numeric Value Display, or a configured Menu entity driving the page
mashup with a Menu Bar. Legacy styling and display settings may be dropped. Radio button lists
and trees are kept because their data and selection contracts need a redesign. Kept widgets
are listed by name.

MCP uses `mashup_migrate` with `mashup` and `dry_run` defaulting to true.
After migration, run `mashup validate` and `mashup spec` to inspect the result. Migration refuses
new content validation errors; existing findings still need review.

`twaco widgets --search html` finds `ptcsrte`: set `ReadOnly=true` and
`HideToolbar=true` for display-only HTML. `--search collapsible` points at the existing
`mashup recipe collapsible`; these are discovery hints, with no authoring aliases or presets.
After `mashup add`, the result suggests `twaco mashup describe <mashup>` to inspect the
layout (after `--apply` for a plan). JSON and MCP return this in `next_steps`.

For a tab container, the catalogue's property names and style value are:

```sh
twaco mashup add Acme.App.Orders_MU ptcstabset --in center \
  --prop NumberOfTabs=3 --prop Tab1Name=Overview --prop Tab2Name=Details \
  --prop Tab3Name=History --prop TabStyle=contained-tabs --apply
```

To place controls into an existing row, use `--in <row>` for the first, then chain
`--right-of <new id>` using each returned widget id. For example, add a button with
`--in <row>` and place the next button with `--right-of <id returned by that add>`.


```sh
twaco mashup add Acme.App.Orders_MU grid --apply
twaco mashup add Acme.App.Orders_MU grid --right-of ptcschartbar-3 --apply
twaco mashup add Acme.App.Orders_MU button --below ptcsgrid-7 --label Save --apply
```

`mashup add` plans a catalogue widget insertion until `--apply`. Without a placement it adds to
`center`; `--in` names a responsive container, and the four beside flags name the widget to place
next to. A matching row or column accepts the sibling directly. When its direction differs, twaco
makes a row or column and gives both widgets their own containers; it also wraps existing leaf
siblings where that is needed to preserve responsive layout. Control rows are fixed to their measured
content height; side-by-side controls are placed directly in one row, from the left, as the design
kits do. One data widget that can fill (such as a grid, chart or collection) fills the remaining row
and column space; its fixed Width and Height are removed. A column with no such widget lets its last
control row grow: Runtime centres every container's box, so a column of only fixed rows would
spread them out. `--below` (or `--above`) a control in its own row adds a row to the enclosing
column. A later `mashup set` or `mashup remove` only grows a fixed row that no longer fits its
content; it never reshapes a layout made in Composer. `mashup add <mashup> container` makes a
panel (a card): a column named `panel-N` whose content stacks, two widgets placed side by side in it
share one row, and the row holding a panel of fixed rows is sized to fit it. `--label` selects the first available LabelText, Label, Text or Title
property; `--prop Name=value` changes a catalogue property with its expected type. Structured
properties take JSON, including a grid's column format:

`mashup add <mashup> button --in <column> --bottom` puts a widget in a footer row at the foot of a
column, as the kits place a filter panel's Apply; `--right-of` that button adds Clear beside it. The
footer stays the column's last row, so widgets added later go above it. In a column of controls it is
the row that grows, its controls at its bottom; beside a grid or a chart it is fixed to its controls.
A compact date, as the kits show in a two-field range, is `--prop FormatToken=DD-MM-YY` on the
date picker; the default format is Composer's.

Every add beside an anchor lands immediately next to it, so five `--right-of A` adds come out
reversed. To add a series in order, chain from the widget just added: the add prints
`next: --right-of <id> keeps order` (in `notes` with `--json`, and in MCP), and `--end` appends
at the far end of the row instead.

Generated panels placed `--right-of` each other share the row's width equally, unless a panel
has an explicit width. A filling chart, grid, tree, collection or contained mashup inside a panel
keeps its enclosing generated rows growing, even when added after the split row was created.
Rows of controls and cards use their content height beside a filling row; the filling row takes
the remaining height and keeps its measured floor. On a short page the enclosing page scrolls,
rather than shrinking every generated row into a separate scroller. Explicit container geometry
set with `mashup set` is retained. Removing a stacked panel unwraps a generated column left with
one generated child, provided the wrapper has no authored properties, styling or references.

For a two-column form, use `--right-of` for the second field, then
`--below <widget> --in-column` to stack within either field's column. Repeat it beneath each
new field to keep that column flat. Without `--in-column`, `--below` places the new row beneath
the whole generated control row. Targeting a panel directly inside a generated split row also
places the new row beneath that whole row; the plan says `below row <id>`. The explicit option uses
the same natural row heights and short-page scrolling rules as other placements. A textarea in
a stack of controls keeps its floor (normally 100px), taking no spare page height; the form's
enclosing rows keep that compact height too, so a following Save button sits beneath the fields.
For example, starting with a blank mashup (the comments name the ids returned by each add):

```sh
twaco mashup new Acme.Form_MU --apply
twaco mashup add Acme.Form_MU label --label Form --apply                          # ptcslabel-3
twaco mashup add Acme.Form_MU textfield --below ptcslabel-3 --label "Field 01" --apply # ptcstextfield-4
twaco mashup add Acme.Form_MU textfield --right-of ptcstextfield-4 --label "Field 02" --apply # ptcstextfield-7
twaco mashup add Acme.Form_MU textarea --below ptcstextfield-4 --in-column --label Description --apply # ptcstextarea-8
twaco mashup add Acme.Form_MU datepicker --below ptcstextfield-7 --in-column --label Date --apply # ptcsdatepicker-13
twaco mashup add Acme.Form_MU datepicker --below ptcsdatepicker-13 --in-column --label Date --apply # ptcsdatepicker-16
twaco mashup add Acme.Form_MU checkbox --below ptcsdatepicker-16 --in-column --label Checkbox --apply
```

The left column contains Field 01 and Description; the right contains Field 02, Date, Date and
Checkbox. Use the ids your command returns in an existing mashup. MCP `mashup_add` takes
`below: "<widget>"` with `in_column: true`; `in_column` requires `below`.

A card of label/value rows, as the design kits draw one ("● Objective ........ 12"), takes three
more steps. `--right-of <widget> --end` puts a widget at the far end of the anchor's row: the row
splits into a start group (what was there) and an end group (the new widget), spread apart and
centred. A split text row in a card keeps a 25px minimum and can grow for larger text or margins;
with 19px body text and a separator, its pitch is 26px. The extra space belongs to the row,
not the labels' margins. In a column that also holds a grid or a chart, such a row
(a toolbar with View Details at the start and Form at the end) is fixed to its controls' height
instead, so the grid takes the spare height, as the kits' toolbars do. `mashup add <mashup> separator --below <widget>` adds
the kits' 1px rule (`#C2C7CE`) between rows. The row holding such cards becomes a `range` row whose
minimum is the cards' measured height (a `label` row is 19px on 10.2, a `sub-header` 27px, a
`header` 33px, before margins). Generated title rows use the same natural label height plus
its top and bottom margins: a default label with 5px margins takes 29px, a sub-header 37px,
a header 43px. Inline label font size and line height count too. The cards' own vertical margins,
padding and borders also count in the enclosing row's minimum, so their inner rows fit without squeezing.
Explicit widget and row sizes are preserved. `--prop` values count in that measure, so set a
dot's size and margins there:

```sh
twaco mashup add Acme.App.Kpi_MU shape --below ptcslabel-4 --prop Width=12 --prop Height=12 --prop "Margin=0 5" --apply
twaco mashup add Acme.App.Kpi_MU label --right-of shape-5 --label Objective --prop "Margin=0 5" --apply
twaco mashup add Acme.App.Kpi_MU label --right-of ptcslabel-6 --end --label 12 --prop "Margin=0 18 0 5" --apply
twaco mashup add Acme.App.Kpi_MU separator --below shape-5 --apply
```

Pages twaco lays out keep working on short screens (a laptop at 1440x717, or a page shown in a
master). Runtime lets every row of a responsive container shrink to nothing and gives each one a
scrollbar of its own, so a squeezed page would grow a scrollbar in every row. The rows a placement
makes never shrink below their content (`flex-shrink` 0); instead the page, the outermost
container, scrolls once. A row holding a widget that fills (a chart, a grid, a contained mashup)
takes the spare height and keeps a floor: a `range` row whose minimum is Composer's drop height
for that widget, at most 300px (a chart with its legend draws cleanly at that size). A widget
whose catalogue has no height, such as a textarea, keeps a modest 100px floor. In a column with
at least two control rows or widgets, all known controls (labels, fields, buttons and textareas),
a textarea and its generated wrappers keep their floors with `flex-grow` 0. A compact generated
column also stops at its measured content height, keeping fields together at the top even beside
a taller column. Side-by-side fields on a blank page keep a vertical page wrapper, and default
`--below <textarea>` places Save below the whole split form; use `--in-column` to keep a new
control inside the textarea's column. The last ordinary
control row can absorb spare height with its controls at the top. Generated rows mixing labelled
inputs with controls align their boxes at the bottom (`align-items=flex-end`). Their direct
widgets get `Margin=0` when the margin is still the catalogue default; custom margins are
preserved. Use the container gap for spacing. A label-less action placed beside a textarea
(or its column) gets its own bottom-aligned column; the shared row uses `align-items=stretch`
so both columns have the same height. Label edits and
removals recompute this alignment. `mashup validate` warns about mixed rows using top alignment,
including authored rows. An explicit `--bottom` footer
keeps its buttons at the bottom. A lone textarea still fills its panel. Charts, grids, other data
fillers and unknown widgets keep the filling rules, even beside a title or buttons. Wrapping a filler
with `--below` or `--right-of` gives the new inner containers their floors too; a nested column
keeps the sum and a nested row the tallest child's height. A horizontal divider is a 1px rule
plus its margins, not a filler. A contained mashup's floor is measured from the child's own rows
instead. Beside such a row, the rows a placement makes take no spare height (`flex-grow` 0), so a row of cards keeps its natural height
and the chart or grid gets the rest. A chart is laid out by its row, so it draws to whatever its
row gets. Rows that were already there, fixed rows, template slots and a `flex-grow` or
`flex-shrink` you set yourself are left alone; to give more spare height to one of two growing
rows, set its `flex-grow` to 2 or 3.

Three things to know when you build a layout by hand. A container from `mashup add <mashup>
flexcontainer` grows like any responsive container (`flex-grow` 1), so a row of buttons beside a
grid takes an equal share of the height; give it `--prop flex-grow=0` to keep its controls' height.
A column whose children all have a fixed height spreads them out, because Runtime gives each a
share of the spare height rather than honouring `justify-content`; add a growing child below them
(or set the column's own height) to keep them together at the top. And `--right-of <widget>` or
`--left-of <widget>` on a lone widget turns its column container into a row, as the summary's
`flipped` says, so later `--in <that container>` adds land in that row too; place the next widget
`--below` the row, or give `--in` a container that is still a column. A template slot keeps the
size the template gives it: `list-page`'s toolbar is a fixed 50px row (`flex-size` `fixed`, equal
`flex-min-height` and `flex-max-height`), which clips a two-line description. Make it taller with
`mashup set <mashup> <toolbar container> --prop flex-min-height=72px --prop flex-max-height=72px`.

When adding a fixed-size control, twaco caps its `Width` at the available pixel width of a fixed
or range-limited container, including through generated wrappers. Container padding, borders,
intermediate margins and the control's horizontal margins reduce that width. Smaller widths
stay as requested; `--prop Width=...` and `--prop Margin=...` are checked together before the
add is written. Percentage bounds and containers without an upper width bound need a Runtime
viewport to measure, so twaco does not guess their width.

The catalogue also has the older Composer `shape`: a rectangle, rounded rectangle, circle or
ellipse (`ShapeType`) for status dots, badges and backgrounds. Its `Data` takes any scalar and its
`ShapeFormatter` colours it by state; `EnableDynamicFill` with `DynamicRangeMinimum` and
`DynamicRangeMaximum` fills it like a level gauge. It raises `Clicked` and `DoubleClicked`.

```sh
twaco mashup add Acme.App.Orders_MU grid --prop 'ColumnFormat={"formatInfo":[]}' --apply
```

Separate sections or cards with fixed empty containers, as the design kits do:

```sh
twaco mashup gap Acme.App.Orders_MU flexcontainer-2 24 --apply
```

`mashup gap <mashup> <container> <px>` plans by default and accepts `--json`.
It replaces only direct twaco spacers: fixed-height rows in a column, fixed-width columns
in a row, between children only. Sizes are 0 to 200px; zero removes the spacers.
The target needs at least two content children. A footer stays last, with no spacer after it.
Container properties stay unchanged. Run `gap` again after adding children; placement does
not insert gaps automatically. Choose a content widget as the placement anchor: placing
beside or below a spacer is refused.

Use `mashup set` to change existing widgets exactly by id or unambiguous display name. It accepts
several properties in one edit and plans unless `--apply`:

```sh
twaco mashup set Acme.App.Orders_MU flexcontainer-2 --prop flex-grow=2 --prop flex-direction=column --prop 'StyleProperties={"gap":"4px"}' --apply
twaco mashup set Acme.App.Orders_MU mashup-root --prop 'CustomMashupCss=.orders { color: red; }' --apply
```

The root accepts StyleProperties (which also hold per-widget styles, keyed by widget id),
CustomClass, DisableLegacyCustomClassStyles, CustomMashupCss, `Master` (the master mashup it
opens in) and any scalar property it already has; a parameter's default goes through
`mashup param set --default`. A chart's series fields (`DataField<N>`) and fixed axis bounds
(`YAxis<N>MinimumValue`, `YAxis<N>MaximumValue`) are accepted for the series and axes the chart
has, though the catalogue lists no default for them. Setting a container's `flex-size` also sets
the palette icon Composer saves with it. In a managed mashup, CustomMashupCss writes `mashup/custom.css`, not a
content.json key; sync then fills the XML copy.

`--style-from <mashup>:<widget>` copies the look of a widget in another mashup, such as a page of
a design kit, to this one. Composer keeps each widget's visual style on the mashup root, in
`StyleProperties.data` under the widget's id; the copy replaces only this widget's entry and keeps
the others. Both widgets must be of one type. A reference widget with no style entry is reported,
and nothing is written. `--prop` is optional with it, and the two go in one edit:

```sh
twaco mashup set Acme.App.Orders_MU ptcslabel-3 --style-from Acme.Kit.Page_MU:ptcslabel-12 --apply
```

`--style [<part>[@<state>]:]<property>=<value>` writes that entry directly, one CSS property at a
time, after any `--style-from` copy. The part and state default to `$`, the widget itself in its
normal state; others are the widget's own parts, such as a collection's `cell@hover`. An empty
value removes the property, and the entry goes when nothing is left. A card frame as the design
kits draw it:

```sh
twaco mashup set Acme.App.Orders_MU flexcontainer-4 --style background=#ffffff \
  --style border-style=solid --style border-width=1px --style border-color=#BEC6CA --apply
```

It knows the style names of the widgets the kits style (containers, labels, buttons, charts,
collections, grids and the rest of the ptcs set); another type takes `--style-from`.

Setting the root's `StyleTheme` takes 10.2's default theme or a StyleTheme in the solution, as
`mashup new --theme` does.
Managed mashups update `content.json` and the entity in one transaction; unmanaged mashups update
only their entity file. If sidecars and entity content disagree, resolve it first with `sync` or
`extract`.

A widget the catalogue does not have can come from one of the solution's `[[extension]]`
projects. twaco reads the project's mashup-builder source: a JavaScript
`TW.IDE.Widgets.<type> = function () {...}` with its `widgetProperties` and `widgetEvents`, or a
TypeScript `@TWWidgetDefinition` class in a file that imports `widgetIDESupport`, whose
`@property` and `@event` members it reads. The widget gets Composer's base properties and every
literal default the source declares; a default worked out at run time is left for Composer to
fill when it next opens the mashup. `--prop` sets a property with no default from JSON text, or
as a string when the text is not JSON; a property with a simple base type and no default is
read as that type, and Composer leaves it unset. Bindings and events on extension widgets are
set in Composer.

A widget of an extension installed on the server, whose source the repository does not have,
comes from the platform cache: `twaco types --platform` also saves the mashup builder's combined
extension code there, and `mashup add` reads its web-component configurations
(`TW.Widget.widgetWrapper.config`) and `TW.IDE.Widgets` definitions offline. A web-component
widget also gets `UseTheme`, as Composer gives it. The cache holds what the server of the
profile last given to `types --platform` had installed; run it again against the server the
mashup is for.

### Collections

Use a collection to render a cell mashup for every row of an existing service result. The cell
mashup declares the parameters it receives. The source call must already be in the parent mashup.

```sh
twaco mashup collection add Acme.App.Orders_MU Acme.App.OrderCell_MU \
  --data data:Acme.App.Orders.Manager.GetOrders --map Name=Title,Status=Status --uid Id --apply
```

The command adds the collection, records the field-to-parameter mapping as an object, and binds
the result to `Data` in one edit. It reports when nothing invokes the source call. `--data` is the whole result, `data:<Entity>.<Service>`, or a call's selected rows, `data:<Entity>.<Service>[SelectedRows]`, when another widget picks the rows to show. See
[Collections: the serialized contract](MASHUP_COLLECTIONS.md) for the stored properties and
runtime behaviour.

Cards as the design kits lay them out (framed, spread evenly across each row, the last row under
the first columns, without an initial selection) take `--preset cards`. `--columns 4` works out the
cell width that fits four on a row of a full-width collection in a 1440 px window (`--across
<px>` names another collection width). A narrower window shows fewer cards per row. `--menu`
names the cell menu's StateDefinition:

```sh
twaco mashup collection add Acme.App.Overview_MU Acme.App.KpiCard_MU \
  --data data:Acme.App.Plant.GetKpis --map title=Title,value=Value --uid id \
  --preset cards --columns 4 --menu Acme.App.CardMenu_ST --apply
```

`--width` and `--height` still set an exact size. With the preset and no `--height`, cells are the
kit card's 270 px tall at any width, since a card's content needs its height; the cell menu's row
adds 50 px below it.

A cell menu (the "⋮" on each cell) is a string StateDefinition whose states are the items. Point
the collection's `CellMenu` at it, then handle each item's `CellMenu:<item>` event; an item with
spaces fires its value with hyphens (`More Details` fires `CellMenu:More-Details`):

```sh
twaco new state Acme.App.CardMenu_ST --type string --state "==Edit=Edit" --state "==More Details=More Details" --apply
twaco mashup set Acme.App.Orders_MU ptcscollection-8 --prop CellMenu=Acme.App.CardMenu_ST --apply
twaco mashup on Acme.App.Orders_MU --event ui:ptcscollection-8.CellMenu:Edit --invoke data:Acme.App.Orders.Manager.Edit --apply
```

### State formatting

Copy a repository StateDefinition into a widget's STATEFORMATTING property or an existing grid
column. This writes Composer's inline snapshot, including its styles and catch-all state.

```sh
twaco mashup state-format set Acme.App.Overview_MU ptcskpidial-1 --state Acme.App.Level_ST --property TargetFormat --apply
twaco mashup state-format set Acme.App.Orders_MU ptcsgrid-1 --state Acme.App.Status_ST --column status --icon-only --apply
```

The judged field defaults to the column field or the KPI dial's `Value`; other widgets require
`--field`. Known service-result DataShapes are checked for missing fields and numeric types.
`--icon-only` hides the grid column's text. Commands plan unless `--apply` is given; an identical
snapshot writes nothing. `mashup validate` reports unknown definitions as errors and changed
snapshots as advisories. Refresh a snapshot by running `state-format set` again.

### Data sources

```sh
twaco mashup source add Acme.App.Orders_MU Acme.App.Orders.Manager GetOrders --on-load --apply
twaco mashup param add Acme.App.Orders_MU Manager --type THINGNAME --default Acme.App.Orders.Manager --apply
twaco mashup source add Acme.App.Orders_MU Acme.App.Orders_TS GetOrders --entity-from mashup:Manager --apply
twaco mashup source list Acme.App.Orders_MU
```

A mashup calls a service through a data source. A Thing's call runs on that Thing; so does a
ThingTemplate's own or inherited service that twaco can resolve. A ThingShape's call, and a
ThingTemplate's with `--dynamic`, is dynamic: it runs on the Thing that a binding to
`data:<Entity>[EntityName]` names, usually a `THINGNAME` mashup parameter such as `Manager`.
`--entity-from` writes that binding in the same edit; twaco never creates the parameter for you.
Later, `mashup bind --from <address> --to data:<Entity>[EntityName]` binds or rebinds it from a
`THINGNAME` or `STRING` parameter, widget property or result field. A dynamic call with no entity
cannot run: `mashup on` refuses it as a handler and `mashup bind` warns. `mashup bind` still
creates a missing Thing call by itself; template and shape calls need `source add` first.

`--as <new>` names a second call of the same service. `--every <seconds>` polls the call;
`--cache` writes ThingWorx's call caching, keyed on declared service parameters
(`--cache-key`). `--on-load` also creates the call's `mashup:Loaded` event in the same edit.
`mashup source list` shows each call and what sets its entity (`fixed` for a
static one, `UNBOUND` when nothing does); `mashup source remove <mashup> <address> --cascade`
also removes the bindings and events proven to name the call, and the entity binding with the
section's last call.

`mashup source retarget <mashup> --from <Entity> --to <Entity>` changes every matching source
section in one edit, rewrites its data bindings and events, and preserves dynamic `EntityName`
bindings. It refuses a target that lacks a called service, a used parameter of the same base type,
or a consumed result field (numeric result types are interchangeable). When a retarget leaves a
number or date chart axis on a STRING field, the plan gives the `mashup set` command that changes
it to a label axis.

### Binding

```sh
twaco mashup bind Acme.App.Orders_MU --from data:Acme.App.Orders.Manager.GetOrders --to ui:ptcsgrid-3.Data --apply
twaco mashup bind Acme.App.Orders_MU --from ui:ptcstextfield-4.Text --to data:Acme.App.Orders.Manager.SaveOrder.note --apply
twaco mashup bind Acme.App.Orders_MU --from mashup:OrderId --to data:Acme.App.Orders.Manager.SaveOrder.id --apply
```

`mashup bind` adds one binding until `--apply`. Addresses are the ones `mashup describe` shows:
`ui:<widget-id>.<Property>`, `mashup:<Parameter>`, and `data:<Entity>.<Service>` for a result or
`data:<Entity>.<Service>.<field-or-parameter>`. A mashup call with its own name is
`data:<Entity>.<Service>[as <alias>]`, and a selected row field is
`data:<Entity>.<Service>[SelectedRows].<field>` (`[as <alias>][SelectedRows]` for both). Reading
selected rows, from a service or from a grid, turns single row selection on in a grid that shows
them and could not select (Composer drops a grid with none), and says so. When the
mashup calls a service more than once, the address must name the call with `[as <alias>]`; an
alias another service's call already has is refused. Widgets are named by id, display name or a
type word only one widget matches, never by a loose catalogue search. The command checks property
direction and base types before it writes, and warns when the target already has another source. A missing call for a Thing is added to a `Things_<Entity>` data source;
templates and shapes need the runtime entity binding Composer creates, so twaco asks you to add
that call there once. The entity and managed content sidecar change in one transaction.

A `SelectedRows` field bound to a text field or another non-grid widget stays empty until a row
is selected, even when the service returns just one record. twaco warns and names the replacement
address. For a record form fed by a one-row service such as `GetRecord(id)`, bind fields from
`data:<Entity>.<Service>.<field>` (for example, `data:Acme.Records.GetRecord.title`): this reads
the first row of the result through ThingWorx All Data. `[SelectedRows]` is for rows a user
selects in a grid.

### Events

Page specs express a refresh chain as `{on: save.done, invoke: rows}` and a failure notification
as `{on: save.error, show: failed}`. Here `save` and `rows` are data declarations and `failed`
is `status_message: {id: failed, message: Save failed, message_type: error}`. Message text accepts
`{bind: ...}`; its type is `info`, `warning` or `error`. Commands use `mashup add statusmessage`
with `--prop Message=... --prop MessageType=error`, then `mashup on` to its `ShowMessage` service.
The `.done` and `.error` aliases work on command data addresses too.

For several calls writing to one widget, use `page.bindings: [{from: start.result,
to: output.LabelText}, {from: stop.result, to: output.LabelText}]`, or one `mashup bind` command
per pair. Derived specs retain every source and Data-to-Data event.

Use `rich_text: {id: header, content: '<h2>Acme</h2>', read_only: true, show_toolbar: false,
font_size: 18, size: {fixed: 56}}` for a native rich text editor or header. Content is bindable;
font size accepts a catalogue size as a number or `Npx`. `size: fill` grows its placement;
the default native height is 280px. Command parity is `mashup add ptcsrte --prop Data=...
--prop ReadOnly=true --prop HideToolbar=true --prop DefaultFontSize=18 --prop Height=56`.
See [Page specs](PAGE_SPECS.md) for the complete data, event and element mappings.

```sh
twaco mashup on Acme.App.Orders_MU --event ui:ptcsbutton-6.Clicked --invoke data:Acme.App.Orders.Manager.SaveOrder --apply
twaco mashup on Acme.App.Orders_MU --event mashup:Loaded --invoke data:Acme.App.Orders.Manager.GetOrders --apply
twaco mashup on Acme.App.Orders_MU --event data:Acme.App.Orders.Manager.SaveOrder.ServiceInvokeCompleted --invoke data:Acme.App.Orders.Manager.GetOrders --apply
```

`mashup on` makes one event run a service, until `--apply` only a plan. A widget address may drop its `ui:` prefix (`ptcsbutton-6.Clicked`) when exactly one widget has that id or display name; the same holds for `mashup bind` and the recipes' addresses. The event is a widget's
(`ui:<widget>.<Event>`, one its catalogue contract lists, such as a button's `Clicked`), the
page's `mashup:Loaded`, or a call's `ServiceInvokeCompleted`, `Data_Error`, `AllDataChanged` or
`SelectedRowsChanged` for a call the mashup already has. It runs a data service, added as a call
when a Thing's service is not called yet, or a widget's own service such as a grid's `Reset`.
Widgets whose contract the catalogue does not know are refused. `mashup describe` lists the
result as `trigger -> handler`.

Use `data:<Entity>.<Service>[as <alias>].Data_Error` to react to a service failure. The inspected
10.2 Runtime emits `Data_Error` and registers it through the normal Data event path, although
Composer's service event list omits it. `ServiceInvokeFailed` and `ServiceInvokeError` are not
the emitted names. `ServiceInvokeCompleted` fires on success; `AllDataChanged` also fires after
a failure clears the result, so use completion when chaining a save to a close or reload.
This event support was checked against local platform source and isolated runtime callbacks,
without a live server test. Composer's binding validator can remove this unlisted event on a
service returning NOTHING when saving the mashup; review the exported wiring after Composer
edits and recheck it when upgrading ThingWorx.

### Removing mashup wiring and widgets

```sh
twaco mashup unbind Acme.App.Orders_MU --from ui:ptcstextfield-4.Text --to data:Acme.App.Orders.Manager.SaveOrder.note --apply
twaco mashup off Acme.App.Orders_MU --event ui:ptcsbutton-6.Clicked --invoke data:Acme.App.Orders.Manager.SaveOrder --apply
twaco mashup remove Acme.App.Orders_MU ptcsbutton-6 --cascade --apply
```

`mashup unbind` and `mashup off` remove exactly the one binding or event handler the two
addresses select. `mashup validate` reports a binding whose widget was removed in Composer as
`unknown-widget` and prints the `unbind` command for it; unbind matches the widget id the binding
names even though the widget is gone, and still refuses an id no binding names. `mashup remove` removes a widget and its descendants. It normally refuses if
bindings, events, data-call configuration, or extension JSON names that subtree. `--cascade`
removes only the proven bindings and events; it still refuses unknown references and reports data
calls made orphaned for you to review rather than deleting a call it cannot prove is unused. All
three commands plan until `--apply` and change the entity and managed `content.json` together.

### Events from a contained mashup

```sh
twaco mashup event add Acme.App.OrderCard_MU saved --when ui:ptcsbutton-6.Clicked --apply
twaco mashup on Acme.App.Orders_MU --event ui:mashupcontainer-7.saved --invoke data:Acme.App.Orders.Manager.GetOrders --apply
```

ThingWorx gives a contained mashup no events of its own, so real mashups signal with a value:
`mashup event add` adds a NUMBER parameter (BOTH, refreshed in every parent's copy) that an
expression sets to the time whenever `--when` fires. A parent reacts with `mashup on --event
ui:<container>.<name>`, which feeds the container's parameter into an events router (reused by a
second handler) whose `Changed` runs the handler. Any BOTH or OUT parameter of the mashup can be
reacted to the same way; an IN parameter cannot.

### Function widgets

```sh
twaco mashup add Acme.App.Orders_MU expression --input note:STRING --input minimum:NUMBER=1 --prop "Expression=Output = note === '';" --prop OutputBaseType=BOOLEAN --apply
twaco mashup bind Acme.App.Orders_MU --from ui:ptcstextfield-3.Text --to ui:expression2-7.note --apply
twaco mashup bind Acme.App.Orders_MU --from ui:expression2-7.Output --to ui:ptcsbutton-6.Disabled --apply
twaco mashup on Acme.App.Orders_MU --event ui:ptcstextfield-3.Changed --invoke ui:expression2-7.Evaluate --apply
```

Expressions, validators, events routers, navigation functions, status messages and auto-refresh
draw nothing: `mashup add` puts them beside the layout, under the mashup itself, and refuses a place
in it. An expression's or validator's inputs are declared with `--input name:TYPE` and become its
bindable targets. `--input name:TYPE=default` writes a typed default; BOOLEAN, NUMBER, INTEGER,
LONG and JSON defaults use their matching JSON values, while STRING stays text. An expression's
`Output` has the base type its `OutputBaseType` says. An events
router's inputs are `Input1` to `Input<NumberOfInputs>`, of its `DataType`. A navigation function's
bindable properties include the parameters of the mashup it opens. The legacy `expression` and
`validator` stay readable in existing mashups; adding either adds `expression2` or `validator2`.

### Recipes

Ordinary new mashups use the v1 page-spec layout rules by default:
`twaco mashup new Acme.Dashboard_MU --template dashboard --apply`
(or `--template blank`). v1 propagates content height to the page and disables inner
container scrolling, so tall grids keep their pagination visible. Filter-panel fields
start at the top, with Apply/Reset in `filter-footer` below the growing fields area.
Panel recipes in v1 use automatic height and cannot shrink below their contents.
Pass `--rules legacy` (MCP `rules: "legacy"`) to opt out at creation. Existing mashups
keep their stored `twacoPageRules` for add, set and recipe edits; an absent marker
means legacy. Copying with `--from` preserves the source rule set. Gadgets and masters
keep their existing layout behavior.

`recipe columns <mashup> <grid> --column Name --auto-select-first` sets
`DefaultSelectedRows: "1"` and single-row selection; use it when the grid drives
`label-pairs --row selected`. The existing picker flag keeps its native dropdown behavior.
`label-pairs --status Severity --status-state Acme.Status_ST` keeps its offline
StateDefinition mapping for status dots.

For combo charts, repeat `--series Count:bar --series Total:line:secondary` on
`recipe chart <mashup> <chart> --data data:Acme.Manager.GetRows --x Name`.
The series order sets DataField/SeriesType slots, and secondary uses the right Y axis
with the field name as its label. Legend groups are disabled and the legend sits
at the top/right under v1 rules (legacy keeps the bottom). An omitted axis means primary; only bar/line and primary/secondary
are accepted. Without `--series`, existing automatic numeric-column selection remains.

`recipe sparkline <mashup> <container> --data data:Acme.Manager.GetRows --x Name --value Count`
adds a 40px line chart after the container's existing value content. It binds All Data
directly, hides axes, rulers and legend, and clears the chart theme's height floor and
padding. The same properties and styles implement page-spec trend-tile sparklines.

`recipe side-panel <mashup> <empty column> --title Compare [--info "Tip"] [--tab Filters]`
makes the kit's grey left column: 276px wide, a title row with an optional help icon over a
one-tab strip; add the content to the tab's container (`mashup describe` shows it).
`recipe empty-state <mashup> <widget> --say "No results."` sets a collection's or grid's
empty text; for a list (which has none) it adds an eye-icon notice shown while
`--data <the rows the list shows>` is empty. `recipe picker ... --multiple` makes a list select
several rows; its `SelectedItems` can feed another list. The page-spec `side_panel`, `list`,
`collection` and `empty` elements run these recipes and `mashup collection add`.

`recipe card-grid <mashup> <empty column> --per-row 3 --cells 6` makes the kit's gallery: rows of
equal height holding equal growing cells (the last row is padded). `recipe section <mashup> <empty
column> --title "Standard Input" [--align center]` makes the kit's framed card in a cell: a fixed
40px title row over a body row that holds the content, centred with `--align center`.
`recipe input-variant <mashup> <text field> --variant rounded|focus-background|focus-glow|focus-underline`
styles the text box through native style parts. `mashup set --style` takes the page specs' colour
names (`primary`, `ink`, `lime`, `pink`, `purple`, `orange`, `mint`) and `font-family=mono`.
The page-spec `card_grid`, `card` with `align`, `text_field` `variant`, `heading`, `block` and `style`
elements use the same code.


```sh
twaco mashup recipe enable-when Acme.App.Edit_MU ptcsbutton-6 --if "note !== ''" --input note=ui:ptcstextfield-3.Text --apply
twaco mashup recipe popup Acme.App.Orders_MU ptcsbutton-6 --mashup Acme.App.EditOrder_MU --pass orderId=data:Acme.App.Orders.Manager.GetOrders[SelectedRows].id --reload data:Acme.App.Orders.Manager.GetOrders --apply
twaco mashup recipe close-after Acme.App.EditOrder_MU --after data:Acme.App.Orders.Manager.SaveOrder --apply
twaco mashup recipe message Acme.App.EditOrder_MU --after data:Acme.App.Orders.Manager.SaveOrder --say "Saved" --on-failure "Save failed; try again" --apply
twaco mashup recipe validate Acme.App.Edit_MU ptcsbutton-6 --if "note !== ''" --input note=ui:ptcstextfield-3.Text --then data:Acme.App.Orders.Manager.SaveOrder --else-say "A note is required" --apply
twaco mashup recipe confirm Acme.App.Orders_MU ptcsbutton-6 --then data:Acme.App.Orders.Manager.DeleteOrder --title "Delete order?" --action-label Delete --cancel-label Keep --apply
twaco mashup recipe columns Acme.App.Orders_MU ptcsgrid-5 --data data:Acme.App.Orders.Manager.GetOrders --column id:Order:100 --column title:Title --column start:Started:180 --apply
twaco mashup recipe tracker Acme.App.Wizard_MU new --data data:Acme.App.Wizard.Manager.GetSteps --field-map StepLabelField=caption --apply
twaco mashup recipe set-on-click Acme.App.Wizard_MU ptcsbutton-6 --param CurrentStep --expr "CurrentStep + 1" --input CurrentStep=mashup:CurrentStep --apply
```

For a details header above tabs, use `mashup recipe panel Acme.App.Details_MU <container>
--fit content`: the panel uses `flex-grow: 0`, basis `auto`, and managed `height: auto`
at both normal and compact widths. The default `--fit fill` grows to fill the available
height. The choice appears in plan notes and JSON/MCP. The grey preset keeps the kit's
`#F7F7F7` background and `24 24 12` margins.

Adding above or below a widget in a fixed-height title row creates a sibling row outside
that fixed row; the plan says which row was promoted. Below a panel in a template body row
also starts a new row, so chaining `--right-of`, `--below`, `--right-of` makes a 2 by 2 card
layout. `--in-column` retains the explicit within-column placement.

`mashup new Acme.App.Details_MU --template tabs --tab History=Acme.App.History_MU`
and `mashup add-contained ... --in <tab-container>` use the kit's responsive contained
mashup in a growing row, with no child-derived minimum height on the tab. They keep the
inner mashup's responsive layout intact. A contained page template produces a warning:
check its own filling/scrolling at runtime; prefer a responsive content layout. The kit's
History is itself responsive and scrolls, so scrolling alone is not grounds to rewrite it.

Use `mashup recipe toolbar Acme.App.History_MU <row> --band` to style an existing responsive
row as the kit's date-picker band: `#F7F7F7`, no border or padding, fixed 48px. Add a date
picker and buttons into that row with `mashup add --in`. This form retains existing
controls and does not require a search call. The search toolbar recipe uses the same grey band.
`--end` also works inside rows created by templates, including their toolbar slots.

For stacked bars, add `--stacked` to `mashup recipe chart`: it sets the bar widget's real
`SeriesDisplay` property to `auto` (the kit's stacked bar), rather than `grouped`. The option
refuses other chart types. All these commands plan by default; add `--apply` to write.

`columns` accepts repeatable `--column field[:Title[:width[:format]]]` entries.
New DATETIME columns use `yyyy-MM-dd HH:mm:ss`, without milliseconds; existing
column formats are preserved. `--date-format dd-MM-yyyy` sets the format for listed
DATETIME fields, with a fourth column component taking precedence (the remainder
may contain colons, for example `start:Started:180:yyyy-MM-dd HH:mm`). The pattern
is stored as `ColumnFormat.FormatOptions.FormatString`; 10.2 rendering remains a
live verification step. `--columns <n>` belongs to label-pairs; a non-number value
on the columns recipe explains the repeatable `--column` flag.

`columns --status Severity=Acme.Status_ST` copies the repository StateDefinition into
the column formatter, preserving the kit's icon and text (`FormatString=full`). The field
must be listed with `--column`. Column recipes also remove header dividers using the kit's
`--ptcs-header-vert-divider-width: 0px`, preserving other widget styles.

`recipe pagination <mashup> <grid> --data data:Acme.Manager.GetRows` adds a centred pager,
binds the result count, and slices the result into grid Data with expression widgets. It
pages locally, defaults to 10 rows, and resets to page 1 when results or page size change.
Repeating it reuses the same pager. Verify client expression evaluation in Runtime.

Recipes warn when a call they bind has no event that runs it, including after a retry.
The note prints `twaco mashup on <mashup> --event mashup:Loaded --invoke data:<Entity>.<Service> --apply`.
A button or another event that already invokes the call suppresses this warning.

Plans, applies, JSON and MCP notes suggest status/state/severity column icon formatting,
explicit date formatting, `--menu` for cards without a menu, and attaching a new
page when the solution contains a master. Review the suggested StateDefinition or
master before applying it.

For two-column dialogs, use `mashup new Acme.Form_MU --template form-2col`.
The plan names both column widget ids; add controls with `--in left` or `--in right`
(or those ids). Controls stack using the existing compact form placement rules.
Use `--in fields` for the full-width textarea, then add its divider with
`--below <textarea-id>` as in form-dialog. The two columns follow that area;
`title` and `actions` retain the existing fixed dialog rows.

`tracker` now seeds `CurrentStepNumber=1` (override with `--initial-step <n>`, including
0 for comparison) and removes stored `CurrentStepMashup`, which is an output.
The catalogue has no initial-selection flag or explicit fit option. `MinStepSpacing=24`
reduces the default 90px spacing; `--step-size small|medium|large` defaults to large.
Five large steps were reported to scroll horizontally at 617px with the old spacing.
Initial selection and the tighter layout are candidates awaiting live verification;
empty or delayed data is left to the widget, with no fabricated initial mashup output.

Optional `--host <mashupcontainer>` seeds host.stepNumber to the same initial step and wires host.stepNumber to tracker.CurrentStepNumber,
then tracker.CurrentStepNumber to host.stepNumber, then tracker.CurrentStepMashup to
host.Name, before binding Data. Keep the host's default first-step Name and declare a
bindable NUMBER `stepNumber` parameter on each child. Next/Back in the child update it.
This is an alternative wiring sequence for runtime comparison; stored binding order
alone cannot guarantee asynchronous event order.

```sh
twaco mashup recipe tracker Acme.Wizard_MU tracker --data data:Acme.Manager.GetSteps --initial-step 1 --step-size small --host host --apply
twaco mashup recipe tree Acme.Wizard_MU tree --data data:Acme.Manager.GetNodes --field-map NameField=caption --apply
```

`tree` binds Data and infers all four catalogue FIELDNAME properties. IDField,
NameField and ParentIDField are required; ColorField is optional. Common aliases include
id/nodeId/itemId/identifier, name/nodeName/label/title/displayName, parentId/parent,
and color/colour/nodeColor. Matching ignores case and separators. Missing required or
ambiguous maps list available fields and require `--field-map Property=field` overrides.
IDs and parents accept STRING/TEXT/GUID or numeric fields; names and colors accept
STRING/TEXT. Bind SelectedItem to an ID parameter, or SelectedData fields to detail
widgets, and run the data call on load. MCP uses recipe `tree` with `field_maps`;
tracker also accepts `initial_step`, `step_size`, and `host`. Plans remain the default.

`mashup recipe toolbar` fills an empty responsive flexcontainer with a fixed 48px row,
a search field in the left group and optional buttons in the right group. The groups center
their children vertically; the right group uses `flex-end`. The field has a search icon,
clear button, `Search...` hint, width 240 and margin `5 12 5 5`. Override the hint and width
with `--hint` and `--width`.

```sh
twaco mashup recipe toolbar Acme.App.Assets_MU toolbar --then data:Acme.App.Manager.SearchAssets --search-param query --button "Reload=mashup:Refresh" --apply
```

Add the data call to the mashup first. `--search-param` must name one of its STRING input
parameters; refusals list those parameters. The field's Text feeds that parameter.
`--run-on change|enter|both` defaults to both: Changed runs the call on each keystroke,
without debounce, and EnterKeyPressed runs it on Enter. Clearing with the clear button
fires Changed once (checked on 10.2; Enter does not fire Changed again). In enter mode, clearing
does not run the call until Enter is pressed.

Repeat `--button "Label=<handler>"` to add transparent buttons in order, with centered
labels and zero margin as in the reference export. Handlers use the `mashup on` grammar.
With no buttons, the right group stays empty. The export's extra controls are omitted.
Plans include the properties, bindings, events and keystroke/clear notes. Use `--json` for
structured output and `--apply` to write. MCP uses `mashup_recipe`, `recipe: "toolbar"`,
`widget` for the container, `then`, `search_param`, optional `hint`, `width`, `run_on`,
and `buttons` (an array of `Label=handler`); `dry_run` defaults to true.

`mashup recipe card` turns an empty column into one small status card: a caption, a value and
a coloured status chip in one bordered box, with equal flex so cards added to one row share its
width. `--say` and `--status` take text or a `data:` or `ui:` address that is bound to the label.

```sh
twaco mashup recipe card Acme.Line_MU flexcontainer-9 --title "01 / CUTTING" --say "162 U/H" --status RUNNING --kind ok --apply
```


## Tokens and themes

Design tokens resolve locally. `twaco mashup tokens` lists `convergence` (default), `clean`
and `brutalist`; `twaco mashup tokens brutalist --json` shows resolved names and native theme
props. Presets contain twaco's own values. Convergence retains the existing colour names and
`mono`/`sans` values.

A spec's top-level `tokens: brutalist` or `tokens: ./tokens.yaml` overrides `[mashup] tokens`
in twaco.toml, then convergence. Spec paths are relative to the spec; config paths are relative
to twaco.toml. Command styling uses the config setting or convergence.

```yaml
version: 1
name: Acme
extends: brutalist
colors:
  accent: '#52A4E8'
roles:
  primary: accent
fonts:
  sans: Arial, sans-serif
radius:
  default: none
shadow:
  hard: 4px 4px 0 ink
vars:
  e-chart-tick-label-color: '${colors.paper}'
```

Token files are strict version 1 YAML. Sections are `colors`, `roles`, `fonts`, `radius`,
`border`, `shadow`, `space`, `chart` (a colour list), `vars`, and optional `block` defaults
(`border`, `shadow`, `radius`). Colour scales such as `primary-50` and `grey-900` are optional.
Roles (`primary`, `success`, `warning`, `danger`, `info`, `background`, `surface`,
`surface-alt`, `text`, `text-muted`, `heading`, `line`, `on-primary`, `on-dark`, `selected`) name
colours or hex values; `border` takes `width` and `color` for the `border:` style shorthand and
`line` for the native line thickness of inputs and grids. Qualified references use `${colors.ink}`, `${roles.text}`,
`${fonts.mono}`, etc. Unknown references and circular inheritance are refused with known names.
Inheritance accepts presets or another file relative to the extending file.

```sh
twaco new theme Acme.Page_TH --tokens brutalist
twaco new theme Acme.Page_TH --from Acme.Base_TH --tokens ./tokens.yaml --prop global-color-core-primary=#CCFF00 --apply
```

Themes overlay base props, token props, then `--prop`. The mapping sets native ptcs globals
(colours, text colours, fonts, radii), the primary button text and chart text and series; other
widget variables follow those globals through the platform's theme engine. Layout containers
stay borderless and lines keep their native thickness unless `vars` sets them, and a token set
to `inherit` writes no variable, so the platform value stays. `vars` overrides the mapping. Variable names must use lowercase hyphens:
`backgroundColor` is refused with a `global-color-bg-primary` hint. Well-formed names outside
twaco's mapping are allowed and reported in the plan.

`page.theme` names an existing StyleTheme. Tokens resolve style values and do not create a theme.
With explicit tokens and the default theme, the build plan prints a `new theme --tokens` reminder.
Generate and select the theme to restyle widgets natively, including chart axis and legend text.
Custom CSS is separate from tokens; use native theme variables for ptcs styling.

Colour properties take colour or role names, `font-family` takes font names, `border-radius`
takes radius names, and `box-shadow` takes shadow names. For example:

```yaml
tokens: brutalist
# inside page.slots:
# - block: {id: oee, color: pink, caption: OEE, value: 84, size: xl,
#           style: {border: ink, shadow: hard, radius: none}}
```

Style maps accept `background`, `color`, `border`, `font`, `shadow`, `radius`. A border colour
uses the token border width and a solid line. Brutalist blocks default to ink borders and hard
shadows; `size: xl` sets the value to 48px. A label with `band: true` grows to the full row width.
Derived specs retain explicit `tokens:` and keep derived hex colours as hex.

Command parity: set `[mashup] tokens = "brutalist"` in twaco.toml, then use
`twaco mashup set Acme.Page_MU <widget> --style box-shadow=hard --apply`. MCP provides
`mashup_tokens` and `entity_new` with `kind: "theme", tokens: "brutalist"`.

`mashup validate` and `mashup set --style` advise on style settings the runtime is likely to
ignore. A value ending in `!important`, a placement property (`position`, `top`, `transform`,
`flex`) on a widget's own part, and a part the widget does not have are named. A container's own
`--style flex...` is refused: use `--prop flex-grow`, `flex-basis` or `flex-min-height`.
`mashup set <mashup> mashup-root --style` names the page container to style instead. These notes
come from comparing built pages with the kits, not from a specification.

`mashup recipe panel` styles an existing responsive column as a full-width grey
(`#F7F7F7`) panel with 24/24/12 gutters. It grows by default (`--fit fill`);
`--fit content` keeps it at natural content height. Default descendant wrappers
without a background inherit it; explicit backgrounds (including white), descendant
margins, borders and leaf styles survive. Contained mashups are boundaries.

```sh
twaco mashup recipe panel Acme.Detail_MU details --compact 768 --detail
twaco mashup recipe panel Acme.Detail_MU details --compact 768 --apply
twaco mashup recipe slider-action Acme.Controls_MU ptcsslider-8 ptcsbutton-9 --apply
```

`--style card` uses the measured padded focus-card surface: `#ffffff`, solid `1px #BEC6CA`
border, radius `initial`, `12px` top/bottom and `24px` left/right padding and an 8px margin on every side (16px between cards, like the kit).
The managed box is 16px narrower and shorter than its slot (the margins), with border-box sizing,
flex growth and min-height 0, so rows do not scroll. Default inner wrappers inherit its white
background. The export also has two unpadded focus cards; this preset chooses the three padded
focus-card variants. The reference trend cards share the surface but leave padding empty and
use asymmetric sibling margins (`0 16 0 0` and `0 0 0 8`); those page-specific offsets
are not applied by this reusable preset. `--style grey` keeps the existing defaults.
MCP uses `style: "card"`.

Panel appends a `twaco-panel-<widget-id>` class token and owns one delimited CSS
block in `custom.css`. Existing classes and other CSS survive. `--compact 768|960`
is an inclusive viewport breakpoint for 12px gutters; omitting it removes the
owned media query. It does not stack children or inset absolutely positioned leaves.
Checked live on 10.2: the class lands on the panel's bounding box, which computes to
`flex: 1 1 auto` with 24/24/12 margins, a width of its parent minus 48px and a height
minus 36px (without it the margins made every row scroll by 36px); with
`--compact 768` the gutters are 12px at 768px and below and 24px at 769px.
Panel refuses roots, static containers, non-column targets, named non-default
styles, width constraints, malformed styles/markers and bindings to overwritten
properties. Plans list affected files, including changed CSS; `--detail` lists
before/after properties, wrapper styles and the CSS block. Apply writes XML,
content and CSS in one transaction; repeated application is unchanged.

`slider-action` requires exactly a horizontal `ptcsslider` followed by a
`ptcsbutton`, as flow-sized direct children of an existing responsive row. It sets
row `align-items:flex-end`, range sizing with no maximum height, slider Margin
`"0"`, and button Margin `"0 0 18 12"` when `DisplayMinMaxLabels` is true or absent,
or `"0 0 0 12"` when false. The 18px bottom offset compensates for the min/max
label row; 12px gives the horizontal gap. On 10.2 the button centre matches the
slider track centre with the default 34px button. Non-default button height still
assumes 34px, as stated in the plan. Dimensions, slider options, labels, values,
button type and wiring survive; no CSS is emitted. Vertical or filled controls,
extra/reversed siblings, separate parents, non-row parents, malformed styles,
stale sidecars, bound overwritten properties and unrelated flags are refused.
MCP `mashup_recipe` takes `recipe:"panel"`, `widget`, optional `compact`, or
`recipe:"slider-action"`, `widget` (slider) and `button`; `dry_run` defaults true.

`mashup recipe label-pairs` fills an empty responsive container with caption/value labels
from an existing data call's result DataShape. By default it uses all fields in DataShape order,
splits field names into captions, and gives each pair its own column in a wrapping row, matching
the measured detail-panel pattern. Repeat `--field name[:Caption]` to pick, order and rename
fields. With `--columns n` (above zero), pairs go across the n columns in order, then continue in
the first column; there are never more columns than pairs. `--title` adds a heading above the
wrapping row. Inline captions and values use `LabelType=body`; stacked captions use `label`.

```sh
twaco mashup recipe label-pairs Acme.App.Asset_MU details --data data:Acme.App.Manager.GetAssets --field assetName:Name --field status:Status --title Details --columns 3 --replace ptcspropertydisplay-8 --apply
```

`--replace` removes a widget inside or beside the destination, its descendants, and their
bindings and event handlers in the same edit. Unknown references refuse. A non-empty destination
refuses unless it already matches the recipe or the replacement is its only child; there is no append mode. Plans list added
widgets with properties, bindings and removals. No files change without `--apply`.

`--row first` binds scalar fields through All Data (`data:Acme.Records.GetRecord.title`).
`--row selected` binds `[SelectedRows]` and follows selection. By default the recipe uses selected
when a selecting grid, list, dropdown or collection receives this exact call's All Data; otherwise
it uses first. The plan names the choice and reason. Service names and offline signatures do not
establish cardinality. Named calls keep `[as alias]`. Empty results have no first row; generated
value labels start empty rather than displaying a placeholder.

`--layout inline` is the default: captions left, values right, one line per pair, with a 1px divider
between lines in each column (kit color `#C2C7CE`). `--layout stacked` retains captions above values. The kit export's
inline margins are caption `0 5`, value `0 18 0 5`, circle `0 5`; circles are 12 by 12 and rows have
no fixed height. `--status field --status-state Acme.Status` adds a circle per pair, binding the
status field to the shape's `Data` and using the repository StateDefinition's inline snapshot in
`ShapeFormatter`. Supply both options so the color meaning is explicit; the kit's dots themselves
use static colors. Columns keep the same distribution in either layout. Repeating an identical
recipe preserves bytes; a different recipe still requires an empty destination or `--replace`.

A manually requested `[SelectedRows]` binding remains a warning when no selecting widget receives
the same call's All Data. Bind the field from All Data to read the first row, or bind the result to
a grid/list/collection/dropdown and turn on that widget's AutoSelectFirstRow.

The wrapping row uses range sizing with no maximum height; on 10.2.1 the plan also names CSS height
overrides (see `twaco guide quirks`). MCP `mashup_recipe` uses `row`, `layout`, `status`, `status_state`,
`fields` (array), `title`, `label_columns` and `replace`; `columns` remains the grid-column array.
MCP plans by default with `dry_run: true`.

The chart recipe clears catalogue chart names (`Label`) and axis placeholders, including combo
`YAxis1Label` through `YAxis100Label`. Existing authored names survive. `--title`, `--x-title` and
`--y-title` override these labels (MCP `title`, `x_title`, `y_title`); the combo Y title applies to
all its Y axes. Pie charts have no axis labels.

`mashup recipe` writes, in one edit, the wiring real mashups repeat, from the same pieces `mashup add`,
`bind` and `on` use:

| Recipe | What it writes |
|---|---|
| enable-when, show-when | an expression of `--if`, fed by each `--input name=address`, into the widget's `Disabled` (negated) or `Visible`, evaluated on load and whenever an input changes |
| text | a STRING expression (`--expr`) into a label's text |
| message | a success status message (`--say` or bound `--from`; `--kind info|warning|error`) on the `--after` call's `ServiceInvokeCompleted`; optional `--on-failure <text>` adds a separate error status message on `Data_Error`. A failure message may be used alone |
| confirm | a confirmation (`--title`, `--say`) the click opens; its action runs `--then`; `--action-label` and `--cancel-label` set its button text |
| popup | a navigation function opening `--mashup` (`--window`, `--size WxH`, `--title`), each `--pass name=address` into its parameters, `--reload` run when it closes |
| close-after | the mashup closes itself (when it is a popup) once the `--after` call succeeds; failure leaves the form open |
| auto-refresh | `--then` run every `--every` seconds, or at a bound `--interval` |
| validate | a validator of `--if` that evaluates only when its event fires (`AutoEvaluate=false`): true runs `--then`, false shows `--else-say` |
| chart | `--data` bound into the chart and its category field `--x` named (a pie: `--x` label and `--value` fields); every other numeric column of the result becomes a series; `--kind` bar/column or linechart/areachart |
| columns | only the listed `--column field[:Title[:width]]` fields visible, in order; unlisted DataShape fields excluded from the layout; DATETIME fields use the localized default date/time format. Uses `--data` or the grid's existing binding; without a known DataShape only the listed columns are written and unlisted fields stay visible |
| picker | a dropdown or list filled from `--data`, showing `--x`, valued by `--value`, its selection bound from `--selected` |
| tracker | a progress tracker (existing widget or `new` in `center`) bound to `--data`, with `IsInteractive=true`, `CurrentStepNumber=1`, `MinStepSpacing=24`, `StepSize=large` and field maps inferred from its result DataShape (number and label required); `--field-map Property=field` overrides any map |
| set-on-click | an expression of `--expr`, fed by `--input name=address`, evaluated by the button's click and bound into the existing `--param` mashup parameter, using that parameter's type; no evaluation on load or input changes |

For `columns`, repeat `--editable-column <field>` to make listed columns and the grid editable.
`--column-editor <field>=<editor>` chooses an editor allowed by that field's base type;
STRING defaults to `textfield`, TEXT to `textarea`. Dropdown editors need a source and are
not supported by this recipe. Repeat `--preserve-whitespace <field>` to keep newlines and spaces
when shown (`preserveWhiteSpaces: true`; false by default). Both options require a listed
`--column` field and neither makes it editable. Editable columns need `textarea` to keep newlines
while editing; other editors produce a plan note. An editor on a noneditable column also produces
a note. MCP uses lists `column_editors` (each `field=editor`) and `preserve_whitespace` (field names).
For a TEXT `Notes` field:

```sh
twaco mashup recipe columns Acme.App.Orders_MU ptcsgrid-5 --data data:Acme.App.Orders.Manager.GetOrders --column Notes --editable-column Notes --column-editor Notes=textarea --preserve-whitespace Notes --apply
```

`tracker` matches field names ignoring case and separators: number/step/stepNumber for
`StepNumberField`, name/title/label/description for `StepLabelField`, state/status for
`StepStateField`, interactive/isInteractive/enabled for `StepInteractiveField`, and
mashup/mashupName/stepMashup for `StepMashupNameField`. The number and label maps are required; the other three stay unset when
no field matches. Missing required or ambiguous matches are refused together, with the property names and available fields listed;
use repeatable `--field-map StepLabelField=caption` overrides to resolve them. Number fields must
be numeric, labels and states text, interactive flags BOOLEAN, and mashup names STRING or
MASHUPNAME. The service's DataShape must be in the repository. For placement in another slot,
add the progress tracker there with `mashup add` first and give its widget id to the recipe.

`set-on-click` needs an existing mashup parameter. For Next and Back, use separate buttons and
expressions such as `CurrentStep + 1` and `CurrentStep - 1`; feed the parameter back with
`--input CurrentStep=mashup:CurrentStep`. Automatic evaluation and initial output are disabled,
so that feedback waits for each click. Existing button handlers remain wired.

Repeating `set-on-click` with the same trigger, expression, input bindings and destination
parameter is a no-op: it reuses the existing expression and wiring. Repeating `message` with
the same service call, message type and text (or `--from` binding) also writes nothing;
`--on-failure` independently reuses the matching `Data_Error` error message. These retries
preserve both the entity and content sidecar byte for byte. Different arguments still add
their own wiring, so Next and Back expressions or distinct error messages remain independent.

MCP uses the same `mashup_recipe` tool: `action_label`/`cancel_label`, `field_maps` (an array of
`Property=field` strings), and `param`/`expression`/`inputs` correspond to these CLI options.
`dry_run` defaults to true; use `dry_run: false` to apply.

### Collapsible sidebars

```sh
twaco mashup recipe collapsible Acme.App.Main_MM sidebar --add-toggle --in header --tab none --apply
twaco mashup recipe collapsible Acme.App.Main_MM sidebar --toggle ptcsbutton-19 --tab outside --start collapsed --apply
```

The container must have a sibling in its parent. Keep the toggle outside the collapsing
container so it remains available to reopen it. The recipe enables expand/collapse, starts
expanded unless `--start collapsed` is given, and wires `Clicked` to `ToggleExpandCollapse`.
`--add-toggle --in <container>` adds an icon button and reuses it on an identical rerun.
`--tab inside|outside` shows the native tab with chevrons (default: outside); `--tab none`
hides it. The container services `Expand` and `Collapse` also work with `mashup on --invoke`.
Plans are read-only until `--apply`. MCP uses `mashup_recipe` with recipe `collapsible`,
`widget` for the container, and `toggle`, `add_toggle`, `in_container`, `tab`, `start`.

When `mashup add` or `mashup set` assigns `PrimaryNavMenu`, twaco counts that repository Menu's
items and raises `PrimaryNavMaxItems` if needed (catalogue default: 5). A larger explicit
limit stays intact. `menu item add` warns with the affected mashup and a fix command if its
menubar limit is too small; it edits only the Menu.

### Validating mashups

```sh
twaco mashup validate Acme.App.Orders_MU
twaco mashup validate --all --json
```

`mashup validate` reads the repository and reports what ThingWorx would load but not honour, or
what the next edit would trip over: content that is not a mashup twaco can edit, a container holding
both containers and widgets, bindings and events naming a widget, data source or call the mashup no
longer has (Composer leaves these behind when a call is removed), a binding against a catalogue
widget's contract (the wrong direction, a property it lacks, such as a misspelt expression input),
an event or service a widget lacks, a binding with several property maps, the bound service's
declared fields, and the contained-mashup drift `twaco check` also reports. It reports an advisory,
not an error, when a number or date chart axis is configured on a STRING field: the chart renders
only values that read as numbers or dates, so set the axis to `label` when that is not the data
contract. An obsolete collection cell-parameter map is also advisory, because Runtime ignores it.
What it cannot judge, extension and legacy widgets, properties and events a widget makes per
configured action, it leaves alone. It exits 1 only when it finds an error; advisory-only output
exits 0.

### Finding widgets

```sh
twaco widgets --search chart
twaco widgets grid
```

`widgets` reads the embedded ThingWorx 10.2 catalogue, so it needs neither a solution nor a
server. Search by type, Composer label or alias; name one widget to see the properties that can
bind, their base types and directions, and its events and services. `--json` gives the same data
to automation. A container with no binding contract is marked so it can be placed without being
mistaken for a bindable widget.

A word for a widget Composer has but the catalogue lacks (`gauge`, `webframe`) finds nothing, and
says so with the closest native widget: the KPI dial `ptcskpidial` for a gauge, a Link or a popup
for a Web Frame. `mashup add` names it in its refusal too.

### Reading a mashup's wiring

```sh
twaco mashup describe Acme.App.Orders_MU
twaco mashup describe Acme.App.Orders_MU --json
```

`mashup describe` answers "which services drive this page, and is anything left unset" without the
mashup's XML: the widget tree with each container's direction, the mashup's parameters, every
service it calls with what sets each declared parameter (a binding's source, `static`, or
`unbound`, which falls back to the service's default) and what runs it, then every binding and
event. It reads the sidecar `content.json` when there is one. Addresses are written as
`ui:<widget>.<Property>`, `data:<Entity>.<Service>[.<Parameter>]` and `mashup:<Parameter>`; a call
the mashup names differently from its service is `data:<Entity>.<Service>[as <name>]`, a source of
selected rows `data:<Entity>.<Service>[SelectedRows].<field>`, and the entity a shape's data source
runs on `data:<Entity>[EntityName]`. A property map after a binding's first is listed as ignored,
since the runtime applies only the first.

### Why a widget is laid out as it is

```sh
twaco mashup why Acme.App.Orders_MU toolbar
twaco mashup why Acme.App.Orders_MU container-10 --json
```

`mashup why` prints what the layout rules decide for one widget (named by id, display name or a
unique type): size, gutter, align, justify, surface, whether a row of cards is equal, and the
properties a rule sets. Each decision shows its value, the rule that made it (`size.toolbar-50`),
whether it came from the rule table or from a setting someone made by hand (which always wins),
what the mashup holds now and whether that agrees, and the `twaco mashup set` command that
overrides it. A container twaco did not record how it made (no template slot) is explained as
`inferred`: the rules' answer now, not provenance. A widget that decides nothing shows the container
it sits in. The same rules drive `mashup add`, the recipes and `mashup validate`, which reports a
template slot whose fixed size, or a row of cards that, contradicts its rule as an advisory
(`layout-slot-size`, `layout-siblings`), never an error. MCP: `mashup_why`.

### Comparing mashups

```sh
twaco mashup diff Acme.App.Orders_MU Acme.App.OrdersNext_MU --tier layout
```

`mashup diff` compares repository mashups without treating Composer's allocated widget and UUID
identifiers as a change. Widgets pair by aligning sibling types and looking through one added or
removed wrapper level when its children fit better. The wrapper is one layout difference, with
the widgets and wiring below it still paired. Sibling order counts; bindings and events pair by
both endpoints after widget IDs are paired, while calls and parameters compare without order.
A missing binding or event is one executable difference naming its widgets and services.
What Composer saves but nothing shows is not a difference: editor state (`_baseVersion`,
`isLocked`, `DisplayName`, `iconClass`, `LastContainer`), a property only one side writes at its
empty or default value, numbered chart settings past the chart's series, axis or reference-line
count, caching switched off, and the styles of widgets that no longer exist. It reports
executable wiring, layout and visual differences separately;
`--tier executable`, `layout`, `visual` or `all` selects what controls its exit status. `--json`
returns the same deterministic report as MCP `mashup_diff`.

## Moving entities to another project

```sh
twaco reproject Acme.App.Report_DS Acme.App.Reports --to Acme.Reporting           # plan
twaco reproject Acme.App.Report_DS Acme.App.Reports --to Acme.Reporting --apply
```

`reproject` changes each entity's `projectName` and, when the projects keep their files in
different folders, moves the file to the same collection folder under the other project's root.
Sidecars are filed by entity name and stay where they are. Every file changes in one transaction,
or none does. The plan also names each reference twaco resolves (templates, shapes, DataShapes,
script references it can read, mashup bindings, `twaco.toml`) that the move puts outside the deploy
order: an entity of a project that does not depend on the new one using a moved entity, or a moved
entity using one of a project the new one does not depend on, each with the `depends_on` that
allows it; a mere mention of the name is not checked. A misfiled entity, or a collection the new
project does not keep, is refused. On the server, the next deploy's import gives the entities their
new project; until then `entity status` reports them `local-changed`, which that deploy records.

## Changing a template

Pointing a Thing at a different template, a template at a different base, or adding or removing an
implemented shape changes what the entity inherits, and the platform says nothing about what it
leaves behind. `retemplate` works it out first:

```sh
twaco retemplate Acme.Boiler01 --to Acme.Boiler_TT                  # a plan
twaco retemplate Acme.Boiler_TT --to Acme.Equipment_TT --apply
twaco retemplate Acme.Boiler01 --add-shapes Acme.Alarmed_TS --remove-shapes Acme.Legacy_TS
```

The plan lists the entity and everything inheriting it, the properties, services and configuration
tables each gains and loses, the stored property values and configuration-table rows that would be
left with no definition, and the scripts, bindings, alerts and mashups that still refer to a lost
member. A loss that holds data or is still referenced is refused unless `--accept-loss`. The only
edits are the `thingTemplate` or `baseThingTemplate` attribute and the `ImplementedShape` elements,
made in place. A template that is not in the solution (a platform template) is accepted, and the plan
says its own members are not known.

## Backups before something cannot be undone

A delete is gone for good, and a forced push or deploy replaces changes the repository has never
seen, so twaco saves the server's copy first. `entity delete --apply` exports every entity it is
about to delete, and `entity push --force` and `deploy --force` export the ones they would overwrite
that hold such changes, into `.twaco/backups/<date-time>/<Collection>/<Name>.xml` with a
`backup.json` saying why. A backup that cannot be taken stops the command before anything changes;
`--no-backup` goes ahead without one. The newest 20 sets are kept, pruned only after an operation succeeds: a failed one's set stays as the record of what it was about to change.

```sh
twaco entity restore                          # the sets there are
twaco entity restore 20261002-164541          # a plan: what would be imported
twaco entity restore 20261002-164541 --apply  # import it all, or name entities after the set
```

A set is the Exporter's XML of each entity, which the server imports as it is: definitions,
configuration and permissions. It does not hold persisted property values, DataTable rows, stream
data or a FileRepository's files. A delete backup is therefore not a backup of a FileRepository's
files, which is why deleting one needs its own explicit acknowledgement. Keep `.twaco/backups/`
and `.twaco/transactions/` out of git; `twaco init --agents` adds both to `.gitignore`.

## Carrying permissions to the new entities

A rename creates new entities, and permissions set on the server at run time (who may invoke a
service, edit an entity, see it) are not in the XML twaco imports. `entity carry` copies them from
the old entity to the new one before you delete the old one:

```sh
twaco entity carry --renamed                  # a plan: which permission sets differ, nothing written
twaco entity carry --renamed --apply
twaco entity carry Things/Acme.Old.Thing Things/Acme.New.Thing --apply
```

It reads run-time, design-time and visibility permissions through the platform's
`Get...PermissionsAsJSON` services, maps every principal through the rename ledger (so a group
renamed by a prefix rename is granted under its new name, including `Organization:Group` forms),
writes only the sets that differ, reads each back, and marks the ledger entry carried. A set that
reads back different is reported as a failure, and the rest are still attempted (exit 2).
`--detail` also shows the platform's own difference count. Entities missing on either side are
reported and skipped.

## Permissions the import leaves behind

An import only adds permissions. A grant removed from the entity XML stays on the server after the
next deploy, and a principal the server already lists keeps its own allow or deny whatever the XML
says, so a deny written in the repository can be silently ignored. Deploy reports such an entity as
not kept, and says when its permissions are the only difference.

```sh
twaco permissions diff --all                 # what differs, set by set; exit 1 when anything does
twaco permissions push Acme.App.Manager      # a plan
twaco permissions push Acme.App.Manager --apply
```

`diff` compares each set the entity XML declares with the server's, through the platform's
`Get...PermissionsAsJSON` services, and names every grant the server alone has, every grant the
repository alone has, and every allow/deny that differs. Order is not a difference. `push --apply`
writes each differing set whole through `Set...PermissionsAsJSON`, which replaces the set, reads it
back, and records the baseline of every pushed entity that then matches the server, so the next
deploy needs no `--force`. A set the XML has no block for is never compared or written. A
ThingShape's `InstanceRunTimePermissions`, and a ThingTemplate's three `Instance...Permissions`
(what its Things get), are sets of their own and are compared and pushed the same way.

## A permission policy

Write who may use what once, in the project's `permissions.toml`
([Configuration](CONFIGURATION.md#permissionstoml-who-may-use-a-project)), and let twaco check
the entity XML against it. For a project that already has permissions, start from a draft:

```sh
twaco permissions init                  # print a draft for each project without a policy
twaco permissions init --apply          # write them; `permissions apply` then has nothing to do,
                                        # except what the drafts' notes name
twaco permissions init --from-helper    # the grants of the helper's tables, not the entity XML
```

A draft names each rule's roles outright and lists resources one by one; `includes` and
patterns such as `Get*` make it shorter. Roles come from the permission helper when the project
has one. An entity whose run-time block holds a deny or a principal that is not a group, or whose
visibility block denies a role's unit, is left `unmanaged`, with a note. When the helper's
tables disagree with the entity XML, a note says `apply` will rewrite them. `--from-helper` is how a matrix someone edited in the helper's mashup
comes back into the repository.

```sh
twaco permissions audit                 # every project with a policy; exit 1 on any error
twaco permissions audit --detail        # and every grant behind a finding
```

Without a server, the audit reports:

- **errors:** run-time and visibility blocks that differ from the policy; services of a `strict`
  entity that no rule names; a group or user in a visibility block (the server answers HTTP
  500); an Organization in run-time permissions; a principal `[visibility] remove` names.
- **warnings:** principals under one of the solution's projects that no entity defines, such as
  an organizational unit an Organization does not declare; rules and patterns that match nothing.
- **notes:** explicit denies.

With `--server` (and `--profile`), the audit also reads the server, and writes nothing:

- each entity's permission sets against the repository's, as `permissions diff` compares them;
- in helper mode, the helper's three tables on the server against the repository's;
- each `[[platform]]` grant and membership: what the Solution Framework's `DeployComponent` does
  on entities the project does not own, which an import cannot carry. An entry whose `requires`
  project is not on the server is skipped, with a note;
- each role's organizational unit: it must exist and hold the role's group, or the role sees
  nothing.

```sh
twaco permissions audit --server --profile production
twaco permissions push --platform                # what is missing
twaco permissions push --platform --apply        # add it, read it back; nothing is removed
```

`push --platform` adds the `[[platform]]` grants and memberships the server lacks, one at a time
(`AddRunTimePermission`, `AddMember`), as `DeployComponent` does. Those entities are shared by
every block on the server, so it never removes anything.

`permissions apply` writes the policy into the entity XML: the run-time block of each Thing, the
instance run-time block of each ThingShape and ThingTemplate, and the role principals of each
visibility block. Only blocks whose grants differ are rewritten, in the export's layout and the
file's line ending; what a block keeps stays in its order, and new principals follow in the
order of the roles. Every changed file is written in one transaction. It is refused while a
strict entity has a service no rule names.

```sh
twaco permissions apply                 # the plan: files, grants added and removed
twaco permissions apply --apply
twaco deploy --apply                    # an import adds grants ...
twaco permissions push --all --apply    # ... and only a push removes them on the server
```

A project with a Solution Framework permission helper Thing is in helper mode. The helper's
template ships in `PTCDTS.Base`, so a server with only the common blocks can have one; a project
without one is in plain mode. Nothing needs the Solution Framework itself. In helper mode the
audit also compares the helper's three tables and the columns of its two DataShapes with the
policy, and `apply` writes them, so the helper's mashup shows what the entity XML grants. A
change made in that mashup shows up in the audit; carry it into `permissions.toml`.

## Testing services as users

A permission policy says who may call what; `twaco test` checks that the server agrees. The test
users are declared in `twaco.toml`, each with its groups ([Configuration](CONFIGURATION.md#test-and-testuser-test-users)),
and share one password, the profile's `test_password`. A profile must say
`allow_test_users = true` before twaco creates an account on its server or runs a case there.

```sh
twaco users list                 # each test user: present, signs in, in its groups
twaco users seed --apply         # create what is missing; nothing that exists is changed
twaco test                       # read and check tests/*.toml, list the calls
twaco test --apply               # run them; exit 1 when one fails
twaco test dashboards --apply    # only the cases whose name, service or file says dashboards
twaco users delete --apply       # remove the test users
```

A case names a service, the test users or groups it runs as, and the status it expects: 200 for
a call the role may make, 401 for one it may not, 404 for a user who cannot see the entity at all.
A new user in no group is answered 404 by most of the platform's resources too, `EntityServices`
and `CurrentSessionInfo` included; a wrong name or password is always 401.

```toml
[[case]]
name = "a viewer reads the dashboards"
service = "Acme.App.Manager.GetDashboards"   # Thing.Service, or Collection/Name.Service
as = ["Acme.App.Viewers_UG", "nobody"]       # a group means each test user in it
expect = 200
params = { limit = 10 }
rows = 2                                      # optional, with expect = 200
first = { name = "Overview" }                 # optional: these fields of the first row
```

A case calls its service as written: one that creates something creates it, as the user it runs
as. The cases run in file and case order, so a case can clean up after the one before it. `seed`
needs the groups on the server, so deploy first; it never resets a password, and `users list`
reports a user that cannot sign in with `test_password`.

For one call by hand, `twaco call <target> <service> [<json>] --as <test user>` (or
`<target>.<service>`) signs in as that `[[test.user]]` with `test_password` (the profile needs `allow_test_users`). A user in no group
that can see the entity gets 404; a wrong password gets 401. No other account can be named.

Add `--lang <code>` to make that call in another language: `--lang de`, or a preference list
`--lang fr,de` (the first language with a localization table wins; one without falls back to
Default). ThingWorx ignores `Accept-Language` and takes a call's language only from the calling
user's stored preference, so twaco reads the test user's preference with the profile's own
account, sets it, makes the call, and puts the old one back, even when the call fails. It works
only with `--as`, so your own account's language never changes. If putting it back fails, the
error says what it was and how to restore it. MCP: `call` with `as` and `lang`.

## Application keys

An application key lets a script or another tool call the server as a user without its password:
an `appKey` header on each request, or `?appKey=` in a request's URL. It does not open a mashup in a
browser: `Runtime/index.html?appKey=...` loads the page, but the server starts no session for it and
the Runtime sends the key with none of its own calls, so every one is refused (ThingWorx 10.2).

```sh
twaco appkey create Acme.Kiosk_AK --user kiosk --expires 90d --project Acme --save default --apply
twaco appkey show Acme.Kiosk_AK --show
twaco appkey delete Acme.Kiosk_AK --apply
```

`create` plans until `--apply`. It always sends an expiration, `30d` unless `--expires` says
otherwise (`12h`, a date at midnight UTC, or a timestamp): without one the server expires a key
after a day. `--whitelist 10.0.0.0/8,127.0.0.1` limits where it may be used from. The key itself
is a credential and twaco prints it only with `--show`; `--save <profile>` writes it as that
profile file's `app_key` instead, replacing an old one and keeping the file's other lines and
permissions, and the profile file must already exist. A key that was made but not saved is not
lost: `appkey show <name> --save <profile>` reads it again. Re-importing a key's XML never changes
its expiration, so twaco creates keys through the server rather than as repository entities.
`appkey delete` is `entity delete ApplicationKeys/<name>`, with its plan and backup. A profile that holds
only `url` and `app_key` signs twaco in with the key (an `appKey` header); one that also has a
username and password keeps signing in with them, so saving a key into it never changes who it
acts as. MCP: `appkey` (create, show); delete with `entity_delete`.

## Copying DataTable rows

Renaming a DataTable creates a new, empty one: its rows live on the server, not in the XML.
`datatable copy` moves them:

```sh
twaco datatable copy Acme.Old_DT Acme.New_DT                  # a plan: the field mapping, the row count
twaco datatable copy Acme.Old_DT Acme.New_DT --map label=title --apply
```

Fields are matched by name, then by the field renames in `.twaco/renames.json`, then by `--map
old=new,...`. A source field with no target is refused (`--drop-unmapped` leaves it behind), as is
a type change, a target that already has rows (`--append` allows it) and a table over `--max-rows`
(default 100000). After the write the target's row count and rows are read back and compared. Each
row's source, tags and timestamp are not carried: the platform stamps the caller and the time.

## SQL through a Thing

A DBConnection table, or any database work a rename needs, can be run through the platform itself,
which is the only route on an instance where you have no psql:

```sh
twaco db run migration.sql                    # a plan: the Thing, the JDBC URL, the SQL
twaco db run migration.sql --apply            # one atomic script
twaco db query -q "SELECT count(*) FROM dashboards"
```

`db run --apply` imports a throwaway Thing on the built-in `Database` template with a `SQLCommand`
service, copies the project's connection, sets its password (encrypted through the platform) from
the profile's `database_password`, runs the script, and deletes the Thing whatever happens. The
script is one transaction: a failing statement undoes the whole script. Use `--no-transaction`
for a statement that cannot run in one (`CREATE DATABASE`). `db query` runs a read-only
`SQLQuery`, with the database itself set read-only (PostgreSQL), so it cannot change anything.
The password is never printed.

If a run is killed before it can delete its Thing (power loss, a closed terminal), the Thing stays
on the server. `twaco db clean` lists such leftovers and `--apply` deletes them; it touches only
names twaco generates (`ZZ.Twaco.Sql.` and eight hex digits), only on `Database` Things, and
confirms each is gone.

## Running and observing

### Platform Java API reference

`twaco javadoc search`, `class` and `service` search the public API documentation. By default
they use the cached public 10.1 documentation. To read the matching documentation shipped with a
ThingWorx Extension SDK offline, pass `--sdk <path>`, set `TWACO_SDK`, or set `sdk = "..."` in the
selected local server profile. A path may be the SDK zip, its extracted folder, or its
`thingworx-javadocs-*.jar`; the jar is read in place and `--refresh` does not apply. JSON results
keep a `jar:file:` URL and report the SDK version.

- **`twaco call <Thing> <Service> '<json>'`** calls a service now when it reads (platform
  category READ, the built-in list, a name starting Get, Query, Is, Has, Search or Find, or
  `[call] read` in twaco.toml; `--read` says so for one call). Any other service is a dry run
  that says why and sends nothing until you add `--apply`; under `Resources/*` only the built-in
  list counts. `--with-logs` then shows what the
  call wrote to ScriptLog and ApplicationLog, waiting up to 3 seconds for them. Simple
  parameters can be bare pairs, `twaco call Acme.Press.Run Count=3 Name=Acme.Robot1`: split at
  the first `=`, typed by the service's signature (numbers, booleans; text as given), and a
  name the signature lacks is refused with the closest one, because ThingWorx would ignore it
  silently. INFOTABLE and JSON parameters need the JSON object; pairs and a JSON object never
  mix. A target
  other than a Thing is written `ThingTemplates/<Name>` or `Resources/<Name>`.
- **`twaco logs ScriptLog --since 10m --level WARN`** reads a log, newest first, in local
  time. `--grep`, `--user` and `--thread` narrow it.
- **`twaco logs level ScriptLog DEBUG --apply`** changes a log's level for the whole server.
  The command prints the undo; run it afterwards.
- **`twaco config-table set Acme.Broker Settings --row Enabled=true --apply --json`**
  replaces the live table's rows and reads them back. Omit `--apply` for a plan; repeat
  `--row k=v[,k=v...]` for a multi-row table (commas inside JSON values are kept). The live definition supplies cell types
  and selects `SetConfigurationTable` or `SetMultiRowConfigurationTable`. PASSWORD
  cells must be set through entity XML / deploy or Composer because REST silently
  drops them. This edits the server only; run `twaco entity pull` afterwards.
- **`twaco config-table <Thing> <Table> --backup before.json`** saves a configuration table
  before a test that writes it. `--diff` compares it with the repository, and
  `--restore before.json --apply` puts it back. `SetConfigurationTableRows` replaces whole
  rows, so a backup is the only undo. Restore reads `GetConfigurationTableDefinition` first:
  single-row tables use `SetConfigurationTable`, multi-row tables use
  `SetConfigurationTableRows`. The plan names the service; an unreadable definition refuses
  the restore before any write.
- **`twaco settings --search <words>`** finds a subsystem setting by name or description.
  It is read-only, and password values are never shown.

## Asking the server

- **How many instances:** `twaco model resolve ThingTemplates/Acme.Pump_TT` says how many
  Things implement the template (or a ThingShape) on the server and lists the first 50
  (`--limit`), with the total always given: Things made at run time, or by another solution,
  that the repository cannot know about.
- **What an entity is made of there:** `twaco entity inspect Things/Acme.Pump01` lists its
  properties, services and events as the server has them, each with what declares it: the
  Thing itself, its template, a shape, or a platform package (`ConfiguredThing` and the like),
  and how many come from each. `--member <name>` narrows to one; `--values` adds a Thing's
  current property values, and names the properties the profile may not read.
- **Can this user call this service:** `twaco access explain ann Things/Acme.Pump01 Reset`
  answers allowed, denied or unknown, with the reasons. The run-time half is the server's own
  check (`CheckPermissionForUser`, the same rule the call would meet), with the grant it found;
  visibility is the entity's visibility grants against the user's organizations: a member of
  Administrators and the entity's owner see it whatever they say, and a deny for one of the
  user's organizations wins over an allow. A grant to an organizational unit is not resolved
  to its members, and visibility an entity takes from its template is not read: either makes
  the answer "unknown", never "allowed". The service is never
  invoked, so it is safe for any service; `twaco call --as <test user>` is the way to try one.

## Server content

- **File repositories:** `twaco repo ls`, `get`, `status`, `put`, `mkdir`, `rm`, `mv`, `push`
  and `pull` mirror Composer's Repository page. `filerepository/<repo>/` in the solution
  holds a repository's tree. `push` and `pull` never delete, and a file that differs on both
  sides needs `--overwrite`.

  In Git Bash, disable MSYS path rewriting for repository paths: for example,
  `MSYS_NO_PATHCONV=1 twaco repo put MyRepository file.md /a/b.md`, or use `//a/b.md`
  instead of `/a/b.md`. This also applies to source-control export and import `--path`.

- **Extensions:** `twaco ext list`, `show`, `import` and `remove`. `import` without `--apply`
  only has the server validate the package; nothing is installed.
- **Finding entities:** `twaco search <text>` asks the server what Composer's Spotlight box
  asks it, for text anywhere in a name or a description (`*` makes it a pattern: `*_DS`).
  `--type` narrows to entity types, given either way (`Mashup` or `Mashups`), and `--project`
  to one project. Each result is `Collection/Name`, which `twaco entity get` prints and
  `twaco export entity` writes to a file, whether or not the entity is in the repository.
  The list stops at `--limit` (100) and says when more match. `--modified-since 1d` (or a
  date, or a timestamp) lists only what changed on the server since then, newest first: what
  someone changed in Composer since your last deploy. `--sort name` puts it in name order.
- **Exports and imports:** `twaco export` and `twaco import` do what Composer's Import/Export
  dialog does, for an entity, a collection, a project or a source-control tree. An import
  without `--apply` lists what it would add and what it would replace.

### Localization tables

A solution keeps its tokens of the shared localization tables under `localization/`, one file
per table: `localization/<Project>/LocalizationTable.xml` for `Default` and
`LocalizationTable_<table>.xml` for each language, holding only the project's tokens. Other
names and flat layouts are read too, by the table name inside each file. twaco edits these files
in place, so section comments and row order survive. A file holding several tables, as an
extension ships them, is read table by table: `status` compares it and `push` imports each of its
tables alone (the other tables cut out of the bytes it sends); `pull`, `set` and `remove` edit it
table by table, leaving its other tables byte-for-byte unchanged.

```sh
twaco localization status --detail                 # each token: same, differs, local only, server only
twaco localization pull --apply                    # the server's tokens into the files
twaco localization push --apply                    # import the tables that differ, Default first; read back
twaco localization push --prune --apply            # also delete server tokens no file has
twaco localization new de --language-common German --language-native Deutsch --apply
twaco localization set Acme.App.Title --value Title --apply
twaco localization set Acme.App.Title --value Titel --table de --apply
twaco localization remove Acme.App.Title --apply   # from every table
```

A project's tokens are those named under its prefixes: the project name followed by `.`, or
`[project.localization] prefixes`. Every command but `status` plans until `--apply`. An import
never removes a token, which is why deleting needs `--prune`. A language token must also be in
Default: the server's token services refuse one that is not, although an import takes it, so
twaco refuses to push one, and a token pruned from Default is pruned from every language table
that has it. `status` exits 1 for such a token, a duplicate or an unreadable file, since each
blocks a push. Files twaco creates carry no
`projectName`: importing one with a `projectName` would put the shared table into that project.

## Releases

`twaco package` builds release artifacts from the repository, offline:

```sh
twaco package bundle --out dist/acme.xml                    # one importable XML
twaco package bundle --project Acme.Core --backend-only --out dist/core-backend.xml
twaco package source-control --out dist/acme-sc.zip         # <Project>/<Collection>/<Name>.xml
twaco package extension --project Acme.Core --out dist/acme-core.zip
twaco package extension --out dist/acme-extensions.zip      # every project, a zip of zips
```

An extension package is a ThingWorx extension zip: `metadata.xml` from `[package]` and each
project's `depends_on`, then every entity. With `--editable`, its entities stay editable once
installed; without it they are locked, as a shipped extension's are. Entity files go in byte
for byte except that one attribute. `twaco ext import <zip>` has a server validate a project's
package before anyone installs it. A zip that holds only extension zips (no `metadata.xml` of its
own) is a bundle: each package is imported in `dependsOn` order, those the server holds at the same
or a newer version are skipped, and the first failure stops the run and names what was not sent.
A plan validates packages whose dependencies are already installed at the required versions.
When a dependency needs an earlier package's planned install or upgrade, it reports
`would import after Acme.Base 10.2.0 (server validation waits for it)` and continues planning.
Only `--apply` installs those prerequisites so the server can validate their dependents.
A queued package does not satisfy its dependents until restart; they are reported as
`waits for restart (needs X)`. Versions must use numeric dotted segments, and inner zip names
must be root filenames without Windows separators or drive syntax.
A transient Windows "registering CSS resources" failure announces one retry before waiting
about three seconds, including when the retry fails.

## Updating twaco

Once a day, a command run in a terminal checks for a newer twaco release, with a two-second
timeout. When one exists, a line on stderr says so after the command's own output. These never
check:

- `twaco mcp`, `twaco update` and `twaco --version`.
- A run with `CI` set, or with stderr redirected.
- Any run with `TWACO_NO_UPDATE_CHECK=1`.

The result is cached in twaco's cache directory, so the network is asked at most once a day.

`twaco update` compares this binary with the latest release. `twaco update --apply` does this:

1. It verifies the minisign signature of the release manifest, `updater.json`.
2. It downloads the release archive for this platform.
3. It verifies the archive's signature. The signature names the archive, so the archive of
   another release cannot pass as this one.
4. It replaces the running binary.

`twaco update --apply` installs a release only when it is newer than the running binary.

The cache also records the highest version that a signed manifest showed. An old copy of the
manifest can still have a valid signature, so twaco uses that record:

- The daily notice keeps naming the newer release.
- `twaco update` refuses a manifest older than the recorded version. Try again later, or
  download the release by hand.

On Windows, a failed replacement puts the old binary back. When that also fails, the error
names the copy of the old binary, `.twaco-backup-<number>.exe`. Rename it to `twaco.exe`.

When the binary is in a directory you cannot write, such as `/usr/local/bin`, run
`sudo twaco update --apply`. A `.deb` install and an AppImage are not replaced: install the next
release's `.deb` or AppImage instead.

## Working together

- **One writer at a time.** A command that writes twaco's managed files takes a lock in
  `.twaco/`, so an agent and a person, or two agents, cannot interleave their writes: extract,
  sync, fmt, types, bundle, an applied deploy, push, adopt or `repo pull`, and `entity status
  --record`. A file you name yourself (`export`, `package`, `entity get --out`, a
  `config-table` backup) is written without it. A lock left by a crashed process is detected
  and cleared.
- **Agents.** `twaco mcp` serves most of this work to an AI agent ([MCP server](MCP_SERVER.md)),
  and `twaco guide` gives it the knowledge it needs ([Knowledge](KNOWLEDGE.md)). Write what
  you learn about the solution in its AGENTS.md or `docs/`: `guide` searches them, and the next
  agent starts from them.

## Shell completions

`twaco completions <shell>` writes a completion script for bash, elvish, fish, powershell or zsh
on stdout: every command and flag, with the descriptions `twaco` lists, and in bash and zsh the
action words too (`users list|seed|delete`).

```sh
twaco completions bash > ~/.local/share/bash-completion/completions/twaco
twaco completions zsh > "${fpath[1]}/_twaco"
twaco completions fish > ~/.config/fish/completions/twaco.fish
```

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

JSON and MCP configuration-table results include a `warnings` array; applying still replaces the rows.

`twaco doctor` reports whether optional `TWACO_SDK` and `TWACO_STRUCTURE_XSD` are set and their
paths exist. It reads the configured XSD or jar/zip with the same reader as the structure
gate, checks for `schema.xsd` in archives, and infers the platform schema generation from
Roles, PermissionGroups and MCPNamespaces (absent in 10.0, present in 10.2). Unset is
informational; a broken configured path or archive is a warning.

MCP `entity_new` refuses arguments outside the selected kind's CLI grammar, including
explicit empty lists and false switches. Pass only options accepted by `twaco new <kind>`.
Panel recipes preserve existing CRLF when adding or replacing managed CSS; only whole,
trimmed marker lines delimit a managed block.

`config-table set` replaces all rows. Its plan and apply warn for valued columns omitted
from every supplied row, columns supplied in some rows but omitted in others (those cells
are cleared), and existing rows omitted from the replacement. With a primary key, dropped
rows are identified by that key; without one, the warning reports a reduction in row count.


## Build a mashup from a page spec

Write a [page spec](PAGE_SPECS.md) with the mashup name, template and authored node IDs, then:

```sh
twaco mashup new Acme.Alerts_MU --spec alerts.page.yaml
twaco mashup new Acme.Alerts_MU --spec alerts.page.yaml --apply
# Edit src/Acme.Alerts_MU/page.yaml, then review and apply the rebuild:
twaco mashup build Acme.Alerts_MU
twaco mashup build Acme.Alerts_MU --apply
```

Use `--project <name>` on new in a multi-project solution. Add `--json` for structured plans.
MCP equivalents are `mashup_new` with `spec` and `mashup_build`; both plan unless `dry_run:false`.
Commit page.yaml and .page-baseline.json with the XML and mashup sidecars. Build keeps hand
edits where generation is unchanged, merges independent edits, and reports competing changes
with the widget/property and spec line. Conflicts write nothing; reconcile the edits and plan
again. Existing mashups can adopt only specs whose generated values already match their current
values. All local output files apply together under the workspace lock; deployment is separate.


Page specs support page headers with actions, grey toolbar bands and spacers, equal KPI rows,
cards, filter panels with Apply/Reset footers, inline or contained tabs, line/bar/pie charts,
date ranges, dropdowns, text fields, grids and local pagination. Grid columns can use bare
field names (`columns: [Name, Count]`). See the [element reference](PAGE_SPECS.md#element-reference)
for one example of each. These elements reuse the command recipes, templates and native
widgets, with layout from the pinned v1 rules. Widget IDs keep stable hash suffixes in a readable
four to six digit range; old ID-policy baselines require their compatible twaco version.


Native page elements include `link`, `image`, `icon`, `divider`, `checkbox`, `radio`, `toggle`,
`textarea`, single `date_picker`, `value_display` and parameterised `embed`. Charts support
pie/combo/pareto/waterfall alongside line/bar. Expression data items provide typed inputs and
bindable outputs; `events_router` merges typed input bindings; event `navigate` shares popup/page navigation recipes. Use `pagination` with
`mode: server` to keep service-driven pagination wiring. Derivation recognises native collection
bindings, unbound controls, Items-based tab labels and KPI dial layouts. See the
[native controls and wiring reference](PAGE_SPECS.md#native-controls-media-and-wiring) for fields,
command equivalents and deliberate raw-widget limitations. All observations are offline.

Native page elements include `link`, `image`, `icon`, `divider`, `checkbox`, `radio`, `toggle`,
`textarea`, single `date_picker`, `value_display` and parameterised `embed`. Charts support
pie/combo/pareto/waterfall alongside line/bar. Expression data items provide typed inputs and
bindable outputs; `events_router` merges typed input bindings; event `navigate` shares popup/page navigation recipes. Use `pagination` with
`mode: server` to keep service-driven pagination wiring. Derivation recognises native collection
bindings, unbound controls, Items-based tab labels and KPI dial layouts. See the
[native controls and wiring reference](PAGE_SPECS.md#native-controls-media-and-wiring) for fields,
command equivalents and deliberate raw-widget limitations. All observations are offline.

## Build a page from a spec

Write a YAML page spec with `version: 1`, `rules: v1`, a page name, template,
data services and slot elements. Start with the [worked examples](PAGE_SPECS.md#worked-examples).
Services resolve from your local solution; building needs no server.

```sh
twaco mashup new Acme.Alerts_MU --project Acme --spec alerts.page.yaml
twaco mashup new Acme.Alerts_MU --project Acme --spec alerts.page.yaml --apply
twaco mashup build Acme.Alerts_MU
```

Creation copies the spec to `src/Acme.Alerts_MU/page.yaml`. Edit it and plan another build;
add `--apply` to write local changes. Commit the spec and `.page-baseline.json` beside the
mashup sidecars. Builds retain independent hand edits and report conflicts without writing.
Use your normal deploy workflow after reviewing the generated files. MCP offers the same
operations through `mashup_new` (`spec`) and `mashup_build`, with `dry_run: true` by default.


Reusable page components live in the binary and in `twaco/components/*.yaml` in a solution.
Use `twaco components list` / `show <name>` to inspect their kit source, typed props and tree.
Specs use `component: {use: section_card, id: inputs, title: Inputs}`; commands use
`twaco mashup recipe component Acme.Page_MU section_card center --set id=inputs --set title=Inputs`.
Recipes plan by default. MCP exposes `components` and the same `mashup_recipe` path.

`twaco mashup spec Acme.Page_MU --out adopted.page.yaml` writes a page spec offline. It refuses
to replace the spec or the `page.css` beside it; `--force` replaces both. A mashup
built from a spec returns its own `page.yaml` while it still matches its baseline, and with the
hand-edited widgets named when it does not. Any other mashup gets a readable YAML spec of
elements (rows and columns with sizes, grids with columns, charts, buttons, filter and side
panels, tabs, collections, services with their bindings and triggers); widgets without an element
become `widget:` nodes holding only the properties that differ from the catalogue. The report
counts nodes written as elements against raw nodes by type and says what it left out (styles,
custom CSS, bindings a spec cannot express). Build the result to review a plan before adopting
it. MCP `mashup_spec` returns the same report. See [Page specs](PAGE_SPECS.md#deriving-a-spec)
for the mapping and its limits.

Building the derived spec adopts the mashup: `twaco mashup spec Acme.Page_MU --out
src/Acme.Page_MU/page.yaml`, then `twaco mashup build Acme.Page_MU` plans no change, and
`--apply` records the baseline (which keeps every widget id). If something still differs the plan
lists each JSON path with the mashup's and the spec's value and the spec line to change. See
[Adopting an existing mashup](PAGE_SPECS.md#adopting-an-existing-mashup).

Master specs set `page.kind: master` and place exactly one `page_host: {id: host}` in a slot.
`twaco new mashup Acme.Master_MM --spec master.page.yaml --apply` creates a target mashup
with the same master-root defaults as `--master`. Native `menu_bar` represents `ptcsmenubar`;
its properties and bindings use `props`. `page.props` carries mashup-root properties such as
`WindowStyle`, `Favicon` and `Font`; `page.root.props` addresses the root container.
`mashup spec` derives masters and an untouched spec adopts them without changing existing bytes.
Ordinary pages still use `page.master: Acme.Master_MM` and `page.use_master_theme: true`.
See [Master mashups](PAGE_SPECS.md#master-mashups-and-page-hosts). Coverage is offline.

Page-spec side columns use full-bleed kit structure with the gutter on the content area.
Filters share a title row, reserved collapse-tab space, grey background and vertical divider.
Trend values sit together below their caption. V1 charts use compact top legends, hide
single-series legends by default, and retain pie labels; filled grids omit the outer bottom
frame. Explicit chart props and `legend:` override these defaults.

Navigation accepts `selected: Details` and grouped items such as `{label: Details, indent: 1}`.
Generated collection cells add `image: Image` and
`status: {field: Status, state: Acme.Status_ST}` alongside title/dial roles. The built-in
`nav_menu` and `collection` components expose the same options through `recipe component`.
See [the page-spec examples](PAGE_SPECS.md#side-columns-navigation-and-generated-cell-roles).
The clean preset's Acme A golden covers white rounded cards, soft shadows, a grey page and
Inter. These checks are offline; visual rendering remains for live review.

Page-spec side columns use full-bleed kit structure with the gutter on the content area.
Filters share a title row, reserved collapse-tab space, grey background and vertical divider.
Trend values sit together below their caption. V1 charts use compact top legends, hide
single-series legends by default, and retain pie labels; filled grids omit the outer bottom
frame. Explicit chart props and `legend:` override these defaults.

Navigation accepts `selected: Details` and grouped items such as `{label: Details, indent: 1}`.
Generated collection cells add `image: Image` and
`status: {field: Status, state: Acme.Status_ST}` alongside title/dial roles. The built-in
`nav_menu` and `collection` components expose the same options through `recipe component`.
See [the page-spec examples](PAGE_SPECS.md#side-columns-navigation-and-generated-cell-roles).
The clean preset's Acme A golden covers white rounded cards, soft shadows, a grey page and
Inter. These checks are offline; visual rendering remains for live review.
