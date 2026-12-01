# Server tools

Explains the commands that call, observe and search the server.

## Running and observing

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

## Server content

- **File repositories:** `twaco repo ls`, `get`, `status`, `put`, `mkdir`, `rm`, `mv`, `push`
  and `pull` mirror Composer's Repository page. `filerepository/<repo>/` in the solution
  holds a repository's tree. `push` and `pull` never delete, and a file that differs on both
  sides needs `--overwrite`.

  In Git Bash, disable MSYS path rewriting for repository paths: for example,
  `MSYS_NO_PATHCONV=1 twaco repo put MyRepository file.md /a/b.md`, or use `//a/b.md`
  instead of `/a/b.md`. This also applies to source-control export and import `--path`.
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

## Configuration table warnings

JSON and MCP configuration-table results include a `warnings` array; applying still replaces the rows.

`config-table set` replaces all rows. Its plan and apply warn for valued columns omitted
from every supplied row, columns supplied in some rows but omitted in others (those cells
are cleared), and existing rows omitted from the replacement. With a primary key, dropped
rows are identified by that key; without one, the warning reports a reduction in row count.
