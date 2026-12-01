# Collaboration

Explains how to take in work from a designer or another developer, and how to share a workspace.

## Taking in a designer's or another backend developer's work

Give a collaborator the exact package they start from, then keep that package as the comparison
base. A twaco-built package records itself while it is written; a package built another way can
be recorded directly.

```sh
twaco bundle --handoff acme-orders --apply
twaco handoff record backend.xml --name acme-orders --apply
twaco handoff list
twaco adopt returned-export.xml                 # review the three-way plan
twaco adopt returned-export.xml --apply         # take safe collaborator changes
```

`adopt` lays out incoming entity bytes like the destination file (or a peer in its collection
for a new entity), retaining the repository's indentation and CDATA presentation and removing
export-only metadata. A single-line Exporter response therefore keeps a reviewable diff.
`twaco entity get --out` writes that importable Exporter XML as-is. It refuses an existing
file unless you pass `--force`:
`twaco entity get Things/Acme.T --out t.xml`, then
`twaco adopt t.xml --entity Acme.T --take theirs:Acme.T` takes the server's form of that entity.
Pass `--rest` only to inspect the REST read and its runtime data; that representation is not
importable.

`adopt` compares Composer's canonical form, so formatting and platform noise do not count. It
uses the named `--base <file|handoff|git-rev>`, otherwise the most similar recorded handoff; with
no base it uses git history to spot stale content and calls the rest unknown. The first report line
names the selected base, and says when it matched under half of the export. Two handoffs equally
similar are refused, not guessed between: name the one the export answers with `--base`. Handoffs are local derived files under `.twaco/handoffs/`; pass a package
with `--base` on another machine.

When a new mashup shares its short name with a mashup in another project, `adopt` warns with
both full names and projects, including when both mashups are incoming. For example,
`Acme.Billing.Orders_MU` in `Acme.Billing` shares `Orders_MU` with `Acme.Sales.Orders_MU`
in `Acme.Sales`. The short name removes the entity's own project name followed by a dot;
repository layout and `twaco.toml` supply the project when an existing entity has no
`projectName`. An entity with no established project prefix gets no warning. This advice
appears in the plan, with `--detail`, and in `notes` in CLI JSON and MCP adopt results. It
does not change what adopt plans or writes; full-name and case-insensitive collisions are
still refused.

A base type that changed on something both sides have (a mashup parameter, a binding, a service
parameter, a field) is listed under its own heading, with the old and new type, whatever else
changed: whoever passes the old type now sends a value the other side does not expect. `--json`
and MCP `adopt_report` return them as `type_changes`.

When an export changes a service parameter's base type, `adopt` lists the literal arguments
repository scripts pass to it (`me.GetOrder({orderId: "42"})`, or through `Things[...]`) and
whether the new type takes them, and checks the parameter's default. `--apply`, when it adopts
that entity, rewrites each one that maps (`"42"` to `42` for a `LONG`) in the sidecar and the
entity XML alike. One that does not map (`"abc"`) is left as written and named, and apply exits 1;
MCP `adopt_apply` lists them as `unmapped`. Only service and subscription code is read; a
variable or other expression is not a literal, and a script that declares its own `me` is
skipped, since which Thing it calls cannot be told.

| State | Meaning | Apply |
| --- | --- | --- |
| same | both sides already agree | does nothing |
| stale | ours changed after the handoff | keeps ours |
| theirs | only the collaborator changed it | writes theirs |
| conflict | both changed differently | reports it; use `--take` |
| added | it did not exist at the handoff or here | writes theirs |
| we removed | it was removed here | reports it |
| unknown | no base can prove its origin | reports it as a conflict |

Mashups, media, themes and configured UI collections are UI; everything else is backend. Use
`--only ui` or `--only backend` to narrow a run. Backend service and entity changes that are safe
to take are folded into XML and sidecars in the apply transaction. Mashup sidecars alone may need
`twaco sync --all` afterwards. Apply writes every selected UI entity: mashups with their sidecars,
and media, themes and other UI collections as whole entities. Resolve an individual conflict with
`--take theirs:Acme.Orders.Manager.GetOrders` or keep it with
`--take ours:Acme.Orders.Manager`; a take may name an entity or one service, and taking ours for
an entity leaves it whole. `--take theirs:ui` takes every UI conflict and unknown at once, for a
designer's export adopted without a base. `[adopt]` in `twaco.toml` still lists values that differ on every
export by design.

States compare entity XML, so sidecars edited since the last `twaco sync` are protected
separately: a backend entity with such a service is merged service by service rather than
replaced, and a mashup whose sidecars changed is kept until you sync and adopt again (or
`--take theirs:` it).

## Working together

- **One writer at a time.** A command that writes twaco's managed files takes a lock in
  `.twaco/`, so an agent and a person, or two agents, cannot interleave their writes: extract,
  sync, fmt, types, bundle, an applied deploy, push, adopt or `repo pull`, and `entity status
  --record`. A file you name yourself (`export`, `package`, `entity get --out`, a
  `config-table` backup) is written without it. A lock left by a crashed process is detected
  and cleared.
- **Agents.** `twaco mcp` serves most of this work to an AI agent ([MCP server](MCP_SERVER.md)),
  and `twaco guide` gives it the knowledge it needs ([Knowledge](KNOWLEDGE.md)). Write what
  you learn about the solution in its AGENTS.md or `docs/`: `guide` searches them, and the next
  agent starts from them.
