# Refactoring

Explains how to rename, move, copy and delete entities, and how to carry their permissions.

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
