# Repository

For a developer who owns a twaco repository. Read this page to start a repository from a server,
edit sidecars, lint scripts and review contract changes before a release.

On this page:

- [Start from a project that is only on a server](#start-from-a-project-that-is-only-on-a-server)
- [Edit a sidecar and sync](#edit-a-sidecar-and-sync)
- [Override an inherited service](#override-an-inherited-service)
- [Change a DataShape's fields](#change-a-datashapes-fields)
- [Add or remove a service](#add-or-remove-a-service)
- [Lint your scripts](#lint-your-scripts)
- [Adopting house-v1 in an existing solution](#adopting-house-v1-in-an-existing-solution)
- [Review public contract changes](#review-public-contract-changes)

## Start from a project that is only on a server

Use this task to turn a project built in Composer into a repository. Run the commands in an empty
folder.

WARNING: `init --from-server` refuses a folder that already has a `twaco.toml` or entity files. To
add a project to an existing repository, run `twaco export project` and then `twaco adopt` the
export.

```sh
twaco init --from-server Acme.App            # the plan: files, twaco.toml, notes
twaco init --from-server Acme.App --apply    # write it all and record the baseline
twaco localization pull --apply              # the project's tokens, when it has any
twaco requirements init                      # what it needs from a server, to review
twaco check                                  # a script Composer formatted fails `formatting`: twaco fmt
```

`init --from-server` takes the server's export of each named project. It writes these files:

- One file per entity, laid out as `adopt` lays out a new entity.
- `twaco.toml`, as `twaco init` proposes it.
- `AGENTS.md`, `CLAUDE.md` and the `.gitignore` lines.
- The sidecars that `twaco extract --all` makes.
- The baseline that `entity status --all --record` records.

An entity that does not come out in sync is listed, not recorded. The command then exits 1.
Several project names put each project in a folder of its own. The command sets `depends_on` from
the projects' own dependencies.

When a declared project gains entities on the server, plan only the missing entities:

```sh
twaco init --from-server Acme.App --missing
```

`--missing` plans only the entities that the repository lacks. It leaves `twaco.toml` unchanged and
writes under that project's declared root. Add `--apply` to create the files, sidecars and
baselines.

## Edit a sidecar and sync

Edit the sidecars, not the XML. `twaco extract` writes the parts worth editing out of the XML into
files under `src/` (`[solution] src`):

| Sidecar | From | Path |
| --- | --- | --- |
| A service's code | a Thing, ThingTemplate or ThingShape | `src/<Entity>/services/<Service>/script.js` |
| A service's signature | the same | `src/<Entity>/services/<Service>/definition.xml` |
| A DataShape's fields | a DataShape | `src/<DataShape>/fields.json` |
| A mashup's layout and CSS | a Mashup | `src/<Mashup>/mashup/content.json`, `custom.css` |
| A DataTable's configuration | a DataTable Thing | `src/<DataTable>/datatable.json` |

1. Edit the sidecar.
2. Run `twaco sync`. It writes the sidecars back into the XML.
3. Commit the XML and its sidecars together.

`sync --apply` explicitly requests the same default behavior. `--check` plans without writing.
Do not combine `--check` with `--apply`. The `sidecars` gate fails when a sidecar and its XML
disagree.

## Override an inherited service

An inherited service that a Thing, ThingTemplate or ThingShape implements locally is an
**override**. `extract` writes its `services/<Service>/script.js`, with no `definition.xml`,
because the definition belongs to its ancestor.

- A script-only service folder is an override.
- A folder that contains only `definition.xml` is incomplete.
- The first `extract` of a solution whose overrides have no folder writes those folders. This is a
  one-time layout change.
- Until that `extract`, `sync` leaves an override without a folder exactly as it is, even with
  `--allow-add-remove`.
- Only `thing service override --revert` removes an override.

`check` resolves an override's inherited definition for these uses:

- its JSDoc contract
- `lint fix-headers`
- `types`, including `types --check`

Its parameters and `result` have the types that the parent declares. A strict permissions policy
also treats the override as that entity's `ServiceInvoke` resource.

If an ancestor is outside both the repository and `.twaco/platform.json`, the contract and type
checks wait for `twaco types --platform`. `[validate] inherited_overrides` only suppresses that
unresolved case. When the full ancestry is known and nobody defines the service, `check` says to
revert the override or restore the parent definition.

## Change a DataShape's fields

Edit `src/<DataShape>/fields.json`. Then preview and sync:

```sh
twaco sync Acme.Asset_DS --check --allow-add-remove
twaco sync Acme.Asset_DS --allow-add-remove
```

WARNING: The second command writes immediately.

`twaco extract Acme.Asset_DS` adopts the fields from the entity XML into the sidecar. Use it when
the XML is the version to keep.

## Add or remove a service

A service or a DataShape field that appears or disappears is a bigger change than an edit. `sync`
refuses it unless you pass `--allow-add-remove`. With that flag:

- A new service folder that holds a `definition.xml` and a `script.js` adds the service. Its Script
  implementation is laid out like the entity's others.
- A deleted folder removes the service, together with the entity's run-time permissions for it.

The folder's name and the `name` in its `definition.xml` must agree. `sync` refuses a sidecar that
names a SQL service or a service that the entity only overrides. twaco does not add those from
sidecars.

An existing but empty `services/` directory means that the entity deliberately manages zero
services.

- `sync --allow-add-remove` removes its last script service.
- Without the flag, `sync` reports the removal.
- An entity with no `services/` directory remains unmanaged.

Git does not retain empty directories. Use `thing service remove` for a durable last-service
removal.

## Lint your scripts

Use `twaco fmt` and `twaco lint` to keep scripts in one style.

Plain `twaco fmt` formats only the files changed against git HEAD, plus untracked files. Outside
git, it formats the whole solution. It ends by counting what it left alone. `twaco fmt --all`
formats everything. `twaco fmt --check` and the `formatting` gate always judge everything.
`twaco fmt` also orders Events directly under a Subscription by alias. It preserves their XML bytes
and surrounding layout.

`twaco lint` runs these rules, and reports each finding at the configured rule severity:

- formatting
- script traps
- code order
- the enabled comment rules

Options:

- `--entity <Collection/Name-glob>` narrows the run. It takes `Collection/Name` or just the entity
  name.
- `--service <glob>` narrows the run to services.
- `--rule` selects a rule or a group: `format`, `traps`, `order` or `comments`.
- `--explain` gives the reason for a rule.
- `--print-config` shows every resolved severity and where it came from.
- `--json` writes JSON Lines findings only. This suits a `[[check]]` command.

Unlike `check`, `[gates].advisory` does not apply to lint. Lint reports the configured rule
severity directly.

With `house-v1`, the comment budget and prose checks use the configured house style. Select all
prose rules with `--rule comments.prose`. Tune their thresholds and word lists in `[lint.rules]`.

The comment-header rules also hold the leading JSDoc to `definition.xml`.

- `twaco lint fix-headers` shows contract repairs.
- `twaco lint fix-headers --apply` writes them to sidecar `script.js` files. It corrects
  `@function`, moves each existing tag whole and generates only what is missing. See
  [Configuration](CONFIGURATION.md#service-headers).
- It then syncs the entities it changed, so the XML follows.

## Adopting house-v1 in an existing solution

Use this task to move an existing solution to the full house style.

`twaco init` (including `--from-server`) writes `[lint] extends = ["platform-v1"]`. This preset
keeps script traps and parse failures. It leaves formatting style, code order and comments off, so
adopted code keeps its own style. `format.will-not-parse` stays an error: a script that does not
parse is broken, not unstyled.

A solution without `[lint]` uses the gates of the `checks-v1` preset. To take up the full house
style from either preset:

1. Set `[lint] extends = ["house-v1"]` in `twaco.toml`. If a `[[check]]` hook is named
   `comment budget`, `comment prose` or `comment header`, remove it first. twaco runs that gate
   itself, and refuses a hook with its name.
2. Run `twaco fmt --all` to format and order existing scripts. `twaco lint --rule comments` lists
   what the comment rules find, by rule.
3. Run `twaco lint fix-headers` to show the header repairs. `--apply` writes them and syncs their
   entities.
4. Fix the rest by hand. Alternatively, keep a legacy entity out of a rule with
   `[[lint.override]]`, and set a rule you do not want to `warn` or `off` in `[lint.rules]`.
5. Deploy. Every script that the repair or a reworded comment changes differs from the server until
   you deploy it.

## Review public contract changes

Run this review before you release a solution. The solution may live in a repository
subdirectory.

```sh
twaco contract diff --against origin/main
```

The command compares these declarations with that revision's own `twaco.toml`:

- declared services and their signatures
- properties
- events
- DataShape fields
- mashup parameters

No profile or server is needed. Neither git state nor entity files change.

The summary counts breaking and compatible changes. It then lists breaking changes with their first
three current callers.

- `--detail` lists every change and caller.
- `--json` returns the complete arrays (`breaking`, `compatible`, `skipped`).
- `--project <name>` limits both sides.

Exit 1 means a breaking change. Compatible changes alone exit 0. Unreadable entities make the
report partial. Ledger records turn matching removals and additions into breaking renames.

WARNING: Callers outside this repository are invisible. Review REST clients and other projects
too.

## Related

- [Gates](GATES.md): every gate that `twaco check` runs.
- [Deploy](DEPLOY.md): send the repository to a server.
- [Configuration](CONFIGURATION.md): `twaco.toml` and the `[lint]` table.
