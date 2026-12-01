# Collaboration

For a developer who takes in work from a designer or another backend developer, or who shares a
workspace with a person or an agent. Read this page to hand off a package, adopt what comes back
and avoid two writers in one workspace.

On this page:

- [Hand off a package and adopt the returned work](#hand-off-a-package-and-adopt-the-returned-work)
- [Pick the comparison base](#pick-the-comparison-base)
- [Read the adopt plan](#read-the-adopt-plan)
- [Choose which changes to apply](#choose-which-changes-to-apply)
- [Work together](#work-together)

## Hand off a package and adopt the returned work

Give a collaborator the exact package they start from. Then keep that package as the comparison
base. A twaco-built package records itself while it is written. Record a package built another way
directly.

```sh
twaco bundle --handoff acme-orders --apply
twaco handoff record backend.xml --name acme-orders --apply
twaco handoff list
twaco adopt returned-export.xml                 # review the three-way plan
twaco adopt returned-export.xml --apply         # take safe collaborator changes
```

`adopt` lays out incoming entity bytes like the destination file. For a new entity, it uses a peer
in the entity's collection. It keeps the repository's indentation and CDATA presentation, and
removes export-only metadata. A single-line Exporter response therefore keeps a reviewable diff.

To take the server's form of one entity:

1. Run `twaco entity get Things/Acme.T --out t.xml`. It writes the importable Exporter XML as-is.
   It refuses an existing file unless you pass `--force`.
2. Run `twaco adopt t.xml --entity Acme.T --take theirs:Acme.T`.

Pass `--rest` only to inspect the REST read and its runtime data. That representation is not
importable.

## Pick the comparison base

`adopt` compares Composer's canonical form, so formatting and platform noise do not count. It picks
the base in this order:

1. The base that you name with `--base <file|handoff|git-rev>`.
2. The most similar recorded handoff.
3. With no base, git history. Git history spots stale content. `adopt` calls the rest unknown.

The first report line names the selected base. It says when the base matched under half of the
export. `adopt` refuses two handoffs that are equally similar, and does not guess between them.
Name the one that the export answers with `--base`.

Handoffs are local derived files under `.twaco/handoffs/`. On another machine, pass a package with
`--base`.

## Read the adopt plan

The plan gives each entity and service one state. The table lists the states and what `--apply`
does.

| State | Meaning | Apply |
| --- | --- | --- |
| same | both sides already agree | does nothing |
| stale | ours changed after the handoff | keeps ours |
| theirs | only the collaborator changed it | writes theirs |
| conflict | both changed differently | reports it; use `--take` |
| added | it did not exist at the handoff or here | writes theirs |
| we_removed | it was removed here | reports it |
| unknown | no base can prove its origin | reports it as a conflict |

The diagram shows how `adopt` classifies one entity or service. The order of the checks follows the
code.

```mermaid
flowchart TD
    here{"Is it in our repository?"} -- "no" --> baseHas{"Does the base hold it?"}
    baseHas -- "yes" --> weRemoved["we_removed: reported"]
    baseHas -- "no" --> added["added: writes theirs"]
    here -- "yes" --> eq{"Theirs equals ours?"}
    eq -- "yes" --> same["same: nothing to do"]
    eq -- "no" --> hasBase{"Is a base known?"}
    hasBase -- "yes" --> which{"Which side equals the base?"}
    which -- "theirs" --> stale["stale: keeps ours"]
    which -- "ours" --> theirs["theirs: writes theirs"]
    which -- "neither" --> conflict["conflict: use --take"]
    hasBase -- "no" --> hist{"Does git history<br/>hold theirs?"}
    hist -- "yes" --> stale
    hist -- "no" --> unknown["unknown: reported as conflict"]
```

### Type changes

A base type that changed on something both sides have is listed under its own heading. Examples are
a mashup parameter, a binding, a service parameter and a field. The list shows the old and new type,
whatever else changed. Whoever passes the old type sends a value that the other side does not
expect. `--json` and MCP `adopt_report` return them as `type_changes`.

When an export changes a service parameter's base type, `adopt` does these things:

- It lists the literal arguments that repository scripts pass to the parameter
  (`me.GetOrder({orderId: "42"})`, or through `Things[...]`), and whether the new type takes them.
- It checks the parameter's default.
- With `--apply`, when it adopts that entity, it rewrites each argument that maps (`"42"` to `42`
  for a `LONG`). It rewrites the sidecar and the entity XML alike.
- It leaves an argument that does not map (`"abc"`) as written, and names it. Apply then exits 1.
  MCP `adopt_apply` lists these arguments as `unmapped`.

Only service and subscription code is read. A variable or other expression is not a literal. A
script that declares its own `me` is skipped, because twaco cannot tell which Thing it calls.

### Mashups with the same short name

When a new mashup shares its short name with a mashup in another project, `adopt` warns with both
full names and projects. It warns when both mashups are incoming too. For example,
`Acme.Billing.Orders_MU` in `Acme.Billing` shares `Orders_MU` with `Acme.Sales.Orders_MU` in
`Acme.Sales`.

- The short name removes the entity's own project name followed by a dot.
- Repository layout and `twaco.toml` supply the project when an existing entity has no
  `projectName`.
- An entity with no established project prefix gets no warning.
- The warning appears in the plan, with `--detail`, and in `notes` in CLI JSON and MCP adopt
  results.
- The warning does not change what adopt plans or writes. Adopt still refuses full-name and
  case-insensitive collisions.

## Choose which changes to apply

Mashups, media, themes and configured UI collections are UI. Everything else is backend. Use
`--only ui` or `--only backend` to narrow a run.

- Adopt folds the backend service and entity changes that are safe to take into XML and sidecars,
  in the apply transaction.
- Mashup sidecars alone may need `twaco sync --all` afterwards.
- Apply writes every selected UI entity: mashups with their sidecars, and media, themes and other UI
  collections as whole entities.

Resolve an individual conflict with `--take`:

- `--take theirs:Acme.Orders.Manager.GetOrders` takes their version.
- `--take ours:Acme.Orders.Manager` keeps ours. A take may name an entity or one service. Taking
  ours for an entity leaves it whole.
- `--take theirs:ui` takes every UI conflict and unknown at once. Use it for a designer's export
  that you adopt without a base.

`[adopt]` in `twaco.toml` lists values that differ on every export by design.

States compare entity XML, so twaco protects sidecars that you edited since the last `twaco sync`
separately:

- A backend entity with such a service is merged service by service, not replaced.
- A mashup whose sidecars changed is kept until you sync and adopt again, or `--take theirs:` it.

## Work together

- **One writer at a time.** A command that writes twaco's managed files takes a lock in `.twaco/`.
  An agent and a person, or two agents, cannot interleave their writes. These commands take the
  lock: extract, sync, fmt, types, bundle, an applied deploy, push, adopt, `repo pull` and
  `entity status --record`. A file that you name yourself is written without the lock: `export`,
  `package`, `entity get --out` and a `config-table` backup. twaco detects a lock left by a crashed
  process and clears it.
- **Agents.** `twaco mcp` serves most of this work to an AI agent ([MCP server](MCP_SERVER.md)).
  `twaco guide` gives it the knowledge it needs ([Knowledge](KNOWLEDGE.md)). Write what you learn
  about the solution in its AGENTS.md or `docs/`. `guide` searches them, and the next agent starts
  from them.

## Related

- [Deploy](DEPLOY.md): conflicts with the server, and `entity pull`.
- [MCP server](MCP_SERVER.md): the tools an agent uses.
- [Knowledge](KNOWLEDGE.md): what `twaco guide` serves.
