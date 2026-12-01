# Gates

For a developer who runs `twaco check` or fixes a failing gate. Read this page to learn what each
built-in gate checks, which script traps the gate `script traps` finds, and which separate reports
exist for unused fields, types and requirements.

On this page:

- [Run the gates](#run-the-gates)
- [The built-in gates](#the-built-in-gates)
- [Script traps](#script-traps)
- [Find unused fields](#find-unused-fields)
- [Check types](#check-types)
- [Record and check requirements](#record-and-check-requirements)

## Run the gates

`twaco check` runs every gate. It exits 0 when no blocking gate fails.

- A `[[check]]` hook with `gate = false` reports its findings without failing the run.
- `--detail` lists every finding. Without it, each gate gives a summary.
- `[gates] advisory` makes a gate report without blocking.
- `[gates] strict` makes a gate block on its warnings too.

## The built-in gates

The table lists the 21 built-in gates in the order of `twaco check`. The gate name is also its name
in `[gates] advisory` and `[gates] strict`. "Blocks" means that a finding fails the run, unless
`[gates] advisory` names the gate. Each gate has its own section below the table.

| Gate | What it checks | Default |
| --- | --- | --- |
| [line endings](#line-endings) | no file mixes CRLF and LF | blocks |
| [sidecars](#sidecars) | each sidecar agrees with its XML | blocks |
| [formatting](#formatting) | each script has the formatter's layout | blocks |
| [script traps](#script-traps-gate) | no script uses a Rhino trap | blocks |
| [code order](#code-order) | main code comes before helper functions | blocks |
| [comment budget](#comment-budget) | scripts hold little comment text | blocks, preset only |
| [comment prose](#comment-prose) | comments follow `comments.prose.*` | blocks, preset only |
| [comment header](#comment-header) | service headers follow `comments.header.*` | blocks, preset only |
| [project](#project) | entity files agree with each other | blocks |
| [project dependencies](#project-dependencies) | `dependsOn` names every used project | blocks |
| [configuration tables](#configuration-tables) | table definitions, rows and DataShape agree | blocks, with notes |
| [mashup bindings](#mashup-bindings) | mashup services and fields exist | blocks |
| [mashup content](#mashup-content) | `mashup validate` finds no error | blocks on errors |
| [contained mashups](#contained-mashups) | contained mashup parameters are current | blocks |
| [localization tokens](#localization-tokens) | named tokens exist in the tables | blocks, with notes |
| [result shapes](#result-shapes) | a script builds the declared result shape | blocks |
| [networks](#networks) | each Network is a valid forest | blocks |
| [menus](#menus) | submenu items name a Menu | blocks |
| [requirements](#requirements) | `requirements.toml` lists every dependency | blocks, skipped when absent |
| [ai references](#ai-references) | MCP namespaces and AI agents name real items | blocks, with notes |
| [structure](#structure) | exports follow the structure rules | reports; blocks only with `[gates] strict` |

Two more gates are not in the list of 21. [your hooks](#your-hooks) runs your `[[check]]` commands.
[live parse](#live-parse) runs only on request.

### line endings

Fails when a file mixes CRLF and LF. A mixed file is a tool's half-rewrite. A file entirely in CRLF,
or entirely in LF, passes.

The gate skips these files:

- Files that the solution's own `.gitignore` files match. Only the patterns count, so a tracked file
  that matches a pattern is skipped too.
- Files that a `.ignore` file lists. Use this for tracked files kept verbatim, such as raw exports.

Ignore files above the solution and global excludes do not count.

### sidecars

Fails when:

- a sidecar and its XML disagree;
- a defined service sidecar lacks its `definition.xml` or `script.js`;
- an override has a definition mismatch or lacks `script.js`;
- a fields or DataTable sidecar cannot be read;
- a sidecar directory has no entity.

An entity without sidecars is unmanaged, and the gate does not fail for it. Run `twaco sync` or
`twaco extract` to fix the disagreement (see [Repository](REPOSITORY.md#edit-a-sidecar-and-sync)).

### formatting

Fails when a script is not as the built-in formatter writes it. `twaco fmt` fixes it.

### script traps gate

Fails when a script uses something that the ThingWorx Rhino engine punishes. See
[Script traps](#script-traps).

### code order

Fails when a service's main code is below its helper functions.

### comment budget

Fails when a script has too much comment text, as a `comments.budget.*` rule counts it. The gate
runs only when the `[lint]` preset enables it.

### comment prose

Fails when a comment breaks a `comments.prose.*` rule, such as `history` or `passive`. The gate runs
only when the `[lint]` preset enables it.

### comment header

Fails when a service header comment breaks a `comments.header.*` rule. The gate runs only when the
`[lint]` preset enables it, such as `house-v1` ([Configuration](CONFIGURATION.md#lint)).

### project

Fails when the entity files disagree with themselves or each other:

- a file is named for another entity;
- two files exist for one entity;
- an entity is misfiled or has no project;
- a service is declared without its implementation, or the reverse;
- a mashup's JSON does not parse;
- a folder under a project root holds entity documents in no collection folder (deploy and bundle
  leave these out);
- a model tag is not `Vocabulary:Term`, or names a term that a fixed vocabulary of the solution
  lacks;
- a multi-row configuration table definition has own fields that mark no primary key (the import
  fails);
- a multi-row configuration table definition also names a DataShape (the table reads back as not
  kept).

### project dependencies

Fails when a Thing or ThingTemplate uses a ThingTemplate or ThingShape of another of the solution's
projects, and the Project file's `dependsOn` does not name that project. The use can be the
template, the base template or an implemented shape.

The server adds that project to `dependsOn` when it imports the entity, so the Project reads back as
not kept. The finding gives the `<project>:<version>` entry to add.

### configuration tables

Checks a multi-row configuration table whose definition names a DataShape and lists no fields of
its own (the export form). It blocks when:

- the DataShape marks no primary key (the import fails);
- the table has rows but the DataShape has no fields (the import drops every row);
- a row holds a cell that the DataShape does not define (the import drops it).

It gives an informational note when the table's own fields differ from the DataShape's in name,
base type, description or key. Ordinal-only differences are ignored.

- This gate is an offline copy and shape comparison. It is not proof of server drift: some servers
  retain differing copies. Check `entity status` before you change a retained copy.
- A definition with inline fields belongs to the `project` gate.
- A table whose definition is inherited is not checked.
- Rows without fields are found whatever the DataShape.
- The key, cell and field comparisons need the DataShape in the repository or in a configured
  extension source. They skip a DataShape that derives from another.

### mashup bindings

Fails when:

- a repository-resolved mashup service, result field or parameter is not declared;
- a grid, chart or field-setting property names a field that the result bound to its `Data` does
  not have.

The gate leaves unresolved platform details and inherited DataShape details unchecked.

### mashup content

Errors from `twaco mashup validate` block. The gate shows its advisories and counts them as
warnings. It exits 0 when there are no errors. Set `[gates] strict = ["mashup content"]` to block on
advisories too.

The checks include:

- a binding to a property, event or service that its widget or data source does not have;
- a binding in the wrong direction;
- mixed container layouts.

The gate does not judge widgets outside the catalogue (extensions).

### contained mashups

Fails when a binding to a contained mashup's or navigation function's parameter has one of these
faults:

- its copy of the parameters lacks the parameter (the value is dropped);
- the mashup it shows does not declare the parameter.

`twaco mashup param set <mashup> <parameter>` refreshes every copy. A stale copy that nothing binds
is only counted.

### localization tokens

Fails when:

- an entity names a `[[token]]` under one of the solution's token prefixes, and no Default table
  file holds it (the label shows the raw text);
- a language table holds a token that Default lacks;
- a token is in one table twice;
- a table file cannot be read.

The gate does not check tokens outside the prefixes. They belong to the platform or an extension.

Notes never fail the gate:

- per language table, the solution's tokens that it lacks (they show the Default text);
- Default tokens that no entity names, as `[[token]]` or as a bare name.

### result shapes

Fails when a service's script does one of these:

- It builds its result with `CreateInfoTableFromDataShape` from another DataShape than its
  definition declares. A literal, or a `const` that holds one, names the DataShape. A mashup bound
  to the declared shape finds other fields.
- It adds a row to the result with `AddRow({...})`, and sets a field that the declared DataShape
  does not have (ThingWorx drops it).

The gate does not check these cases:

- a name computed at run time;
- a spread or a computed key;
- a DataShape that derives from another.

### networks

Fails when a Network has one of these faults:

- a Thing with two parents;
- a cycle;
- a parent that is not in the network;
- a connection listed twice.

### menus

Fails when a Menu submenu item names a `linkTarget` that is not a Menu in the solution.

### requirements

Fails when `requirements.toml` exists and one of these is true:

- a collected dependency is undeclared;
- a dependency's declared version is lower than the collected one.

The gate is skipped when `requirements.toml` is absent. It runs offline. List `requirements` in
`[gates] advisory` to report without blocking. See
[Record and check requirements](#record-and-check-requirements).

### structure

Reports when:

- subscription attributes or event rows are invalid;
- an entity export disagrees with the XSD that `[gates] structure_xsd` or `TWACO_STRUCTURE_XSD`
  selects.

The gate is offline. It reports `skip` when no XSD is configured. It does not stop a run. It blocks
only when `[gates] strict` names it. Deploy reports its findings.

### ai references

Fails when an MCP namespace or an AI agent breaks one of these rules:

- An MCP namespace tool or service resource calls a service that its Thing, template or shape does
  not declare. The check includes what they inherit and, for a platform template or shape, the
  platform cache.
- An MCP namespace tool or service resource names a provider of the wrong kind.
- An AI agent references an MCP namespace that is neither in the repository nor `AgentUtilities`.
- An AI agent allows a tool, resource or prompt that its namespace does not define.
- An AI agent names a taxonomy type of the wrong kind.
- An AI agent names a hierarchy resolver that does not implement `HierarchyResolver`.
- An MCP File resource or a skill names a file that the `[repositories]` mirror of that file
  repository does not hold (the import refuses such a namespace).

Notes do not fail the run. A provider, taxonomy type or resolver under one of the solution's
projects that the repository lacks is a note, because another project may share the prefix. The gate
does not judge names outside the solution's projects, because they may belong to another solution.

### your hooks

Fails when a `[[check]]` command fails. See
[Configuration](CONFIGURATION.md#check-your-own-gates).

### live parse

Runs with `--live` or `[gates] live`. Fails when the server's own parser rejects a script.

## Script traps

The script traps cover platform syntax errors and runtime failures in otherwise valid JavaScript.
The `script traps` gate and `twaco lint --rule traps` find them.

- **`for-in`:** `for (x in y)` is a syntax error in the script engine.
- **`const-in-loop`:** on 10.2.1, `const v = rows[k].item + k` in a three-iteration loop keeps the
  first value (`a0, a0, a0`). Use `let`. A `const` inside a `forEach` callback is fine.
- **`const-redeclared`:** function-scoped declarations in sibling blocks collide. The caller sees
  "No service handler defined".
- **`for-of`:** `for (x of y)` does not compile on ThingWorx 10.2.1. Use an index loop or `forEach`.
- **`unbounded-loop`:** a `while` loop that can run forever pins a platform thread.
- **`nan-risk`:** a NaN in a result row makes the whole service fail to serialise.
- **`read-before-assign`:** a variable is read before it is assigned.
- **`event-data`:** a bare `eventData` in a version 2 subscription script. It compiles, and throws
  a ReferenceError when the event fires. The payload is `events["<alias>"].eventData`. The rule
  reads the subscription from the entity file. It warns unless a `[lint]` table raises it.

## Find unused fields

`twaco unused --fields` is a separate advisory report. For each service result that mashups bind
field by field, it lists the fields that no mashup binds or names.

WARNING: Only mashups are read. A field that a script, another service or a REST client reads looks
unused. Review before you remove a field.

The report does not judge a result that some mashup binds whole, such as a grid that shows every
column.

## Check types

`twaco types --check` type-checks every service against declarations generated from the entities,
the DataShapes and the server's platform metadata. It needs TypeScript.

1. It prints the TypeScript version.
2. It checks that the compiler reports twaco's known type-error canary. It trusts the findings only
   after that check.
3. It reports type errors.

The check catches a typo in a property name or a wrong parameter before a deploy. Suppress a wrong
finding with `// @ts-ignore` on the line above.

## Record and check requirements

Use `requirements.toml` to record the dependencies that the solution does not ship with.

1. Run `twaco requirements init`. It prints a draft of `requirements.toml`.
2. Add `--apply` to create the file. The command refuses to overwrite an existing file.
3. Review the external entities, extensions, projects and platform minimum. Commit the file.
4. Run `twaco requirements check`.

`twaco requirements check` reports undeclared dependencies and versions below Project declarations
as blocking findings. Stale entries are notes.

- `--detail` includes every finding and its referrers.
- `--json` returns structured counts and findings.
- The command does not infer references built at run time or script mentions.

`twaco requirements check --server --profile staging` also verifies the platform version, installed
extension versions and entity existence. It uses read-only requests. A failed read blocks.

`deploy` runs the same server check against the server it is about to import into, as its
`requirements` gate. A missing extension or entity stops the deploy before anything is imported.
`--skip-checks` skips it with the other gates.

Both commands work through MCP as `requirements_init` (dry run by default) and `requirements_check`.

## Related

- [Configuration](CONFIGURATION.md#lint): the `[lint]` presets and `[gates]` options.
- [Repository](REPOSITORY.md#lint-your-scripts): `twaco fmt` and `twaco lint`.
- [Deploy](DEPLOY.md): how deploy runs the gates.
