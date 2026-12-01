# Deploy

Explains how to check status, send changes to a server and recover from conflicts.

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

## How a deploy runs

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

The states that `entity status --all` reports are listed in [How twaco works](HOW_TWACO_WORKS.md#the-three-way-baseline).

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

## State that belongs to the server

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

## Deploys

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

## Localization tables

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
