# Changelog

All notable changes to twaco are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.84] - 2026-12-01

- A failed CLI `--json` command prints one JSON value on stdout: its own result, or
  `{"ok": false, "exit": N, "error": "..."}`. This covers usage errors and a missing solution.
- MCP push and deploy refusal and failure advice names MCP tools and arguments, not CLI
  commands and flags.
- MCP read-only `status` refuses an unreadable entity file, as the CLI does, instead of
  returning a partial result.
- CLI `adopt --json` uses the MCP report shape. `changed` and `new` are arrays of objects, and
  the report gains `reverts`, `unmatched_services` and `services[].compared_with`. `--detail`
  adds `differences`. MCP `adopt_apply` returns the full report beside the apply result.

## [0.1.83] - 2026-12-01

- Mashup parameter add refuses a name that matches a root or container property of its widget
  type. Remove keeps the root property, and a type change drops the old default value.
- Entity delete guards FileRepositories derived from a template. A transaction or rename that
  cannot write its journal reports what it installed. An unreadable journal is refused, not read
  as empty. An empty dependency reply is refused, not read as "no dependents".
- Sync keeps a script for a service whose code is empty. `repo` treats hidden files the same way
  in every command, and refuses a path that leaves the repository or names its root.
- The server client checks the HTTP status before the charset. It leaves out an error body that
  declares another charset, is not valid UTF-8 or holds a NUL byte, also on file downloads.
  DELETE sends the XSRF header, and every JSON GET sends `Content-Type` and `X-Requested-With`.
  Errors name their HTTP method. A forced push runs the project check, and a push read-back that
  cannot be read reports that.
- A reply without rows is refused, not read as empty, in access `explain`, the building-block
  check and the repository listing. An empty repository listing reply still means none.
- MCP `adopt_apply` lists only the steps that wrote something under `applied`, and the others
  under `not_applied`.
- `adopt --apply --json` prints one JSON value. The CLI and MCP list applied, conflict, kept and
  skipped steps the same way. MCP `adopt`, `adopt_apply`, `handoff` and `widgets` refuse paths
  outside the solution.
- An entity delete or carry plan with a refusal or a failed entity exits 2 and reports
  `ok: false`. A rename whose verification fails reports `ok: false`. MCP `deploy` names the
  backup folder on every result.
- `call` plans without a profile, and names a bad target before a missing profile.
- `deploy --json` gives the same result as MCP `deploy`: failed scripts, not-kept entities, data
  loss and post-import calls. Plan decisions are kebab-case words, and the network key is
  `network`.
- Push and deploy refusals give one `reason` word, such as `server-changed`, in the CLI and in
  MCP. CLI JSON no longer holds Rust debug text.
- MCP `check` with `live: false` no longer skips a live gate that `[gates] live = true` sets.
- MCP `deploy` failures carry `error`, and a dry run lists `imported`, `kept` and
  `changed_by_deploy_step`.
- Parse-failure messages from the server pass through credential redaction.

## [0.1.82] - 2026-12-01

- Redact credentials shorter than 4 characters as whole tokens. Refuse an HTTP success body over
  1 GiB and any other body over 1 MiB.
- Run hooks, the type compiler and extension builds in their own process group (a job object on
  Windows) with a deadline. A timeout or a failed wait stops the whole group. Add
  `package.build_timeout_seconds`, default 1800.
- Strip `TWACO_` and `TWX_` variables from the extension build environment. Build errors redact
  known credential values, also when the output limit cuts a value.
- Outputs are create-only unless `--force` is given: `export xml --out`, `repo get --out`,
  `entity get --out`, `docs --out`, `mashup spec --out`, `bundle --out`, `init --write`, package
  output and extension scaffolds. IntelliJ files are replaced atomically. The MCP `bundle` tool
  gets an `overwrite` field.
- Replace existing agent-file blocks and MCP configs with a whole-file atomic replace. An agent
  file that changed since planning is refused. MCP config backups are created with the config's
  permissions and never overwrite an earlier backup.
- `repo move` moves without replacing the target. `repo move` and `repo remove` take the
  workspace lock and refuse a mirror path that leaves the mirror or passes through a link.
- `ext new`, `ext add` and `ext deploy` share the workspace lock. A failed run keeps what it wrote
  and names the files, and never rolls back over other edits.
- `network list` reports unreadable, empty and nameless files in the Networks collection, in the
  CLI and in a new MCP `failures` array. Graph and template-chain walks visit each node once.
- Discovery keeps file paths that hold `: ` intact in unreadable-file reports.
- Add `scripts/hooks/pre-push`, which refuses a push that is behind `origin/main`.

## [0.1.81] - 2026-11-27

- Add multi-event subscriptions with stateful and distributed settings. Impact, trace, inspection
  and rename follow their event lists. Read-back accepts a single-node server clearing distribution.
  Deploy reports advisory structure findings, including invalid subscription attributes.
- Set property data-change modes and numeric thresholds on Things, ThingTemplates and ThingShapes.
- Add and remove DataShape fields with their `fields.json` sidecars in one transaction. Removal
  reports references and refuses shapes used by DataTables or Streams.
- Configure `mashup add ptcstabset` with tab names, style and width. Repeated horizontal placement
  of filling widgets reuses the row, and the plan shows its container tree.
- Show Composer's allowed widget values and labels. `mashup set` and `mashup bind` with
  `literal:<value>` check select options. `--force` permits a custom value.
- Write `rename --sql-dir` migrations outside the solution after the rename commits. A failed write
  returns the migration text and destination for manual recovery.
- Generate legacy-widget migration rules from Composer 10.2. `mashup migrate` identifies each
  rule's source, including twaco's gauge, LED display and configured menu equivalents.
  Migration preserves shared widget and layout properties. Mashup copies accept `Mashups/<name>`
  as the source.
- Derive friendly grid `columns:` when the recipe reproduces the stored grid, and carry native
  `column_config:` for custom configurations.
- Read extension widget contracts from IDE TypeScript and compiled decorators in
  `widgets --platform` and `widgets --webapp`.

## [0.1.80] - 2026-11-26

- **Page specs: native navigation, grids and dynamic containers become elements.** `navigate:`
  keeps navigation identity, parameter snapshots and event wiring; grids carry `column_config`
  verbatim with selection and editing fields. Dynamic `mashup_container:` names and parameters
  use runtime bindings, and `dynamic_panel:` keeps both named panes and collapse settings.
  Shapes accept inline fill and unfilled style objects. Existing native properties and styles
  survive derivation and fresh builds.
- `mashup migrate` and MCP `mashup_migrate` plan offline legacy-widget replacements using
  Composer 10.2 mappings, report dropped properties, and apply atomically.
  Widgets with no migrator are kept as they are and listed; they never block the rest.
- MCP `widgets` can refresh `.twaco/widgets.json` with `platform: true` (GET only, optional
  `profile`) or a local `webapp` folder, using the same workspace lock as the CLI.
- Page adoption aligns bindings that use Composer's legacy property names, retaining the
  original entity bytes and binding IDs.

## [0.1.79] - 2026-11-25

- **Page specs: the last offline kit pages copy executably, and `shape:` is an element.** A gadget
  derives as `kind: gadget` with `gadget_size` and builds a gadget entity with its widgets in the
  mashup root; a call to a service its entity dropped derives with `unknown_service` (parameter
  base types) and is kept as found on an as-built page, with a note; a binding that stored another
  parameter type than the service declares carries `param_types`. A function that stores no
  position (`Left`/`Top` null) keeps none, a binding into the root widget is stored in the
  `Mashup` area, and adoption reads a missing `TargetPropertyType` as `property`. The `shape:`
  element covers the outline, fill and unfilled styles, corner radius and dynamic fill range;
  `mashup spec` derives a raw shape as the element when each of those is a plain value (state
  formatting and position stay in `props`).

- **Page specs: copies of the offline kit pages lose less.** A call keeps a stored `APIMethod` other
  than `post` (`method: get`); a section that names an entity and calls nothing is kept
  (`empty_sources: [Things_Acme.Thing]`); a Network is a data source (`entity_type: network`, with
  `GetNetworkConnections` built in) and a Wiki Thing knows `GetWikiPages`. `GetProperties` takes
  `useWebsockets` and `showSubscriptionMsg`, and `SetProperties` is a known runtime service whose
  parameters are the Thing's properties. The field types a binding reads from a built-in service's
  unshaped rows are carried (`field_types: {Level: NUMBER}`, `NUMBER:field` when the stored kind
  is not the usual one), and `GetProperties` fields are `Property` bindings. A bare expression
  keeps its stored text, a mashup template derives as `kind: template`, a property the source
  binds that Composer 10.2 does not list as a target is a warning on an as-built page, and
  adopting a gadget no longer stops on its entity type. `mashup diff` reads a root parameter without
  aspects, a mashup-parameter binding without a source type, `STRING` against a name type, and
  legacy property names (`CollapseByDefault`) the way Composer does.
- **Page specs: copies keep alignment and pane heights, state formatting is carried, `widget:`
  nodes take events.** A derived spec now states `align-items` and `flex-wrap` on rows and columns
  that differ from the build's `stretch` and `nowrap` (a copy of a `flex-start` header no longer
  stretches), and a tab pane that holds a chart states its own `flex-min-height`, which the build
  keeps instead of raising it to 240px. State formatting snapshots (`ShapeFormatter` and the like)
  are carried verbatim in `props`: the 46 "state formatting snapshots are not carried" notes are
  gone. A binding into a mashup-root property such as `StyleTheme` derives as `to: page.StyleTheme`.
  `widget: {id, type, props, events, children}` takes the widget's events (`on: Changed`, checked
  against its contract); a wrong event or service is refused with `did you mean`, so is a widget
  type one letter from a catalogued one. `twaco widgets <type>` prints what its `widget:` node
  takes, and PAGE_SPECS.md has a section on it.
- **`widgets --platform` and `widgets --webapp <webapp folder>`: contracts for legacy and extension
  widgets.** Both read the installation's widget files (`Common/mashup-common-widgets-shared.js`,
  `-builder.js`, `widget-meta-values.json` and each extension's `*.ide.js`; `--platform` fetches
  them by GET, `--webapp` reads a folder) with the JavaScript parser, without running them, and write
  `.twaco/widgets.json` with the platform version and fetch time. The last `return` of each
  definition function is read, a name bound to a literal stands for it, webpack dev-mode `eval`
  modules are opened, and `translate("key")` is its key; a widget built any other way is listed as
  unknown with the reason, never guessed. With a cache, `twaco widgets tree` describes the legacy
  contract instead of "unknown (legacy widget ...)", and `mashup validate`, `check` and the page
  specs judge such widgets' properties, events and services. The embedded catalogue still wins
  for the widgets it has and is the offline default; without a cache nothing changes.
- `scripts/generate_widget_catalog.mjs` reproduces the committed `catalog.json` again: the
  progress tracker's removed `CurrentStepMashup` default moved into the overlay
  (`remove_defaults`), and a duplicate `Icon` key the text field's entry carried is gone (its
  `target` flag, which the overlay declares, now holds).
- **Breaking: `call` now needs `--apply` for writes.** `twaco call` used to run anything at once
  (`Resources/EntityServices DeleteDataTagVocabulary` deleted on the spot). It now runs only a read:
  a service whose platform category is READ or QUERY, one on the built-in read list, one named
  Get, Query, Is, Has, Search or Find, one `[call] read` in twaco.toml lists, or one called with
  `--read`. Under `Resources/*` only the built-in list and `[call] read` count; the name prefix does
  not. Any other call is a dry run: exit 0, nothing sent, `{"called": false, "dry_run": true,
  "reason", "would_call", "params"}` with `--json`. `--apply` calls it. A real call's `--json`
  output is unchanged (the bare result). MCP `call` shares the classification, says `called: false`
  and the reason, and `read_only` can now be `category` or `name`.

- `mashup spec` no longer calls a page "edited by hand" after a build that kept no hand edit and
  wrote nothing: that build refreshes the digest the spec check compares against.
- A contained mashup's own properties (`ResponsiveLayout`, the editor's and twaco's managed ones)
  are no longer reported as orphan contained-mashup parameter values in `cell_notices`.
- A page spec's `root:` carries the root container's stored styles (`styles:` or `style:`), so a
  fresh copy keeps them and derive no longer says "style properties not carried" for it; a
  `{bind: ...}` on a root prop is written as a binding like on any widget.
- `mashup spec` names stored parameter definitions of contained mashups and navigations that a
  build refreshes from the target mashup ("refreshed the stored parameter definitions of X from
  Y: added A, B"). A copy also warns when a PermissionGroup gives the source design-time or
  run-time access the copy lacks.
- A build plan lists as `changed` only widgets whose own properties or child order change, not
  their ancestors.
- Services every Thing, ThingTemplate and ThingShape has (`GetProperties`, `GetPropertyValues`,
  `GetImplementingThingsWithData`, `QueryImplementingThingsWithData`...) resolve for data sources
  without `types --platform`, with the parameters and result types the 10.2 platform declares;
  a dynamic source on a ThingShape or ThingTemplate resolves a service only an implementing Thing
  declares. The "not visible" error now names the templates and shapes twaco could not see.
- Page derive renames the legacy property names the Composer migrates on open (`CollapseByDefault`
  to `Collapsed`, `Href` to `LinkURL`...) with a note, keeps a stale name whose new name is set,
  and `mashup check` reports a binding to an old name as the advisory `migrated-property`.
- A collection's `Event:<field>` source, a contained mashup chosen at run time, and a result
  field the service's DataShape lacks no longer stop a page build: they warn instead.
- Comment prose rules skip commented-out code: a comment or run of comment lines that parses as
  JavaScript statements is no longer judged as prose (no more "one sentence, two instructions"
  or "4 nouns in a row" on a disabled statement). Prose that only contains code words is still
  checked.
- `ext import --apply` compares the package version the server lists semantically, so a server
  that normalises `1.1` to `1.1.0` no longer turns a successful import into an error.
- `import` plans and applies check each imported Project's `dependsOn` first: an extension that
  is not installed (or installed older than required) and a project that is neither in the
  import nor on the server are refused before anything is sent, each one named, instead of
  an HTTP 406 at the end of an apply.
- `entity delete` retries a Project delete that fails with "contains N other entities" after
  all other deletes, up to three times a few seconds apart, and says so if it still fails.
  Projects that depend on each other (a cycle inside the delete set) have their `dependsOn`
  cleared by an import before they are deleted; the plan says so and a project that was not
  deleted gets its original `dependsOn` back. A project outside the set that depends on one
  inside is still refused by the server, and the error is reported.
- Data and model tag vocabularies (`DataTags`, `ModelTags`) are known to `entity status` (no
  more "twaco does not know the collection"), so `init --from-server --missing` adopts them,
  and `entity delete` removes them with `DeleteDataTagVocabulary` / `DeleteModelTagVocabulary`.
- `init --from-server` reads the property values of each Thing that has any a second time
  after a short pause. Things whose values moved between the reads (a timer or logger
  simulates them) are proposed as `[[server_owned]]` with `parts = ["property-values"]`, so
  they no longer read as server-changed minutes later.

- `init` now selects the new `platform-v1` lint preset: adopted scripts keep their formatting,
  code order and comments, while parse failures and script traps still block. Existing preset
  behaviour and the `checks-v1` default without `[lint]` are unchanged.
- Configuration-table copies with only different field ordinals no longer produce a note;
  other metadata differences still report as before.
- Menu button `MenuMaxWidth` and menu bar `MaxWidth`/`SubMenuMaxWidth` retain runtime CSS size
  text such as `auto` through page derivation, builds and mashup property edits.

- Page derivation keeps raw container subtrees, static template and shape services, reset
  events and legacy binding types in fresh copies. Derived tabs retain their container ids;
  pinned pages resolve generated id collisions and accept distinct ids sharing a number.
  Mashup diff treats binding property-type casing consistently with adoption.
- Legacy widget type ids (`tree`, `collection`, `container`, `label`, `button`...) are no longer
  aliases of the modern widgets: `twaco widgets tree` says it is a legacy widget outside the
  catalogue, and a legacy widget on a page keeps its own events. `mashup add` still takes the
  everyday words (`button`, `label`, `container`), places the modern widget and says which.
  `init --from-server` writes the permission kinds the server exported (`<Create/>`...) instead
  of empty blocks, and leaves out the project dependency that would close a cycle (the edge whose
  entities name the fewest of the other project's, with a comment and a note); the cycle error
  names a real path and the edge to remove.

## [0.1.78] - 2026-11-25

- Page builds name spec nodes and source lines in widget diagnostics, report retained edits to
  managed custom.css and refuse competing stylesheet changes. The page content height floor
  follows the template's content slot even after it is renamed, including master page areas.
- Mashup property edits and additions note literal `//Thingworx/` URLs from the Git Bash
  workaround. Page-spec help describes page.css, and push/deploy conflict advice names the
  entity diff and pull commands before suggesting a forced overwrite.

- `twaco call` takes bare `name=value` parameters after the service, typed by the service
  signature, and refuses a name the signature lacks (ThingWorx ignores it silently) with the
  closest one. Plain `twaco fmt` formats only the files changed against HEAD plus untracked
  ones and counts the rest; `twaco fmt --all` formats everything, `--check` still judges all.
- Page-spec round trips accept horizontal image positions and case variations in catalogue
  options, omit read-only props, bind numbered chart sources, and retain legacy container
  children and navigation parameter cache order/defaults. Extension wiring is carried with an
  unchecked-contract warning, including recipe triggers; external navigation targets warn
  instead of refusing the page. A data call's `fixed:` keeps the static value of a parameter that
  a binding feeds, and a master's claimed root id is applied before nodes are placed, so a row
  can keep the template center's id.
- Remove the false-positive indexed InfoTable rows lint; indexed reads work on 10.2.1.
  Keep the confirmed `const` loop warning concrete and catch unsupported `for...of`
  syntax offline. Entity pushes report each advisory reference once.
- Complete the ThingWorx 10.2 CDS catalogue from the 10.2.1 runtime bundle: 215 CDS
  icons, including the AI icons (the bundle's 216th name belongs to `chat-panel`).

- Fresh mashups built from derived page specs keep parameter defaults, root styles and layout
  flags, custom widget ids, empty bound-label text, native session/user-extension data, mashup
  events and services, and navigation return/geometry bindings. Semantic diff follows reordered
  function widgets and ignores duplicate identical bindings and Composer migration/cache metadata.
  Adoption and build share hand-edit comparison and name changed properties. Copy names override
  `page.name`; no-op builds say `nothing to write`; conflicts locate `text`, and spec export creates
  missing output folders.
- New entity pushes refuse a missing server Project before importing. Read-back diagnostics
  count template-provided additions separately from changes to authored content.
- Mashup derive notes itemise actual losses, distinguish stale styles, and recognise carried
  wiring despite Composer metadata. Copies warn about direct and PermissionGroup visibility,
  including copies built from a spec (the old `page.name` names the source). Static contained-widget properties no longer warn
  as orphan parameters.
- Comment noun lint recognises participles, conjunctions and camelCase identifiers. Permission
  comparisons ignore live-only built-in Group membership grants absent from exported XML,
  preserving explicit drift and those defaults during other permission updates. Recovery
  hints include complete entity commands.

## [0.1.77] - 2026-11-24

- Mashup adoption accepts service result fields bound to mashup parameters, legacy contained
  mashup contracts, platform or declared server-provided result DataShapes, collection global
  properties and menu-button item wiring. Missing result DataShapes and orphan contained
  parameter values warn while keeping adoption bytes. Derive keeps parameter descriptions
  through a new long form and places logout and confirmation functions beside the layout.

- Adoption fidelity on a real solution: bindings written by an older Composer (lower-case property types, no
  `SourceDetails`) match what a build generates and keep their bytes; defaults the source does not state
  (`CustomClass`, `TooltipField`, empty function-widget inputs) and numbers stored as text are no difference;
  function widgets pair with their own kind whatever their order against the layout, so expression and router
  ids are kept; navigation parameter defaults and order are ignored; an as-built page names a navigation
  function as the source does, carries wiring to widgets the catalogue does not know, accepts a binding
  stated twice and a formatter threshold (`TargetFormat_thresholdMin`), and a call without an entity no longer
  precedes the call of its ThingShape that names one. Derive emits `null` for an events-router input that is
  not bound.
- v1 pages scroll once, in the mashup root: the page container takes `overflow: visible` (masters keep their
  page host's own scrolling). A spec returned without a file (`mashup spec` without `--out`, MCP
  `mashup_spec`) no longer references `page.css`; the report carries the stylesheet text instead.
- Derive and adoption from a second real solution: dynamic ThingShape data sources (`entity: {bind: ...}`)
  derive with their events and bindings and rebuild; scalar binding mismatches that ThingWorx coerces bind
  with a warning instead of a refusal (`mashup bind` and page specs; tables stay refused); derive no longer
  emits what its own build refuses (non-numeric text for a number, events on unlisted services, references
  to navigation functions, unknown legacy widgets), and says what it left out; an as-built page builds
  unknown-type `widget:` nodes verbatim, claims bindings and events by their endpoints, and keeps
  non-responsive containers, positions, root style and expression flags; `mashup new --spec` picks the
  project from the mashup name's prefix in a multi-project solution.
- Template-filled Thing values and reporting configuration pass import read-back verification;
  push and deploy record the actual server baseline. Push failures name diff, adopt and force recovery.
- Push plans warn about discarded permissions on inherited services and read-back explains the cause.
- Entity renames update schema-owned configuration selectors, count review references, and report
  failing gates and missing database choices together.
- Grid page-spec columns support editable textfield/textarea editors and whitespace preservation;
  recipes enforce Composer's field types and whitespace rules. Root help highlights `new thing`.

- Entity drift ignores server-rewritten ordinals only in stored property infotable DataShapes;
  comparison hashes are now v14, so older baselines need recording again when both sides agree.
- Prose lint recognises common conjunctions, adverbs and verbs in suspected noun runs.
- Missing permission policies point to embedded help and `permissions init`; permission diffs explain
  built-in group service grants absent from server XML and skip disabled Things with a clear note.
- Configuration-table copy differences are informational offline evidence rather than a prediction
  that the server will discard the copy. Mashup-only deploy plans call out project hooks that still run.
- The guide covers Kafka startup order, leftover portable PostgreSQL and account lockout effects on app keys.

- Page specs carry a mashup's look: `mashup spec --out` writes its custom.css sidecar to `page.css` and each
  widget's stored styles as `styles:`, and a build (new or existing) writes both back verbatim. A v1 page
  container's minimum height now counts its rows' margins, padding and measured widgets, so the page scrolls
  only in the mashup root.
- Test runs use cargo nextest in CI and document quick and changed-file selections for local work.
- Page specs accept every platform built-in theme (Base, Composer, Legacy Styles, PTC Convergence and its
  Green Accent). Token presets paint the whole page through an inline mashup style instead of framing it in
  white; v1 side columns no longer trip twaco's own wrapped-content advisory; display-size labels get room
  for their glyphs and stop scrolling.
- Page-spec round trips: a rebuild right after adopting a mashup reports no hand edits; a refused plan
  reports `files_state: refused` and no files; fresh builds keep a derived spec's widget ids; bound labels
  keep their design-time text; derive notes name each container whose styles are not carried and each
  unsupported binding; duplicate YAML keys and non-numeric sizes on as-built pages are refused in twaco's
  words; `mashup new --from` warns when the source's visibility permissions are not copied.

## [0.1.76] - 2026-11-23

- `fmt` orders set members, including group and role members, deterministically.

- Page specs support master mashups through `page.kind: master`, native `page_host` and
  `menu_bar` elements, and mashup-root `page.props`. Derive/adopt keeps IDs and existing bytes;
  fresh builds preserve target mashup type and master-root properties using the command master
  defaults. Ordinary pages still attach through `page.master`. Masters require one page host.

- Page specs preserve service completion refresh chains, failure handlers and every source when
  several calls bind to one property. Events accept `<data>.done` / `.error` and `show` for a new
  `status_message` element; `page.bindings` adds explicit source/target pairs. Native `rich_text`
  exposes content, read-only mode, toolbar, font size and existing sizing controls. Derive recognises
  both elements. Commands use the same `mashup on`, `bind`, `add statusmessage` and `add ptcsrte`
  paths; numeric rich-text font sizes also work through `add` and `set`.

- `mashup spec` then `mashup build` adopts a mashup nobody built from a spec without changing it:
  the page root maps onto the template's root (no extra container level), widget, wiring and data
  ids are kept (recorded in the baseline), and the spec carries what the mashup has (custom classes,
  margins, wrap, sizes, scrolling, display names, properties the catalogue does not list, master).
  A derived spec on a page without v1 markers is `layout: as-built`. Adoption conflicts list each
  JSON path with both values and the spec line; `mashup spec` notes itemise the bindings, events and
  properties it left out; derived specs always compile (numeric font sizes, contained mashups);
  `mashup build --json` reports spec errors as a JSON error object that names the spec file and the
  key's line; a plan says it would write the baseline.
- `mashup diff` (also MCP `mashup_diff`) pairs bindings and events by both endpoints, reports
  missing wiring with widget display names/types and service names, and looks through one extra
  container wrapper without cascading differences into its children. Wiring order is ignored;
  each added or removed wrapper counts once as layout.

- V1 page specs and command recipes share full-bleed side columns, reserved filter headers,
  visible filter dividers, left-aligned trend figures, compact chart legends, pie value labels,
  inside bar values and grid row framing. Band text centres vertically; legacy output stays unchanged.
- Navigation menus accept initial selection and indented items. Generated collection cells add
  image and StateDefinition status roles, also available through built-in command components.
- The clean preset styles card corners/shadows and page background/fonts, with a synthetic Acme A golden.

- Page specs add native links, images, icons, dividers, boolean controls, text areas, single dates,
  value displays and contained mashups, plus typed expressions, events routers and navigation
  events. Pareto and waterfall charts share the chart recipe; schedule charts explain their nested data requirement.
  Derivation recognises more kit variants and reports deliberate raw-widget limitations. Coverage
  JSON always includes `raw_types`, including an empty map for pages without raw widgets.

## [0.1.75] - 2026-11-23

- Page-spec blocks with large values grow without a height cap; ticker bands use a full-width row.
- Design tokens reach recipe cards, bands, sections, panels and page surfaces, preserving convergence values.
- Creation plans suggest the accepted `deploy --only-projects` flag.
- Document the page-spec wireframe workflow and add the searchable `page-specs` guide topic.
- Add design token YAML files and convergence, clean and brutalist presets; generate native
  StyleTheme props with `new theme --tokens` and inspect them with `mashup tokens` (also MCP).
  Specs and command styles share token resolution. Theme variable names reject camelCase.
- Add token shadows, radii and borders, brutalist block defaults, block value sizes and full-row
  band labels; retain explicit tokens when deriving specs.

## [0.1.74] - 2026-11-22

- Add embedded and solution YAML page components with typed props, composition, kit provenance,
  offline data contracts, `components list|show`, and shared `mashup recipe component` authoring (CLI/MCP).
- Add offline `mashup spec` (CLI/MCP): a mashup built from a spec returns its `page.yaml`, naming
  the hand-edited widgets when it no longer matches its baseline; any other mashup gets a readable
  YAML spec of elements (rows, columns, grids, charts, panels, tabs, collections, services with
  bindings and triggers) with raw `widget:` nodes holding only non-default properties, and a
  coverage report of element and raw nodes by type.

### Changed

- V1 filter panels follow the kit exports: direct controls in one growing fields column,
  with a footer containing the divider and `LastContainer` button row. Spec and command
  additions share the structure. Remove trailing remaining-space fillers and estimated filter
  row totals; side-panel tabs and main grid/collection rows use the kit's remaining-height
  containers. Legacy layout output is unchanged.

- Ordinary `mashup new` creations now default to v1 layout rules in CLI and MCP.
  Pass `--rules legacy` (MCP `rules: "legacy"`) to opt out. Existing mashups keep
  their stored rule set for add, set and recipe edits; no `twacoPageRules` marker
  means legacy. Copies preserve their source rules; gadgets and masters are unchanged.

### Added

- Page specs gain the elements of the kit's Compare and Administrator pages: `side_panel`
  (276px grey column with a title, help icon and one-tab strip), `list` (native list with
  `selection: multiple`, whose rows feed another list through `<list>.selected`), `collection`
  (a cell mashup and field map, or a generated KPI cell page `<page>Cell_MU` kept in sync beside
  the page), `nav_menu`, `empty: <text>` on lists, collections and grids, `info` icons on
  labels, headings and page headers, `icon: search` on text fields, and `title` and
  `collapsible` on `filter_panel`. A page may declare `parameters` and bind `{bind: param.Name}`.
- Command-mode parity for them: `recipe side-panel`, `recipe empty-state`,
  `recipe picker --multiple`, and the existing `mashup collection add`, `recipe collapsible
  --tab inside` and `mashup new --param` run the same code. CLI and MCP expose the same options.
- Benchmarks L and M as specs with offline Acme fixtures and goldens.
- Command page-spec parity: `mashup new --rules v1` shares page scrolling and filter
  footer layout, `recipe columns --auto-select-first` selects the first grid row,
  `recipe chart --series field:kind[:axis]` configures combo secondary axes and compact
  legends, and `recipe sparkline` adds the same 40px native trend chart. CLI and MCP
  expose the same options; legacy layout output is unchanged.

- Page specs gain the elements of the kit's inputs gallery and a web-page layout: `card_grid`
  (equal rows and cells that fill the page), `card` with `align: center` (the kit section: a
  fixed 40px title row over a centred `LastContainer` body), `block` (a coloured KPI card),
  `heading` with `size: sm|md|lg|display` and `highlight`, `text`, `page_header` with
  `color: primary`, `text_field` with `variant: rounded|focus-background|focus-glow|focus-underline`
  (native text box style parts), and `style: {background, color, border, font}` on label,
  heading, text, block and chart. Benchmarks P and S as specs with offline Acme fixtures and
  goldens; S has no theme or tokens yet.
- Command-mode parity for them: `recipe section`, `recipe card-grid`, `recipe input-variant`,
  and `mashup set --style` accepting the colour names (`primary`, `ink`, `lime`, `pink`,
  `purple`, `orange`, `mint`) and `font-family=mono|sans`. CLI and MCP expose the same options.

- Page specs support combo-chart series with `title` and `axis: secondary`, 40px trend-tile
  sparklines (`sparkline: {data, field, x}`), StateDefinition detail dots (`state`), and grid
  `auto_select` with first-row selection by default for selection-bound details.

### Fixed

- Titled collapsible filter columns keep full-width fields stacked at the top. Inner row
  styles no longer apply the fixed row height as a horizontal flex basis. A trailing growing
  filler takes spare height before platform bounding-box auto margins can spread fixed rows;
  the shared v1 spec and command helper also covers card stacks, side-panel content and
  navigation columns without growing children. Existing widget IDs and the pinned filter
  footer are preserved; legacy output is unchanged.
- Page builds refresh generated collection cells while their files match the recorded
  hashes. Edited or untracked cells are preserved with `cell edited, not regenerated` in
  CLI and MCP reports.

- Compare and Administrator page layouts constrain side-panel and filter text fields to
  their inner column width. Empty lists hide their bordered row and show a centred,
  content-height eye-icon notice. Card collections start without a selection, and
  uncaptioned v1 KPI dials no longer show Composer's placeholder label. These fixes
  share command and spec authoring code.
- Administrator navigation uses compact 14px semibold items with full-width selection
  backgrounds. Filter rows keep explicit content heights under a title and collapsible
  toggle, with spare space above the footer, in spec and command builds.

- State dots (page-spec `detail_pair state` and `label-pairs --status --status-state`) name the
  bound source field in the shape's formatter; the runtime evaluates it against that field, so
  the dot no longer renders black.
- v1 filter panel: the footer keeps a horizontal margin only (a vertical margin clipped its 34px
  buttons), and the fields area keeps the height its rows need, scrolling only when the column
  is capped below it. Sparklines also drop the marker allowance and loading placeholder.
- State-bound detail dots share the caption container instead of a zero-height
  placement branch. Page and recipe sparklines clear native axis allowances, title/legend/notes
  and zoom regions at 40px. v1 filter columns stay within the viewport; only overflowing fields
  scroll, keeping Apply/Reset visible on short screens. Legacy layout output is unchanged.

- Page sparklines override the chart theme minimum and padding at 40px and bind service rows
  directly. Content-fit detail-card rows clear generated height caps; combo legends disable axis grouping.

- v1 page content propagates its minimum height through the center container without giving it
  an inner scrollbar, keeping pagination reachable by page scrolling. Filter fields start at
  the top and action footers remain at the bottom. Legacy layout output is unchanged.

## [0.1.73] - 2026-11-21

### Changed

- Page specs support `row`/`column`, proportional fill weights and gaps, equal chart widths,
  minimum chart heights and optional hidden legends. Overflow scrolls at the page so pagination
  and content-height status cards stay in flow. Field-only filter panels no longer reserve an
  empty content pane, and narrow date ranges fit their fields.
- Page detail values can bind to `<grid>.selected.<Field>`; mixed detail pairs reserve the same
  status-dot column. Added combined-layout Q1-Q4 examples and offline acceptance fixtures.

### Fixed

- `mashup new --spec` overflowed the stack on specs with a few nested containers (tabs in a column in a row): parsing and placing recurse with large frames, so the page work now runs on a 64 MiB thread; over-deep YAML is refused by the parser's depth budget with a located error. A page header with help and actions collapsed to zero height in a column (the spacer rule left a 0px flex basis); it now keeps `auto`. The v1 header golden changes deliberately; legacy output is unchanged.

- Page-spec v1 inline tabs no longer reserve an empty toolbar band. Nested charts stay in their panels and share remaining height with a floor for short viewports; cards and KPI rows size to content. Filter footers fit equal buttons inside their gutters, and bound date filters start empty unless explicitly initialized to today. Legacy layout output is unchanged.

- Page-spec v1 blank pages now own a 24px gutter; toolbar bands stay 48px with centered controls, spacers push later controls right, and date ranges use the kit's 340px width and short dates. Explicit sizes and props remain overrides; legacy output is unchanged.

### Added

- Page-spec v1 `panel` (framed grey panel with an optional title and a toolbar band above its content), `chart: {kind: combo, series: [{field, kind: bar|line}]}` on the native combo chart, `slider` and `kpi_dial` (`dial`, `half`, `horizontal`, `vertical`, bound to the slider's `Value`). Card and trend-tile titles use the regular label size. Benchmarks A and H follow the kit (framed chart panels, bar+line combo, transparent eye-icon View Details, no Refresh); a new O benchmark builds the Gauges & KPI page. v1 goldens updated deliberately; legacy output is unchanged.

- Page-spec v1 `trend_tile` and `detail_pair` elements, button `variant`, `icon` and `enabled_when: <grid>.selected`, and short `From`/`To` hints for narrow date ranges. The A, H, J, K and N benchmark specs use them (kit transparent icon buttons, selection-gated Preview and View Details, pagination); legacy output is unchanged.

- Five reproducible page-spec benchmark examples (A, H, J, K, N), offline Acme contracts, artifact goldens and CLI/MCP rebuild/hand-edit coverage. Page-spec worked examples document remaining kit gaps.

- Page-spec v1 elements: page headers, toolbar bands and spacers, equal KPI rows, cards, filter panels, tabs, line/bar/pie charts, date ranges, dropdowns, text fields and grid pagination through existing authoring helpers. Grid columns accept bare field names.
- Page widget IDs now use stable four to six digit suffixes with collision refusal. Baselines record ID policy v2 and refuse incompatible older policies without renumbering.

- `mashup build` (MCP `mashup_build`) plans baseline-aware page-spec rebuilds, preserves independent hand edits, refuses conflicts, and applies XML, sidecars and the generated baseline atomically. `mashup new --spec` creates through the same path and copies page.yaml.

- Internal page-spec compiler: strict, located YAML diagnostics, stable widget IDs and deterministic source/binding IDs; compiles grid, text, button and raw-widget specs to entity XML and sidecars through shared authoring operations.

- `mashup why <mashup> <widget>` (MCP `mashup_why`) explains a widget's layout: each decision with the rule that made it, rule table versus an explicit authored setting, what the mashup holds now, and the `mashup set` command that overrides it; containers twaco did not record are explained as inferred. `mashup validate` reports a template slot or a row of cards that contradicts its rule as an advisory (`layout-slot-size`, `layout-siblings`).
- The layout rules gain `op`, `label` and `facts` predicates and a `siblings` decision. Authoring (add, add-contained, set, the toolbar, card, panel and label-pairs recipes, equal card widths, natural row heights, mixed control rows) now asks one evaluator; output is unchanged.

## [0.1.72] - 2026-11-21

## [0.1.71] - 2026-11-21

### Added

- Mashup panel `--fit content` keeps details headers at natural height; default `--fit fill` still grows. Plans report the choice. Toolbar `--band` styles existing date-picker/button rows with the kit?s grey band. Chart `--stacked` uses the bar widget?s `SeriesDisplay=auto`.
- Above/below placement promotes fixed title rows, and below-panel placement promotes template body rows. Tab-contained mashups use responsive kit sizing without a child-height floor, with warnings for inner page templates.

- Share a short task index across top-level help, `guide tasks` (CLI/MCP) and generated agent guidance; MCP instructions name authoring tools.
- `init --agents` adds or refreshes marked guidance in existing AGENTS.md and CLAUDE.md, preserving human text and CRLF and reporting changes per file. Doctor points out missing or stale blocks.
- Widget search hints find display-only HTML (`ptcsrte`, ReadOnly and HideToolbar) and the collapsible recipe; mashup add reports describe next steps in text, JSON and MCP.
- Document DataShape sidecar field edits, tab container properties, row placement and explicit baseline recording across hash or ownership policy changes.

- `doctor` reports optional SDK/XSD setup, archive schema availability and inferred 10.0/10.2 schema generation.
- Record attributed ThingWorx 10.2.1 field quirks separately from maintainer-verified observations.
- `deploy --exclude` now names, in the plan, the repository entities that still structurally reference each excluded entity (transitively, preserving collection identity and ignoring prose), with a warning that the import will fail; `--with-dependents` (and `with_dependents` over MCP) leaves them out too. A refused import whose server response body or log reason names an entity suggests `--exclude <it> --with-dependents`.
- `ext import` takes a zip of extension zips (such as a solutions-common bundle): each inner package is read, ordered by `dependsOn` (a cycle or a dependency neither in the bundle nor installed is refused before anything is sent), skipped when the server holds that version or a newer one, and imported one by one, reporting imported, skipped or failed for each. A plan validates what it can and marks packages waiting for the bundle. Queued prerequisites defer their dependents until restart. Unsupported or overflowing versions and Windows-style inner zip paths are refused before upload.
- `entity status --all --record` prunes baseline entries of entities in neither the repository nor on the server, and says how many (names with `--detail` or live `--json`; `pruned` and `pruned_entries` over MCP without needing detail). `twaco doctor` names incompatible and orphan baseline entries (all of them in `--json` as `entries`) and which command fixes each.
- `thing service set <Entity> <Name> (--script <file.js> | --then <code>)` replaces the body of an own service and keeps its signature and callers (MCP `entity_edit` action `service_set`); it refuses an override, a missing service and a sidecar that differs from the XML.
- A `styling` guide topic and task-index lines for `mashup set --style`, themes and custom CSS, so `guide --search "custom CSS"`, "style" and "colour" find them.
- `widgets --search gauge` and `webframe` name the closest native widget (the KPI dial, a link or popup) when the 10.2 catalogue has no such widget, instead of only "no widget matches".
- `mashup recipe card <container> --title <caption> [--say <value>] [--status <text>] [--kind info|ok|warning|error]` fills an empty column with one bordered box: caption, value and a coloured status chip; `--say` and `--status` take text or a `data:`/`ui:` address. Cards in one row get equal flex.
- `mashup validate` and `mashup set --style` advise on style settings the runtime is likely to ignore: values ending in `!important`, placement properties (`position`, `top`, `transform`, `flex`) on a widget's own part, and parts a widget does not have (a chart's text, axes and bars are not styled through parts). `widgets ptcstabset` documents the `Items` objects.

### Changed

- Clarify that `mashup new --master` creates a master mashup with a page container filling the center.
- A bare `widget.property` in `mashup bind`, `on` and recipes is read as `ui:widget.property` when exactly one widget has that id or display name; otherwise the error offers `ui:` and `data:`. An unresolved `data:` service says to write the alias as `data:<Entity>.<Service>[as <alias>]`.
- `mashup collection add --data` accepts `data:<Entity>.<Service>[SelectedRows]` as well as the whole result.
- `lint fix-headers --apply` syncs the repaired scripts into the entity XML, and `--entity` (also on `lint`) takes an entity name without its collection.
- Usage text lists the accepted values of `recipe panel --style` (`grey|card`), `--step-size`, `--window` and chart `--kind`.
- `mashup set` and `mashup add` explain a split argument (a double-quoted CSS value on Windows) and show the single-quote form.
- `mashup set <mashup> mashup-root --style` names the page container to style instead. `--style flex*` on a container is refused: the runtime applied `flex: 0 0 74px` inside the header's own box and made it 74px wide; use `--prop flex-grow`, `flex-basis` or `flex-min-height`/`flex-max-height`.

### Fixed

- A tab set added or created without tab names gets `Tab 1`, `Tab 2`... instead of `Tab Name 1`.
- A row container added with only `--prop flex-direction=row` is no longer treated as an authored size, so a toolbar row keeps its buttons' height instead of sharing the spare height with the grid below; cards added into a container row share its width equally; a date picker in a column of up to 320px, or a fixed column of that width, defaults to the short `DD-MM-YY` format.
- Mashup benchmark J/K follow-ups: multi-word widget alias search, actionable address errors and untriggered-call warnings; template toolbar `--end`; gutter-free `tab-content` children under 24px-gutter tabs; grid status icon/text formatting and hidden header dividers; filter title alignment, bottom action footer, native toggle reuse and short dates; grey search toolbars and a centred grid pagination recipe.

- Entity push retains blocking findings in consuming mashups caused by the pushed entity, and treats runtime script references as advisory while checking typed import prerequisites.
- XML-only service scripts respect entity and service lint overrides.
- Agent guidance refresh recognises only whole trimmed marker lines and validates AGENTS.md and CLAUDE.md before writing either.

- Entity push shows only gate findings, once each, and ends with one gate summary in plans and applies.

- Behaviour change: `entity push` now runs scoped deploy gates and server script parsing in plans and applies, so an entity with an existing blocking finding is refused until it is fixed or `--skip-checks` is given; blocking findings import nothing, advisories remain visible, and `--skip-checks` reports skipped gates independently of `--force`.
- Missing push dependencies name the prerequisite entity and suggest pushing it first or deploying the solution.
- MCP `entity_new` rejects options outside the selected kind's CLI grammar.
- Managed panel CSS preserves existing CRLF and recognises only whole trimmed marker lines.
- Configuration-table replacement warns about partially omitted columns and dropped existing rows.
- Deploy apply (CLI and MCP) refuses before importing when selected entities still reference an excluded entity, naming the referrers and suggesting `--with-dependents`; dry runs keep the plan note.
- Extension bundle plans defer server validation when a dependency needs an earlier package's planned install or upgrade, report its name and version, and continue planning. Dependencies already installed at the required versions still allow validation.
- `twaco doctor` counted entities with derived PermissionGroup grants as unrecorded right after a full `--record`: it compared a different hash scope than status writes. Both now share one definition, and the broken spacing in its message is gone.
- `ext import --apply` sends the install once more after about 3 seconds when the server reports "An error occurred while registering CSS resources" (Runtime/index.html in use by an antivirus or indexer on Windows), announcing the retry before waiting even if the second attempt fails.
- `twaco doctor` explains a 401 from a local profile: on a fresh portable server the Administrator password is the `AdministratorUserSettings.InitialPassword` setting in `platform-settings.json`, not the one the start banner prints.

## [0.1.70] - 2026-11-20

### Added

- Add `form-2col` with full-width fields and named equal left/right columns; add grid `--date-format` and per-column date patterns, with new DATETIME columns omitting milliseconds.
- Add shared CLI/JSON/MCP next-step notes for status icons, date formats, card menus and master attachment.
- Add `mashup recipe tree` with checked DataShape inference for ID, name, parent and optional color maps, explicit overrides and CLI/MCP parity.
- Add `mashup recipe panel --style card`: measured white focus-card surface, thin border and padding, inherited wrapper backgrounds and managed CSS; grey remains the default.

### Fixed

- Match the list-page kit content margin across its title, toolbar and body; avoid wrapped-content warnings for short labels, and report mashup advisories as check warnings unless `[gates] strict = ["mashup content"]`.
- Explain `recipe columns --columns <list>` with the repeatable `--column` grammar before numeric parsing.
- Tracker recipes seed `CurrentStepNumber=1`, support `--initial-step`, `--step-size` and optional `--host` round-trip wiring before Data, and reduce `MinStepSpacing` to 24. Initial load and 617px fit await live verification; plans state the chosen values and wiring order.
- Detail label recipes use All Data for first-load values unless a selecting widget is bound to that call; `--row first|selected` overrides the choice. Inline caption/value rows are now the default, with right-aligned values, thin dividers and optional state-formatted status circles (`--status` with `--status-state`); `--layout stacked` keeps the older presentation. Identical reruns preserve bytes.
- Chart recipes clear catalogue chart-title and axis-name placeholders, preserve authored names, and accept `--title`, `--x-title` and `--y-title`.
- Keep generated panel rows growing when filling widgets are added inside nested panels, share card widths evenly, and give spare page height to data rows while content rows retain their natural height and page scrolling.
- Place `mashup add --below <panel>` below its generated split row; `--in-column` keeps explicit stacking. Removing a stacked panel also unwraps an unreferenced, unstyled generated singleton wrapper. Explicit container geometry set with `mashup set` is preserved during later layout changes.
- `mashup recipe panel` subtracts its 36px of vertical margins from the panel height; before, every row holding panels scrolled by 36px inside a page that already scrolled (live 10.2).

## [0.1.69] - 2026-11-20

### Added

- Add disabled LDAP and Active Directory repository constructors (`new directory-service`, MCP `entity_new`), complete exported configuration defaults, Composer password guidance and guarded REST deletion.
- `mashup recipe panel` (also MCP `mashup_recipe`) styles an existing responsive column grey (#F7F7F7), inherits backgrounds on default wrappers, preserves explicit surfaces, and manages one class/CSS block with optional inclusive `--compact 768|960` viewport gutters (live-checked on 10.2, including the 768/769px boundary).
- `mashup recipe slider-action` (also MCP `mashup_recipe`, with `widget` and `button`) aligns a default 34px button centre to a horizontal slider track using measured 10.2 bottom margins (18px with min/max labels, 0px without) and a 12px gap; preserves controls and wiring, with unbounded range row sizing. Both recipes plan by default and apply transactionally; `--detail` lists property/style changes and panel CSS.
- Add repository-first `new thing-group`, `new notification` and `new notification-content`, with MCP parity, registered handler DataShape discovery and explicit offline field fallback.
- Classify ThingGroups and notifications in status inventory, list notifications through their REST collections, track notification dependencies and bundle contents before definitions.
- `mashup new --gadget --layout <columns>x<rows>` creates fixed dashboard gadgets in all nine sizes; `new mashup` shares the same flags and executor. Legacy MashupGadgets folders/wrappers are diagnosed for explicit migration. Exact mashup authoring lookups suggest full names without resolving short names.
- `mashup recipe toolbar` (also MCP `mashup_recipe`) builds a 48px search row in an empty responsive container, binds a STRING service input, wires change/Enter events and adds ordered action buttons. Plans explain per-keystroke execution; live-checked on 10.2: one call per keystroke, Enter adds one, the clear button fires Changed once.

### Changed

- Accept `sync --apply` as an explicit form of the existing default; refuse combining it with `--check`.
- Warn when `config-table set` clears valued columns omitted from every supplied row; include warnings in JSON and MCP results.
- Clarify Role server ownership selectors for repository-defined Group members; cover contained and cell mashup moves, bottom/end placement and menubar floors.

## [0.1.68] - 2026-11-19

### Added

- `mashup recipe label-pairs` (also MCP `mashup_recipe`) builds caption/value detail panels from an existing call's DataShape, with selected-row field bindings, optional title, ordered captions, column count and property-display replacement. Plans include properties, removals, selection hints and wrapping guidance.
- `config-table set` (also MCP `config_table` action `set`) types cells from the live definition, plans by default, replaces single/multi-row tables with the correct service, refuses PASSWORD cells, and verifies read-back. Pull afterwards to update the repository.
- `traps.event-data` lint rule (warns by default, in `check` and `lint`): a bare `eventData` in a version 2 subscription script is a ReferenceError at run time; the finding names `events["<alias>"].eventData`.
- `mashup add --right-of/--left-of` prints `next: --right-of <id> keeps order` (in `notes` for `--json` and MCP) so a series can be chained in order; the usage text and guide explain it.
- A field quirk covers Playwright text lookups that hit hidden Rich Text Editor text.
- `url <entity>` (also MCP `url`) prints a Composer deep link from the selected profile without contacting the server, with type-specific tabs and JSON output; routes checked live on 10.2, and types without a Composer details page are refused.
- Three ThingWorx 10.2.1 field quirks cover read-only ptcsrte links, Builder filter subproperties, and per-user Custom workspaces.
- Roles and PermissionGroups participate in status, pull baselines, deploy, delete, references and script globals; `new role`, `new permission-group`, and `group member` / `role member` add/remove repository members (also MCP entity tools).
- `server_owned` accepts `members:User,Group` alongside `members`, preserving selected member types on Groups, Roles and PermissionGroups. Deploy warns when a Role import removes unowned server members.
- RBAC field notes from ThingWorx 10.2.1 cover grants, visibility, mashup bootstrap services, permission checks and import membership behaviour.

### Fixed

- Subscription authoring accepts cached template events including Java ThingPackage events; unknown extension-template events warn offline while plain-template unknown events still refuse.
- Entity creation reports repository scope and the deploy command, uses known template packages and cached configuration tables, and omits an unknown effective package. Derived `effectiveThingPackage` no longer causes false read-back differences.
- The widget overlay adds the field-verified 10.2.1 text-field Icon property with CDS validation. The guide and wrapped-row advisory explain first-line sizing and late content.
- `mashup new --from` settles the copy's entity file against the sidecars it writes, so the next `mashup set`/`add` needs no `twaco sync`.
- `mashup unbind` removes a binding whose widget no longer exists, by the id the binding names, and `mashup validate` prints the exact `unbind` command in its `unknown-widget` finding.
- Adding the first `[[server_owned]]` rule to an entity no longer makes its next deploy refuse for lack of a baseline: while the server still matches the plain baseline, only the repository counts as changed, and the baseline is re-recorded under the new policy. When the baseline cannot be restated, the refusal advises `entity status <entity> --record` instead of `--force`.
- Repository PermissionGroups explain their target principals in permission comparisons, entity status/diff and deploy read-back. Targets explained by PermissionGroups hash with a `pg1:` marker, so adding or removing a PermissionGroup grant re-baselines those targets. Pull, adopt and `init --from-server` never write the explained principals into target XML, and a permission push names the PermissionGroup principals it removed. Missing derived grants name the PermissionGroup to deploy; target permission pushes never synthesize them. External targets are checked only for derived grants or listed as not checked.
- SelectedRows field bindings with no selecting widget produce a non-blocking bindings/validation advisory and authoring hints suggesting All Data or widget selection.
- Entity inclusion selectors accept comma-separated names with surrounding spaces, preserving exact names containing commas and repeated flags; excluded literal names fail rather than becoming lists.
- `fmt` stages formatted scripts and synced XML together per entity, rolls back failed writes, and reports every changed path. Sidecar repair commands quote collection-qualified addresses and permit structural changes when required.
- Composer links preserve explicit profile application contexts; origin-only profiles use `/Thingworx`.
- Help and guide searches ignore common English stopwords, retaining them when they are the entire query.
- PermissionGroup EntityPermissions and Role/PermissionGroup Members compare as sets; `fmt` orders these rows through byte spans. Comparison hashes are v13 (which also ignores the server-derived `effectiveThingPackage`); repositories need `twaco entity status --all --record` once.
- Re-running `mashup recipe columns` preserves state formatting and unrelated column options, and refreshes renderer, format and editor defaults when a field's base type changes.
- Deploy lists Role member removals as intended changes when the server matches the baseline; uncertain removals warn before import, suggest extending existing typed ownership, and remain visible after import or read-back failures.

## [0.1.67] - 2026-11-18

### Added

- `entity set --description` edits existing entity descriptions; Menu icons can be set with `new menu --icon` and `entity set --icon`.
- `menu item set` changes titles, destinations, icons, descriptions and defaults; add/set support sub-Menus, and check validates their targets.
- `mashup describe --detail` shows non-default widget properties and bindings, with full property values in JSON.
- Mashup copies accept repeatable `--replace old=new`, report round-trip differences, accept empty CSS and keep their sidecars synchronized.
- Global `--log` works before and after commands; binding address errors suggest selected-row syntax, and Text Field trailing-zero behaviour has catalogue coverage.
- `mashup recipe collapsible` configures sidebar expand/collapse, native tabs and external toggle buttons; flexcontainer services work with `mashup on`.
- `mashup validate` warns when a row aligns controls with field labels and shows the bottom-alignment fix.
- Flexcontainer property bindings and checked edits, including tab-container lazy loading and flex sizing.
- `call --param name=value` accepts repeated parameters, typed from known service signatures.
- `menu nest <Root> --group "<Label>=<icon>:<Title>=<Mashup>,..."` writes a root Menu of sub-Menu links and one leaf Menu per group, byte-identical on a rerun (also MCP `entity_edit` action `menu_nest`).
- `mashup recipe nested-menu` turns a menu bar into an accordion over a nested Menu in a fixed-width column; `mashup recipe navigate-on-click` opens the mashup a clicked collection cell or grid row names.
- The ThingWorx 10.2 CDS icon names are embedded: every `cds:` value twaco writes (menu `--icon`, `mashup set`, recipes) is checked and an unknown name is refused with the closest names; `twaco widgets --icons [<filter>]` lists them.
- `mashup move <mashup> <widget>` (also MCP `mashup_move`) moves a widget with its subtree to a new place, keeping its id, properties, bindings and events; the old place is tidied as `mashup remove` does, the new one laid out as `mashup add` does, with the same placement flags, and a widget already in place is a no-op.

### Fixed

- Mashup copy replacements preserve structural references; selector hints respect dotted entity names, submenu edits accept partial repositories, and widget settings without a catalogue type print without a blank column.
- Fixed-size leaf widgets set `ResponsiveLayout=false` so Width/Height apply, fit twaco-owned rows, and support explicit layout overrides; validation warns about ignored sizes.
- `mashup validate` warns when wrapping containers have fixed or maximum heights that clip the second line.
- Mixed control rows clear default widget margins; textarea/action columns stretch together and bottom-align the action.
- Menubars assigned a Menu with `mashup add` or `set` grow `PrimaryNavMaxItems` to show every item; adding a Menu item warns about bound mashups with smaller limits.
- Generated mashup rows bottom-align controls beside labelled inputs, including after Label edits and removals.
- Widgets above or below a menubar keep their measured height and leave spare column height to the menu; menubar rows no longer inherit the 300px data-panel minimum.
- Free-form property, service-call and configuration-table values rewritten by Git Bash are refused with `MSYS_NO_PATHCONV=1` guidance.
- Subscription Events compare as a set and `fmt` orders them by alias, preventing false server-change conflicts. Comparison hashes are version 12; older baselines are invalidated. Run `twaco entity status --all --record` again to record entities that already agree; investigate `no-baseline-differs` with `entity diff`, pull or adopt.
- `guide --search menu title` searches the same words as `guide --search "menu title"`; extra operands extend the search.
- Gate-blocked deploys explicitly report that nothing was sent, include `deployed: false` in JSON and MCP, and exit 2.
- Deploy conflicts proven to differ only in property values show the entity-specific `server_owned` configuration.
- Rows `mashup add` creates inside a container with a `CustomClass` or non-default `Style` inherit its background instead of painting the default white; fixed rows in templates and placements set `flex-grow` 0.
- Content placed below a growing `Remaining space` container goes above it, so the remainder stays last; `mashup validate` warns when it sits above content.
- A textarea column beside an action column grows while the action column keeps its natural width.
- `mashup validate` advises on a button centred beside a slider, and on fixed or capped containers holding a property display or multi-line label.
- `mashup collection add --preset cards` notes the double outline when the cell mashup draws its own frame.

## [0.1.66] - 2026-11-18

### Fixed

- Contained mashup rows retain their measured minimum height through side-by-side placement and later layout edits, using the tallest card in a shared row.
- `appkey show` and `appkey create` with `--show` keep text summaries on stderr so stdout contains only the key.
- `mashup add` identifies the direct children of new containers in text and `container_contents` in JSON and MCP.
- Deploy and XML import distinguish encrypted server-owned fields cleared by an empty repository value from fields sent with a repository value.

## [0.1.65] - 2026-11-17

### Added

- `mashup recipe columns` supports typed `--column-editor` and `--preserve-whitespace` options (also in MCP); TEXT columns default to textarea.

### Fixed

- `mashup recipe validate` evaluates only on its event, preventing saves on form load; selected-row binding warnings name the first-row All Data address for record forms.
- Template menu bars show item icons and fit their labels when expanded for both service and Menu entity sources.
- Entity edits accept one-line exports, preserving their compact layout and untouched bytes.
- Progress tracker rows size to the tracker's height, leaving spare column height to the grid or contained mashup below.
- Progress trackers omit the stored output that blanks the step container at load; the tracker recipe removes stored CurrentStepMashup/CurrentStepNumber from existing trackers.
- Repeating an identical mashup recipe reports that there is nothing to write, in plan and apply mode; JSON and MCP include `unchanged`.
- JavaScript parser panics are handled as parse errors so malformed scripts cannot take twaco down.
- Repository paths rewritten by Git Bash are refused with guidance to use `MSYS_NO_PATHCONV=1` or a `//` prefix.
- `twaco --help` starts with a compact command index so truncated output still shows every command family.

### Notes

- After upgrading to a release that changes the comparison hash version (v0.1.64 moved from v10 to v11), run `twaco entity status --all --record` to recover baselines invalidated by the version change. It records baselines only where the repository and server already agree. Entities listed as `no-baseline-differs` need investigation with `entity diff`, pull or adopt; `--record` does not resolve their differences.

## [0.1.64] - 2026-11-16

### Added

- `mashup new --template sidebar|header-sidebar --menu-entity <Menu>` (MCP `menu_entity`) uses a Menu in the solution as the menu bar's source, with no service or load event, instead of `--primary-menu <service>`.
- `mashup source add ... --param-value name=value` (MCP `param_values`) gives a service call fixed parameter values, stored as Composer does: BOOLEAN and numeric parameters as JSON booleans and numbers, others as text. Unknown parameters and values of the wrong type are refused.
- `mashup add <mashup> ptcstabset` creates a container per tab as the `tabs` template does, and `mashup set` of `NumberOfTabs` adds or removes trailing tab containers (refusing one that holds widgets). `mashup set` accepts a tab set's `Tab<n>Name`, `Value`, `Visible`, `Disabled`, `Icon` and `SVGIcon` up to `NumberOfTabs`.
- `mashup recipe columns --editable-column <field>` (MCP `editable_columns`) makes listed columns editable and sets the grid's IsEditable; `recipe picker --no-none-row` and `--auto-select-first` (MCP `no_none_row`, `auto_select_first`) turn off the "(None)" row and select the first row.

### Fixed

- `mashup source add` and data addresses no longer say a platform service (a Timer's EnableTimer, a Thing's GetProperties) "is not a service in the solution" when the platform cache lacks the entity's template: they say the template chain is not all visible and to run `twaco types --platform`.
- DataShape renames keep service definition and script sidecars in step, including call argument dataShapeName references; unrelated script strings remain review findings.
- Entity renames and server_owned patterns accept names with internal single spaces; renaming a name that is part of a longer spaced entity name (`Acme.Foo` beside `Acme.Foo Bar`) is refused rather than rewriting that entity's references.
- Missing entity and selector errors quote and escape input and explain invisible whitespace or control characters.
- Entity rename accepts Collection/Name selectors to disambiguate the old entity and accepts the same collection on the new name.

- Configuration-table restore reads the table definition and uses SetConfigurationTable for single-row tables; plans name the restore service and refuse unreadable definitions.
- Entity delete orders Industrial Things before their gateways and refuses the whole set when an outside Industrial Thing still references a targeted gateway.
- Menu writers copy the menu description into the effective root row; comparison ignores server-computed effectiveMenu while retaining MenuItems changes.
- Empty service-parameter defaults compare as absent; project validation rejects empty numeric, BOOLEAN and DATETIME defaults before the server refuses import with HTTP 406. Comparison hashes are version 11; older baselines are invalidated as with previous version changes.
- Mashup edits with non-empty custom.css work with legacy empty or stale CustomMashupCss keys; newly written content sidecars omit the generated key.

- Scalar service bindings require `.result`; mashup validation flags existing whole scalar result bindings.
- Grid INTEGER and LONG columns use `0`; NUMBER columns retain `0.00`.
- Menubar add/set selects `DataSource=menuentity` for `PrimaryNavMenu`, reports the choice, and refuses conflicting sources or existing Data bindings.
- Status recognizes QueueProviders from project inventory; Spotlight search filters are unchanged.
- CLI and MCP building-block help now states that a namespaced name, e.g. Acme.Orders, is required.

## [0.1.63] - 2026-11-13

### Added

- `mashup add --below <widget> --in-column` (MCP `in_column`) stacks inside a split row's
  column, so two-column forms keep independent field stacks.
- `mashup recipe confirm` accepts `--action-label` and `--cancel-label` (MCP `action_label`,
  `cancel_label`). `recipe tracker` configures an interactive large progress tracker from a
  service result DataShape, with explicit `--field-map` / MCP `field_maps` overrides.
- `mashup recipe set-on-click` sets a mashup parameter from a typed expression when a button is
  clicked, including parameter feedback for Next/Back controls; available through `mashup_recipe`.
- `mashup on` accepts the ThingWorx 10.2 Runtime's service failure event `Data_Error`, including
  named calls. `mashup recipe message --on-failure <text>` (MCP `on_failure`) shows a separate
  error message and can be used without a success message. `close-after` remains success-only.
- `mashup collection add` (MCP `mashup_collection_add`) lays cells out as the design kits do.
  `--preset cards` (`preset: "cards"`) writes the kit's card collection: a framed cell (`cell` part
  style), the last row aligned under the first columns, content at the top, a transparent cell
  background, the first card selected, and the kit's 270px cell height at any width.
  `--columns <n>` (`columns`) works out the cell width that fits n cells on a row, from the 10.2
  collection's wrap rule, for a full-width collection in a 1440px window or the width
  `--across <px>` (`across`) names. A narrower window shows fewer per row. `--menu <StateDefinition>` (`menu`) sets a checked cell menu and lists the events its
  items fire. `--width` and `--height` still set exact sizes.

### Changed

- `mashup add --right-of` the only widget on a page wraps the two in a new row and keeps the page
  a column; it used to turn the page itself into a row.
- `mashup add --below` a widget inside a two-column form places the new widget below the whole
  form; `--in-column` stacks inside that widget's column instead.
- Charts in rows twaco makes no longer get `OverrideChildrenAbsolute`; their row's floor sizes them.

### Fixed

- New `filter-panel` mashups put a centered 240px `filters` slot inside the continuous grey
  276px `filter-column`. Controls fit the slot with the kits' per-control margins (`5 0` first,
  then `13 0 5`), and their rows keep their height without nested scrollbars. The bottom
  Apply/Clear footer uses 110px buttons with no button margin. Added fixed-size controls also
  fit pixel width bounds in other containers, accounting for margins, padding and borders.
- Textareas stacked with known form controls keep their minimum height without taking spare page
  height, including the enclosing rows of a two-column form. Compact columns stop at their
  content height so Runtime cannot spread the fields vertically; side-by-side fields on a blank
  page keep a vertical page wrapper. A following Save placed below the textarea stays beneath
  the whole form; lone textareas and chart/grid panels still fill. Generated rows keep their
  floors and short-page scrolling rules.
- Repeating `mashup recipe set-on-click` or `recipe message` with identical wiring leaves the
  entity and content sidecar byte-identical, including `message --on-failure`. Different
  expressions, inputs, parameters, triggers or message text still add their own wiring.
- Filling widgets keep a usable minimum height when `mashup add --below` or `--right-of`
  wraps them in nested containers. Textareas without a catalogue height keep a 100px floor;
  horizontal dividers keep their 1px thickness instead of taking the column's spare height.
- Generated title rows use the label's natural text height and margins. Split label/value rows
  in cards keep a 25px minimum (26px pitch with a separator), can grow for larger text, and do
  not shrink on short pages. Card rows include each card's own margins, padding and border in
  their minimum height, so the inner rows are not squeezed. Explicit sizes are preserved.
- `mashup recipe columns` excludes unlisted DataShape fields from the grid layout and resolves
  an existing Data binding (including named calls) to render DATETIME columns with the platform's
  localized default date/time format. Without a known DataShape only the listed columns are written.
- Binding a service's `SelectedRows` field to a non-grid widget warns that a row must first be
  selected, even for a one-record form. No service-level first-row selection option was found
  in the inspected 10.2 platform code; the warning explains how to select through a list,
  dropdown or grid while preserving existing service settings.
- Pages twaco lays out no longer grow a scrollbar in every row on a short screen (a laptop at
  1440x717, or a page shown in a master): the rows a placement makes keep their content's height
  (`flex-shrink` 0) and the page scrolls once. A row holding a chart, grid or contained mashup takes
  the spare height and keeps a floor (a `range` row at Composer's drop height, at most 300px; a
  contained mashup's is measured from the child's rows); beside it the other new rows take no spare
  height. Charts are laid out by their row again (no `OverrideChildrenAbsolute`), so they draw to
  what the row gets instead of overflowing it. Measured on 10.2 with the KPI benchmark in a master:
  30 nested scrollbars at 1440x717 before, one page scroll now; at 1440x900, two clipped KPI tiles
  before, nothing clipped and no scrollbar now.

## [0.1.62] - 2026-11-12

### Fixed

- `twaco update` and `twaco help` trust the operating system's certificate store, as server calls already did, so they work behind corporate TLS inspection that re-signs traffic with a root installed in that store.

## [0.1.61] - 2026-11-12

### Added

- `mashup gap <mashup> <container> <px>` (MCP `mashup_gap`) puts the kits' fixed spacers between a
  container's children: 24px rows between sections, 24px columns between cards. Running it again
  replaces them, `0` removes them, and removing a child never leaves a stray spacer.

- `adopt` warns when a new mashup shares its short name with a mashup in another project,
  including two incoming mashups. The advisory names both entities and projects without changing
  the plan or writes, and is also returned by MCP.
- `mashup add ... --in <column> --bottom` (MCP `bottom`) puts a widget in a footer row at the foot
  of a column, as the kits place a filter panel's Apply and Clear; widgets added later go above it.
- Templates can style their slots: `filter-panel` gets the kits' grey 290px filter column and white
  content with a 24px margin, `list-page` a grey toolbar band, and `dashboard` the kits' 24px page
  margin. Mashups made before keep their look.
- `datepicker` names the date picker, as `date-picker` does. A property a widget does not have is
  refused with the closest real names (`PlaceholderText` suggests `HintText`) in `mashup add`,
  `mashup set` and bindings.
- `entity status --against <export.xml>` (MCP `status` with `against`) compares an export
  with repository XML offline, without profiles or baselines. Reports same, different and
  entries present on only one side; detail includes differing paths. Repository-only entries
  are scoped to the export's collections/projects and do not imply deletion.

### Fixed

- When an import fails for a profile that signs in with only an app key, the reason read from
  ApplicationLog is the key's own user's, asked of the server once; when the server will not say
  who the key is, the Importer's error is reported without a log reason.
- `adopt` without `--base` refuses two recorded handoffs that are equally similar to the export,
  naming them, instead of taking the newest; a pick that matches under half of the export says so.
- Binding from `data:<Entity>.<Service>[SelectedRows]` (as `recipe enable-when`, `popup --pass`
  and `bind` do) turns single row selection on in the grid showing that service's rows, as reading
  the grid's own selection already did; a details button enabled by a selected row never enabled.
  Recipes now print what such a binding changed.
- A chart placed in a row twaco makes keeps its own size (`OverrideChildrenAbsolute` on that row),
  as the kits' charts do: before, Runtime positioned it absolutely, its row counted only its date
  picker, and the label/value cards above took the page's spare height. Measured on 10.2 with the
  KPI benchmark: chart row 527px with a hand-set flex-grow of 3 before, 587px at flex-grow 1 now.
- A toolbar row split by `--end` in a column with a grid or a chart is fixed to its controls'
  height; it took a share of the page's spare height and pushed the grid halfway down.

### Changed

- The documentation no longer says `?appKey=` on a Runtime URL opens a mashup: the server starts no
  session for it and the Runtime never forwards the key, so the mashup's calls are refused.
- `init --from-server` reads the Groups and Organizations it compares by members up to eight at a
  time instead of one by one; its notes and its first error come out in the same order as before.

## [0.1.60] - 2026-11-12

### Added

- A profile with `url` and `app_key` and neither username nor password signs twaco in with the
  key, sent as an `appKey` header (no server setting needed). A profile with both keeps signing in
  with its username and password, so `appkey create ... --save` never changes who it acts as.
  `doctor` says which sign-in a profile uses.

### Fixed

- `appkey create` and `appkey show` with `--save` write into a profile that holds only a `url`.
- The documentation no longer says the Importer refuses app keys; on ThingWorx 10.2 it accepts
  one, as do REST reads, service calls, the Exporter and deletes.

## [0.1.59] - 2026-11-12

### Added

- A `configuration tables` gate checks each multi-row ConfigurationTable whose definition names a
  DataShape. It blocks a DataShape with no primary key, rows with no DataShape fields in the table
  and row cells the DataShape does not define (each fails the import or loses data), and warns
  when the table's fields differ from the DataShape's (they read back not kept).
- `thing service override --from-parent` (MCP `from_parent`) starts an override from the script it
  inherits, read from the repository. It refuses a parent that is not a Script, one outside the
  repository, an ambiguous shape implementation and a parent sidecar out of sync.

### Fixed

- `init --from-server --missing` names the `[[server_owned]]` members rule that a new Group or
  Organization needs when it differs from the server only in members. `twaco.toml` is still left
  unchanged.
- A deploy narrowed by `--only`, `--changed-since` or `--exclude` with a selector that matches
  nothing reports the selector error, not the gate findings of entities it would leave out.
- `entity diff` and read-back differences say which side numbers an element only the server has
  (`Note (element 1 on the server)`), so it no longer shares a number with a repository element.
- `entity get` says "the server has no ..." only when the REST read agrees; when the REST read finds
  the entity but the Exporter returns nothing for it, it says so and points at `--rest`.

## [0.1.58] - 2026-11-10

### Added

- `init --from-server <project>... --missing` adds the server entities a declared project lacks
  in the repository, without changing `twaco.toml`.
- `entity status --all` lists the declared projects' entities that are only on the server
  (`server_only` in JSON and MCP), with the command that takes them.
- `search --type` knows `AIAgent` and `MCPNamespace`.
- `fmt --entity <name>` (repeatable; a name or `Collection/Name` glob) and
  `fmt --changed-since <git-rev>` limit formatting to those entities' scripts (MCP `entities`,
  `changed_since`).

### Fixed

- `entity get` now returns the importable Exporter XML by default; `--rest` keeps the REST read.
- `adopt --apply` writes themes, state definitions, new media and other UI entities whole instead
  of listing them as `not adopted`.
- `adopt --apply` of a new mashup leaves its entity file in step with its sidecars; no
  `twaco sync` is needed afterwards.
- A deploy narrowed by `--only`, `--changed-since` or `--exclude` is no longer blocked by gate
  findings in entities it leaves out; they are shown as warnings.
- `thing service override` and `--revert` work on an entity that has no `ServiceDefinitions` or
  `ServiceImplementations` section.
- `entity diff` names every differing unnamed sibling instead of stopping at the first pair of
  different kinds; an element only one side has is named on its own.
- On Windows, replacing a file retries briefly when a virus scanner or indexer holds it, so a
  failed `ext deploy` puts the version bump back reliably.
- A bare entity file without the `<Entities>` export wrapper (a REST read an older `entity get`
  saved) is reported as unreadable, with the command that fetches the export, instead of being
  skipped without a word.

## [0.1.57] - 2026-11-09

### Fixed

- `extract`, `sync`, `adopt` and rename now manage inherited service overrides as script-only
  sidecars (`services/<Service>/script.js`); the next extract exposes that layout where needed.
- Inherited service overrides now use their resolved parent definition for comment headers and
  TypeScript globals/checking, and strict permissions policies classify them as run-time services.
  Validation distinguishes an unresolved external ancestor from a parent that no longer defines
  the service.
- `mashup add` measures a new widget's row with the `--prop` values it is given (a margin, a label
  type), not with the catalogue defaults it replaces.
- `thing service add --script` keeps a header the script brings and completes its tags, instead of
  adding a second header that fails `comment header`.
- The header `thing service add` writes passes the solution's comment lint: a description too long
  for it is cut to the leading sentences that fit, or left out; definition.xml keeps it whole.
- `twaco call` takes `<target>.<service>` as well as `<target> <service>`, as `catalog` and `trace`
  do.
- `new data-shape --field rows:INFOTABLE:<DataShape>` names a nested table's DataShape.
- A read-back that is not kept says how many differences it leaves out after the first five.
- `adopt` takes one entity as `entity get --out` writes it, not only an `<Entities>` export.

### Added

- `thing service override <Entity> <Service>` (MCP `entity_edit` action `service_override`)
  creates a script-only local implementation of an inherited service; `--revert` (`service_revert`)
  removes it without dropping that service's run-time permission grants.
- Collection cell menus: `mashup on --event ui:<collection>.CellMenu:<item>` once the collection's
  `CellMenu` names a StateDefinition; an item the StateDefinition lacks is refused, and
  `mashup validate` reports one.
- `mashup add --right-of <widget> --end` (MCP `end`) puts a widget at the far end of its row, split
  into a start and an end group as the kits lay out a label and its value; `mashup add separator`
  adds the kits' 1px rule between rows. A row of such cards gets a measured `range` height.
- `mashup set --style [<part>[@<state>]:]<property>=<value>` (MCP `styles`) writes a widget's look
  into the root StyleProperties directly: card frames, header bands, a collection's cell on hover.
- `twaco entity diff <entity>` (MCP `entity_diff`): the element paths where the repository's copy
  of an entity and the server's differ, compared as status and deploy compare them. It never
  prints a value, so a credential shows only as its cell's text changing.
- The `project` gate reports a multi-row configuration table definition whose own fields mark no
  primary key (the import fails) or that also names a DataShape (it reads back not kept).

## [0.1.56] - 2026-11-06

### Changed

- `mashup add container` makes a panel: a column named `panel-N` that keeps stacking its content
  and is never taken for a twaco wrapper. Adding one to a container that holds widgets moves those
  widgets into rows instead of refusing, two widgets side by side in a panel share one row, and a
  panel of fixed rows is measured so the row holding it fits its content.
- A shape is a fixed mark (a status dot), never a filler.
- `mashup set` stores JSON object text for a style property as Composer's inline style object.
- `mashup recipe chart` names a combo chart's series (`DataField1..N`, every numeric field but the
  x axis); a combo chart drew nothing without them.

## [0.1.55] - 2026-11-06

### Added

- `mashup state-format set` copies StateDefinitions into widget or grid-column state formatting, with field checks and snapshot validation; also available as `mashup_state_format_set` over MCP.

### Changed

- Mashup placement now lays out like the design kits: control rows are fixed to their content,
  side-by-side controls share one row from the left, and one grid, chart or collection fills the
  remaining column space; a column with no such widget lets its last control row grow, so Runtime
  does not spread the rows out. `--below` a control adds a row to the enclosing column instead of
  nesting. Only a placement reshapes rows, only those it made or used; a later `mashup set` or
  `mashup remove` only grows a row that is already fixed, so a Composer layout is left alone.
- A new collection aligns its cells to the top, and a new grid has no default "Grid Title", as in
  the design kits. Binding from a grid's
  RowSelected, SelectedRows or SelectedRowsIDs turns its RowSelection from none to single (and
  says so), since those outputs never change otherwise.
- `mashup validate` distinguishes errors from advisory findings. A chart axis on a STRING field
  and an obsolete collection cell-parameter map are advisory and do not make the command fail.
### Fixed

- `entity delete --apply` forgets the deleted entities in the profile's baseline, so pushing an
  entity of the same name again is no longer refused as "deleted on the server since the last
  sync".
- `mashup state-format set` accepts the final catch-all state that Composer saves without a
  `defaultValue`.
- `mashup remove` lists the empty containers it removes with the widget.

## [0.1.54] - 2026-11-05

### Added

- `mashup source add --on-load` (MCP `mashup_source_add` `on_load`) creates a source call and its
  `mashup:Loaded` event in one edit. Expression and validator inputs accept typed defaults as
  `--input name:TYPE=default` (the MCP `inputs` field uses the same grammar).
- `mashup collection add` (MCP `mashup_collection_add`) adds a collection that repeats a cell
  mashup for every row of a service result: it maps row fields to the cell's parameters, checks
  both, and binds the result in one edit.
- `mashup validate` also reports what the `mashup bindings` gate finds in the mashup, and advises
  when a number or date chart axis reads a STRING field: Runtime draws only values that read as
  numbers or dates.
- The bindings gate checks a chart's series fields (`DataField1` to `DataField<NumberOfSeries>`).
- `mashup source retarget` refuses a swap whose new result lacks a field the mashup uses, or
  gives it another base type; its plan carries the chart-axis advice as notes.
- `deploy --only-projects` is not stopped by the projects it leaves out: their gate findings
  are warnings, and a `depends_on` cycle among them no longer refuses the deploy.
- An import the Importer refuses with HTTP 406 now says why, from what the server logged to
  ApplicationLog at that moment (`entity push`, `deploy`, `import`).
- `mashup new --from` prints a summary of the copy instead of every copied widget.
- `mashup set --style-from <mashup>:<widget>` (MCP `style_from`) copies one widget's visual style,
  its entry in the root's `StyleProperties`, from a reference mashup; setting the root's
  `StyleTheme` now refuses a theme that is neither the default nor in the solution.
- `mashup add shape`: the older Composer shape widget (status dots, badges, level fills), with
  its contract read from the 10.2 installation as Composer writes it.

### Fixed

- `mashup bind` takes any scalar into an ANYSCALAR property, such as a value display's `Data`;
  it refused a NUMBER.
- `mashup remove` refused a widget whose `DisplayName` is its own id, such as a shape, as if
  something else named it.
- The widget catalogue generator read a function widget's contract up to the next widget in the
  bundle, which could take in another widget's helper code; it now reads the widget's own body.

## [0.1.53] - 2026-11-04

### Added

- `twaco mashup new --from <mashup>` (MCP `mashup_new` `from`) copies a repository mashup's
  authored design without bundling a kit, and `twaco mashup source retarget` (MCP
  `mashup_source_retarget`) safely points its compatible data sources at another entity.
- `twaco mashup source` (MCP `mashup_source_add`, `mashup_source_list`, and
  `mashup_source_remove`) authors explicit static and dynamic ThingWorx data sources.
- `twaco mashup set` (MCP `mashup_set`) changes checked widget and root properties, including
  structured JSON values, managed mashup CSS, the root's master and chart series fields and
  axis bounds.
- `twaco mashup diff` (MCP `mashup_diff`) compares repository mashups by executable wiring,
  layout and visual content, ignoring Composer-generated identifiers and the defaults and editor
  state Composer saves, so a mashup rebuilt with twaco commands can be checked against the
  original.

### Changed

- A solution whose projects depend on each other in a cycle loads: reading, checking and editing
  work, and only what needs a deploy order (deploy, bundle) refuses it.
- `mashup bind` binds a scalar service result (`data:<Entity>.<Service>.result`), a STRING into
  an entity-name property such as THINGNAME or MASHUPNAME, and one number type into another, as
  Composer does.
- Linux builds need glibc 2.39 or later (Ubuntu 24.04, Debian 13), from glibc 2.35 (Ubuntu
  22.04). The builds run on Ubuntu 24.04, because GitHub deprecates its Ubuntu 22.04 runner.

## [0.1.52] - 2026-11-03

### Changed

- `zip` 9.0.5 (from 9.0.4), a bug-fix release. It corrects the file mode type on NetBSD and
  OpenBSD, and stops a raw copy from writing a duplicate AES extra field.

## [0.1.51] - 2026-11-03

### Added

- `[lint]` configures the script rules one by one: presets (`checks-v1`, today's gates and what a
  solution without the table keeps; `house-v1`, which `init` now writes; `traps-only-v1`), then
  `error`, `warn` or `off` per rule in `[lint.rules]` and per entity or service in
  `[[lint.override]]`. A `warn` finding is reported without failing `check`. `doctor` names the
  preset in effect.
- `house-v1` adds three comment gates. `comment header` holds each service's leading JSDoc to its
  definition.xml: one `@function`, `@param` in ordinal order, `@returns` naming the result
  DataShape, the first statement right after it, and its line width. `comment budget` limits
  header prose, `//` runs and the comment share. `comment prose` holds comments to a house style
  (no `--` asides, no history, short single-instruction sentences, no hedges; condition first,
  active voice, short noun runs and one word per concept as warnings). Thresholds and word lists
  are options in `[lint.rules]`.
- `twaco lint` runs the script rules alone, reporting each finding with its rule id and severity,
  narrowed by `--entity`, `--service` and `--rule`; `--json` prints JSON Lines, `--explain` says
  why a rule exists and `--print-config` where each severity comes from. MCP `lint` does the same.
- `twaco lint fix-headers [--apply]` (MCP `lint_fix_headers`, a dry run by default) repairs
  service headers from definition.xml, correcting `@function`, moving each existing tag whole and
  generating only what is missing. `entity edit ... service add` writes the header for a new
  service when the rule is on.
- `// twaco-lint-disable-next-line <rule>: <reason>` and `twaco-lint-disable` / `-enable`
  suppress a named script-trap or code-order finding; a malformed directive, or one that
  suppresses nothing, is reported.
- `[format.script]` sets service-script indentation, line width and preferred quote style for
  `fmt`, the formatting gate and newly added services. `init` proposes them from the scripts it
  finds, and `doctor` and the formatting gate say when the setting differs from most scripts.

### Fixed

- The script-trap and code-order gates read a statement the formatter wrapped over several lines
  as one statement, so a narrow `line_width` finds the same traps as the default. Code order no
  longer reports each continuation line of a wrapped statement (such as a ternary's `?` and `:`
  lines) as main code of its own.

## [0.1.50] - 2026-10-30

### Fixed

- `new thing --template` and `new thing-template --base` fetch a platform template or shape into
  the platform cache holding the workspace lock, also for a plan, and the plan's effects say it
  wrote the cache; a plan with nothing to fetch still takes no lock. Before this, the cache was
  written before any lock, so two commands could lose each other's entries.
- MCP `permissions_push` reports an applied push that did not write everything as an error
  (`isError`), naming what was pushed, what failed and why, and what is not on the server; it
  returned a normal result with `ok: false`.
- A failure part-way through a server write now says what had already changed, and that running
  the command again finishes the rest: a permission push (the sets of the entity already
  written), a localization push (tables imported, tokens deleted), `users seed` and
  `users delete` (steps done), and `ext import` or `ext remove` when the read that confirms
  them fails (the change was sent and may have happened).

## [0.1.49] - 2026-10-30

### Fixed

- A mashup parameter's default is written and read as Composer keeps it: the root property of
  the parameter's name (a JSON default as an object), with no `DefaultValue` in the parameter's
  definition. `mashup describe` and `mashup param` now see a default set in Composer.
- `db query` and `db run` check that the temporary Thing's generated name is free before importing
  it; a taken name was imported over and then deleted by the cleanup.
- `db clean` deletes a leftover temporary Thing only when its description is the one twaco gives
  it, not on its name and template alone.
- `datatable copy` refuses when the source returns another number of rows than it counted, and
  its read-back check needs one matching row for each copied row, so two equal rows need two.
- `twaco types` (and the refresh after sync, extract and adopt) writes every changed declaration
  file, and with `types platform` the platform cache, in one transaction under the workspace lock:
  a failure leaves the old set whole instead of some files new and some old.
- Taking the workspace lock removes only temporaries named as twaco names them, and warns about a
  lookalike instead of deleting it.
- Backup sets are pruned only after the forced push, forced deploy or delete they guard succeeds.
- A UTF-8 byte-order mark at the start of a sidecar (which a Windows editor may add) is read as its
  encoding, not its content: sync, check and adopt no longer see a script that only gained one as
  changed, no longer fold U+FEFF into the entity's script, and read a `fields.json` or
  `content.json` that has one. Extract, adopt and sync keep the mark when they rewrite the file.

## [0.1.48] - 2026-10-30

### Fixed

- Entity comparison hashes are version 10: stored JSON and QUERY values, VEC values, TIMESPAN and
  VARIANT defaults and nested INFOTABLE cells compare as the server stores them. Run
  `twaco entity status --all --record` once to record the new baselines.
- A TIMESPAN property default is sent in the form an import reads (`start,end,period`) even when
  the file holds the form the server exports (`{period=Ă˘â‚¬Â¦, start=Ă˘â‚¬Â¦, end=Ă˘â‚¬Â¦}`), which an import
  misreads: before this, deploying a pulled TIMESPAN default reset or garbled it.
  `thing property add --default` accepts a TIMESPAN. A VARIANT default stays refused: a 10.2
  server imports it once and then fails every later import of the entity.
- A style or theme value holding `]]>` can be edited and cloned after it is created.
- `entity delete` puts back the defaults it cleared to break a cycle when the entity is not
  deleted after all.
- MCP `entity_new` creates `twaco.toml` for a first project in an empty root, as the CLI does.
- `thing property add` checks that a VEC2-VEC4 default has that many numeric components.
- The rows of an infotable value compare by its own DataShape's types: a server stores a NUMBER
  cell `1` as `1.0`, which read back as "not kept".
- Mashup parameters accept a JSON `--default`, and names holding `-`, non-ASCII letters or a
  leading digit, all of which the server keeps.
- Stored JSON and QUERY property values compare with their keys sorted, as the server stores
  them. Before this, a Thing with a persistent JSON or QUERY property whose keys were not in order
  read back as "not kept" after a deploy.
- `new timer` and `new scheduler` accept `]]>` in `--then` and `--script`, writing split CDATA.
- `entity delete` breaks a cycle made by a THINGNAME property default that names a Thing of the
  set depending on the entity: it imports the entity without those defaults, then deletes the
  Thing first. Before this, the server refused both deletes.
- `entity pull` says when the entities are already in sync instead of "pulled 0 entities", and
  prints the entities it skipped for lack of a baseline when applying too. Its JSON adds `in_sync`.
- A ConfigurationTable cell is typed by the table's own fields only; a field of the same name
  inside an INFOTABLE cell no longer changes how the table's cell compares.
- `entity pull` given two names for one entity pulls it once instead of refusing.
- `new scheduler` writes a `--cron` holding `]]>` as split CDATA instead of malformed XML.

### Added

- `thing property add --persistent` accepts an INFOTABLE property, writing an empty table of its
  repository DataShape's fields as the stored value, as the server does. It was refused on the
  grounds that an import re-stamps the value, but comparisons have ignored that stamp since hash
  version 6.
- Properties, service parameters and DataShape fields take every base type of the 10.2 platform,
  such as XML, VEC2-VEC4, IMAGE, THINGCODE, TIMESPAN, VARIANT, GROUPNAME and PROJECTNAME. A
  persistent one gets the stored value the server writes for its type; a persistent TIMESPAN with
  a default, or VARIANT with one, is refused. VEC values compare as the doubles the server stores.
- Property, service and parameter names may hold `-` and non-ASCII letters, which the server
  accepts; a leading digit and a dot stay refused, as the server refuses them.
- `mashup new --param` takes an INFOTABLE parameter as `name:INFOTABLE:DataShape[:DIRECTION]`,
  as `mashup param add` already did, and mashup parameters take every platform base type.
- `]]>` is accepted in style, state, theme and menu values, in menu items, in AI agent text and in
  `--run-as`, written as split CDATA.
- `new project` in a folder with no `twaco.toml` creates one declaring the project.

## [0.1.47] - 2026-10-29

### Fixed

- Entity comparison hashes are version 9. Split CDATA payloads compare as their joined text,
  EventDefinitions and subscriptions compare by name, and declared LOCATION and QUERY values
  compare as the server stores them. Run `twaco entity status --all --record` once to record the
  new baselines.
  Before this, a script containing `]]>` that the server stored trimmed read back as "not kept",
  and the next deploy was refused.
- `new thing` writes the stored value of each persistent property the Thing inherits from its
  repository templates and shapes, which the server adds on import.
- A failed project import shows the Importer's reason from the ApplicationLog (such as a name
  conflict or a bad index field) after the HTTP status.
- Deploy no longer re-imports a project whose entities are all already on the server; it reads
  them back and records their baselines. When deploy refuses, it prints what the other entities
  would do before the refusals.
- `access explain` says when the entity has no such service, or the server no such user, instead
  of answering "allowed" or printing a raw 404.
- `thing property add` writes DATETIME defaults in UTC milliseconds, and service, subscription,
  property-default and localization editing accepts `]]>` by using split CDATA. `new data-table`
  writes semicolon-separated multi-column indexes, which the server accepts.
- `check` reports a property, service or event sharing a member name in one entity before the
  importer rejects it. `appkey show` preserves expiration milliseconds, `call Thing.Service`
  gives the two-argument invocation hint, and CLI summaries handle long gate names and singular
  occurrences correctly.

## [0.1.46] - 2026-10-29

### Added

- `requirements.toml` supports `[optional.entities]` for dependencies that are allowed to be
  absent from some target servers.

### Fixed

- Entity comparison hashes are version 8. A NUMBER, INTEGER, LONG or JSON value whose type the
  entity declares compares by value (the server returns `10800000.0` as `1.08E7` and JSON
  compacted with sorted keys), PropertyDefinitions compare in any order, and an empty script
  equals the server's `<code/>`. Entities twaco authored no longer deploy as "not kept" and then
  get refused. Run `twaco entity status --all --record` once to record the new baselines.
  Adopt compares through the same rules.
- `new timer` and `timer set` write the update rate as the server does; `thing property add`
  refuses a LONG default beyond 2^53, which the server would round.
- `init --from-server`, `entity pull` and adopt keep a stored property value's `Timestamp` and
  `Quality`; without them the server refused the whole project import. Deploy refuses such a
  value before importing.
- `entity pull --all` names the entities it skips for having no baseline.
- The no-baseline refusal no longer prints runs of spaces; with `--force`, deploy shows the
  reason without the advice.
- `model resolve` answers 0 for a template or shape no Thing implements; `types --check` with no
  TypeScript installed says how to install it; an XSD whose occurrence counts overflow is
  refused instead of mis-validated.

## [0.1.45] - 2026-10-29

### Fixed

- The `structure` gate now finds the export schema in the Eclipse plugin JAR's nested
  platform-common JAR, and in an Eclipse distribution zip, without copying the vendor schema.
- User-scoped MCP registrations no longer pin `TWACO_ROOT` to the solution that configured them.
- `types --check` names the TypeScript version it ran, and refuses a compiler that does not
  report a known type error twaco plants, rather than reporting a silent compiler as a pass.
  TypeScript 7 reports fewer JavaScript findings than 5.x, such as a value that may be null.

## [0.1.44] - 2026-10-29

### Added

- `twaco check` has an offline, advisory `structure` gate. Set `[gates] structure_xsd` (or
  `TWACO_STRUCTURE_XSD`) to an XSD, Eclipse plugin JAR, or directory; the vendor schema is read
  only at runtime and is never stored by twaco. It reports unknown attributes, unexpected or
  missing children, text where only elements belong and values of the wrong type (a boolean that
  is not `true`/`false`). Child order, `aspect.*` attributes, server-computed sections, an empty
  `ExtensionPackages`, the empty `Subscriptions` a 10.2 export writes under a Thing, and
  collections the schema does not know are not findings.

### Notes

- A `fields.json` written before 0.1.43 lists fields as its XML did. It still reads as in sync;
  the next `extract` of that DataShape rewrites it once, in ordinal order.

### Fixed

- `twaco sync` leaves an unedited service script whose lines all end `\r\r\n` (a CRLF export
  checked out with CRLF conversion) alone again. Since 0.1.40 it counted those endings as mixed
  and rewrote the payload, so every sync reported the script as changed.

## [0.1.43] - 2026-10-29

### Changed

- `twaco deploy` and `twaco entity push` (MCP `deploy`: `differences` on each `not_kept` item)
  say where an entity read back "not kept" differs from what was sent: up to five paths such as
  `Project[P]/@dependsOn: changed`, compared as the hash compares them. Paths carry element and
  `name` attributes only, never a value.

### Fixed

- `twaco adopt` rewrites a DataShape's `fields.json` and a DataTable's `datatable.json` along
  with the XML it adopts. They were left as they were, and `sync`, which reads them as the source
  of truth, put the old field description, type or aspects back. A sidecar edited since the last
  sync is never overwritten: the adopt is refused and nothing is written. A DataShape or
  DataTable the adopt creates gets its sidecar too.
- `fields.json` lists a DataShape's fields in `ordinal` order wherever its XML came from. A
  server export lists them by name, so a pulled DataShape's sidecar came out in another order
  than an authored one. A `fields.json` written in another order still reads as in sync.

## [0.1.42] - 2026-10-28

### Added

- `twaco model resolve <ThingTemplates|ThingShapes>/<name>` (MCP `model_resolve`): how many
  Things implement a template or shape on the server, and the first of them.
- `twaco entity inspect <Collection/Name>` (MCP `entity_inspect`): an entity's members on the
  server, each with what declares it, and with `--values` a Thing's current property values.
- `twaco access explain <user> <Collection/Name> <service>` (MCP `access_explain`): whether the
  user may invoke the service, from the server's run-time check and the entity's visibility
  through the user's organizations, with the reasons; the service is never invoked.
- `twaco mcp configure <codex|claude-code|cursor>` registers twaco's MCP server with the client:
  a plan until `--apply`, only twaco's entry added, the old file saved beside it, nothing done
  when the entry is already there, a different one replaced only with `--replace`.

- `twaco mashup remove`, `mashup unbind`, and `mashup off` (MCP `mashup_remove`,
  `mashup_unbind`, and `mashup_off`) remove a widget/subtree, one binding, or one event handler
  offline. Widget removal refuses unproven references; `--cascade` removes only the bindings and
  events it can prove depend on the widget and leaves orphaned data calls for review.

## [0.1.41] - 2026-10-28

### Added

- `twaco sync --json` and `twaco bundle --json` print the report the MCP `sync` and `bundle` tools
  return.
- `scripts/live_smoke.py` builds a small app on a disposable test server with twaco, checks after
  each step that the server kept what was sent and that every entity is in sync, and deletes it.

### Fixed

- `twaco localization set`, `new`, `remove`, `pull` and `push` accepted `--json` and printed text;
  they print the JSON the MCP tool returns.
- `twaco check` (`mashup bindings`) reports a dropdown's or list's display or value field, or a
  chart's axis or data field, naming a field the result bound to the widget does not have.

## [0.1.40] - 2026-10-28

### Added

- `twaco mashup add` (MCP `mashup_add`) places widgets the solution's `[[extension]]` projects
  define: twaco reads a JavaScript `TW.IDE.Widgets.<type>` definition or a TypeScript
  `@TWWidgetDefinition` class and writes Composer's base properties plus the literal defaults the
  source declares. `--prop` reads a property with no default as its base type, or as JSON.
- `twaco types --platform` also caches the mashup builder's code of the extensions installed on
  the server, and `mashup add` places their widgets offline: web-component widgets
  (`TW.Widget.widgetWrapper.config`) and `TW.IDE.Widgets` definitions alike.

- A new `check` gate, `project dependencies`, names a project a Project file's `dependsOn` lacks
  although its Things or ThingTemplates use that project's ThingTemplate or ThingShape. The server
  adds such a project on import, which made the Project read back not kept (verified on 10.2; a
  base DataShape adds nothing).

- `check` finds a removed DataShape field still in use: the `mashup bindings` gate reports a grid
  column for a field the result bound to the grid lacks, and the `result shapes` gate a row the
  script adds to the result with a field the declared DataShape lacks.

### Changed

- `twaco call` refuses an argument in the service's place (`call Entity.Service limit=3` sent
  `limit=3` to the server as the service name) and shows the form it meant.
- `twaco entity status` says when entity files are behind their sidecars, which it does not
  compare; an edited script or an adopt read as in sync before.
- `twaco sync` no longer leaves a carriage return from a CRLF script in an LF entity file, and
  repairs a file a sync left that way; `mashup param add` and `set` keep a CRLF mashup CRLF.

- `twaco doctor` (MCP `doctor`) reports the server's ThingWorx version and warns when it is not
  the version of the widget catalogue (10.2) that mashup add, new and validate judge widgets by.
- `twaco adopt --apply` refuses to create a mashup whose sidecar folder already exists, or that
  differs only in letter case from a mashup in the repository: creating it overwrote the other
  mashup's sidecars.
- `twaco deploy` (MCP `deploy`, `added_dependencies`) explains a Project read back "not kept"
  because the server added projects to its `dependsOn`: importing an entity that needs another
  project adds that project. The server keeps what the file declares otherwise, so pulling the
  Project once settles it.
- `twaco mashup new` refuses a name that differs from an existing mashup's only in case, which
  ThingWorx refuses too ("Already Exists, With Different Case", verified on 10.2); before, only
  a case-insensitive file system stopped it.
- `twaco adopt` lists conflicts and skipped entities under "not applied" rather than "applied",
  says "Nothing was adopted" when that is so, and, with no base, names the conflicting entities
  that are as last deployed to (or recorded against) the default profile's server, for which
  `entity pull` is the way.
- `twaco deploy --apply` reports "create" and "update" for what it sends, not "would create".
- `twaco update` prints the executable's path without Windows' `\\?\` prefix.

## [0.1.39] - 2026-10-27

### Added

- `twaco ext new <name> --widget` (MCP `ext_new` with `widget`) lays out a widget extension
  project as the ThingWorx widget template does: package.json (`packageName`, `version`,
  `author`, `minimumThingWorxVersion`), TypeScript IDE and runtime widgets on
  `typescriptwebpacksupport`, and an esbuild `build.mjs` that writes `zip/<name>-prod-v<version>.zip`
  with a generated metadata.xml. Verified on ThingWorx 10.2: the widget is listed and edited in the
  mashup builder and renders at runtime.
- `twaco ext build [<root>]` (MCP `ext_build`) builds an extension project's zip, with npm, yarn
  or pnpm, its Gradle wrapper, Gradle or Ant, or packs one that has no build itself, and reports
  its widgets and entities and any file its metadata.xml names that the zip lacks. A build that
  stops on `ERR_OSSL_EVP_UNSUPPORTED` (webpack 4 on Node 17 and later, as in the template's
  older projects) is run once more with `NODE_OPTIONS=--openssl-legacy-provider`.

### Changed

- `ext deploy` builds, bumps and checks package.json widget projects too, the webpack template's
  and gulp projects that keep metadata.xml at the root included: the version is package.json's
  (a root metadata.xml is bumped with it, and `ext check` reports one that disagrees), and the zip
  is under `zip/`. A zip missing a file its
  metadata.xml names is refused before it is sent.
- `ext new` adds the Gradle wrapper to a new Java project when Gradle is installed, so it builds
  with `gradlew build` anywhere.
- `ext check` checks a package.json widget project's package.json and entry points.

### Fixed

- twaco runs Gradle with `--no-daemon` and stops waiting for a build's output soon after the build
  itself ends: a Gradle daemon left running held the output open, so `ext new` (adding the
  wrapper) never returned to a caller reading its output.

## [0.1.38] - 2026-10-27

### Added

- `twaco block list | show <block> [--server]` (MCP `block`): the solution's Solution Framework
  building blocks from the repository (type, version, entry point, manager, organization and
  groups, permission helper, dependencies) and, with `--server`, the framework's version, state
  and deploy order for each, with a note when the version differs or the block is not configured;
  `show --server` adds the parameters its `DeployComponent` takes.
- `[project.deploy] framework = true` runs a building block's deploy step as the Solution
  Framework does: after the import, unless the block is already `Configured` (`deploy
  --redeploy-blocks`, MCP `redeploy_blocks`, runs it anyway), its entry point's
  `DeployComponent` with the `deploymentConfig` parameters, which must hold what
  `GetComponentDeployConfigurationParameters` requires and pass
  `ValidateComponentDeployConfigParams`; a true result sets `componentDeploymentState` to
  `Configured`, an exception sets `Error`. The plan says which blocks would run (MCP
  `building_blocks`) and calls none of these services.
- `twaco block version <block> (<x.y.z> | --bump patch|minor|major)` (MCP `block_version`) writes
  the entry point's `componentVersion` and the Project's `packageVersion` together; plan unless
  `--apply`.

### Changed

- `check` accepts a service implemented with no local definition when an ancestor defines it: a
  template or shape of the solution or of an `[[extension]]`, or one in the platform cache
  (`twaco types --platform`), such as the Solution Framework's `DeployComponent` or a platform
  template's resolver services. Only a definition found counts; the rest still need
  `[validate] inherited_overrides`.

### Fixed

- A building block's lifecycle state on its entry point (`componentDeploymentState` and the
  deploy, upgrade and migrate status tables of each project's `Things/<project>.EntryPoint`) is the server's: an
  import keeps the server's values and comparisons leave them out. Before, every deploy reset a
  configured block to `Not Configured`, and once the Solution Framework had configured it, the
  next deploy refused its entry point as changed on the server.
- `new building-block` with no description writes an empty value, which the first deploy reads
  back as kept, rather than a whitespace one the server does not keep.

## [0.1.37] - 2026-10-27

### Added

- `[[extension]] root = "../Acme_Extension"` reads a Java extension's source checkout, which may
  sit beside the solution: its `metadata.xml`, the services, properties and events its Java
  annotations declare (with those of superclasses in the same project) and the DataShapes it
  ships. `impact` on an extension template's service names the solution's Things, scripts and
  mashups that use it, `catalog` shows its signatures marked `[extension <name>]`, and the mashup
  binding checks resolve its services. The extension is only read; no command writes to it, and
  an absent or unreadable one is reported without stopping anything else.
- `twaco ext check [<root>]` (MCP `ext_check`) checks a Java extension project in its own folder,
  offline and without a solution: classes `metadata.xml` names that the source lacks, an undeclared
  `thingPackage`, JarResources files that are not there and are not the jar the build makes,
  widget files, `packageVersion` against `extension.properties`, duplicate services, properties
  or events, and base types; notes for what it cannot prove. It exits non-zero on a finding.
- `twaco ext new <name>` and `twaco ext add thing-template|thing-shape|resource|widget|jar <name>`
  (MCP `ext_new`, `ext_add`) lay out a Java extension project (Gradle build that makes the
  importable zip, metadata.xml, the Extension SDK's jars in `twx-lib/`) and add to one: the Java
  class or widget files with their metadata.xml entry, which keeps its formatting. A plan unless
  `--apply`; an applied run ends with `ext check`.
- `twaco ext deploy [<extension>]` (MCP `ext_deploy`) builds one of the solution's
  `[[extension]]` projects, has the server validate the package it makes and, with `--apply`,
  installs it and confirms the server lists what its metadata.xml declares. `--bump
  patch|minor|major` raises `packageVersion` first, since the server skips a version it has, and
  puts it back if the build fails, or the install fails and the server lacks the new version;
  an upgrade queued for the server's restart is reported as queued.
- `twaco ext intellij` installs IntelliJ IDEA live templates for the ThingWorx extension
  annotations (service, parameter, properties, events, subscriptions, configuration table,
  logger) and External Tools for `ext check`, `ext add` and `ext deploy`; the files are also in
  `editors/intellij/`.

- `javadoc` can read the matching, offline Javadoc packaged in a ThingWorx Extension SDK: pass
  `--sdk`, MCP `sdk`, `TWACO_SDK`, or a local profile's `sdk` path (SDK zip, extracted folder or
  Javadoc jar). Results report the SDK version and jar source without copying PTC files into the
  repository or cache.
- Discovery reads every collection a ThingWorx export can hold, so a project's ThingGroups,
  NotificationDefinitions, DataTags, Roles, PermissionGroups, ScriptFunctionLibraries and the
  other system collections deploy and bundle like the rest. `check`'s project gate names a
  folder under a project root that holds entity documents in no collection folder (a misspelt
  `Thinsg/`, say), which deploy and bundle would otherwise leave out without a word.
- The reference index reads AI agents and MCP namespaces: a namespace's tools and service
  resources refer to the service on their Thing, template or shape, a File resource to its file
  repository, and an agent to its namespaces, hierarchy resolver, taxonomy types and skill
  repositories. `impact`, `unused` and the other index readers see them as structural, so
  `impact <Thing> --member <service>` names the namespace whose tool calls it and the agent that
  uses that namespace.
- A new `check` gate, `ai references`, finds what breaks an agent: a tool calling a service its
  provider, what that inherits, or the platform cache for a platform template does not declare;
  a provider of the wrong kind; a namespace an agent references that is not there; an allowed
  tool, resource or prompt the namespace does not define; a taxonomy type of the wrong kind; a
  resolver that does not implement `HierarchyResolver`; and an MCP File resource or skill whose
  file the `[repositories]` mirror does not hold, which makes the import refuse the namespace. A
  provider, taxonomy type or resolver under the solution's own projects that the repository
  lacks is a note, since another project may share the prefix.
- `new mcp-namespace` (tools, service and file resources, prompts) and `new ai-agent`
  (namespaces and what it may use from each, skills, hierarchy resolver, taxonomy rows, system
  prompt), with MCP `entity_new` kinds `mcp-namespace` and `ai-agent`. Each reference is checked
  as the `ai references` gate checks it, and the files are the platform's 10.2 export, so a
  first deploy reads back as kept. ThingWorx refuses a tool, resource or prompt without a
  description: a tool takes its service's, a prompt its text, and `--describe` sets any.
- `mcp-namespace add|remove`, `agent allow|disallow`, `agent taxonomy add|remove`,
  `agent skill add|remove` and `agent set` (resolver, instructions, routing description, display
  name), and the matching MCP `entity_edit` actions. Each writes what `new` would have written,
  and undoing an edit gives back the same bytes. Removing a namespace item takes it out of every
  agent that allows it, because the import refuses a namespace that drops an item an agent on
  the server still allows.
- `deploy` removes a namespace item an agent allows in one run. Before the first import it
  imports each deployed agent whose server copy allows an item a deployed namespace drops as
  that copy without those allowances, then the bundles as usual; the plan says so for each agent
  (MCP `agents_narrowed_first`, items by kind). If the bundle that writes the agent does not
  import, the server's own copy is put back; when a namespace it was narrowed for did import, it
  stays narrowed, which is what that namespace allows, and the baseline records it. An agent on
  the server outside the deploy that allows a dropped item refuses the deploy before anything is
  sent, naming the agent and the items.
- The reference index reads more structure: a Thing's or template's value stream, a data
  table's or stream's DataShape, a Network's Things, a Menu's mashups, a mashup's master, and the
  users and groups in a group or an organization. `impact` on a value stream lists the Things
  logging to it, on a group the organizations it belongs to. `unused` treats Networks, Menus, AI
  agents, MCP namespaces, groups and organizations as entry points, since the platform uses them
  by their being there, so a Thing in a hierarchy, or one whose service an agent's tool calls, is
  no longer reported.
- ThingGroups are read into the index too: `impact` on a Thing names the ThingGroups that hold it,
  and `unused` treats a ThingGroup as an entry point.
- `check`'s project gate reads an entity's model tags: a tag that is not `Vocabulary:Term`, and
  a term that a fixed vocabulary of the solution does not have. A vocabulary the solution does
  not define is the platform's or another solution's and is not judged.

### Changed

- The reference index reads the solution once instead of twice, and `trace`, `docs` and
  `mashup describe` reuse what it read rather than reading every entity again for each mashup.
  On a 228-entity solution with 12 projects, `trace` fell from about 2.7 s to 0.22 s, `docs`
  from 0.64 s to 0.28 s, `unused` from 0.43 s to 0.22 s and `mashup describe` from 0.23 s to
  0.12 s. `check` reads the solution once for all its gates rather than about nine times, and
  went from about 1.2 s to 0.64 s; `mashup validate` reads it once rather than twice. The
  answers are unchanged.

### Fixed

- The AI agent reader no longer panics on a self-closed empty value, such as `<entityType/>`,
  which the Exporter writes where a file export writes an empty pair of tags.
- `ext import --apply` (MCP `extension_write`) reads the server's install report, not only its
  validation: an upgrade the server queues for its next restart is reported as queued rather
  than as an HTTP 406 error, a refused install says why in one line rather than as a cut-off JSON
  reply, and a version the server has already is refused up front, since the server skips it
  while answering success.
- `search --modified-since` checks the order of every dated row, not only those before the
  cut, so a server that ignores the order is refused instead of a newer change behind an older
  one being left out unseen.
- `javadoc service` reads a call whose arguments hold an array, such as
  `Resources["InfoTableFunctions"].Sort({ rows: [] })`, and an entity name holding a bracket.
- twaco's own copy of a service call's body, which for `db` carries the database password, is
  zeroed once the call returns rather than when the command ends, as its other credential copies
  already were. Copies inside the HTTP library are outside its reach.

## [0.1.36] - 2026-10-25

### Added

- `search --modified-since <when>` lists only what changed on the server since then (`1d`, `12h`,
  a date or a timestamp), newest first: what someone changed in Composer since the last deploy.
  `--sort name|modified` picks the order, and each result says when it last changed. The window
  is cut by twaco from the newest-first list rather than sent to the server, and a reply out of
  order or without dates is refused, so a filter the server ignores cannot widen the list
  silently. The MCP `search` tool takes `modified_since` and `sort`.
- `impact --server` (MCP `impact` with `server: true`) also asks the server what refers to the
  entity, one step away: its dependency graph, and for a template or shape the Things that have
  it. Each dependent is marked when the repository does not have it, which the offline answer
  cannot see. The server's graph is structural only, and it is reported beside the repository's
  answer, never merged into it. A disabled Thing, an entity the server lacks, or a server that
  cannot be reached is said in a note, not shown as having no dependents, and the repository's
  answer is still given.
- `javadoc service <ref>` (MCP `javadoc` with `action: "service"`) reads one service as a script,
  a log or a REST path names it: `Resources["InfoTableFunctions"].Sort`, `Things/Name.Service`,
  `me.Service` or `Class.member`. It finds the class that declares the member, looking in the
  classes it extends, and says where it found it. A Resource or Subsystem the Javadoc lacks is
  answered from its type's class, with a note saying so. A miss names the classes searched and
  those that do declare a member of that name.

## [0.1.35] - 2026-10-24

### Changed

- `logs level` is a subcommand of `logs` rather than a first operand named `level`. `--sublogger`,
  `--reset` and `--apply` belong to it alone, so `logs <log> --reset` is a usage error from the
  parser, and any option before `level` (`--profile` and `--log` included) is refused instead of
  being dropped: write `logs level <log> --profile <name>`. `--json`, which `logs level` accepted
  and ignored, is refused. `logs --help` now shows reading only; `logs level --help` shows the
  level usage.
- A tab, line feed or carriage return in a value twaco writes into an attribute is written as a
  character reference, so a server's XML parser reads it back as given instead of as a space.

### Fixed

- Every command that writes a value into an XML attribute refuses one holding a character XML 1.0
  cannot hold (a control character other than tab and line breaks, U+FFFE, U+FFFF) and names it.
  Before, only `package` refused one; the rest wrote a file no XML parser reads.
- Credentials are zeroed in every copy twaco makes of them: a profile's address, user and
  free-form values (such as `database_password`), the values read from `TWACO_*` and `TWX_*`
  variables, the `Authorization` header, the forms kept for scrubbing error messages, the values
  hook output is redacted with, and the password sent to `EncryptPropertyValue` by `db`. A
  client's debug output no longer shows the forms it scrubs.

## [0.1.34] - 2026-10-24

### Changed

- `--every` (timers) and `logs --since` (CLI and MCP) read one duration grammar: `500ms`, `30s`,
  `15m`, `2h`, `1d`, compounds such as `1h30m`, and ISO 8601 such as `PT15M`. Before, `--every`
  took no days and `--since` no milliseconds. A bare number is still milliseconds for `--every`.
- `[unused] keep` patterns use the glob dialect every other `twaco.toml` pattern uses: `*` stays
  within one `/` step and `**` crosses steps. CONFIGURATION.md now describes the dialect once.

### Added

- `network import` reads a semicolon-separated CSV when its header has semicolons and no comma,
  as spreadsheets save CSV where the decimal mark is a comma.

### Fixed

- `bundle` no longer follows a linked folder under a collection, which bundled entities from
  outside the solution; it now walks exactly as entity discovery does, so a link under a
  collection makes it refuse, as `deploy` refuses, and `check` names the link.
- `move` refuses a service sidecar folder that is or holds a link rather than deleting the files behind
  it, and removing emptied folders never enters a link.

## [0.1.33] - 2026-10-24

### Fixed

- `help read --section` no longer takes a `#` line inside a code block for a heading, which cut
  the section short.

## [0.1.32] - 2026-10-24

### Fixed

- `init` writes a project name or root holding a line break or another control character as a
  TOML string that reads back, rather than one `twaco.toml` cannot parse.

## [0.1.31] - 2026-10-24

### Fixed

- `rename param` finds a parameter key in `twaco.toml` however its table is written: under its own
  `[project.deploy.deploy_parameters]` header (refused before), dotted, or inline across lines,
  where a comment holding `old =` was renamed instead of the key. A quoted key spelled with an
  escape is refused rather than guessed.

## [0.1.30] - 2026-10-23

### Changed

- `import <file.xml>` now preserves configured `server_owned` parts for existing server
  entities, like deploy; archives refuse when preservation is needed and source-control imports
  warn that they cannot preserve those parts.
- Baselines are now per server profile, in `.twaco/baselines/<profile>.json`, so status and deploy
  against one server no longer judge changes by what was recorded against another. The former
  `.twaco/baseline.json` is read as the `default` profile's and removed when that profile next
  records; other profiles begin without one (`entity status --all --record --profile <name>`
  records every entity that already matches). `doctor` reports each profile's baseline and warns
  about a legacy file left beside a new one.

### Added

- MCP `call` without `dry_run` runs services known to only read: platform reads from a list
  reviewed from the ThingWorx Javadoc (never for a service name the repository defines) and
  `[call] read_only` entries in twaco.toml. The result says `read_only`.
- `deploy` and `bundle` can select changed entities with `--changed-since` and remove selectors
  with `--exclude`; bundle can write a chosen `--out` file and apply profile mashup patches.
- Per-profile `server_owned` rules and mashup property `patches` in `twaco.toml`.
- `call --json` writes exactly one complete service reply to stdout; call logs and notices remain
  on stderr.
- Localization status identifies the token fields that differ, including local and server values
  in its JSON and MCP detail results.
- MCP `bundle` can record a handoff, and `adopt --suggest-base` ranks recorded handoffs for an
  export; adopt now explains how to provide a base when none matches.
- `config-table <thing> <table> --compare <backup>` (MCP `config_table` action `compare`) compares
  the server's table with a backup, including one whose rows share a key.
- `entity status --ancestor <export.xml>` (MCP `status` `ancestor`) uses an export as the common
  ancestor instead of the recorded baseline, so a workspace whose baseline is missing or from an
  older hash version can still tell server changes from local ones. It records nothing.

### Fixed

- `adopt` compares lists by what their members are, not where they sit: a mashup's widgets by
  `Properties.Id` (a container's widget order is one change of its own), bindings and events by
  what they connect (their `Id` is regenerated by Composer), permission blocks by resource and
  principals by type and name. A reorder is no longer a change of every member, and a Group and
  an Organization of the same name no longer hide each other. `ignore_paths` written against the
  old positional paths (`DataBindings[3]`) need the new member paths shown by `--detail`.
- `config-table --diff` compared only the first of several rows sharing a key; rows are now
  matched by position when a key repeats, and the output says so.

## [0.1.29] - 2026-10-23

### Added

- `doctor --json` and `projects --json` return the same structured reports as their MCP tools;
  the projects report, and MCP `projects`, now list misfiled entity documents.

### Fixed

- `types` whose write fails after other generated files were already updated names those files
  (the first five) and says to run it again, instead of reporting only the failed write.
- The MCP server bounds what a client can make it hold: at most 32 queued calls (more are
  answered busy, `-32000`) and messages of at most 32 MiB (a longer one is answered `-32000` and
  skipped).
- Workspace writes now refuse symbolic links and Windows junctions below the solution root,
  preventing writes through `.twaco`, sidecar, project, repository, or localization roots.
- `types --check` runs its configured TypeScript compiler without twaco credentials, with a
  600-second deadline and a 16 MiB cap on each output stream; compiler output also redacts
  credential values before twaco returns a finding or error.

## [0.1.28] - 2026-10-22

### Added

- `twaco entity pull <entity>...|--all` (and MCP `entity_pull`) takes the server's version of an
  entity whose working file is unchanged since its baseline: the server's export in the file's own
  envelope, layout and line endings, its sidecars, and its baseline. A deploy whose read-back finds
  an entity changed by the server now names it.
- `new thing --template`, `new thing-template --base` and `--shape` fetch a platform template or
  shape the repository does not use yet (FileRepository, RemoteThing) into the platform cache.
- `twaco new project` writes a Project entity (and its `[[project]]` with `depends_on` when the
  solution does not declare it yet), so a solution's entities stop landing in `PTCDefaultProject`
  on import; `twaco new group` writes a Group without members.
- `config-table <thing>` without a table (MCP `config_table` action `list`) lists the Thing's
  configuration tables.

### Changed

- `repo mv` moves the copy under `filerepository/` with the server's file, and `repo rm` removes it
  when it is identical to what the server had (a differing copy is kept and named).
- `localization set --table <language>` creates that table's file on first use, as it does for
  Default, instead of asking for `localization new`.
- `adopt` reports an element only one side has as one difference, with its attributes, and no
  longer counts a stored property value's Timestamp and Quality, as `entity status` does not.
- A recipe whose binding is already in the mashup leaves it as it is instead of refusing.

### Fixed

- `deploy` refuses a project that is neither bundled nor present on the server, preventing its
  entities from silently landing in `PTCDefaultProject`.
- `deploy` says how many baselines it recorded instead of "baseline written once".
- `call` refuses arguments the service's signature in the repository rules out (an undeclared
  parameter, a value its base type cannot take, a required parameter left out), and a 406 from the
  server says to check them.
- The help shows the `--state` spec format of `new state` and `state set`, and the error for a
  malformed spec quotes it; `thing service add --then` and `entity push` show what they take.
- `logs` names the platform's logs when the server does not know the one asked for.
- `entity delete` of Projects deletes one whose `dependsOn` names another in the set first; the
  server refuses to delete a Project another still needs.
- `entity status` reports `converged`, not `both-changed`, when the working file and the server
  both changed since the baseline to the same content (as after `adopt --apply` of a server
  change); it is not drift and `--record` records it.

## [0.1.27] - 2026-10-22

### Added

- `init --from-server` in a folder that already has a `twaco.toml` adds the named projects, each in
  its own folder: `twaco.toml` is only appended to, and only the added projects' sidecars and
  baseline are written.
- `init --from-server` also pulls the localization tokens the new projects own; a failed pull is
  reported and left to `twaco localization pull`.
- MCP tool `init_from_server` does the same in the MCP server's root.

### Fixed

- `init --from-server A B --apply` no longer reads `--apply`, `--json` or `--profile` after the
  project names as more project names.
- `init --from-server` proposes `[[server_owned]] parts = ["members"]` for a Group or Organization
  whose user members the server's export leaves out, so it records in sync instead of never; and
  drops the deploy-order hint when the server gave the projects' `depends_on`.
- A new entity written by `init --from-server` or `adopt` keeps its export's CRLF line endings in
  the envelope too, instead of mixing LF lines in.

## [0.1.26] - 2026-10-21

### Added

- `init --from-server <project>...` starts a repository in an empty folder from projects that
  exist only on a server: one file per entity, sidecars, `twaco.toml`, the agent files and the
  baseline, planned unless `--apply`.
- `localization pull`, `set` and `remove` edit one table at a time in extension exports that hold
  several localization tables, preserving every byte outside the table being changed.

### Fixed

- A new entity whose script is split across CDATA sections (to hold a `]]>`) was written with the
  sections framed by new whitespace, which changed the script, so it never came out in sync.

## [0.1.25] - 2026-10-21

### Added

- `adopt` maps the literal arguments scripts pass to a service parameter the export retypes to
  values the new base type takes (`"42"` to `42` for a `LONG`), on apply, and names the ones it
  cannot map and a default the new type does not take.
- `deploy` checks `requirements.toml` against the server it deploys to, in its `requirements`
  gate: an unmet platform, extension or entity requirement stops it before any import.
- `doctor` warns when a `[[server_owned]]` rule names `members` but matches no Group or
  Organization, or property values but matches no Thing or ThingTemplate: such a part hides
  nothing.
- The `localization tokens` gate notes, without failing, each language table's untranslated
  solution tokens and the Default tokens no entity or sidecar script names. MCP `check` with
  `detail: true` gives each gate its `notes`.

### Changed

- A deploy the gates stop lists what each blocking gate found (CLI text and `--json`, and MCP
  `blocking_gates[].first`, all with `detail: true`), and its stage is `gates`, not
  `offline gates`: the live parse and requirements gates read the server, so `twaco check` alone
  could not show them.

### Fixed

- On Windows, a gate's finding for an unreadable file named only the drive letter (`C`) as its
  file; both gates now name it relative to the repository.
- A `[[check]]` hook with `needs_credentials` that printed a server URL carrying
  `user:password@` printed the password; twaco now hides the user and password, and the
  password alone, as written and decoded.
- `requirements check --profile <name>` without `--server` ignored the profile; it now refuses.
- A push refused for a missing baseline says how to settle it: look at the server's copy,
  bring its change in or overwrite it with `--force --apply`, and record the baseline once both
  sides agree.

## [0.1.24] - 2026-10-21

### Added

- `[[server_owned]]` declares members, permissions, configuration tables or cells, and property
  values that belong to each server. Status and guards omit them; push and deploy preserve the
  current Exporter values in memory, and adopt keeps the repository's copy. Changed ownership
  rules invalidate the affected baselines. Status detail and plans expose the parts over CLI
  and MCP; push and deploy accept `--json`, and doctor reports rules that match no entity.
  An encrypted owned value is compared out but never carried, since an import cannot carry it;
  `entity push` refuses such an entity without `--force`.

- `contract diff --against <git rev>` compares public contracts offline, classifies breaking
  and compatible changes, recognizes ledger renames and lists current repository callers.
  Exit 1 flags breaking changes for CI; MCP exposes the read-only `contract_diff` tool.

- `requirements init` drafts a reviewed `requirements.toml` for external entities, extensions,
  projects and the minimum platform version. `requirements check` gates the repository offline;
  `--server` also verifies the dependencies with read-only server requests. MCP exposes
  `requirements_init` and `requirements_check`, and `check` runs the offline requirements gate
  when the contract exists (advisory through `[gates] advisory`).

### Fixed

- `adopt` preserves repository bytes and set-member order for unchanged content, lays out real
  changes like the repository, and strips incoming export-only metadata.
- `entity status --record` reports the recorded count and post-record verdicts and exit status.
- Repository entity operands accept `Collection/Name`, including collection-scoped short names.

## [0.1.23] - 2026-10-19

## [0.1.22] - 2026-10-19

### Added

- A `mashup content` gate in `twaco check` (and so before `deploy`): the content rules of
  `twaco mashup validate`, such as a binding to a property its widget does not have, now fail the
  run. A solution adopting it can list it in `[gates] advisory` until its findings are fixed.

### Fixed

- `mashup validate` accepts `DataSource1` to `DataSource<NumberOfSeries>` on a chart with
  `MultipleDataSources`, one data source per series.
- The help of `bundle` says the document is always written (`--apply` changes nothing), and the
  help of `db query` says it imports a temporary `ZZ.Twaco.Sql.*` Thing and deletes it.

### Added

- `network show --server`, `network diff` and `network pull` inspect and reconcile live Network
  connections; pull splices only the connections that differ. Deploy plans say how many
  connections each Network import adds, moves and removes on the server.

- `twaco network list|show|add|move|remove|import` reads and edits repository Network hierarchies as
  byte-preserving XML splices. `network import` maps RFC 4180 asset CSV files and can create
  Things in the same transaction; MCP `network` and `network_write` expose the hierarchy and its
  plans. `new network` creates an empty Network entity and the `networks` check gate catches
  connection shapes the server refuses.

### Changed

- Entity hashes are version 7: an Organization's connections and organizational units, and the
  keys of a mashup's JSON, compare in any order, since a 10.1 server returns both reordered. An
  unchanged Organization or mashup no longer reads as changed on the server. Baselines recorded
  by an earlier twaco count as unrecorded: run `twaco entity status --all --record` once.

## [0.1.21] - 2026-10-17

### Added

- `twaco catalog <Entity>.<Service>` (MCP `catalog` with `entity: "Entity.Service"`) narrows the
  catalog to one service, including one the entity inherits; a bare service name works when only
  one entity declares it, and names the candidates when several do. `--body` (`body: true`) adds
  each service's script, from its sidecar or, never extracted, from the declaring entity's XML.
- The AGENTS.md that `twaco init --agents` writes lists the commands to use before grepping:
  `catalog <Entity>.<Service> --body`, `impact --member`, `trace`, `mashup describe`, `entity
  status` and `permissions diff`. An existing AGENTS.md is never replaced.
- `twaco appkey create <name> --user <user>` (MCP `appkey`) creates an application key on the
  server, always with an expiration (`--expires`, default 30 days; the server's own default is one
  day), and `appkey show <name>` reads an existing one. The key is printed only with `--show`, or
  written as a profile's `app_key` with `--save <profile>`. `appkey delete` is `entity delete
  ApplicationKeys/<name>`.
- `twaco call ... --as <test user> --lang <code>` (MCP `call` with `lang`) makes one call in
  another language (`de`, or a preference list `fr,de`). ThingWorx takes a call's language only
  from the user's stored preference, so the test user's preference is set for the call and put
  back after it, even when the call fails; `--lang` without `--as` is refused.
- `twaco thing service add <Entity> <Name>` (MCP `entity_edit` action `service_add`) creates a
  script service on a Thing, ThingTemplate or ThingShape: its definition from `--param
  name:TYPE[:DataShape]` and `--returns`, its script, and both sidecars, written as `sync` would.
  `thing service remove` (`service_remove`) removes one with its run-time permissions and sidecar
  folder, and refuses while something still calls it unless `--force`.

### Changed

- The value name of `--param` in clap's messages and shell completions is `name:TYPE[:...]` for
  `trace`, `mashup new` and `thing service add` alike (it was `name:TYPE[:DIRECTION]`); the help
  text still gives each command's own form.

### Fixed

- A number default in a DataShape's `fields.json` (and a property's `--default`) goes into the
  XML as the server stores it, Java's `Double.toString` for NUMBER (`3` -> `3.0`, `10000000` ->
  `1.0E7`, `0.0001` -> `1.0E-4`) and the plain integer for INTEGER and LONG (`07` -> `7`). Before,
  the deploy read-back reported such a DataShape "not kept", and property defaults of 10^7 and up
  or below 10^-3 were written in a form the server rewrote.
- Removing an entity's last service: deleting its sidecar folder used to leave the service in
  the XML without a word (`sync` treated the entity as unmanaged and `check` passed). An existing
  empty `services/` folder now manages zero services, so `sync --allow-add-remove` removes it and
  `check` reports it; `thing service remove` does it in one step.
- `sync` keeps the `accumulatedDataShape` of the DataTables and Streams on a DataShape in step
  with it, as the server does on import: a removed field is kept and marked deleted, a new one gets
  the next ordinal. Before, the repository's tables drifted from the server after every DataShape
  change (deploy read-back reported them "not kept"). A DataTable's `datatable.json` follows too,
  `sync <DataShape>` brings its tables along, and the `sidecars` gate of `check` reports a table
  that does not follow its DataShape (`accumulated-shape-stale`).
- `rename field` treats a DataTable's or Stream's accumulated shape as the server does, a delete
  and an add, instead of renaming the entry in place, which the server never kept; Streams were
  skipped before. The plan now says that values stored under the old field in DataTable and
  Stream rows are not carried over.

## [0.1.20] - 2026-10-17

### Changed

- The library's modules are nested by domain (`core::mashup::*`, `core::rename::*`,
  `core::entity::*`) and most of its items are now crate-private, so the `twaco` library API is
  smaller. The CLI and MCP server are unchanged.

### Fixed

- A failed MCP tool call no longer puts its `{error, code}` object in `structuredContent`, where
  it broke the tool's published `outputSchema`; the error stays in the text block.
- The warning for a profile file other users can read now shows on stderr, once per run, without
  `--log`; before, it reached only the logs.
- A server read that timed out is no longer sent a second time, which doubled the wait; only a
  read whose connection failed or dropped is retried.
- `TWACO_MCP_TOOLS` set to an empty value serves every tool group instead of refusing to start.
- The MCP server answers a tool call that fails with an internal error instead of leaving the
  client waiting, and a call that reuses a finished call's id can still be cancelled.
- `twaco completions zsh` escapes the colons in value names such as `name:TYPE[:DIRECTION]`,
  which broke completion of seven flags (`trace --param`, `adopt --take`, `mashup add --input`
  and others). A flag's description in the script ends where its help line moves on to other
  flags.
- The `completions` help and README no longer promise action words in every shell: clap_complete
  offers them in bash and zsh only. The 0.1.19 notes also said a missing action keeps its
  message; that holds only when nothing follows it: `mashup param M.MU Count` gets clap's
  refusal naming `M.MU`.

## [0.1.19] - 2026-10-17

### Added

- `twaco completions <shell>` writes a shell completion script (bash, elvish, fish, powershell or
  zsh) on stdout, built from the same command tree twaco parses with: every command, flag and
  action, described in the words `twaco` lists. It needs no solution and never prints the update
  notice.

### Changed

- The command-line parser is now typed clap derive structs, one beside each command's handler,
  in place of the hand-written flag table. No change to commands, flags or messages.
- clap now refuses a bad `--timeout` (`call`, `db run`, `db query`) or an `--only-projects` that
  names no project (`deploy`) before the command runs, in its own words: `twaco: invalid value '0'
  for '--timeout <seconds>': needs a positive whole number of seconds` (was `twaco: --timeout needs
  a positive whole number of seconds`) and `twaco: invalid value ' , ' for '--only-projects <a,b>':
  needs at least one project` (was `twaco: --only-projects needs at least one project`), each
  followed by `For more information, try '--help'.`; exit 2 as before.
- The sub-action of `users` (`list|seed|delete`), `help` (`search|page`), `javadoc`
  (`search|class`) and `mashup param` (`add|set|remove`) is checked by clap before the command
  runs, so a word it does not take is refused with the words it does, for example
  `twaco: invalid value 'frob' for '[action]'` and `[possible values: list, seed, delete]`. This
  replaces `users takes: list | seed | delete` (which came only after the solution was found),
  ``help has `search` and `page`, not "frob"``, ``javadoc has `search` and `class`, not "frob"`` and
  `action must be add, set or remove`. `users` given anything after its action now gets clap's
  `unexpected argument` refusal. A missing action keeps its message.

## [0.1.18] - 2026-10-17

## [0.1.17] - 2026-10-17

## [0.1.16] - 2026-10-17

## [0.1.15] - 2026-10-17

### Fixed

- `datatable copy` refuses a row count the server sends negative, fractional or out of range,
  instead of reading it as 0. Close-match ranking in `javadoc` no longer wraps for names more
  than 255 edits apart.

## [0.1.14] - 2026-10-17

### Security

- `zip` 9.0.4 (from 8.6.0) for RUSTSEC-2026-0368 and RUSTSEC-2026-0369. twaco never calls the
  affected `extract`, so it was not exposed, but the advisories fail the dependency check.

### Changed

- MCP `entity_new` lists its kinds in its schema, so a client can offer them and a wrong one is
  refused before the tool runs.
- Parallel server reads hand each worker the next entity as it frees up, so one slow request no
  longer holds back a fixed share of the others.
- A profile file other users can read gets a warning on Unix, as ssh gives; passwords and app
  keys are zeroed in memory once used.
- Every MCP tool, all 73, now publishes an `outputSchema` describing its successful result (it
  was 9); clients on the `2025-06-18` revision or later see them.

## [0.1.13] - 2026-10-16

### Fixed

- `check` and `fmt` no longer skip a file or folder they cannot read: the gate fails and names it.
  Script gates walk the scripts once even through a linked folder, and find a service named like
  a build folder (`build`, `target`, ...). Every walk now honours `.gitignore` the same way and
  never follows links.
- A write to a ThingWorx server is never retried; a read whose connection drops is tried once
  more, after a pause. Connecting gives up after 10 seconds instead of waiting for the whole call.
- A replaced file's folder is synced after the rename on Unix, so a crash cannot lose the rename.
- Every MCP tool failure carries a code: `javadoc` failures used to come back `unclassified`; a
  failed fetch is now `server_unreachable` or `io_error`, an unknown member `invalid_arguments`.

## [0.1.12] - 2026-10-16

### Added

- `twaco mcp --tools <groups>` (or `TWACO_MCP_TOOLS`) serves only the named tool groups: `core`,
  `entity`, `refactor`, `mashup`, `permissions`, `data`, `server` and `reference`. All 73 tool
  definitions come to about 89 KB of an agent's context; `core` is about 25 KB. The default is
  still every tool.
- The MCP server answers `ping` and `tools/list` while a tool call runs, and honours
  `notifications/cancelled`: a queued call that is cancelled never runs, and a running one sends
  no further progress and no response. Calls still run one at a time, in order.

## [0.1.11] - 2026-10-16

### Changed

- `twaco.toml` refuses a key or table it does not know, naming it and the keys it expects.
  Before, a misspelled `[gatez]` or `depends_onn` was ignored, so `check` could run fewer gates or a
  deploy go out of order without a word. Free-form tables such as `deploy_parameters` are unchanged.
- MCP tool annotations are set per tool. `openWorldHint` is true for the tools that can reach a
  ThingWorx server or the Platform help; `destructiveHint` is false for tools that only add or
  regenerate (`fmt`, `types`, `status`, `bundle`, the `new` tools, ...); writing tools now carry
  `idempotentHint`. Read-only tools no longer carry `destructiveHint`.

## [0.1.10] - 2026-10-16

### Added

- `twaco trace <Entity>.<Service>` (MCP `trace`): how each caller uses a service. For each mashup,
  what runs the call, what sets each parameter (or that it is unbound, and the default it gets) and
  where each result field goes; for each script, the call, the variable and what it reads of the
  result; and what the service itself calls.
- `twaco adopt` lists base-type changes (a mashup parameter retyped from LONG to STRING, say) under
  their own heading, and as `type_changes` in `--json` and MCP `adopt_report`; before, they were one
  node in an entity's count unless `--detail` was given.
- A `result shapes` check gate: a service whose script builds its result from another DataShape
  than its definition declares. In 391 real services built this way it found 10, often a
  same-named DataShape of another project.
- `twaco call ... --as <test user>` (MCP `call` with `as`) makes one call as a declared
  `[[test.user]]`, with the profile's `test_password`, on a profile that allows test users.
- `twaco thing property|subscription|shape`, `timer set`, `scheduler set`, `style set`, `media set`,
  `menu item` and `state set` (MCP `entity_edit`) change existing entities as Composer would, plan
  until applied, and keep the stored values of persistent properties in every inheriting Thing.
- `twaco new thing|thing-template|thing-shape|data-shape|timer|scheduler|data-table|stream|value-stream|media|style|state|menu|theme` (MCP `entity_new`)
  plans or creates common ThingWorx 10.1 entity exports in the repository. DataShapes get their
  `fields.json` sidecar and DataTables get `datatable.json`; timers and schedulers require a run-as
  user and can carry an event script.

- `twaco mashup add-contained` (MCP `mashup_add_contained`) adds a repository child mashup as a
  Composer-compatible `mashupcontainer`, including its parameter cache and static input values.
  Bindings and `mashup describe` now treat visible child parameters as the container's properties;
  a binding repairs a stale container cache in the same edit.

- `twaco mashup param add|set|remove` (MCP `mashup_param`) keeps mashup parameter definitions,
  content metadata, binding base types and every containing mashupcontainer cache in step, planning
  until applied in one transaction. `mashup new --param name:TYPE[:DIRECTION]` creates scalar
  parameters with a new mashup, and `mashup describe` reports container cache health.
- `twaco mashup templates` (MCP `mashup_templates`) lists the 14 embedded responsive mashup templates and their slots. `mashup new --template <name>` creates any one of them, accepts aliases, reports its slots, places master pages in the template's master slot, and finds menu bars from the generated document; `--layout` remains a compatibility alias.
- `twaco mashup on <mashup> --event <address> --invoke <address>` (MCP `mashup_on`) makes a widget event (from its catalogue contract), the page's `mashup:Loaded` or a call's `ServiceInvokeCompleted` run a data service or a widget service, adding a Thing service call when needed. It plans until applied and updates the entity plus managed content sidecar atomically.
- `twaco mashup bind <mashup> --from <address> --to <address>` (MCP `mashup_bind`) adds one checked mashup data binding, creating a Thing service call when needed. It plans until applied and updates the entity plus managed content sidecar atomically.
- `twaco mashup add <mashup> <widget>` (MCP `mashup_add`) adds a catalogue widget to an existing responsive mashup, in a container or beside another widget, with simple label and property settings. It plans until applied and updates the entity plus managed content sidecar atomically.
- `twaco widgets [<widget>] [--search <text>]` (MCP `widgets`) reads the embedded ThingWorx 10.2 widget catalogue without a solution or server: its types, Composer labels, aliases, containers and binding contracts; detail gives bindable properties with directions, events and services. `--json` returns the same data.
- `twaco mashup describe <mashup>` (MCP `mashup_describe`) shows what a mashup holds and how it is wired, without its XML: the widget tree (row/column containers, which widget fills its container, text and `[[tokens]]`), its parameters, each service it calls with what sets each declared parameter (a binding, `static`, or `unbound`) and what runs it, each binding (one row per property map, with a warning when a binding has more than one, since the runtime applies only the first) and each event. `--json` for the same as data.
- `twaco mashup validate <mashup>|--all` (MCP `mashup_validate`) reports what ThingWorx would load but not honour: bindings and events to widgets, sources or calls that are gone, bindings against a widget's contract, several property maps, contained-mashup drift. On two real solutions it found 110 orphaned bindings, a misspelt expression input and three stale popup caches, and nothing that was not a problem.
- `mashup describe` says what each function widget does: what an expression computes and feeds, what a validator checks and runs, which mashup a navigation function opens and passes, what a status message shows and when.
- `twaco mashup recipe <recipe> <mashup> ...` (MCP `mashup_recipe`) writes the wiring real mashups repeat in one edit: enable-when, show-when, text, message, confirm, popup, close-after, auto-refresh and validate, and chart, columns and picker, which configure a chart, a grid or a dropdown from a service result and check every field against its DataShape.
- `twaco mashup event add <mashup> <name> --when <event>` (MCP `mashup_event`) gives a mashup an event its parents can react to: a NUMBER parameter set to the time when the event fires, the way real mashups signal since ThingWorx has no contained-mashup events. `mashup on --event ui:<container>.<name>` in a parent reacts through an events router.
- The widget catalogue knows the function widgets ThingWorx 10.2 offers: expressions, validators, events routers, navigation functions, status messages and auto-refresh, with their events and services. `mashup add` puts one beside the layout (`--input name:TYPE` declares an expression's or validator's inputs), and `mashup bind` / `mashup on` wire their inputs, outputs, events and services.
- `twaco check` has a `contained mashups` gate: a binding to a parameter that a contained mashup's or navigation function's copy of the parameters lacks, or that the mashup it shows no longer declares. ThingWorx drops those values without a word; three real popups in a shipped product had them. `mashup param set <mashup> <parameter>` with no other change refreshes every copy and leaves the bindings alone.
- `mashup new --template tabs --tab "Label=Mashup"...` (MCP `mashup_new` with `template: "tabs"` and `tabs`) makes a page whose tab set shows a mashup in each tab, each in the tab container Composer gives it with the mashup's parameters cached; two more templates: `sidebar-header` (the stock ThingWorx master shape) and `dashboard`.
- `twaco mashup new <name>` (MCP `mashup_new`) creates a ThingWorx 10.2 responsive mashup in the repository as Composer would: the entity file from the 10.2 template and its `content.json` / `custom.css` sidecars, written by the same sync as any mashup, in one transaction. `--layout sidebar` binds required `--primary-menu` and optional `--secondary-menu` INFOTABLE services to its menu bar and loads them with the page; `--layout header-footer` creates fixed header and footer regions. `--master` makes a master mashup with a page container filling the center; `--theme` takes a StyleTheme in the solution (default PTC Convergence Theme); `--visibility Organization/<name>` or `OrganizationalUnit/<org>:<unit>` grants visibility, and nothing is granted unless asked. Plans until `--apply`.

### Changed

- Entity hashes are version 6: a Thing's stored values (`ThingProperties`) compare in any order and
  without their timestamp and quality, because a 10.1 export reorders them and an import re-stamps a
  value whose property changed. Baselines from v5 count as unrecorded until the next deploy
  or `entity status --all --record`.

### Fixed

- `twaco deploy` and `entity status` handle a MediaEntity the server does not have yet: the
  export route answers it with an empty collection and HTTP 200, which read as malformed XML and
  stopped the deploy. It is now absent, like any other missing entity.
- A flag with an optional value, given bare, no longer takes the next flag as its value
  (`--default --label Main`); a negative value still works.
- `twaco entity delete` no longer fails on a disabled Thing, whose dependency service answers
  HTTP 503: its dependents are reported as unknown, refused under `outside_dependents` until
  acknowledged, and warned about when they are.
- `twaco impact <entity> --member <service>` narrows mashups to those that bind that service. An exported mashup lists a data source's services as `Services: [{Name, Target}]`, which the index did not read, so every mashup binding any service of the entity was reported as a dependent of each of them.

## [0.1.9] - 2026-10-15

### Added

- `twaco reproject <entity>... --to <project>` (MCP `reproject`) moves entities to another project: their `projectName`, and their files under that project's root, in one transaction. The plan names each reference the move puts outside the deploy order, with the `depends_on` that allows it.

- The user guide shows how a project that is only on a server becomes a repository: `export project`, `adopt --apply`, `entity status --all --record`.

- `twaco test [<filter>...]` (MCP `test`) runs the service cases of `tests/*.toml` (`[test] cases` names another folder): each case calls a service as each of its test users or groups and expects a status (200, 401, 404, ...) and optionally a row count and first-row fields. Without `--apply` it reads, checks and lists the cases; with it, it calls them and exits 1 when one fails. Running needs `allow_test_users = true` in the profile.
- `twaco users list|seed|delete` (MCP `users`, `users_write`) manage test users: the accounts `[[test.user]]` declares, each with its groups, all with the profile's `test_password`. `list` shows whether each exists, signs in and is in its groups; `seed` creates what is missing (users, memberships, an optional `[test] project`) and changes nothing that exists; `delete` removes the users. Both writes plan until `--apply` and need `allow_test_users = true` in the profile.

- `twaco check` has a `localization tokens` gate: a mashup, menu or other entity that names a `[[token]]` under one of the solution's token prefixes that no Default table file holds fails it, since the label would show the raw `[[name]]`. A language table token Default lacks, a token in one table twice, and an unreadable table file fail it too. Tokens outside the solution's prefixes (the platform's, an extension's) are counted as not checked. `[gates] advisory = ["localization tokens"]` makes it report without failing.

- `twaco docs --out <file> --check` writes nothing and exits 1 when the file is missing or no longer matches what `twaco docs` would write with the same `--detail` and `--json`, so CI can fail a pull request whose committed solution document is stale. A CRLF checkout of an up-to-date file is up to date.

### Changed

- `twaco deploy` of the whole solution carries the localization tables: it plans them before anything is imported, stopping on a table the server would refuse, and after the entities are imported it imports each table that differs from the server, Default first, and reads it back. It never prunes. A deploy of some projects or entities, or `--backend-only`, leaves them to `twaco localization push`. The MCP `deploy` result has a `localization` list, and a failure there is `stage: "localization"` with `entities_deployed`.

- `twaco rename prefix` renames the tokens in the localization tables (`[localization] root`) together with the `[[token]]` references to them, without `--text`: `rename prefix Acme.App Acme.Platform` turns `Acme.App.Save` into `Acme.Platform.Save` in every table file's name cells and every entity. Values, comments and XML files that are not tables stay other text (`--text`). An entity rename leaves the tables alone, as it leaves a dotted `[[token]]` alone. Before, the references changed and the tables kept the old names unless `--text` was given. The plan has a `localization` row and the JSON a `localization` count.

- A localization file holding several tables, as an extension ships them, is read table by table instead of being unreadable: `localization status`, `push` and the `localization tokens` gate use it, and `push` imports each of its tables alone. `pull`, `set` and `remove` refuse to edit such a file and say to split it.

- `repo pull --apply` downloads every file before it writes any, then writes them all as one journaled transaction: a download that fails midway, a failed write or a killed process no longer leaves some files copied. A file that appears or changes locally while the pull runs is refused, not overwritten. A pull needs the repository folder (`[repositories] root`) to be inside the solution.
- `localization pull --apply` and `localization remove --apply` write every table file in one journaled transaction, or none, and refuse a file edited since they read it. `localization new` and `set` write through the same journal. Both refuse a `[localization] root` outside the solution.

### Security

- rustls 0.23.46: fixes RUSTSEC-2026-0346 to 0349 in the TLS client every server command uses.

## [0.1.8] - 2026-10-14

### Added

- `twaco check` has a `mashup bindings` gate: a mashup that binds a field its service's result DataShape does not declare, passes a parameter the service does not have, or calls a service its entity does not have fails it. ThingWorx imports all three and the widget quietly draws without the value. What twaco cannot see (a DataShape or entity outside the repository, a platform service before `twaco types --platform` has cached them) is counted as not checked rather than guessed. `[gates] advisory = ["mashup bindings"]` makes it report without failing.
- `twaco unused --fields` (and `fields` on the `unused` MCP tool) lists, for each service result mashups bind field by field, the fields no mashup binds or names.

### Changed

- `adopt --apply` without a base no longer writes a mashup or media entity it can only call unknown: it is a conflict, as everywhere else. `--take theirs:ui` takes every UI conflict and unknown at once.
- `adopt --base <git-rev>` reads the revision with one git process instead of one per file: about ten times faster on a solution of 700 files.

### Fixed

- `adopt --apply` no longer overwrites a service or mashup sidecar edited since the last `twaco sync` when the collaborator changed the same entity.
- `adopt --take ours:<Entity>` keeps the entity whole; it used to be accepted and ignored.
- `adopt --apply` lists a theme, menu or other UI entity it does not write as `not adopted`, instead of saying nothing.
- `adopt --apply` keeps the CRLF line endings of a service sidecar it changes.
- `adopt` without a base recognises a committed script that lives only in the entity XML as stale, not unknown.
- `adopt --apply` refuses a backend entity or service name that cannot be a file name, naming it.
- `adopt --base <git-rev>` reads files whose names git quotes (non-ASCII), skips submodules, and refuses a revision that starts with `-`.
- `handoff record` refuses two files with the same name, and an interrupted recording no longer breaks every later `adopt`.

## [0.1.7] - 2026-10-09

### Added

- `twaco localization` and the MCP `localization` and `localization_write` tools compare, synchronize and edit localization table files.
- Three-way `adopt` collaboration, recorded handoffs, and `--base`, `--only` and `--take` support designer and backend handoffs.

### Changed

- `adopt --fail-on-revert` now counts stale, conflicting and unknown services only, and `adopt --apply` writes safe backend changes as well as UI changes.

### Fixed

- `twaco import` of a localization table that already exists no longer reports a failure: the Importer answers partial-success although it took the tokens.
- A designer's stale mashup no longer overwrites a newer repository mashup when an adopt base is known.

## [0.1.6] - 2026-10-08

### Added

- Progress for long commands. `deploy` (also its live parse gate), `entity status`, `entity push`, `check --live`, `permissions`
  (also `permissions push --platform`), `repo`, `types`, `import`, `export` and `ext import`
  draw a progress bar on stderr when stderr is a terminal. With a pipe, a file or a CI run, twaco
  draws nothing, and stdout does not change. Logs on stderr switch the bars off.
- Colour in terminal output. `check`, `entity status`, deploy results and the `twaco:` error prefix
  use colour. A non-empty `NO_COLOR` turns it off and wins over `FORCE_COLOR`. `FORCE_COLOR` turns it on. Piped output stays plain and
  byte-identical.
- MCP progress notifications. A `tools/call` request with `_meta.progressToken` gets
  `notifications/progress` lines before its response, for `deploy`, `status`, `types`, `import`,
  `export`, `extension_write`, `check`, `push`, `permissions`, `permissions_audit`,
  `permissions_apply`, `permissions_push`, `repo` and `repo_write`. Twaco sends at most about ten per second.
- Diagnostic logs for every command, including `twaco mcp`. `--log <filter>` or `TWACO_LOG`
  writes them to stderr. `--log-file <path>` or `TWACO_LOG_FILE` appends them to a file.
  Logs are off by default. They never hold credentials, headers, bodies, subprocess argument
  values or string MCP message IDs. A log file that is standard output is ignored with a warning.
- Logs show workspace lock actions, transaction stages, recovery decisions, subprocesses
  (`[[check]]` hooks, the TypeScript compiler, `git`) and each phase of a deploy, rename or adopt.
  A stale temporary that twaco removes and an interrupted operation that twaco recovers log a warning.

### Fixed

- A server error message no longer shows a credential that appears in the request URL. This
  happens when an entity name holds a secret. Every client error now hides the password, the app
  key and secret profile values in its URL, reason and body.
- A server error body no longer shows part of a secret that crosses the 4096-byte cut. Secrets
  are now removed before the cut.
- Progress bars stay off when `--log-file` names stderr, for example `/dev/stderr`.

## [0.1.5] - 2026-10-08

### Added

- The MCP server has a `doctor` tool and a `bundle` tool (a dry run says whether the configured
  bundle is current, as `twaco bundle --check`; `dry_run: false` rebuilds it), and
  `config_table` can write a backup into the solution (`action: "backup"`).
- MCP `extract` and `sync` take several entities (`entities`), and `settings` shows one table
  (`table`), as the command line does.

### Changed

- MCP `guide` with no action lists the topics, searches when given text and reads when given a
  topic, as `twaco guide` does; before, it searched and refused for want of text.
- MCP `logs` returns 100 entries unless asked for more, as the command line does (was 200).
- `documentation/MCP_SERVER.md` says why `init` and `update` have no tool, and what differs
  between the tools and the commands on purpose.

### Fixed

- `doctor` showed a profile's `url` as written, credentials in it included; it now shows `***`
  in their place.
- `bundle --backend-only` worked out its notes over every collection instead of the ones it
  bundles, so a reference to an entity the backend bundle leaves out went unreported.
- An MCP `config_table` restore read a backup from any path on the machine; like every file a
  tool reads, it must now be inside the solution.
- A server error quoted the request's address as written, so credentials put into a profile's
  `url` (`https://user:token@host/`) could be printed, in its message and its debug form; both
  now show `***` there, and a reply echoing them is scrubbed.
- Backup files were named by the low byte of each character, so `CafÄ‚Â©` and `CafĂ‡Â©` shared one file
  and a restore lost one of them. A set's `backup.json` now records each entity's file, unique
  even where case is not told apart and cut to a safe length; sets saved before still restore.
- `repo pull` wrote two server files whose paths differ only in case (`A.txt`, `a.txt`) to one
  file on Windows and macOS, keeping whichever came last. Such a pull is now refused.
- An import zip or an extension package whose entries expand without end was read into memory
  until it ran out; an entry past 512 MiB (1 MiB for `metadata.xml`) is now refused.
- What a `[[check]]` hook with `needs_credentials` printed of those credentials was shown by
  `twaco check`; it is now `<redacted>`, in its text and in its JSON findings once decoded.
- `retemplate --to` and `--add-shapes` wrote a name into the XML as given, so a quote in it
  (`'P.New" x="1'`) added an attribute; names are now escaped (`P.B&amp;C`).
- `sync` rewrote a script, a mashup's content or a DataTable value spread over several CDATA
  sections as one, dropping a comment between them; it now refuses and names the element.

## [0.1.4] - 2026-10-08

### Added

- `twaco search` and the MCP `search` tool find server entities as Composer's Spotlight does:
  text anywhere in a name or a description, entity types (singular or plural, an unknown one
  refused instead of searching everything), a project, and a limit that says when it cut the
  list. Results are `Collection/Name`, ready for `entity get` or `export`.
- The MCP `entity_get` tool returns one entity's XML as the server has it, cut at `max_chars`.
  `entity get` on the command line, and the tool, take `Collection/Name` for any entity on the
  server, in the repository or not.
- `twaco doctor` reports profiles, backups and journal backups that git already tracks, which an
  ignore line added later does not untrack. A tracked profile fails (change the credentials it
  holds: history keeps them); a tracked backup warns. Only file names are shown.

### Changed

- `adopt` makes its writes as one transaction: an export it cannot adopt in full, or a run that is
  killed partway, leaves the repository as it was. Before, a write that failed left the earlier
  ones in place.
- `extract` writes each entity's sidecars as one transaction, so a crash never leaves a service's
  new definition beside its old script, and it leaves a sidecar that already holds what it should
  alone, so an editor watching it sees no change. The count of entities it reports counts each
  entity once, not once per kind of sidecar.
- `sync` writes each entity file once, with every kind of sidecar in it, instead of once per kind.
- Every server address for an entity is built from a checked collection and name. An import file,
  a backup set's `backup.json` or a repository entity whose name is empty, `.`, `..` or holds a
  `/` is refused with the name, instead of asking the server about the collection itself or
  another entity.

## [0.1.3] - 2026-10-08

### Changed

- The command line is parsed by clap, from one table of commands (`src/cli/spec.rs`). Every
  command answers `--help`; a mistyped flag is refused with the flag it most likely meant
  (`--cehck`: did you mean `--check`); `--flag=value` works; and a command that takes no
  operands refuses one instead of ignoring it (`twaco fmt stray`). Errors still start
  `twaco:` and exit 2. An unknown command says so in one line and points to `--help` instead
  of printing every command. An operand may be a negative number (`call ... -5`); one that
  starts with a dash otherwise goes after `--`. `documentation/COMMANDS.md` is generated from
  the same table.

## [0.1.2] - 2026-10-07

### Added

- `permissions diff` compares the run-time, design-time and visibility permissions in the entity
  XML with the server's, and `permissions push` makes the server's exactly the repository's,
  reading each set back. An import only adds: it never removes a grant, and it keeps the server's
  allow or deny for a principal the server already lists, so a deny in the repository could be
  silently ignored (verified on a live server). A ThingShape's or ThingTemplate's instance
  permissions (what its Things get) are sets of their own. MCP tools `permissions` and
  `permissions_push`.
- A deploy whose read-back differs only in permissions says so, and names the commands above.
- `permissions audit` checks each project's permission policy, `permissions.toml` in the
  project's root folder, against the entity XML without a server: roles with the groups and
  organizational units behind them, which roles may use which resources, and who sees which
  entity. It reports blocks that differ from the policy, unclassified services of a strict
  entity, principals the server refuses or no entity defines, and rules that match nothing.
  A project with a Solution Framework permission helper Thing is found to be in helper mode;
  the Solution Framework itself is not needed. MCP tool `permissions_audit`. With `--server`
  it also reads the server: each entity's permissions, the helper's tables, the policy's
  `[[platform]]` grants and memberships (what DeployComponent does, which an import cannot
  carry), and each role's organizational unit.
- `permissions init` drafts a project's `permissions.toml` from what it grants today, from the
  entity XML or with `--from-helper` from the permission helper's tables, so that
  `permissions apply` then changes nothing; what a policy cannot say (a deny, a principal that is
  not a group) is left `unmanaged` with a note. `permissions push --platform` adds the policy's
  `[[platform]]` grants and memberships the server lacks, and never removes anything. MCP tool
  `permissions_init`, and `platform` on `permissions_push`.
- `permissions apply` writes the policy into the entity XML: each Thing's run-time block, each
  ThingShape's and ThingTemplate's instance run-time block, and the role principals of each
  visibility block. Only blocks that differ change, in the export's layout; every changed file
  is written in one transaction. MCP tool `permissions_apply`. In helper mode it also writes the
  permission helper's `RoleGroupsAndOrganizations`, `RunTimePermissionsTable` and
  `VisibilityPermissionsTable` and the columns of their two DataShapes, keeping existing rows and
  their IDs, so the helper's mashup shows what the XML grants; the audit compares them too.

### Fixed

- `deploy` replaces a `${profile:key}` placeholder anywhere inside a string parameter, such as a
  connection URL or a JSON configuration passed as a string. Before, only a string that was
  exactly one placeholder was replaced, and a longer string reached the server with the
  placeholder text in it, while the redacted plan looked right. An array or a table cannot be
  embedded in a string and is refused.
- `sync --allow-add-remove` adds a service from a new sidecar folder and removes one whose
  folder is gone, with the entity's run-time permissions for it. Before, the flag only silenced
  the refusal: a new service was reported "already in sync" and never written, although
  DataShape fields were added and removed. A folder whose `definition.xml` names another service
  is refused.
- `rename entity` finds the entity followed by one of its members, such as
  `Acme.App.Manager.GetOrders` in `[validate] inherited_overrides`, in `twaco.toml` and the other
  text files, and renames it. Followed by anything else that is not another entity, it is left for
  review. Before, such a name was neither changed nor counted, and the plan said "0 review".
- A rename planned with `--text` no longer says the other files "were not changed; pass --text".
- An entity with permissions no longer reads back as "not kept" after a deploy. ThingWorx
  reorders principals and resources on import and fills in the permission kinds a resource left
  out; the comparison now treats each permission list as a set. Without a matching read-back no
  baseline was recorded, so every later deploy of the entity needed `--force`.

### Changed

- Entity hashes are version 5 (`v5:`). The instance permission blocks of a ThingShape or
  ThingTemplate are compared as sets too, as the entity's own blocks are. A baseline entry recorded by an earlier twaco counts as
  unrecorded, not as changed: an entity that matches the server reads `no-baseline-same` and its
  next deploy records it again. `twaco doctor` counts such entries, and
  `twaco entity status --all --record` records them again at once.

## [0.1.1] - 2026-10-06

### Added

- twaco has an icon. `twaco.exe` shows it in Explorer, and `assets/icon/` holds the sources, a
  macOS `.icns` and a Windows `.ico`.
- Every merge to `main` that changes what ships publishes a release, with archives for Windows,
  Linux and macOS. The patch number bumps on its own; a minor or major version is set by hand in
  `Cargo.toml`.
- Installers: a per-user Windows setup that adds twaco to `PATH`, a macOS `.pkg`, a Linux
  `.deb` and an AppImage. The plain archives stay, with a minisign signature each, and
  `SHA256SUMS.txt` covers every asset.
- `update` compares twaco with the latest release. `update --apply` downloads the release for
  this platform, verifies its signature, and replaces the binary. It is command-line only.
- Once a day, a command run in a terminal says on stderr when a newer release exists.
  `TWACO_NO_UPDATE_CHECK=1` turns this off; `mcp`, CI and a redirected stderr never check.
  An old copy of the release manifest cannot hide a newer release that twaco saw before.

### Changed

- MCP tool input schemas are generated from the typed request objects the tools read their
  arguments through, so a schema can no longer drift from what a tool reads; the arguments a tool
  accepts and the messages for refused ones are unchanged. Clients that negotiate the `2025-06-18`
  protocol revision or later also get an `outputSchema` for `projects`, `check`, `status`, `sync`,
  `extract`, `fmt`, `types`, `push` and `deploy`. See `documentation/MCP_SCHEMAS.md`.
- MCP tool failures now carry a stable `code` alongside their unchanged message; refused `push`
  results carry the corresponding code as well.

- MCP tool input schemas now declare `additionalProperties: false` and nested arguments are
  validated; the published tool definitions are held by a golden file.
- `entity delete` now has separate acknowledgements for repository-defined entities, outside
  dependents and FileRepository data loss; deleting a FileRepository Thing is refused unless
  `--allow-file-repository-data-loss` is given, and refusals carry stable codes.
- Rename now analyses service scripts with a real ECMAScript parser instead of a lexical scan,
  so calls split over lines or inside template literals are found, and text in strings,
  comments and regular expressions is not mistaken for code. A script the parser refuses
  (Rhino-only syntax such as `for each`) is no longer edited; its mentions are left for review.
- A variable counts as a Thing only if every declaration of it names the same `Things` entity and
  it is never reassigned or taken as a parameter. A service rename follows an `@function` tag
  only inside comments.
- The `GetDBInfo` reader now uses the ECMAScript parser; a script it refuses or whose literal
  cannot be read completely is reported as unsure, and the former JavaScript lexer is removed.
- `twaco --version` and `twaco doctor` name the commit a build came from (`0.1.0 (a1b2c3d4e
  2026-10-06)`, with `+dirty` for uncommitted changes), so a stale binary can be told from a current
  one. A build outside a git checkout says only the version.
- `twaco init --write` and `twaco init --agents` add twaco's local state to the solution's
  `.gitignore` when it is in a git repository, backups and the transaction journal included (a backup
  holds a server's copy of an entity, secrets and all); `twaco doctor` warns when any line is missing.
  An existing file is only appended to, in its own line endings.
- An applied `entity delete` that saves a backup now takes the workspace lock, as one that marks
  the rename ledger already did: two applies in the same second no longer share one backup folder.
- `new building-block` writes the project it adds to `twaco.toml` in that file's line endings, so a
  CRLF file no longer fails the line-endings gate; the rest of the file is left exactly as it was.
- CONFIGURATION.md says that `[[project.deploy.post_import]]` tables belong to the last
  `[[project]]` written above them.

### Added

- A crash-recoverable journal for local multi-file writes (`core::transaction`). It writes its
  intent to `.twaco/transactions/` before the first change, stages every new file and keeps a copy
  of every original beside it, and the next command to take the workspace lock finishes the
  interrupted operation or undoes it. When a person has edited a file in between, it refuses,
  names every path with the digests found and expected, and changes nothing. `twaco new building-block --apply`, `twaco move` / `copy` and every `twaco rename` are on it: a
  crash while it writes leaves the workspace as it was, or finished, once the next command runs;
  see `documentation/TRANSACTIONS.md`.

- `twaco impact <entity> [--member <name>]` (and the `impact` MCP tool) reports what changing an
  entity, or one service, property or field of it, would reach: the Things, templates, shapes,
  mashups and projects that depend on it, directly or through others, each at the strength of its
  weakest reference (structural, resolved or review), with the projects in deploy order, as text,
  JSON or a Graphviz graph. It is offline and read-only, says what it cannot see, and lists any
  input it could not read.

- `twaco unused` (and the `unused` MCP tool) lists the Things, templates, shapes and DataShapes that
  no entry point reaches, with what still names each (a dead cluster names itself). Entry points
  are what `twaco.toml` deploys, every mashup, anything that runs on events (subscriptions, Timers,
  Schedulers) and what the new `[unused] keep` list names. It is advisory and deletes nothing.

- `twaco docs` (and the `docs` MCP tool) writes the solution down from the repository: the projects
  in deploy order, how Things, templates and shapes inherit, every service with its signature, the
  DataShapes with their fields and where they are used, a dependency diagram, and the references
  that only look like a name. The text has no dates, so regenerating it and diffing shows what
  changed. `--out <file>` writes it atomically and refuses to replace a file without `--force`.
  It says what it does not cover: permissions are not read yet.

### Changed (internal)

- State-changing commands now keep their policy (lock, profile, plan versus apply, backup) in one
  executor each under `core::commands`; the command line and the MCP server only parse and
  project. Output is unchanged. A command that takes the workspace lock now reports what taking it
  did (temporaries swept, interrupted operations recovered): printed on the command line and
  returned as `notices` by MCP. See `documentation/COMMAND_FACADE.md`.

### Fixed

- `twaco impact` no longer drops a caller that calls one member of a Thing and also passes the
  Thing along in the same service: the passed Thing concerns every member, so asking about another
  member still finds it. A template or DataShape that inherits itself is now reported as an
  inheritance cycle. A Graphviz graph (and the `dot` form of the MCP tool) from a partly unreadable
  repository now says so, as the text and JSON forms always did.

- A rename that is refused for the database now says why. An entity or prefix rename in a
  solution with DBConnection tables said "a GetDBInfo it could not read completely" even when every
  `GetDBInfo` was read; it now says the tables' rows store entity names.
- A server error that echoes the request back (a reflecting proxy, a verbose error page) no longer
  makes twaco print the credentials: the password, the app key and the Basic token, as given,
  JSON-escaped and percent-encoded, are replaced by `<redacted>` in error text. Successful
  responses are returned unchanged.

### Deprecated

- `--force` on `entity delete`, and `force` for the `entity_delete` tool; use the relevant
  acknowledgement instead.

## [0.1.0] - 2026-10-03

The first public release.

### The repository

- `init` proposes a `twaco.toml` from the repository's entities and can write it; `projects`
  reports project roots and deploy order, and `doctor` checks resolved configuration, server
  reachability and missing requirements.
- `extract` and `sync` move service scripts, DataShape fields, mashup content and DataTable
  configuration between entity XML and sidecar files. Sync changes only the targeted byte spans,
  supports check-only and controlled add/remove modes, and can relayout script CDATA.
- `check` runs line-ending, sidecar, formatting, script-trap, code-order and project-validation
  gates plus declared hooks; optional live checking parses every script on the server and fails
  closed when it cannot run.
- `fmt` formats service scripts with the built-in TypeScript formatter or reports changes with
  `--check`.
- `types` generates editor declarations from repository entities and platform metadata, caches
  platform declarations, and can run TypeScript once across every service.
- `catalog` provides an offline, searchable catalog of services with their signatures,
  descriptions, origins and implementation status.
- `adopt` compares a Composer export with the repository after normalising platform-managed
  differences, reports the effective changes, and can apply them to selected entities.

### Refactoring

- `rename` plans and applies entity, prefix, DataShape field, service, parameter, configuration
  table and property renames across the applicable XML, sidecars, scripts, mashups and
  configuration. It checks the result in a scratch workspace, applies file changes atomically
  with rollback, records server follow-up in a typed ledger, and requires an explicit SQL or
  no-SQL choice when an entity, prefix or field rename touches DBConnection tables.
- `move` and `copy` relocate or duplicate services and properties among Things, Thing Templates
  and Thing Shapes, with inheritance conflict checks, caller reporting, optional renaming and an
  optional forwarding delegate for a moved service.
- `retemplate` changes a Thing's template, a template's base or implemented shapes and reports
  the effective members gained and lost throughout the inheritance tree; changes that orphan
  stored values or references require explicit acceptance.
- `new building-block` plans or creates standard, abstract and implementation building blocks as
  repository files, including their project, entry point, manager where applicable, groups,
  organization and `twaco.toml` project entry.

### The server

- `entity status`, `entity get` and `entity push` compare repository, server and recorded baseline
  state, fetch raw server XML, and plan or import one entity while refusing conflicts; forced
  overwrites save the server copy unless backups are disabled.
- `bundle` builds an ordered importable document offline and can exclude configured UI
  collections; `deploy` runs repository checks, bundles in project order, live-parses scripts,
  checks conflicts, imports, reads entities back, runs deploy services and records the baseline,
  with entity, project and backend-only scopes.
- `entity delete` plans dependency-guarded deletions, saves server XML in backup sets by default,
  deletes in dependency order and confirms absence; `entity restore` lists backup sets and plans
  or imports all or selected entities back, confirming each result.
- `entity carry` plans or copies run-time, design-time and visibility permissions from renamed
  entities to their replacements, maps principals through the rename ledger, reads changes back
  and records completed work.
- `datatable copy` plans or copies rows from a replaced DataTable, mapping fields by identical
  name, the rename ledger or explicit mappings, with controls for unmapped fields and populated
  targets.
- `db run`, `db query` and `db clean` execute SQL commands in a transaction by default, run
  read-only queries and clean up temporary Database Things; writes plan by default.
- `call`, `logs`, `logs level`, `settings` and `config-table` call services with optional captured
  logs, filter server logs, inspect or change logger levels, search subsystem settings without
  displaying PASSWORD values, and read, diff, back up or restore configuration tables.
- `repo`, `ext`, `export` and `import` manage file-repository content, inspect and change extension
  packages, export entities, collections, projects or source-control layouts, and plan or import
  XML, zip and source-control content while preserving property values and table rows by default.

### Release

- `package` creates offline importable bundles, source-control layout zips and extension
  packages for a project or the full solution.

### Knowledge and MCP

- `guide` lists, searches and reads the compiled workflow, verified platform quirks,
  service-code reference and solution-local documentation.
- `help` searches the ThingWorx Platform help for the server's version or another release and
  reads pages or selected sections as cached Markdown.
- `javadoc` searches ThingWorx Platform Java API classes and members and reads cached class,
  method, parameter, return and exception documentation.
- `mcp` serves 39 tools over stdio to MCP clients, with compact summaries, validated arguments
  and dry runs by default for tools that can write to a server.

[0.1.84]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.84
[0.1.83]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.83
[0.1.82]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.82
[0.1.81]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.81
[0.1.80]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.80
[0.1.79]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.79
[0.1.78]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.78
[0.1.77]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.77
[0.1.76]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.76
[0.1.75]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.75
[0.1.74]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.74
[0.1.73]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.73
[0.1.72]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.72
[0.1.71]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.71
[0.1.70]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.70
[0.1.69]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.69
[0.1.68]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.68
[0.1.67]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.67
[0.1.66]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.66
[0.1.65]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.65
[0.1.64]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.64
[0.1.63]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.63
[0.1.62]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.62
[0.1.61]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.61
[0.1.60]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.60
[0.1.59]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.59
[0.1.58]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.58
[0.1.57]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.57
[0.1.56]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.56
[0.1.55]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.55
[0.1.54]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.54
[0.1.53]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.53
[0.1.52]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.52
[0.1.51]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.51
[0.1.50]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.50
[0.1.49]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.49
[0.1.48]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.48
[0.1.47]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.47
[0.1.46]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.46
[0.1.45]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.45
[0.1.44]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.44
[0.1.43]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.43
[0.1.42]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.42
[0.1.41]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.41
[0.1.40]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.40
[0.1.39]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.39
[0.1.38]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.38
[0.1.37]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.37
[0.1.36]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.36
[0.1.35]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.35
[0.1.34]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.34
[0.1.33]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.33
[0.1.32]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.32
[0.1.31]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.31
[0.1.30]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.30
[0.1.29]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.29
[0.1.28]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.28
[0.1.27]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.27
[0.1.26]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.26
[0.1.25]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.25
[0.1.24]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.24
[0.1.23]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.23
[0.1.22]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.22
[0.1.21]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.21
[0.1.20]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.20
[0.1.19]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.19
[0.1.18]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.18
[0.1.17]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.17
[0.1.16]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.16
[0.1.15]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.15
[0.1.14]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.14
[0.1.13]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.13
[0.1.12]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.12
[0.1.11]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.11
[0.1.10]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.10
[0.1.9]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.9
[0.1.8]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.8
[0.1.7]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.7
[0.1.6]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.6
[0.1.5]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.5
[0.1.4]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.4
[0.1.3]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.3
[0.1.2]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.2
[0.1.1]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.1
[0.1.0]: https://github.com/butteredstardust/twaco/releases/tag/v0.1.0
