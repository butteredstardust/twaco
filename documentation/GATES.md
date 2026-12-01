# Gates

Lists every built-in gate that `twaco check` runs, with the script traps it finds.

## Run the gates

`twaco check` runs every gate and exits 0 when no blocking gate fails; a `[[check]]` hook
with `gate = false` reports its findings without failing the run. `--detail` lists every finding;
without it, each gate gives a summary.

## Built-in gates

| Gate | Fails when |
| --- | --- |
| line endings | a file mixes CRLF and LF, which is a tool's half-rewrite; a file entirely in CRLF, or entirely in LF, passes. Files the solution's own `.gitignore` files match are skipped (patterns only: a tracked file that matches one is skipped too), and so is anything a `.ignore` file lists, for tracked files kept verbatim such as raw exports. Ignore files above the solution and global excludes do not count |
| sidecars | a sidecar and its XML disagree, a defined service sidecar lacks its `definition.xml` or `script.js`, an override has a definition mismatch or lacks `script.js`, a fields or DataTable sidecar cannot be read, or a sidecar directory has no entity; an entity without sidecars is simply unmanaged |
| formatting | a script is not as the built-in formatter writes it (`twaco fmt` fixes it) |
| script traps | a script uses something the ThingWorx Rhino engine punishes (see below) |
| code order | a service's main code is below its helper functions |
| comment header | a service header comment breaks a `comments.header.*` rule; runs only when the `[lint]` preset enables it, such as `house-v1` ([Configuration](CONFIGURATION.md#lint)) |
| comment budget | a script has too much comment text, as a `comments.budget.*` rule counts it; runs only when the `[lint]` preset enables it |
| comment prose | a comment breaks a `comments.prose.*` rule, such as `history` or `passive`; runs only when the `[lint]` preset enables it |
| project | the entity files disagree with themselves or each other: a file named for another entity, two files for one entity, a misfiled or project-less entity, a service declared without its implementation or the reverse, a mashup whose JSON does not parse, a folder under a project root holding entity documents in no collection folder, which deploy and bundle would leave out, a model tag that is not `Vocabulary:Term` or names a term a fixed vocabulary of the solution lacks, or a multi-row configuration table definition whose own fields mark no primary key (the import fails) or that also names a DataShape (it reads back not kept) |
| project dependencies | a Thing or ThingTemplate uses a ThingTemplate or ThingShape of another of the solution's projects (as its template, base template or an implemented shape) that its Project file's `dependsOn` does not name. The server adds that project to `dependsOn` when it imports the entity, so the Project reads back not kept; the finding gives the `<project>:<version>` entry to add |
| configuration tables | for a multi-row configuration table whose definition names a DataShape and lists no fields of its own (the export form): blocks when the DataShape marks no primary key (the import fails), when the table has rows but no DataShape fields (the import drops every row), or when a row holds a cell the DataShape does not define (the import drops it); gives an informational note when the table's own fields differ from the DataShape's in name, base type, description or key (ordinal-only differences are ignored). This is an offline copy/shape comparison, not proof of server drift: some servers retain differing copies. Check `entity status` before changing a retained copy. A definition with inline fields is the `project` gate's, and a table whose definition is inherited is not checked. Rows without fields are found whatever the DataShape; the key, cell and field comparisons need the DataShape in the repository or a configured extension source, and skip one that derives from another |
| mashup bindings | a repository-resolved mashup service, result field or parameter is not declared, or a grid, chart or field-setting property names a field the result bound to its `Data` does not have; unresolved platform and inherited DataShape details are left unchecked |
| mashup content | errors from `twaco mashup validate` block; its advisories are shown and counted as warnings (exit 0 when there are no errors). Set `[gates] strict = ["mashup content"]` to block on advisories too. Checks include a binding to a property, event or service its widget or data source does not have, a binding in the wrong direction, mixed container layouts. Widgets outside the catalogue (extensions) are not judged |
| contained mashups | a binding to a contained mashup's or navigation function's parameter that its copy of the parameters lacks (the value is dropped) or that the mashup it shows no longer declares; `twaco mashup param set <mashup> <parameter>` refreshes every copy; a stale copy nothing binds is only counted |
| localization tokens | an entity names a `[[token]]` under one of the solution's token prefixes that no Default table file holds (the label would show the raw text), a language table holds a token Default lacks, a token is in one table twice, or a table file cannot be read. Tokens outside the prefixes are the platform's or an extension's and are not checked. Notes, which never fail it: per language table, the solution's tokens it lacks (they show the Default text), and Default tokens no entity names as `[[token]]` or as a bare name |
| result shapes | a service's script builds its result with `CreateInfoTableFromDataShape` from another DataShape than its definition declares, named by a literal or a `const` holding one (a mashup bound to the declared shape finds other fields), or adds a row to the result with `AddRow({...})` setting a field the declared DataShape does not have (ThingWorx drops it). A name computed at run time, a spread or a computed key, and a DataShape deriving from another are not checked |
| networks | a Network has a Thing with two parents, a cycle, a parent that is not in the network, or a connection listed twice |
| menus | a Menu submenu item names a `linkTarget` that is not a Menu in the solution |
| requirements | `requirements.toml` exists and a collected dependency is undeclared or its version is declared lower; skipped when absent. Runs offline; list `requirements` in `[gates] advisory` to report without blocking |
| structure | subscription attributes or event rows are invalid, or an entity export disagrees with the XSD selected by `[gates] structure_xsd` or `TWACO_STRUCTURE_XSD`. The gate is offline and advisory. Deploy reports its findings |
| ai references | an MCP namespace tool or service resource calls a service its Thing, template or shape, what they inherit, or (for a platform template or shape) the platform cache does not declare, or names a provider of the wrong kind; an AI agent references an MCP namespace that is neither in the repository nor `AgentUtilities`, allows a tool, resource or prompt its namespace does not define, names a taxonomy type of the wrong kind, or a hierarchy resolver that does not implement `HierarchyResolver`; an MCP File resource or a skill names a file the `[repositories]` mirror of that file repository does not hold (the import refuses such a namespace). A provider, taxonomy type or resolver under one of the solution's projects that the repository lacks is a note, which does not fail the run: another project may share the prefix. Names outside the solution's projects may be another solution's and are not judged |
| your hooks | a `[[check]]` command fails ([Configuration](CONFIGURATION.md#check-your-own-gates)) |
| live parse | with `--live` or `[gates] live`: the server's own parser rejects a script |

## Script traps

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

## Unused fields

`twaco unused --fields` is a separate advisory report: for each service result that mashups bind
field by field, the fields no mashup binds or names. A result some mashup binds whole (a grid
showing every column) is not judged. Only mashups are read, so a field a script, another service
or a REST client reads looks unused: review before removing one.

## Type checking

`twaco types --check` type-checks every service against declarations generated from the
entities, the DataShapes and the server's platform metadata. It prints the TypeScript version and
checks that the compiler reports twaco's known type-error canary before trusting its findings. A
typo in a property name or a wrong parameter is caught before a deploy; a wrong one is suppressed
with `// @ts-ignore` on the line above.

## Requirements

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
