# Refactoring

For a developer who renames, moves, copies or deletes entities. Read this page to change names in
the repository, carry server state to the new entities and clean up the old ones.

On this page:

- [Rename an entity or a building block](#rename-an-entity-or-a-building-block)
- [Rename a field, service, input, property or configuration table](#rename-a-field-service-input-property-or-configuration-table)
- [Rename with DBConnection tables](#rename-with-dbconnection-tables)
- [Carry permissions to the new entities](#carry-permissions-to-the-new-entities)
- [Copy DataTable rows](#copy-datatable-rows)
- [Delete old entities](#delete-old-entities)
- [Move or copy a service or property](#move-or-copy-a-service-or-property)
- [Move entities to another project](#move-entities-to-another-project)
- [Change a template](#change-a-template)
- [Run SQL through a Thing](#run-sql-through-a-thing)

## Rename an entity or a building block

ThingWorx has no rename: an entity's name is its identity. A rename is therefore three steps.
Twaco does the first step and the last step.

1. **Repoint the repository.** `twaco rename` rewrites every reference and moves the files.
2. **Create the new names on the server.** Run `twaco deploy --apply`.
3. **Delete the old names.** Nothing removes them for you, and an import never does.

The diagram shows the whole lifecycle. The two server-state steps in the middle apply only when
you need them.

```mermaid
flowchart LR
    rename["twaco rename<br/>(repository)"] --> deploy["twaco deploy --apply<br/>(new names on server)"]
    deploy -- "when needed" --> carry["twaco entity carry<br/>(permissions to new entities)"]
    deploy -- "when needed,<br/>DataTables only" --> rows["twaco datatable copy<br/>(rows)"]
    deploy --> del["twaco entity delete --renamed<br/>(old names)"]
    carry --> del
    rows --> del
```

WARNING: A rename cannot carry server state. Plan these items before you delete the old entities.
The output says so each time.

- a Thing's persisted property values
- a Stream's or ValueStream's data
- DataTable rows (a renamed DataTable starts empty)
- group memberships
- files already in a repository
- any row in an external database that names an entity

```sh
twaco rename entity Acme.App.Manager Acme.App.Director      # one entity
twaco rename prefix Acme.App Acme.Platform                  # a building block: a Project and everything named below it
twaco rename prefix Acme.App Acme.Platform --apply --text   # write it, docs and sql included
```

Like `adopt`, `rename` plans by default. The plan says how many entities move. It also says how many
references change in these places:

- the entity files
- the sidecars
- `twaco.toml`
- the localization tables
- the other text files

The plan lists what it left for a person. `--apply` writes. `--detail` lists every finding.

- A prefix rename always changes the token names in the localization tables (their name cells only),
  with the `[[token]]` references to them.
- `--text` also changes the other text files (docs, `sql/`). Without it, twaco counts them and
  leaves them alone.

### What counts as a reference

A name matches as a whole token. It is not part of a longer name. Examples are `Acme.App-2` and
`Acme.App_TS`. For an entity, `Acme.App.Manager.Child` is not a match either.

- In `twaco.toml` and the other text files, an entity followed by one of its members is a
  reference, and twaco renames it. An example is `Acme.App.Manager.GetOrders`, as
  `[validate] inherited_overrides` writes it. An entity followed by anything else that is not an
  entity is left for a person.
- Twaco finds the same name in these places: an attribute, a text node, a script, a mashup's JSON, a
  URL (`/Thingworx/MediaEntities/Acme.App.Icon_MD`), a localization token (`[[Acme.App.Save]]`),
  and the ids that a mashup derives from an entity (`DynamicThingShapes_Acme.App.Management_TS`).
- A **short name** such as `T` is rewritten only where it is the entire value or a whole quoted
  string. The same name inside longer text (`T/T1/A1`) is reported as a **review** finding and left
  alone.
- Twaco rewrites nothing that the rule does not name.

### What a rename writes and checks

- Entity files and sidecar folders move to the new name.
- A file repository's `filerepository/<name>/` folder moves with its Thing.
- Every profile's baseline in `.twaco/baselines/` forgets the old entities. The new entities start
  with no baseline, as new entities do.

The command refuses before it touches anything in these cases:

- the new name already exists;
- the new name nests with the old one (`A` to `A.B`);
- the new name is not a plain name;
- `twaco check` already fails (`--skip-checks` overrides that).

Safety measures:

- Twaco writes the files through temporary files. If any step fails, it restores them.
- Twaco refuses a file that someone saved after the plan was made, and does not overwrite it.
- Before the first write, twaco applies the rename to a throwaway copy of the workspace. It refuses,
  and writes nothing, if the rename would leave an entity's sidecars out of step with its XML. A
  workspace over 1 GiB is not copied. The output then says that the rename was not verified first.
- Afterwards, twaco checks that the sidecars match the XML and that the gates pass. It exits 2 if
  they do not.

### The ledger

`.twaco/renames.json` records every rename: date, old name, new name and each entity. It is the only
record of which old entities exist on a server. Commit it.

### Names that contain the old name

Twaco reports files and folders whose *name* contains the old name (`docs/Acme.App.notes.md`). It
does not rename them.

To rename back, run `rename prefix Acme.Platform Acme.App --apply --text`. This restores the
repository byte for byte, apart from the ledger, if the new name did not already occur in it.

## Rename a field, service, input, property or configuration table

Use the `rename` subcommand that matches the part. Each command plans until `--apply`, and lists
every mention it does not change as a **review** finding.

### Rename a field

A configuration table's columns are the fields of its DataShape, so one command covers both:

```sh
twaco rename field Acme.App.Settings_CT Period PeriodKey --apply
```

It renames the field in these places:

- the DataShape and its `fields.json` sidecar;
- every configuration table of that shape on every Thing, ThingTemplate and ThingShape: the inline
  copy of the shape and each row's element (`<Period>` becomes `<PeriodKey>`, start and end tag
  together);
- the InfoTable values of every property that the shape types (a Thing's value is typed by its
  template's property, so twaco follows the inheritance chain);
- a DataTable's accumulated shape and indexes, with `datatable.json` regenerated.

Twaco does not touch tables of another shape that happen to have a field of the same name. Twaco does
not change scripts and mashup bindings that read the field by name. It lists every remaining
whole-word mention as a review finding.

Server rows:

- The rows on a server keep their values only if you deploy with `--overwrite-tables`.
- A DataTable's rows live on the server, and the renamed column starts empty.
- A field stored through DBConnection needs its database column renamed first.

### Rename a service

```sh
twaco rename service Acme.App.Management_TS GetPeriods GetTimePeriods
```

The command renames the definition, the implementation and the `services/<name>/` sidecar folder.
It follows the callers:

- `me.X(`, `this.X(`, `Things["T"].X(` and a variable assigned from `Things["T"]`, in a script;
- the `Services`, bindings and events of every mashup that calls the entity;
- the `post_import`, `deploy_service` and `inherited_overrides` entries of `twaco.toml`.

The service must be declared on the entity that you name. If the entity inherits it, twaco says where
it lives. Twaco also renames entities that inherit the service and override it. Otherwise the
override would stop overriding.

Twaco lists any other mention as a **review** finding and never changes it. Examples are a log
message, a call on a receiver that twaco cannot resolve, and a bare name in `inherited_overrides`.
Twaco does not rewrite scripts and tools outside the entities, such as a documentation generator or
a test.

### Rename a service's input

```sh
twaco rename param Acme.App.Management_TS GetData cardUid cardId
```

The command renames the input in these places:

- the definition;
- the service's own script, as the variable it is (not after a dot, not an object key, not inside a
  string or comment);
- a key of an object-literal argument at the call sites that twaco can resolve;
- the mashups that call the service.

It refuses these new names:

- a name that the script already uses (`n = Number(n)` would capture it);
- a JavaScript keyword;
- a name that every ThingWorx script has (`me`, `result`, `logger`, `Things` and so on).

A shorthand property (`{ cardUid }`) or a redeclared name leaves that whole script as a review
finding. A SQL service names its inputs inside the query as `[[name]]` or `<<name>>`. Twaco lists
those for you to change.

### Rename a property

```sh
twaco rename property Acme.App.Machine_TS Level Height
```

The command renames a property of a Thing, template or shape where it is declared. It follows the
property through the entities that inherit it:

- the definition;
- the value element under `ThingProperties` (a Thing's value is typed by its template's property);
- alert configurations;
- property bindings, including a binding elsewhere that reads the property as its source;
- a subscription's data-change event;
- a run-time permission keyed by the name;
- the reads and writes in scripts: `me.Level`, `this.Level`, `me["Level"]`, `Things["T"].Level`, and
  a variable assigned from `Things["T"]`.

`me.Level(` is a service call, and twaco leaves it alone. Twaco refuses a property declared on an
ancestor, and names the declaring entity. It lists these as review findings: another receiver, a
quoted string, and the mashups that bind the property. A server keeps the old property's persisted
value and a ValueStream's logged data under the old name.

### Rename a configuration table

```sh
twaco rename table Acme.App.Manager_TT Limits_CT Bounds_CT
```

The command renames the table's definition on the entity that declares it, and every instance on the
Things and templates that inherit it. It also renames the `tableName: "Limits_CT"` calls in the
scripts of that entity's whole family: the entity, what inherits it, and the shapes it implements.

- Any other mention of the name, such as `const TABLE = "Limits_CT"`, is a review finding.
- The table's DataShape is a separate entity. Rename it with `rename entity` if it is named for the
  table.
- On a server, the new table's rows come from the entity XML. Deploy with `--overwrite-tables` to
  load them.

## Rename with DBConnection tables

A solution that stores data through DBConnection names its tables in the manager's `GetDBInfo`
service. DBConnection makes a table from the lowercased short name of a DataShape, and a column from
the lowercased field name. `DeployComponent` creates tables but never renames one. The import cannot
carry a rename that touches such a DataShape, so the database must change first.

WARNING: `rename entity`, `rename prefix` and `rename field` **refuse** while a DBConnection table is
involved, until you choose `--sql` or `--no-sql`.

```sh
twaco rename field Acme.App.Dashboards UserName OwnerName --sql --apply
twaco db run sql/2026-10-02-rename-field-Dashboards-UserName-to-OwnerName.sql --apply   # before deploying
twaco deploy --apply
```

- `--sql` (or `--sql-dir <folder>`) writes the migration into `sql/`.
- `--no-sql` says the tables are not in use.
- A folder outside the solution, such as `--sql-dir ../migrations`, receives the script after the
  repository rename commits. If writing that file fails, the result gives the destination and the SQL.

The script is one guarded, re-runnable transaction. It holds these changes:

- the column (or table) rename;
- the index, key and sequence names that DBConnection derived from it;
- for an entity or prefix rename, a plain substring replace of the old name in every text column of
  the DBConnection tables, because rows name entities (a card stores the mashup it renders).

A field rename also edits the field's literals in `GetDBInfo`: its own `fields`, `indexedFields` and
foreign keys, and the foreign keys of other tables that point at it.

Run the script before the import, with `twaco db run` or psql. Back the tables up first. The script
header says how. Twaco lists SQL files outside the sources, such as a migration that an earlier
rename wrote. `--text` never changes them.

## Carry permissions to the new entities

A rename creates new entities. Permissions that you set on the server at run time (who may invoke a
service, edit an entity, see it) are not in the XML that twaco imports. `entity carry` copies them
from the old entity to the new one. Run it before you delete the old entity.

```sh
twaco entity carry --renamed                  # a plan: which permission sets differ, nothing written
twaco entity carry --renamed --apply
twaco entity carry Things/Acme.Old.Thing Things/Acme.New.Thing --apply
```

The command does these things:

1. It reads run-time, design-time and visibility permissions through the platform's
   `Get...PermissionsAsJSON` services.
2. It maps every principal through the rename ledger. A group that a prefix rename renamed gets its
   grants under its new name, including `Organization:Group` forms.
3. It writes only the sets that differ.
4. It reads each set back.
5. It marks the ledger entry carried.

A set that reads back different is reported as a failure. Twaco still attempts the rest, and the
command exits 2. `--detail` also shows the platform's own difference count. Twaco reports and skips
entities that are missing on either side.

## Copy DataTable rows

Renaming a DataTable creates a new, empty one: its rows live on the server, not in the XML.
`datatable copy` moves them.

```sh
twaco datatable copy Acme.Old_DT Acme.New_DT                  # a plan: the field mapping, the row count
twaco datatable copy Acme.Old_DT Acme.New_DT --map label=title --apply
```

Twaco matches fields in this order:

1. by name;
2. by the field renames in `.twaco/renames.json`;
3. by `--map old=new,...`.

The command refuses these cases:

- a source field with no target (`--drop-unmapped` leaves it behind);
- a type change;
- a target that already has rows (`--append` allows it);
- a table over `--max-rows` (default 100000).

After the write, twaco reads the target's row count and rows back, and compares them. Twaco does not
carry each row's source, tags and timestamp. The platform stamps the caller and the time.

## Delete old entities

After a rename and a deploy, the old entities stay on the server. Nothing but you removes them.

WARNING: A delete is permanent. Twaco exports a backup first. See
[Restore a backup](DEPLOY.md#restore-a-backup).

```sh
twaco entity delete --renamed                 # a plan: what would go, in what order, why it may not
twaco entity delete --renamed --apply
twaco entity delete Things/Acme.Old.Thing DataShapes/Acme.Old.Shape --apply
```

`--renamed` takes the old names from `.twaco/renames.json`, and marks them deleted when done. For
each entity, twaco does these things:

- It asks the server what depends on the entity (`GetIncomingDependencies`). It refuses while
  something outside the set depends on it.
- It deletes dependents before what they depend on.
- It confirms that each entity is gone afterwards.

The dependency answer sees structural dependents only. It never sees a name inside a script or a
mashup. The rename's own review findings cover those names.

Refusals and the flags that accept them:

- An entity that the repository defines is refused, because the next deploy would create it again.
  `--allow-repository-defined` accepts that condition.
- `--allow-outside-dependents` accepts structural dependents outside the set.
- A disabled Thing cannot answer the dependency question, so its dependents are unknown. The plan
  refuses it until you enable it or pass `--allow-outside-dependents`. The plan then warns.
- Deleting a FileRepository Thing deletes all its files. Twaco refuses it until
  `--allow-file-repository-data-loss` acknowledges that loss. When you acknowledge it, the plan still
  warns about it.
- `--force` accepts the first two acknowledgements (`--allow-repository-defined` and
  `--allow-outside-dependents`). It never accepts the FileRepository data-loss acknowledgement. Use
  the specific flags instead.

A template, shape or Thing whose THINGNAME property default names a Thing of the set that depends on
it is a cycle. The server refuses to delete either side first. The plan warns about it. The apply
does these things after the backup:

1. It imports that entity again with those defaults emptied.
2. It deletes the Thing before the entity.

## Move or copy a service or property

Use this task to lift a service or property out of a Thing into its template, or out of a template
into a shape that several Things implement.

```sh
twaco copy service Acme.Reports_TS Acme.Common_TS Format --apply            # the source keeps it
twaco move service Acme.Manager_TT Acme.Common_TS Format --as FormatValue   # new name on the way
twaco move service Acme.Common_TS Acme.Singleton Format --leave-delegate    # callers keep working
twaco move property Acme.Manager_TT Acme.Common_TS Level
```

The commands plan by default. Twaco lifts the definition (and a service's implementation and sidecar
folder) out of one entity's XML. It puts the definition into the other entity's XML byte for byte,
re-indented to where it lands. Twaco never re-indents a script inside its CDATA section. It refuses
to write if the script would not arrive unchanged.

Twaco refuses these cases:

- a name that the target already has;
- a name that anything the target inherits has;
- a name that anything inheriting the target has;
- a service that is declared on an ancestor of the source.

### What moving breaks

- Moving up into a template or shape that the source inherits changes nothing for callers.
  `me.Format` and `Things["X"].Format` still resolve.
- Moving anywhere else removes the member from the source's instances. The plan lists the references
  that stop resolving: scripts, mashup bindings and `twaco.toml`. These are the same findings that a
  rename of the member makes.
- `--leave-delegate` keeps the service on the source, with a body that calls the moved service on a
  Thing target. Twaco builds the body from the service's signature.
- Twaco does not move property values stored on Things.
- The next `deploy` makes the server follow.

## Move entities to another project

```sh
twaco reproject Acme.App.Report_DS Acme.App.Reports --to Acme.Reporting           # plan
twaco reproject Acme.App.Report_DS Acme.App.Reports --to Acme.Reporting --apply
```

`reproject` changes each entity's `projectName`. When the projects keep their files in different
folders, it moves the file to the same collection folder under the other project's root. Sidecars are
filed by entity name and stay where they are. Every file changes in one transaction, or none does.

The plan also names each reference that twaco resolves and that the move puts outside the deploy
order. The references are templates, shapes, DataShapes, script references that twaco can read,
mashup bindings and `twaco.toml`. The plan names these cases, each with the `depends_on` that allows
it:

- an entity of a project that does not depend on the new one uses a moved entity;
- a moved entity uses an entity of a project that the new one does not depend on.

Twaco does not check a mere mention of the name. It refuses a misfiled entity, and a collection that
the new project does not keep.

On the server, the next deploy's import gives the entities their new project. Until then,
`entity status` reports them `local-changed`. That deploy records them.

## Change a template

Pointing a Thing at a different template, a template at a different base, or adding or removing an
implemented shape changes what the entity inherits. The platform says nothing about what it leaves
behind. `retemplate` works it out first.

```sh
twaco retemplate Acme.Boiler01 --to Acme.Boiler_TT                  # a plan
twaco retemplate Acme.Boiler_TT --to Acme.Equipment_TT --apply
twaco retemplate Acme.Boiler01 --add-shapes Acme.Alarmed_TS --remove-shapes Acme.Legacy_TS
```

The plan lists these items:

- the entity and everything that inherits it;
- the properties, services and configuration tables that each gains and loses;
- the stored property values and configuration-table rows that would have no definition;
- the scripts, bindings, alerts and mashups that refer to a lost member.

`retemplate` refuses a loss that holds data or has references, unless you pass `--accept-loss`. The
only edits are the `thingTemplate` or `baseThingTemplate` attribute and the `ImplementedShape`
elements, made in place. Twaco accepts a template that is not in the solution (a platform template),
and the plan says its own members are not known.

## Run SQL through a Thing

Use this task for a DBConnection table, or any database work that a rename needs. It is the only
route on an instance where you have no psql.

```sh
twaco db run migration.sql                    # a plan: the Thing, the JDBC URL, the SQL
twaco db run migration.sql --apply            # one atomic script
twaco db query -q "SELECT count(*) FROM dashboards"
```

`db run --apply` does these things:

1. It imports a throwaway Thing on the built-in `Database` template, with a `SQLCommand` service.
2. It copies the project's connection.
3. It sets the Thing's password (encrypted through the platform) from the profile's
   `database_password`.
4. It runs the script.
5. It deletes the Thing whatever happens.

The script is one transaction. A failing statement undoes the whole script. Use `--no-transaction`
for a statement that cannot run in one (`CREATE DATABASE`). `db query` runs a read-only `SQLQuery`,
with the database itself set read-only (PostgreSQL), so it cannot change anything. Twaco never prints
the password.

If a run is killed before it can delete its Thing (power loss, a closed terminal), the Thing stays on
the server. `twaco db clean` lists such leftovers, and `--apply` deletes them. It touches only names
that twaco generates (`ZZ.Twaco.Sql.` and eight hex digits), only on `Database` Things, and it
confirms that each is gone.

## Related

- [Deploy](DEPLOY.md): create the new names, and restore a backup.
- [Permissions](PERMISSIONS.md): compare and push permissions.
- [Configuration](CONFIGURATION.md): `[validate] inherited_overrides` and the profile settings.
