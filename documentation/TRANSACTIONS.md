# Transactions

twaco changes several local files in one operation when it renames an entity, moves a service or
creates a building block. The transaction module (`src/core/transaction/`) makes such an
operation survive a crash: a killed process or a power cut between two writes does not leave the
workspace half changed. The next twaco command that takes the workspace lock finishes the
operation or undoes it.

Before any workspace write, the lock also refuses a `.twaco`, sidecar, project, repository, or
localization path that is a symbolic link or Windows junction, so twaco never writes outside the
solution through one.

The commands that [MUTATION_CLASSES.md](MUTATION_CLASSES.md) classes as multi-file atomic use it,
one transaction for the whole operation. Examples: `new building-block`, `move`, `copy`, `adopt`, every `rename`, `reproject`,
`entity pull`, `repo pull`, `localization`, `mashup`, `permissions apply` and `network import`.
`extract` uses one per entity: an entity's sidecars change together, and entities stay independent.
A failing entity is reported, and twaco extracts the others. `fmt` also uses one per entity.
It stages formatted scripts and the shared sync plan before it writes either. A refused sync writes
nothing for that entity. A failed write rolls its transaction back. A file that already holds what it
should adds no step, so an extract that changes nothing writes nothing.
`sync` needs none: it works out an entity file's new bytes in memory, every kind of sidecar in
turn, and replaces the file once, so a crash leaves it as it was or as it should be. Each
command's entry in [MUTATION_CLASSES.md](MUTATION_CLASSES.md) says what it guarantees.

## What it covers

- Local files only: create a file, replace a file, delete a file, and rename a file or a whole
  folder. A folder is created for a new file or a rename's destination and removed again if the
  operation is undone. Files an operation rewrites inside a folder it also renames are named at
  their old path and rewritten first; the rename comes last, and recovery finds such a file at its
  new place once the rename has happened.
- A server call is never part of a transaction. An import or a delete can succeed on the server
  while a read-back or a local record fails, and no local journal can undo that. Commands that
  talk to a server stay `server-partial`; only their local bookkeeping can use a journal.
- The workspace lock is held for the whole operation, so no other twaco is writing; a transaction
  refuses a lock that is not the one for its own workspace.

## The protocol

1. Every path is checked: it must lie inside the workspace (no `..`, no drive or root) and no
   part of it may be a symbolic link or, on Windows, any reparse point such as a junction. Every
   file the operation expects to find is read and compared with the bytes it was planned against;
   a file that changed since is refused and nothing is written.
2. A journal in the `staging` state is written to `.twaco/transactions/<operation>.json`. The new
   bytes of every file are staged beside its destination (`.<file>.<operation>.twaco-stage`) and a
   copy of every original is kept (`.<file>.<operation>.twaco-backup`), each synced and read back.
3. The journal moves to `applying`. The destinations change one at a time: a staged file is
   renamed over its destination, or the destination is removed. The journal notes each step.
4. The journal moves to `committed`; the stages, backups and journal are removed.

Stages and backups are not `*.twaco-tmp` files, so the lock's sweep for stale temporaries never
touches them.

## States

`staging`, `applying` and `committed` are the three states a journal records. `cleaned`, `rolledForward`,
`rolledBack` and `refused` are outcomes of recovery. They are not recorded in the journal. Recovery
reaches `cleaned` by two more paths: a `committed` journal left behind, and a `staging` journal whose paths fail the path check. Recovery
reads the files, so a `staging` journal whose files already hold their after state is treated as
`applying`.

```mermaid
stateDiagram-v2
    [*] --> staging: journal written,<br/>new bytes and backups staged
    staging --> applying: destinations replaced<br/>one at a time
    applying --> committed: all steps done
    committed --> [*]: stages, backups and<br/>journal removed
    committed --> cleaned: recovery, journal<br/>left behind
    staging --> cleaned: recovery, every file<br/>in its before state
    applying --> cleaned: recovery, every file<br/>in its before state
    applying --> rolledForward: recovery, staged bytes<br/>match and are intact
    applying --> rolledBack: recovery, no roll-forward<br/>and backups intact
    applying --> refused: a file holds neither state
    cleaned --> [*]
    rolledForward --> [*]
    rolledBack --> [*]
```

## Recovery

When a command takes the lock it first reads every journal. Where an operation stands is read from
the files, not from the journal's marks: each destination holds its **before** state, its
**after** state, or something else. A step that became visible just before its mark was written
(the rename consumed its stage) is recognised by its digest.

| What is found | What happens |
| --- | --- |
| No journal | Nothing; the sweep for stale temporaries runs as before. |
| `committed` | Only the artifacts are removed. A later edit of a file is never rolled back. |
| `staging` or `applying`, and every file in its before state | Nothing was visible: artifacts and the folders it made are removed. |
| `staging`, but a file already holds its after state | The mark is a stale copy (a power cut kept the older journal): the files win, and the operation is treated as `applying`. |
| Every file before or after, and the bytes still to install are staged and match | The operation is finished, then committed and cleaned up. |
| The staged bytes are missing or damaged, and every installed file has a matching backup | The installed steps are undone in reverse order, then cleaned up. |
| Any file holds neither state | Refused. Every such path is named with the digest found and the digests expected. Nothing is changed. |
| Neither finishing nor undoing is possible | Refused, as above. |
| More than one `applying` journal | Refused: no order between them is safe to guess. |
| A journal from a newer twaco, or one that cannot be read | Refused; it is not deleted. |
| A journal that names a path outside the workspace or behind a link, or whose operation id is not the name of its own file | Refused before any file is opened, replaced or removed. |

A refusal fails the lock with the error code `rollback_failed` and a message that is the repair
plan: the paths involved, what was expected, and where the remaining copies are. A person keeps
the files as they are, merges or restores them deliberately so that each matches either its state
before the operation (to undo it) or after it (to finish it), and runs twaco again; it then
finishes the recovery.

If a step fails while the operation is running, the steps already made are put back at once,
newest first. A file that somebody saved after the operation wrote it is never overwritten: it is
named in the error, the journal stays, and the next command that takes the lock recovers or
refuses. A file saved between the plan and its step is refused as changed, and the steps before it
are put back. A caller can ask to be called before each step (to make a failure happen at an exact
point in a test).

## Not covered

- A journal file that is deleted by hand while its stages remain: nothing records what they were
  for, so they stay where they are. They are hidden files ending `.twaco-stage` or
  `.twaco-backup` and can be deleted once the workspace is in a state a person trusts.
- Folders a command empties by moving files out of them are removed after the commit, when they
  are empty; a crash in that instant leaves an empty folder.
- Durability of directory entries on Windows: files and the journal are synced; on other
  platforms the containing directory is synced too. Recovery reads digests, so a rename that was
  not made durable is found in whichever state the filesystem kept.

## Tests

`src/core/transaction/tests.rs` covers the recovery table with hand-built crash states.
`src/core/transaction/tests/failpoints.rs` runs a plan in a child process that aborts at every
point of the protocol (after the journal, after staging, after each step is visible and after each
mark, after the commit) and has the parent recover it through the real lock; the building-block
relocate and rename tests do the same for real `new building-block`, `move service` and prefix
rename runs; it also kills the
child, edits a file, and checks that recovery refuses and leaves the edit alone. Those tests need
`--features test-failpoints`, which compiles the abort points in; a normal build contains none.

```sh
cargo test --features test-failpoints
```
