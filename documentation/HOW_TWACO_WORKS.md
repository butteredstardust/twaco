# How twaco works

Explains the model twaco uses: entity XML, sidecars, plans and the three-way baseline.

## The model

The repository holds the entity XML that ThingWorx exports, and twaco keeps the parts you
edit beside it as plain files. Every arrow that reaches the server plans until `--apply`.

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

## The three-way baseline

`twaco entity status --all` compares each entity three ways: the repository, the server, and
the baseline. The baseline holds two hashes per entity, the repository's and the server's,
recorded at the last deploy or push (or by `--record`, below); each side is compared with its
own.

| State | Meaning |
| --- | --- |
| in-sync | neither side changed since the baseline (the two need not be identical: the server may keep an entity slightly differently) |
| local-changed | you changed it since the baseline |
| server-changed | someone changed it on the server since the baseline |
| both-changed | both did: deploying would lose their change |
| converged | both sides changed since the baseline, but they now hold the same normalised content |
| not-on-server | the server does not have it: never deployed, or deleted there |
| no-baseline-same | no baseline yet, and the repository and the server agree |
| no-baseline-differs | no baseline yet, and they differ: twaco cannot tell whose change it is |

The states `in-sync`, `converged` and `no-baseline-same` need no action. Every other state counts as drift.
