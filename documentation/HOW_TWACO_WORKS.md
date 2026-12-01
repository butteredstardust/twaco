# How twaco works

For every new user. Read this page to learn what twaco keeps where, why every server change is a
plan first, and how twaco tells your change from a colleague's. The [glossary](#glossary) fixes
the words that every other page uses.

## The model

The repository holds the entity XML that ThingWorx exports, and twaco keeps the parts you
edit beside it as plain files. Every arrow that reaches the server plans until `--apply`.
The diagram shows each command and the direction it moves your work.

```mermaid
flowchart LR
    sidecars["Sidecars in src/<br/>script.js, fields.json,<br/>content.json, datatable.json"]
    composer["A designer's<br/>Composer export"]
    xml["Entity XML in the repository<br/>Things/, Mashups/, ..."]
    gates{{"twaco check<br/>every gate, one exit code"}}
    server[("ThingWorx server")]
    xml -- "extract" --> sidecars
    sidecars -- "sync" --> xml
    sidecars -.-> gates
    composer -- "adopt" --> xml
    xml -- "deploy, entity push" --> server
    server -- "init --from-server,<br/>entity pull" --> xml
    server -. "entity status" .-> xml
```

### Entity XML is the source of truth

Each entity is one XML file, exactly as ThingWorx exports it, in a folder named after its
collection: `Things/`, `ThingTemplates/`, `ThingShapes/`, `DataShapes/`, `Mashups/` and so on.
twaco never re-serialises these files. It finds the byte range it needs and replaces only
that, so a sync that changes one script changes those bytes and nothing else: not attribute
order, not whitespace, not CDATA boundaries.

An entity belongs to the project its own `projectName` names. A file filed under another
project's folder is reported by `check`, because it would otherwise import into the wrong
project silently.

## Plan, then apply

WARNING: A command that changes a server shows a plan and writes nothing until you apply it.

- On the command line, add `--apply` to apply the plan.
- Over MCP, pass `dry_run: false`. Every MCP tool that changes a server defaults to `dry_run: true`.
- `call` applies at once only when it can show that the service reads. Over MCP, an explicit
  `dry_run: true` always plans. `call` plans any other service.
- `db query` always runs, and only reads.

Commands that change the repository also plan first. Read the plan, then repeat the command with
`--apply`.

## The three-way baseline

`twaco entity status --all` compares each entity three ways: the repository, the server, and
the baseline. The baseline holds two hashes per entity, the repository's and the server's.
twaco records them at the last deploy or push, or when you run `entity status --record`. Each
side is compared with its own hash.

twaco checks the server first, then the baseline, then which side changed. The diagram shows the
order of the checks.

```mermaid
flowchart TD
    start{"Server has the entity?"} -- "no" --> notOn["not-on-server"]
    start -- "yes" --> hasBase{"Baseline recorded?"}
    hasBase -- "no" --> same{"Repository equals server?"}
    same -- "yes" --> nbs["no-baseline-same"]
    same -- "no" --> nbd["no-baseline-differs"]
    hasBase -- "yes" --> sides{"Which side changed since the baseline?"}
    sides -- "neither" --> insync["in-sync"]
    sides -- "repository" --> local["local-changed"]
    sides -- "server" --> server["server-changed"]
    sides -- "both" --> eq{"Equal after both changes?"}
    eq -- "yes" --> conv["converged"]
    eq -- "no" --> both["both-changed"]
```

| State | Meaning |
| --- | --- |
| in-sync | neither side changed since the baseline (the two need not be identical: the server may keep an entity slightly differently) |
| local-changed | you changed it since the baseline |
| server-changed | someone changed it on the server since the baseline |
| both-changed | both did: deploying would lose their change |
| converged | both sides changed since the baseline, but they hold the same normalised content |
| not-on-server | the server does not have it: never deployed, or deleted there |
| no-baseline-same | no baseline yet, and the repository and the server agree |
| no-baseline-differs | no baseline yet, and they differ: twaco cannot tell whose change it is |

The states `in-sync`, `converged` and `no-baseline-same` need no action. Every other state counts as drift.

[Deploy](DEPLOY.md#status-the-baseline-and-conflicts) explains how to pull, adopt or deploy for
each state.

## State that belongs to the server

Some state exists only on a server, such as group membership or an encrypted database password.
Declare it as `[[server_owned]]` in `twaco.toml`. Status leaves it out of the comparison. Push and
deploy keep the server's copy of it. See [Deploy](DEPLOY.md#state-that-belongs-to-the-server).

## Glossary

Every page uses these words, and no other word for the same thing.

- **solution**: all the ThingWorx projects that one `twaco.toml` describes.
- **repository**: the Git repository that holds the solution: entity XML, sidecars and `twaco.toml`.
- **workspace**: the solution's folder on disk, where twaco takes the workspace lock before it writes.
- **project**: one ThingWorx project. An entity belongs to the project its `projectName` names.
- **entity**: one ThingWorx object, stored as one XML file.
- **sidecar**: a plain file under `src/` that holds one part of an entity, such as a service script.
- **baseline**: the two hashes per entity and profile that twaco records at the last deploy or push.
- **profile**: a named server connection, with a URL and credentials, in a `.toml` file.
- **gate**: one check that `twaco check` runs. A gate blocks or only reports.
- **plan**: the preview of what a command would change. A plan writes nothing.
- **apply**: to carry out a plan, with `--apply` or `dry_run: false`.
- **building block**: a project that follows the Solution Framework, with an `EntryPoint` Thing.
- **page spec**: the YAML file `page.yaml` that twaco builds into a mashup.

## Related

- [Quick start](QUICK_START.md): the first deploy, step by step.
- [Deploy](DEPLOY.md): the change loop, deploys and conflicts.
- [Page specs](PAGE_SPECS.md): the page spec language.
