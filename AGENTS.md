# AGENTS.md

Guidance for coding agents working on twaco itself. (For agents working on a ThingWorx
solution *with* twaco, see `twaco guide workflow` and the AGENTS.md that `twaco init` writes.)

## What this is

twaco is a Rust CLI and MCP server that keeps a ThingWorx solution in source control: service
scripts and other parts of entity XML as sidecar files, gates, safe deploys, server tools, and
knowledge for agents. Read [documentation/ARCHITECTURE.md](documentation/ARCHITECTURE.md)
before changing code; it names the principles and where everything lives.

## Rules that are not negotiable

- **Never re-serialise an entity file.** Change bytes through `core::scan` spans and
  `core::splice`. A no-op edit must be the identity, byte for byte; the corpus tests prove it.
- **A server write plans by default.** CLI: nothing is sent without `--apply`. MCP: `dry_run`
  defaults to `true`. One exception, by design: `db query`, which
  runs read-only SQL through a temporary Thing it deletes again.
- **Credentials are never printed, logged, or written,** and `[[check]]` hooks do not receive
  them unless they declare `needs_credentials`.
- **Logs go to stderr or a file, never stdout.** MCP speaks JSON-RPC on stdout. A log field never
  holds a header, a request or response body, a profile field, an environment variable, MCP tool
  `arguments` or an unscrubbed server URL.
- **CLI output goes through `out!`, `outln!` and `errln!`** (`src/cli/output.rs`), never `println!`.
  Clippy refuses `println!` and `print!`. The macros let a failed `--json` command print its one JSON
  envelope on stdout. Warnings and progress use `eprintln!`.
- **Behaviour lives in `src/core/`.** `src/main.rs` with `src/cli/`, and `src/mcp/`, parse, call and print. A
  feature exists in both, or there is a reason it does not.
- **Page specs and commands build mashups alike.** A layout fix or element added to
  [page specs](documentation/PAGE_SPECS.md) reaches `mashup set`/recipes too; v1 rules are the
  default and `rules: legacy` output stays byte-identical. Copy how the platform kits build a
  pattern rather than inventing one, and never commit kit content: fixtures are synthetic Acme.
- **Every behaviour has a test that fails without it.** Servers are fakes behind a `Remote`
  trait or a local TCP listener; no test contacts a real server or the network.

## Commands

```sh
cargo nextest run --profile quick # everyday tests; skips the slow group
cargo nextest run                # all non-doctests; no server or network needed
cargo test --doc                 # doctests, which nextest does not run
cargo clippy --all-targets       # no new warnings in files you touch
cargo fmt --all --check          # formatting; `cargo fmt` fixes it
TWACO_CORPUS=<repo>[:<repo>] cargo nextest run --test corpus   # after touching scan, splice or sidecars
```

On Windows, build with the MSVC toolchain (`rustup default stable-msvc`).

Start every branch from a fresh `origin/main` (`git fetch origin` first). `scripts/hooks/pre-push`
refuses a push that is behind `origin/main`; enable it once per clone with
`git config core.hooksPath scripts/hooks`.

## Style

- Match the surrounding code: naming, error types per module, comment density.
- Library items are `pub(crate)` unless the binary (`src/main.rs`, `src/cli/`) or `tests/` uses
  them; see ARCHITECTURE.md.
- Comments say why, not what. Doc comments state the contract and what is refused.
- Format with `cargo fmt` before you commit; CI runs `cargo fmt --all --check`. The formatting
  commit is listed in `.git-blame-ignore-revs`, so formatting touches only what you changed.
- Results lead with a summary; detail is opt-in (`--detail`, `detail: true`).
- Error messages name the file, entity or flag, and say what to do.

## When you add a command

1. Add the behaviour in a `src/core/` module.
2. Add a clap derive struct beside its handler, a variant in `Command` (`src/cli/command.rs`) and
   its arm in `dispatch`.
3. Add its `USAGE` row and help text in `src/cli/spec.rs`. `decorate()` applies the shared grammar policy.
4. Add the MCP tool and update the `tools/list` test.
5. Take the workspace lock if the command writes (`commands::lock_workspace`).
6. Classify the command in `documentation/MUTATION_CLASSES.md`. A coverage test fails without it.
7. Document the command. When the usage text changes, regenerate `documentation/COMMANDS.md`
   with `TWACO_BLESS=1 cargo test --bin twaco commands_md`.

For detail, read "Adding a command" in [documentation/ARCHITECTURE.md](documentation/ARCHITECTURE.md#adding-a-command).

## Releases

Merging to `main` releases (`.github/workflows/release.yml`). Record user-visible changes under
`## [Unreleased]` in `CHANGELOG.md`, and leave the version alone unless the change is a minor or
major release. CONTRIBUTING.md has the details.

`twaco update` and the daily notice read `updater.json` from the latest release
(`src/core/update.rs`). Keep its format, the archive names and the signing step in the workflow
in step with that file. Tests use the fixtures in `tests/fixtures/update/`, never the network.

## Knowledge topics

`knowledge/*.md` is compiled into the binary and served by `twaco guide`. A quirk is one `##`
section, verified on a live server, with neutral entity names (`Acme.*`).

## Where to read more

- [documentation/README.md](documentation/README.md): the index of every page, by role, task and type.
- [documentation/ARCHITECTURE.md](documentation/ARCHITECTURE.md): principles, layers and "Adding a command".
- [documentation/TESTING.md](documentation/TESTING.md): the test suites and how to run them.
- [documentation/MUTATION_CLASSES.md](documentation/MUTATION_CLASSES.md): what a failure can leave behind, per command.
- [documentation/TRANSACTIONS.md](documentation/TRANSACTIONS.md): crash-safe multi-file writes.
