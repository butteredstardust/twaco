# Deploy

For a developer who imports changes from the repository to a ThingWorx server. Read this page to
check status, deploy, recover from conflicts, restore backups and sync localization tables.

On this page:

- [The change loop](#the-change-loop)
- [Status, the baseline and conflicts](#status-the-baseline-and-conflicts)
- [State that belongs to the server](#state-that-belongs-to-the-server)
- [Deploy to a server](#deploy-to-a-server)
- [Narrow a deploy](#narrow-a-deploy)
- [Push one entity](#push-one-entity)
- [Restore a backup](#restore-a-backup)
- [Sync localization tables](#sync-localization-tables)

## The change loop

Use this loop for every change. Each step that reaches the server plans first, and writes only
with `--apply`. The diagram shows the order of the steps.

```mermaid
flowchart LR
    edit["Edit a sidecar<br/>in src/"] --> sync["twaco sync"]
    sync --> check["twaco check"]
    check -- "a gate fails" --> edit
    check -- "passes" --> status["twaco entity status"]
    status --> plan["twaco deploy<br/>(the plan)"]
    plan -- "conflict" --> resolve["entity diff, then<br/>pull or adopt"]
    resolve --> edit
    plan -- "plan is right" --> apply["twaco deploy --apply"]
    apply --> baseline[("baseline recorded<br/>in .twaco/baselines/")]
    baseline --> commit["Commit"]
```

`deploy` does not run `sync`. It runs the gates itself, so run `sync` and `check` first.

```sh
twaco sync <Entity>                         # sidecars into the XML
twaco check                                 # every offline gate
twaco deploy --only <Entity>                # the plan
twaco deploy --only <Entity> --apply        # the import
twaco call <Thing> <Service> '<json>' --apply --with-logs   # a write needs --apply
```

Then commit. `deploy --apply` and `entity push --apply` record what they imported in
`.twaco/baselines/<profile>.json`, one file per server profile. Commit those files too.

`sync` writes back only the spans it changed, so an untouched entity stays byte for byte the same.

## Status, the baseline and conflicts

Use `entity status` to learn which side changed. The states that `entity status --all` reports are
in [How twaco works](HOW_TWACO_WORKS.md#the-three-way-baseline).

The comparison ignores what ThingWorx changes on its own: change history, owners, timestamps and
the like.

### Record a baseline

`entity status --record` records the current state as the baseline when the two sides already
agree. Use it for a repository that adopts twaco. It reports how many baselines it recorded.
Counts, detail and the exit status reflect the updated baseline.

- When a twaco update changes the comparison hash, older baselines count as missing. Run
  `twaco entity status --all --record`. It records baselines only where the repository and server
  already agree.
- The same applies to baselines from another ownership policy. `twaco entity status <entity> --record`
  or `twaco entity status --all --record` records matching current hashes.
- Status and doctor never migrate outdated baselines automatically.
- Entities listed as `no-baseline-differs` need investigation with `entity diff`, pull or adopt.
  `--record` does not resolve their differences.
- A full `--all --record` also removes baseline entries of entities that are in neither the
  repository nor on the server.
- `twaco doctor` names incompatible and orphan entries and the command that fixes each.

`twaco entity status --all --record --json` reports live status as JSON. When entries were removed,
it includes the `pruned` count and every removed address in `pruned_entries`. MCP status includes
those addresses without requiring detail. Live JSON also works without `--record`. `--detail` adds
hashes.

### Compare with an export offline

`twaco entity status --against export.xml` compares the repository XML with a ThingWorx export. It
works offline. It needs no profile or server access, and it neither reads nor writes stored
baselines.

- It uses adopt's semantic comparison. This includes server-owned omissions and configured adopt
  ignores. It does not use handoff selection, history attribution or merge planning.
- It reports `same`, `different`, `only-in-export` and `only-in-repository`.
- `--detail` lists entities and differing paths.
- `--json` returns counts and attention entries (all statuses with `--detail`).
- Repository-only entries are limited to collection and project pairs that are in the export.
  Absence from a partial export does not prove deletion.
- Differences return the usual drift exit code.
- Sidecars behind the XML still produce the sync advisory.

The default scope is the export. An entity name or `--project Acme.Project` can narrow the
comparison. `--all` also selects the export scope. The input supports the same export forms as
adopt, including a single entity XML.

`--against` refuses `--record`, `--profile` and `--ancestor`. `--ancestor` supplies the common
ancestor for **live** server status. It does not turn status into an offline comparison.

### Resolve a conflict

`deploy` and `entity push` refuse an entity in any of these states:

- server-changed or both-changed;
- different from the server, with no baseline (the common ancestor is unknown);
- known to the baseline, but removed on the server.

1. Run `twaco entity diff <Entity>`. It lists the element paths where the repository and the server
   disagree. It compares them as status and deploy compare them: it leaves out inherited and
   server-derived members, and the profile's server-owned parts. It never prints a value, so a
   credential set on the server shows only as its cell's text changing.
2. Run `twaco entity get <Entity>` to print the server's raw XML.
3. Bring the change into the repository if it matters.
4. Deploy. To overwrite the server's change on purpose, deploy with `--force`.

When only the server changed an entity, run `twaco entity pull Acme.Thing --apply`. It takes that
server version, preserves the repository file's layout and line endings, rewrites its sidecars and
records its baseline.

- `entity pull --all` takes every `server-changed` entity.
- Name a `no-baseline-differs` entity explicitly.
- Pull refuses `local-changed` and `both-changed` entities. Use `twaco adopt` to merge those
  changes instead.

Repository entity operands accept these forms:

- a full name (`Acme.App.Manager`);
- its last dotted segment (`Manager`);
- `Things/Acme.App.Manager`.

The collection prefix also scopes short names (`Things/Manager`). It is case-insensitive. An
ambiguous name needs a collection or a full name.

## State that belongs to the server

Some state exists only on a server. Declare it as `[[server_owned]]` in `twaco.toml` for group
membership that each server assigns separately, an encrypted database password, runtime-filled
configuration, or changing simulation values:

```toml
[[server_owned]]
entities = ["Groups/Acme.*_UG"]
parts = ["members", "run-time-permissions"]

[[server_owned]]
entities = ["Things/Acme.Database"]
parts = ["configuration-table:ConnectionInfo.password"]
```

The kinds are:

- `members`
- `run-time-permissions`
- `visibility-permissions`
- `property-values` (or `property-values:speed,temperature`)
- `configuration-table:Table` (or `configuration-table:Table.column`)

Rules combine, and `*` matches within an entity name. See the
[configuration reference](CONFIGURATION.md#server_owned) for their exact scopes.

What the rules change:

- Status and its `--record` option compare everything outside these parts.
- Push and deploy fetch the existing entity's Exporter copy. They splice its owned content into the
  outgoing import, without changing repository files.
- Plans name what they keep. Status detail names what it omits. Doctor warns about unmatched rules.
- Adopt keeps the repository's owned content.
- The repository's copy is what a fresh server gets. Keep useful initial values there, and leave
  secrets out.
- Changing applicable parts makes that entity's old baseline absent. Run
  `entity status --all --record` to record matching entities under the new rules.

WARNING: An encrypted value (a password) is only left out of the comparison. An import always
clears it. Set it again after the import with a deploy hook. `entity push` refuses such an entity
without `--force`.

## Deploy to a server

`twaco deploy` imports the solution, or the part that `--only <entity>` and `--only-projects` name.
Without `--apply`, it plans and stops. A plan does not skip the parse check and the conflict check.
The diagram shows the order of the steps.

```mermaid
flowchart TD
    gates["Run the gates<br/>(unless --skip-checks)"] --> bundle["Build one bundle per project<br/>in depends_on order"]
    bundle --> loc["Plan localization tables<br/>(whole solution only)"]
    loc --> backup["Back up entities that --force<br/>would overwrite"]
    backup --> parse["Check every script<br/>with the server parser<br/>(unless --skip-checks)"]
    parse -- "a script fails" --> stopP["Refused: entity,<br/>service, line"]
    parse --> conflict["Compare each entity<br/>with the baseline"]
    conflict -- "conflict, no --force" --> stopC["Refused as a conflict"]
    conflict --> applyQ{"--apply?"}
    applyQ -- "no" --> planOut["Print the plan"]
    applyQ -- "yes" --> import["Import each bundle,<br/>read each entity back"]
    import --> calls["Run deploy and post_import services<br/>(--only skips post_import)"]
    calls --> reread["Re-read every entity"]
    reread --> rec["Record the baseline"]
    rec --> locPush["Import changed localization tables,<br/>Default first"]
```

With `--apply`, `deploy` takes these steps:

1. It runs the gates, unless you pass `--skip-checks`. With a `requirements.toml`, the
   `requirements` gate reads the server (in a plan too). A gate that blocks is listed with what it
   found.
2. It builds one bundle per project. Projects follow `depends_on` order. Collections follow the
   order that the importer needs.
3. It plans the localization tables, as `twaco localization push` does. It stops on a table that
   the server would refuse. This step applies to a deploy of the whole solution only.
4. With `--force`, it exports the entities that the deploy would overwrite, when they hold changes
   that the repository has never seen ([Restore a backup](#restore-a-backup)).
5. It checks every script with the server's parser. It stops on any failure.
6. It checks every entity for a conflict with the baseline.
7. It imports each bundle, reads each entity back, and fails if the server did not keep the entity.
8. It calls the project's deploy and post-import services, if `[project.deploy]` names them.
9. It re-reads every entity, then records the baseline on disk.
10. It imports each localization table that differs from the server, Default first, and reads it
   back. It never removes tokens. `twaco localization push --prune` removes server tokens.

With `--only`, the project's deploy service runs, but its `post_import` calls are skipped. They are
written for a whole project's import.

A service can change an entity, for example when it restores a database password. The re-read in
step 9 then moves the server side of the baseline to the changed entity. The result lists that
entity in `changed_by_deploy`.

A deploy stopped by any blocking gate exits 2 and imports nothing. JSON and MCP report
`deployed: false`.

The sequence diagram shows the same flow from the user's side. It leaves out the localization
tables.

```mermaid
sequenceDiagram
    actor You
    participant twaco
    participant Server as ThingWorx server
    You->>twaco: twaco deploy [--apply]
    twaco->>twaco: run the gates, bundle each project in dependency order
    twaco->>twaco: with --force, back up the entities it would overwrite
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
        twaco->>Server: read each entity back
        twaco->>Server: run the configured deploy and post-import services
        twaco->>Server: re-read every entity and record the baseline
        twaco-->>You: what changed
    end
```

`deploy` refuses before it imports anything in these cases:

- a script does not parse;
- the server's copy of an entity is not the one that your last deploy left there (changed, removed
  or never recorded), and `--force` is absent.

When the Importer refuses an entity, it answers only HTTP 406. twaco then reads the server's
ApplicationLog for that moment and adds the reason that it logged, such as a Thing whose template
does not exist. If the response body or the log reason names an entity in the import, twaco
suggests `--exclude Collection/Name --with-dependents`. It does so even when logs are unavailable.

## Narrow a deploy

Use these options to deploy a part of the solution.

- `--only <entity>` deploys named entities.
- `--only-projects` deploys named projects.
- `--changed-since <git rev>` selects entities whose XML or sidecar changed since that revision,
  including untracked files. It intersects with project and backend selections.
- `--exclude` removes exact `Collection/Name` selectors, or the same globs that `server_owned`
  uses.
- `--backend-only` leaves out `[bundle] ui_collections`, so backend work does not overwrite a
  designer's mashups.
- `--only` and `--changed-since` are refused together.

`twaco bundle` builds the document without importing it. Both commands note repository references
left outside a selection, and add nothing for them. Removed entities are reported but never removed
from a server.

### Gates in a narrowed deploy

With `--only-projects`, what is wrong in the other projects does not stop the deploy.

- A gate's finding in a file of a project that the deploy leaves out is a warning. The file can be
  its entity file or its sidecar folder under `src/`.
- A finding that twaco cannot place in one project still blocks. An example is a finding in
  `twaco.toml`. A gate that could not run also blocks.
- twaco takes the projects that the deploy leaves out to be on the server already. A `depends_on`
  cycle among them does not stop the deploy.

`--only`, `--changed-since` and `--exclude` narrow the gates the same way, entity by entity.

- A finding in an entity that the deploy leaves out is a warning.
- A finding in a deployed entity blocks.
- A finding that twaco cannot place in a single entity blocks.

`--skip-checks` is not needed to deploy one entity past an unrelated finding.

### Excluded entities

A deploy's import is all or nothing. When selected entities reference an excluded entity, the plan
names those referrers (transitively). `--apply` then refuses before it imports anything.
`deploy --with-dependents` leaves the referrers out too. MCP deploy follows the same rules.

- The references are typed structural references, including configuration-table CDATA.
- Prose and service scripts are ignored.
- Equal names in different collections stay distinct.

### Localization tables in a narrowed deploy

The localization tables are shared by every project. A deploy of some projects or entities
(`--only`, `--only-projects`), or of the backend only, leaves them to `twaco localization push`.

### Write a bundle to a file

`bundle --out <file>` chooses the target. `--check` reads it.

- An explicit `--out` never replaces an existing file unless you add `--force`.
- The configured dist bundle is always replaced.
- MCP `bundle` takes `overwrite: true` for the same purpose.
- `bundle --profile <name>` applies that profile's mashup patches. Without it, no patch applies.
  A hand-imported bundle cannot preserve server-owned parts.
- `bundle --handoff` records the whole repository. twaco refuses it with any of the options above.

## Push one entity

`twaco entity push Things/Acme.Orders` imports one entity. The same conflict check applies as for
`deploy`.

In plans and applies, it runs the per-entity deploy gates:

- lint and script traps
- sidecar consistency
- validation
- the configured structure XSD

It also parses that entity's service scripts on the server before the import. Blocking findings
name their file and line, and import nothing. Advisories are reported without blocking.

- `--force` only overrides server conflicts.
- `--skip-checks` skips these gates and the script parse, and lists what it skipped (MCP:
  `skip_checks: true`).

A missing referenced entity names the required order. Run `twaco entity push DataShapes/Acme.Rows
--apply` first, or use `twaco deploy --apply` for an ordered deployment.

## Restore a backup

A removal is permanent. A forced push or deploy replaces changes that the repository has never
seen. twaco therefore saves the server's copy first.

- `entity delete --apply` exports every entity it is about to delete.
- `entity push --force` and `deploy --force` export the entities they would overwrite, when those
  entities hold such changes.

twaco writes the exports into `.twaco/backups/<date-time>/<Collection>/<Name>.xml`, with a
`backup.json` that says why.

- A backup that cannot be taken stops the command before anything changes.
- `--no-backup` goes ahead without a backup.
- twaco keeps the newest 20 sets. It removes old sets only after an operation succeeds. A failed
  operation's set stays as the record of what it was about to change.

To restore a set:

```sh
twaco entity restore                          # the sets there are
twaco entity restore 20261002-164541          # a plan: what would be imported
twaco entity restore 20261002-164541 --apply  # import it all, or name entities after the set
```

A set is the Exporter's XML of each entity, which the server imports as it is: definitions,
configuration and permissions. It does not hold persisted property values, DataTable rows, stream
data or a FileRepository's files. A delete backup is therefore not a backup of a FileRepository's
files. For that reason, deleting a FileRepository needs its own explicit acknowledgement.

Keep `.twaco/backups/` and `.twaco/transactions/` out of git. `twaco init --agents` adds both to
`.gitignore`.

## Sync localization tables

A solution keeps its tokens of the shared localization tables under `localization/`, one file per
table:

- `localization/<Project>/LocalizationTable.xml` for `Default`
- `LocalizationTable_<table>.xml` for each language

Each file holds only the project's tokens. twaco also reads other names and flat layouts, by the
table name inside each file. twaco edits these files in place, so section comments and row order
survive.

A file can hold several tables, as an extension ships them. twaco reads it table by table.

- `status` compares it.
- `push` imports each of its tables alone. It cuts the other tables out of the bytes it imports.
- `pull`, `set` and `remove` edit it table by table. They leave its other tables byte-for-byte
  unchanged.

```sh
twaco localization status --detail                 # each token: same, differs, local only, server only
twaco localization pull --apply                    # the server's tokens into the files
twaco localization push --apply                    # import the tables that differ, Default first; read back
twaco localization push --prune --apply            # also remove server tokens no file has
twaco localization new de --language-common German --language-native Deutsch --apply
twaco localization set Acme.App.Title --value Title --apply
twaco localization set Acme.App.Title --value Titel --table de --apply
twaco localization remove Acme.App.Title --apply   # from every table
```

A project's tokens are those named under its prefixes: the project name followed by `.`, or
`[project.localization] prefixes`. Every command but `status` plans until `--apply`.

- An import never removes a token. For that reason, removal needs `--prune`.
- A language token must also be in Default. The server's token services refuse one that is not,
  although an import takes it. twaco therefore refuses to push such a token.
- A token removed from Default is removed from every language table that has it.
- `status` exits 1 for such a token, a duplicate or an unreadable file, because each blocks a push.

Files that twaco creates carry no `projectName`. Importing one with a `projectName` would put the
shared table into that project.

## Related

- [How twaco works](HOW_TWACO_WORKS.md#the-three-way-baseline): the status states.
- [Collaboration](COLLABORATION.md): take in a collaborator's changes with `adopt`.
- [Refactoring](REFACTORING.md): delete old entities and carry permissions after a rename.
- [Configuration](CONFIGURATION.md): `[project.deploy]`, `[bundle]` and `[[server_owned]]`.
