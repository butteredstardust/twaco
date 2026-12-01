# Architecture

How twaco is built, for anyone changing it. It is one Rust crate: a library (`src/lib.rs`,
`src/core/`) with two thin front ends, the command line (`src/main.rs`, `src/cli/`) and the MCP server
(`src/mcp/`). Every behaviour lives in `core`, so the two front ends stay thin and are meant to agree
wherever they share a feature.

Colour belongs to the command line only. All styling lives in `src/cli/style.rs`. Core and MCP code
never style text.

`src/cli/output.rs` holds the stdout and stderr macros and the `--json` failure envelope.

```mermaid
flowchart TB
    cli["Command line<br/>src/main.rs, src/cli/ (clap derive)"]
    mcp["MCP server<br/>src/mcp/ (JSON-RPC on stdio)"]
    subgraph core["src/core"]
        direction TB
        commands["commands, workflow<br/>shared policy: workspace lock, profile,<br/>plan or apply, backups"]
        features["features<br/>deploy, push, status, adopt, check, rename, relocate,<br/>mashup, catalog, impact, trace, permissions, ..."]
        foundations["foundations<br/>scan, splice, sidecar, index, workspace,<br/>transaction, lock, config, profile, server"]
        commands --> features --> foundations
    end
    cli --> commands
    mcp --> commands
    foundations --> files[("Repository files")]
    foundations --> server[("ThingWorx REST API")]
```

## Principles

These decide most design questions. A change that breaks one needs a very good reason.

1. **Never re-serialise an entity.** ThingWorx exports are compared, diffed and reviewed as
   bytes. twaco tokenises XML into byte spans (`scan`) and replaces only the span it means to
   change (`splice`), so a no-op edit is the identity function, byte for byte. No XML library
   round trip, which would change attribute order, whitespace, empty-element style and CDATA
   boundaries. Scripts follow the same rule: an ECMAScript parser (swc) reads them for byte
   spans only, and its output is never printed back.
2. **The server is someone else's.** Every command that writes to a server plans unless told
   to act. CLI `call` runs at once only for a service it can show reads. `db query` runs
   read-only SQL. Deletes are dependency-guarded and confirmed absent. Conflicts are refused
   rather than resolved. A gate that cannot run fails closed.
3. **Summaries first.** Results, on the command line and over MCP, lead with counts and the
   first few items; detail is asked for. An agent's context is a budget.
4. **Offline unless it must not be.** Profiles are read only by commands that talk to a
   server; everything about the repository works without one.
5. **Measured, not assumed.** Platform behaviour twaco relies on was verified against a live
   server, and the knowledge topics record what was found.
6. **Failure guarantees are explicit.** Every command and MCP tool has a checked mutation class
   in [Mutation classes](MUTATION_CLASSES.md), including its safe retry rule.

## Layers

```text
main.rs  mcp/                   front ends: parse arguments, call core, print or return JSON
   \      /
  core::{commands, workflow}    orchestration shared by both: command policy; sync, extract, fmt, types refresh
       |
  core::{deploy, push, adopt, status, check, package, catalog, guide, ...}   features
       |
  core::{scan, splice, sidecar, entity, workspace, config, profile, server, lock}  foundations
```

Modules that belong to one domain nest under it: `core::mashup::*`, `core::rename::*` and
`core::entity::*`. `mcp` is part of the library, but `src/main.rs` and `src/cli/` are a separate
binary crate that uses the library through `twaco::...`. So `pub(crate)` is the default
visibility, and an item is `pub` only when the binary or a test in `tests/` uses it (or a `pub`
item's signature needs it). An item that only unit tests use is `#[cfg(test)]`.

### Foundations

| Module | Role |
| --- | --- |
| `scan` | Tokenises XML into spans (start, end, empty, text, CDATA, comment), validating UTF-8 and refusing markup it would have to guess at. Finds an attribute's span in a tag. |
| `splice` | Applies non-overlapping span replacements to a document. |
| `script` | Parses one service script as ECMAScript and returns facts with byte spans: identifiers and their roles, member accesses and calls, variables bound to a Thing, strings, comments. A script the parser refuses yields no facts, and the rename passes leave it for review. |
| `entity` | Reads which entity a document is: collection, name, project. Its submodules hold the entity commands (see Features). |
| `entity::key` | Validates entity and service-call addresses, preserving whether a service target was a bare Thing or a qualified entity. |
| `index` | The solution as one immutable graph (petgraph) of what depends on what: entities and projects as nodes, references as edges that say how sure they are (structural, resolved, review). Answers dependents, inheritance, cycles and reachability, and lists what it could not read so a command can say what it left out. |
| `workspace` | Finds a solution's entity files, reports unreadable ones and links, and reads and writes sidecars atomically; `atomic_replace` is the one way any file that may exist is replaced. A bare REST entity read is reported as unreadable so it can be fetched again as an `<Entities>` export. |
| `sidecar`, `datashape`, `datatable`, `mashup` | Extract and sync each sidecar kind, including script-only inherited-service overrides. |
| `normalise` | The comparison form of an entity: what ThingWorx changes on its own is removed, so the repository and server versions compare by content. |
| `server_owned` | Validated ownership selectors shared by hashes, status, push, deploy and adopt; omits selected comparison nodes and transfers only scanner spans, keeping server values in memory. |
| `config`, `profile` | `twaco.toml` and server profiles. |
| `codes` | Stable error categories shared by front-end adapters. |
| `server` | The HTTP client (ureq): REST entity reads, services, Importer, Exporter, file repositories, extension uploads. Credentials are redacted from every `Debug` and error. |
| `lock` | One writer per workspace, with stale-lock detection; sweeps every hidden temporary a crashed write left. |
| `parallel` | Bounded parallel map, for server calls. Workers enter the caller's tracing span. |
| `progress` | The `Progress` trait for long operations: `start`, `advance`, `message`, `finish`, and a no-op default. `parallel::map_progress` reports from its workers. The CLI draws bars on stderr, and MCP sends `notifications/progress`. A message holds entity and phase names only. |
| `diagnostics` | Installs the `tracing` subscriber when `--log`, `--log-file`, `TWACO_LOG` or `TWACO_LOG_FILE` asks. Writes to stderr or a file, never stdout. Log fields hold no credential: scrub a server URL with the client's secrets first. |

### Features

| Module | Command |
| --- | --- |
| `check`, `lint`, `fmt`, `order`, `validate` | `check`, `fmt`: the gates, script traps, formatting (dprint's TypeScript formatter), code order, project validation |
| `rules`, `lint_report`, `suppress`, `comments`, `header` | `lint`, `lint fix-headers`: the rule registry and presets behind `[lint]`, inline suppressions, the comment budget and prose rules, and service headers checked against and repaired from definition.xml |
| `types` (+ `types_base.d.ts`) | `types`: declarations from the entities and the server's metadata; `--check` runs TypeScript once over every service |
| `baseline`, `status`, `push` | `entity status`, `entity push`: the three-way comparison and conflict refusal |
| `bundle`, `deploy` | `bundle`, `deploy`: ordered bundles, live parse, import, read-back, deploy services, baseline |
| `adopt` | `adopt`: a designer's export against the repository |
| `config_table` | `config-table` |
| `refs`, `rename` (`identity`, `field`, `table`, `member`, `run`, `apply`, `scan`, `property`, `sql`), `dbinfo` | `rename entity`, `prefix`, `field`, `service`, `param`, `table`, `property`: one matching rule (`refs`), one planner per rename family, a transaction with rollback (`apply`), a scratch-copy check before the first write (`run`), and the database half from parsed `GetDBInfo` literals (`dbinfo`, `rename::sql`) |
| `relocate` | `move`, `copy`: a member's definition and implementation spliced from one entity's XML into another's, re-indented, with the sidecars and the callers it breaks |
| `retemplate` | `retemplate`: the entity's inheritance changed in place, with the effective members compared before and after |
| `backup` | the backup sets taken before a delete or a forced overwrite, and `entity restore` |
| `entity::new`, `entity::edit`, `entity::get`, `entity::diff` | `new <kind>`, the in-place entity edits (`thing property`, `timer set`, `menu item`, ...), `entity get`, `entity diff` |
| `ledger`, `entity::delete`, `entity::carry`, `datatable_copy` | `entity delete`, `entity carry`, `datatable copy`: what happens on the server after a rename, driven by the typed rename ledger |
| `db` | `db run`, `db query`, `db clean`: SQL through a throwaway Database Thing |
| `logs`, `settings` | `logs`, `logs level`, `settings` |
| `repo`, `extensions`, `export`, `imports` | `repo`, `ext`, `export`, `import` |
| `requirements` | `requirements init`, `requirements check`: external entity and Project dependency collection, the reviewed requirements.toml contract, offline gate and read-only server verification |
| `package` | `package`: bundles, source-control zips, extension packages |
| `commands` | One module per state-changing command that holds its policy (lock, profile, plan versus apply, backup) as a request, a typed outcome and an executor; the CLI and MCP adapters only parse and project. See [COMMAND_FACADE.md](COMMAND_FACADE.md). |
| `mcp/requests`, `mcp/registry.rs`, `mcp/outputs.rs` | MCP boundary request objects, the one table that defines every tool, and the shape of each tool's result, published as its `outputSchema`. See [MCP schemas](MCP_SCHEMAS.md). |
| `transaction` | Local file changes that survive a crash: a journal written before the first change, stages and backups beside each file, and recovery on the next workspace lock that finishes the operation, undoes it, or refuses and names every path when a person has edited something. Used by the commands that [MUTATION_CLASSES.md](MUTATION_CLASSES.md) classes as multi-file atomic. That page names the guarantee per command. See [TRANSACTIONS.md](TRANSACTIONS.md). |
| `docs` | `twaco docs`: the solution written down as deterministic Markdown or JSON, from the index, the catalog and the DataShape model; it says what it does not cover (permissions, run-time references). |
| `catalog` | `catalog`, on the same model `types` builds |
| `contract` | `contract diff`: offline public contract comparison against a git revision's own solution, ledger renames and current repository callers |
| `widgets` (+ `widgets/catalog.json`, generated by `scripts/generate_widget_catalog.mjs`) | `widgets`: the embedded ThingWorx 10.2 widget catalogue (defaults, binding contracts, events, services; function widgets from the 10.2 builder) |
| `widget_cache` | `widgets --platform`, `widgets --webapp`: the legacy and extension widgets of an installation, contracts read statically with swc (`extension_widgets::read_report`) into `.twaco/widgets.json`; `Solution::load` installs it per thread, and widget lookups consult it after the embedded catalogue, which wins |
| `mashup::templates` (+ `mashup/templates/layouts/*.json`), `mashup::templates_view` | `mashup templates`; the layout templates, as data, that `mashup new` builds from |
| `mashup::layout` (+ `layout/legacy.json`, `layout/v1.json`) | The layout rule table: ordered rules with stable ids, typed `when` predicates and decisions (surface, size, gutter, align, justify, props), first match per decision. The template files are skeletons whose layout properties read `"@rule"`; `legacy` preserves unversioned mashup output; ordinary new mashups default to `v1`, and edits keep the document's stored rule set. `layout::context` builds the question (an operation or a document node: template and slot, widget, `op`, `label`, facts such as authored or row-of-panels) and `layout::resolve` evaluates it into decisions with the rule id of each; authoring (`add`, `add-contained`, `set`, recipes, `edit.rs` row reflow), `mashup::validate` (advisories only) and `mashup::why` all call it, so they cannot disagree. An explicit authored setting (`twacoLayoutAuthored`) wins over the table. `tests/mashup_layout.rs` holds template and authoring output to `tests/fixtures/mashup/layout/` and `tests/mashup_why.rs` holds `mashup why` output to `tests/fixtures/mashup/why/` (`TWACO_BLESS=1`). |
| `mashup::edit`, `mashup::address` | The mashup content as an editable document (placement by the responsive layout, id allocation, structural problems) and the address language `bind`/`on`/`describe` share |
| `mashup::authoring` (`new`, `add`, `bind`, `on`, `end`, `parameter`, `event`, `recipes`) | `mashup new`, `add`, `add-contained`, `bind`, `on`, `param`, `event`, `recipe`: plans over the content and the entity XML, written through `mashup::sync`, `splice` and one transaction (a parameter's every copy, in the mashup and every container or navigation function that shows it, changes together) |
| `mashup::tokens` (`convergence.yaml`, `clean.yaml`, `brutalist.yaml`, `mapping.txt`) | Offline design-token inheritance and resolution shared by page specs, recipe surfaces, command styling and native StyleTheme generation; convergence preserves the kit values. |
| `mashup::page` (`schema`, `elements`, `components`, `extract`, `ids`, `compile`, `baseline`, `merge`, `build`), `mashup::authoring::session` | Offline page-spec compiler and baseline-aware build: strict located YAML, stable IDs, keyed three-way merging with hand edits, and journaled atomic application through the command facade. See [Page specs](PAGE_SPECS.md). |
| `mashup::describe`, `mashup::validate`, `contained_check` | `mashup describe`, `mashup validate`, and the `contained mashups` gate of `check` |
| `guide`, `help`, `javadoc` | `guide` (topics in `knowledge/`, compiled in), `help`, `javadoc` (fetched and cached) |
| `init`, `doctor` | `init`, `doctor` |

## Testing

- **Unit tests** sit beside the code they test. A server is replaced by a fake behind a small
  trait (`Remote`) or a local TCP listener, so no test needs ThingWorx.
- **`tests/offline.rs` and `tests/call.rs`** run the built binary end to end.
- **`tests/corpus.rs`** asserts the round-trip properties over real repositories: tokens tile
  every document; a no-op edit is the identity; extraction then sync changes nothing; the
  committed sidecars are reproduced byte for byte. Point `TWACO_CORPUS` at one or more real
  ThingWorx repositories (separated as `PATH` is) to run them; without it they skip. These
  are the tests to run after touching `scan`, `splice` or any sidecar module.

See [Testing](TESTING.md) for commands.

## Adding a command

1. Put the behaviour in a `core` module, with its server access behind a trait so tests can
   fake it.
2. Add the CLI command, parsed by clap derive:
   - a `#[derive(clap::Args)]` struct with `#[group(skip)]` beside its handler in `cli/`. Every
     value is an `Option` (the handler says what is missing, in its own words), operands are a
     `Vec<String>` with id `operands`, each flag has an explicit `long` and `value_name` (a flag
     another command already takes keeps its kind and value name; a test holds every flag to
     one meaning), and shared flags (`--profile`, `--project`, `--apply`, `--json`, `--detail`,
     `--all` with operands, ...) are flattened from `cli/flags.rs`;
   - a variant in `Command` (`cli/command.rs`), with its `path()` and any `validate()` rule
     clap cannot say, and its arm in `dispatch` in `main.rs`;
   - one entry in `USAGE` in `cli/spec.rs`: its path, its group in `GROUPS`, and the help text
     `twaco` lists for it and `--help` shows. Tests hold the text to the struct both ways: every
     flag the command takes is described, and every flag described is taken.

   `decorate()` in `cli/spec.rs` gives every command the same grammar policy (a switch said
   twice, a value starting with a dash, negative operands, `--log`/`--log-file`, the usage line
   and help), so a struct declares only names. It also takes the one-line descriptions that
   `twaco completions` shows from the help text (a flag with a line of its own is described),
   never from doc comments, which are for the code. `tests/fixtures/cli_grammar.txt` records the
   whole grammar; review its diff and bless it with `TWACO_BLESS=1 cargo test --bin twaco
   grammar`.
3. Add the MCP tool: a request object in `mcp/requests/`, its adapter in the family file, and one
   entry in `mcp/registry.rs` (see [MCP schemas](MCP_SCHEMAS.md)). Writes take `dry_run` defaulting
   to `true`; results lead with a summary.
4. If it writes the workspace, its executor in `core/commands/` takes the lock through
   `commands::lock_workspace`, so both front ends take it the same way (see
   [COMMAND_FACADE.md](COMMAND_FACADE.md)).
5. Regenerate [Commands](COMMANDS.md) with `TWACO_BLESS=1 cargo test --bin twaco commands_md`, and document
   the command wherever it belongs in [the documentation index](README.md).
6. Classify the command in [Mutation classes](MUTATION_CLASSES.md); its coverage test fails
   until the CLI command and MCP tool each have a row.
