# Server tools

For a developer who calls, observes and searches a server from the command line. Read this page to
call a service, read logs, change a configuration table, find entities and settings, manage file
repositories, and export and import.

On this page:

- [Call a service](#call-a-service)
- [Read logs](#read-logs)
- [Change a configuration table](#change-a-configuration-table)
- [Find a setting](#find-a-setting)
- [Count the instances of a template](#count-the-instances-of-a-template)
- [See what an entity is made of](#see-what-an-entity-is-made-of)
- [Manage file repositories](#manage-file-repositories)
- [Search the server](#search-the-server)
- [Export and import](#export-and-import)

## Call a service

`twaco call <Thing> <Service> '<json>'` calls a service immediately when it reads. A service reads in these
cases:

- Its platform category is READ.
- It is in the built-in list.
- Its name starts with Get, Query, Is, Has, Search or Find.
- `[call] read` in `twaco.toml` names it.
- You pass `--read` for that one call.

Under `Resources/*`, only the built-in list counts.

Any other service is a dry run. The dry run says why and sends nothing until you add `--apply`.

`--with-logs` shows what the call wrote to ScriptLog and ApplicationLog. It waits up to 3 seconds
for them.

A target other than a Thing is written `ThingTemplates/<Name>` or `Resources/<Name>`.

### Pass parameters as pairs

Simple parameters can be bare pairs:

```sh
twaco call Acme.Press.Run Count=3 Name=Acme.Robot1
```

- twaco splits each pair at the first `=`.
- twaco types each value by the service's signature: numbers and booleans, and text as given.
- twaco refuses a name that the signature lacks, and gives the closest one. ThingWorx would ignore
  that name silently.
- INFOTABLE and JSON parameters need the JSON object.
- Pairs and a JSON object never mix.

## Read logs

`twaco logs ScriptLog --since 10m --level WARN` reads a log, newest first, in local time. `--grep`,
`--user` and `--thread` narrow it.

WARNING: `twaco logs level ScriptLog DEBUG --apply` changes a log's level for the whole server. The
command prints the undo. Run it afterwards.

## Change a configuration table

WARNING: These commands change the server only. Run `twaco entity pull` afterwards.

WARNING: `config-table set` replaces all rows. A PASSWORD cell must be set through entity XML or
deploy, or in Composer, because REST silently drops it.

WARNING: `SetConfigurationTableRows` replaces whole rows. A backup is the only undo.

### Replace the rows

```sh
twaco config-table set Acme.Broker Settings --row Enabled=true --apply --json
```

- The command replaces the live table's rows and reads them back.
- Omit `--apply` for a plan.
- Repeat `--row k=v[,k=v...]` for a multi-row table. Commas inside JSON values are kept.
- The live definition supplies the cell types. It also selects `SetConfigurationTable` or
  `SetMultiRowConfigurationTable`.

### Read the warnings

JSON and MCP configuration-table results include a `warnings` array. Applying always replaces the
rows. The plan and the apply of `config-table set` warn about these cases:

- a valued column that every supplied row omits;
- a column that some rows supply and other rows omit (those cells are cleared);
- an existing row that the replacement omits.

With a primary key, the warning identifies the dropped rows by that key. Without one, the warning
reports a reduction in row count.

### Back up and restore a table

Back up a table before a test that writes it.

```sh
twaco config-table <Thing> <Table> --backup before.json
```

- `--diff` compares the table with the repository.
- `--restore before.json --apply` puts it back.
- Restore reads `GetConfigurationTableDefinition` first. A single-row table uses
  `SetConfigurationTable`. A multi-row table uses `SetConfigurationTableRows`.
- The plan names the service.
- An unreadable definition refuses the restore before any write.

## Find a setting

`twaco settings --search <words>` finds a subsystem setting by name or description. It is read-only.
It never shows password values.

## Count the instances of a template

`twaco model resolve ThingTemplates/Acme.Pump_TT` says how many Things implement the template (or a
ThingShape) on the server. It lists the first 50 (`--limit`). It always gives the total. The total
includes Things made at run time, or by another solution, that the repository cannot know about.

## See what an entity is made of

`twaco entity inspect Things/Acme.Pump01` lists the entity's properties, services and events as the
server has them. Each item shows what declares it: the Thing itself, its template, a shape, or a
platform package (`ConfiguredThing` and the like). The output also says how many items come from each.

- `--member <name>` narrows the list to one member.
- `--values` adds a Thing's current property values. It names the properties that the profile may
  not read.

## Manage file repositories

`twaco repo ls`, `get`, `status`, `put`, `mkdir`, `rm`, `mv`, `push` and `pull` mirror Composer's
Repository page. `filerepository/<repo>/` in the solution holds a repository's tree.

- `push` and `pull` never remove files.
- A file that differs on both sides needs `--overwrite`.

In Git Bash, disable MSYS path rewriting for repository paths. For example:

```sh
MSYS_NO_PATHCONV=1 twaco repo put MyRepository file.md /a/b.md
```

You can also use `//a/b.md` instead of `/a/b.md`. This also applies to source-control export and
import `--path`.

## Search the server

`twaco search <text>` asks the server what Composer's Spotlight box asks it. It finds text anywhere
in a name or a description. `*` makes the text a pattern (`*_DS`).

- `--type` narrows the search to entity types. Write them either way (`Mashup` or `Mashups`).
- `--project` narrows the search to one project.
- `--limit` stops the list (100 by default). The output says when more match.
- `--modified-since 1d` (or a date, or a timestamp) lists only what changed on the server since
  then, newest first. It shows what someone changed in Composer since your last deploy.
- `--sort name` puts the list in name order.

Each result is `Collection/Name`. `twaco entity get` prints it and `twaco export entity` writes it
to a file. This works whether or not the entity is in the repository.

## Export and import

`twaco export` and `twaco import` do what Composer's Import/Export dialog does. They work on an
entity, a collection, a project or a source-control tree. An import without `--apply` lists what it
would add and what it would replace.
