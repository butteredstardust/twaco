# Repository

Explains the repository layout, sidecars, lint, starting from a server and contract review.

## Starting from a project that is only on a server

A project built in Composer becomes a repository with one command, run in an empty folder:

```sh
twaco init --from-server Acme.App            # the plan: files, twaco.toml, notes
twaco init --from-server Acme.App --apply    # write it all and record the baseline
twaco localization pull --apply              # the project's tokens, when it has any
twaco requirements init                      # what it needs from a server, to review
twaco check                                  # a script Composer formatted fails `formatting`: twaco fmt
```

It takes the server's export of each named project and writes one file per entity, laid out as
`adopt` lays out a new entity, with `twaco.toml` as `twaco init` would propose it, `AGENTS.md`,
`CLAUDE.md` and the `.gitignore` lines; then the sidecars `twaco extract --all` makes, and the
baseline `entity status --all --record` records. An entity that does not come out in sync is
listed, not recorded, and the command exits 1. Several project names put each project in a folder
of its own, with `depends_on` from the projects' own dependencies. It refuses a folder that already
has a `twaco.toml` or entity files: to add a project to a repository, `twaco export project` it and
`twaco adopt` the export.

When a declared project gains entities on the server, `twaco init --from-server Acme.App --missing`
plans just the entities absent from the repository. It leaves `twaco.toml` unchanged and writes under
that project's declared root; add `--apply` to create the files, sidecars and baselines.

## Sidecars are what you edit

`twaco extract` writes the parts worth editing out of the XML into files under `src/`
(`[solution] src`):

| Sidecar | From | Path |
| --- | --- | --- |
| A service's code | a Thing, ThingTemplate or ThingShape | `src/<Entity>/services/<Service>/script.js` |
| A service's signature | the same | `src/<Entity>/services/<Service>/definition.xml` |
| A DataShape's fields | a DataShape | `src/<DataShape>/fields.json` |
| A mashup's layout and CSS | a Mashup | `src/<Mashup>/mashup/content.json`, `custom.css` |
| A DataTable's configuration | a DataTable Thing | `src/<DataTable>/datatable.json` |

`twaco sync` writes them back into the XML. `sync --apply` explicitly requests the same default
behavior; `--check` plans without writing and cannot be combined with `--apply`. Commit the XML and its sidecars together; the
`sidecars` gate fails when they disagree.

An inherited service that a Thing, ThingTemplate or ThingShape implements locally is an
**override**. `extract` writes its `services/<Service>/script.js`, with no `definition.xml`:
the definition belongs to its ancestor. The next extract after upgrading can therefore make this
visible one-time layout change. A script-only service folder is an override; a folder containing
only `definition.xml` is incomplete. Until then `sync` leaves an override without a folder exactly as it is, even with
`--allow-structural`: an override goes only with `thing service override --revert`.

`check` resolves an override's inherited definition for its JSDoc contract, `lint fix-headers`,
and `types`, including `types --check`; its parameters and `result` are typed as the parent
declares. A strict permissions policy also treats the override as that entity's `ServiceInvoke`
resource. If an ancestor is outside both the repository and `.twaco/platform.json`, those
contract and type checks wait for `twaco types --platform`; `[validate] inherited_overrides` can
only suppress that unresolved case. When the full ancestry is known and nobody defines the
service, `check` says to revert the override or restore the parent definition.

To change a DataShape's fields, edit `src/<DataShape>/fields.json`, then preview and sync:

```sh
twaco sync Acme.Asset_DS --check --allow-add-remove
twaco sync Acme.Asset_DS --allow-add-remove
```

The second command writes immediately. `twaco extract Acme.Asset_DS` adopts the fields
from entity XML into the sidecar; use it when XML is the version to keep.

A service or a DataShape field appearing or disappearing is a bigger change than an edit, so
`sync` refuses it unless given `--allow-add-remove`. With it, a new service folder holding a
`definition.xml` and a `script.js` adds the service, its Script implementation laid out like
the entity's others, and a deleted folder removes the service together with the entity's run-time
permissions for it. The folder's name and the `name` in its `definition.xml` must agree. A
sidecar naming a SQL service, or a service the entity only overrides, is refused: those are not
added from sidecars.

An existing but empty `services/` directory means that the entity deliberately manages zero
services: `sync --allow-add-remove` removes its last script service, and without the flag reports
the removal. An entity with no `services/` directory remains unmanaged. Git does not retain empty
directories, so use `thing service remove` for a durable last-service removal.

## Lint your scripts

Plain `twaco fmt` formats only the files changed against git HEAD plus untracked ones (the
whole solution outside git) and ends by counting what it left alone; `twaco fmt --all`
formats everything. `twaco fmt --check` and the `formatting` gate always judge everything.
`twaco fmt` also orders Events directly under a Subscription by alias, preserving their XML bytes and surrounding layout.

`twaco lint` runs the formatting, script-trap, code-order and enabled comment rules, reporting each
finding at the configured rule severity. Narrow it with `--entity <Collection/Name-glob>` or
`--service <glob>`, select a rule or a group (`format`, `traps`, `order`, `comments`) with `--rule`,
and use `--explain` to read the reason for a rule. `--print-config` shows every resolved severity
and where it came from. `--json` writes JSON Lines findings only, so it is suitable as a `[[check]]`
command. Unlike `check`, `[gates].advisory` does not apply: lint reports the configured rule
severity directly. With `house-v1`, comment budget and prose checks use the configured house style;
select all prose rules with `--rule comments.prose`, and tune their thresholds and word lists in
`[lint.rules]`. The comment-header rules also hold the leading JSDoc to `definition.xml`; `twaco
lint fix-headers` shows contract repairs, and `twaco lint fix-headers --apply` writes them to
sidecar `script.js` files, correcting `@function`, moving each existing tag whole and generating
only what is missing (see [Configuration](CONFIGURATION.md#service-headers)), then syncs the
entities it changed so the XML follows. `--entity` takes `Collection/Name` or just the entity name.

### Adopting house-v1 in an existing solution

`twaco init` (including `--from-server`) writes `[lint] extends = ["platform-v1"]`.
This preset keeps script traps and parse failures, while leaving formatting style, code order
and comments off so adopted code keeps its own style. `format.will-not-parse` stays an error:
a script that does not parse is broken, not unstyled. A solution without `[lint]` keeps today's
gates (`checks-v1`). To take up the full house style from either preset:

1. Set `[lint] extends = ["house-v1"]` in `twaco.toml`. If a `[[check]]` hook is named
   `comment budget`, `comment prose` or `comment header`, remove it first: twaco now runs that
   gate itself, and refuses a hook with its name.
2. Run `twaco fmt --all` to format and order existing scripts. `twaco lint --rule comments` lists
   what the comment rules find, by rule.
3. `twaco lint fix-headers` shows the header repairs; `--apply` writes them and syncs their entities.
4. Fix the rest by hand, or keep a legacy entity out of a rule with `[[lint.override]]`, and set
   a rule you do not want to `warn` or `off` in `[lint.rules]`.
5. Every script the repair or a reworded comment changes differs from the server until deployed.

## Reviewing public contract changes

Run `twaco contract diff --against origin/main` before releasing a solution. It compares
declared services and their signatures, properties, events, DataShape fields and mashup
parameters with that revision's own `twaco.toml`. The solution may live in a repository
subdirectory. No profile or server is needed, and neither git state nor entity files change.

The summary counts breaking and compatible changes, then lists breaking changes with their
first three current callers. `--detail` lists every change and caller; `--json` returns the
complete arrays (`breaking`, `compatible`, `skipped`). `--project <name>` limits both sides.
Exit 1 means a breaking change; compatible changes alone exit 0. Unreadable entities make
the report partial. Ledger records turn matching removals and additions into breaking renames.
Callers outside this repository are invisible; review REST clients and other projects too.
