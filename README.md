<div align="center">

<img src="assets/icon/twaco-512.png" alt="" width="128" height="128">

# twaco

**Keep a ThingWorx solution in Git, and work on it from a terminal or an AI agent.**

[![Release](https://img.shields.io/github/v/release/butteredstardust/twaco?style=for-the-badge&logo=github&color=181717)](https://github.com/butteredstardust/twaco/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/butteredstardust/twaco/ci.yml?branch=main&style=for-the-badge&logo=github&label=CI)](https://github.com/butteredstardust/twaco/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT-blue?style=for-the-badge)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-lightgrey?style=for-the-badge)](https://github.com/butteredstardust/twaco/releases/latest)

<br>

![twaco guide quirks lists the verified platform quirks](documentation/images/guide-quirks.png)

</div>

---

ThingWorx keeps a solution's code inside entity XML, with every service script in a CDATA
section. That is hard to edit, review, diff or hand to an AI agent. twaco makes your repository
the source of truth. It is one binary for Windows, Linux and macOS, with no runtime to install.

**For** ThingWorx developers who work in Git, in a terminal or with an AI agent.

## What you get

- **Edit scripts as files.** twaco extracts service scripts, DataShape fields, mashups and DataTable
  settings to plain files, and puts your edits back without changing anything else.
  See [How twaco works](documentation/HOW_TWACO_WORKS.md).
- **Check before you deploy.** `twaco check` runs every gate offline, in one pass.
  See [Gates](documentation/GATES.md).
- **Deploy without overwriting a colleague.** `twaco deploy` has the server parse every script and
  refuses when someone changed an entity since your last deploy. See [Deploy](documentation/DEPLOY.md).
- **Take in a designer's export.** `twaco adopt` shows only what changed on each side.
  See [Collaboration](documentation/COLLABORATION.md).
- **Rename safely.** `rename`, `move` and `copy` follow every reference and show the plan first.
  See [Refactoring](documentation/REFACTORING.md).
- **Build pages from YAML.** A page spec becomes a responsive mashup, and your hand edits survive a
  rebuild. See [First page](documentation/FIRST_PAGE.md).
- **Work through an AI agent.** `twaco mcp` serves the same tools over MCP.
  See [MCP server](documentation/MCP_SERVER.md).
- **Look things up offline.** `guide` lists platform quirks verified on a live server. `help` and
  `javadoc` search the ThingWorx help center and Java API. See [Knowledge](documentation/KNOWLEDGE.md).

The [documentation index](documentation/README.md) lists every task, from creating entities to
releases.

## Install

Download the installer for your platform from the
[latest release](https://github.com/butteredstardust/twaco/releases/latest). Installers exist for
Windows x64, macOS (Apple Silicon) and Linux x64. [Install](documentation/INSTALL.md) lists the
files, the build-from-source path, updates and removal.

## Quick start

In a repository of ThingWorx entity exports (`Things/`, `ThingShapes/`, `Mashups/`, ...):

```sh
twaco init --write        # write twaco.toml, plus AGENTS.md and CLAUDE.md for agents
twaco extract --all       # scripts, DataShapes and mashups out to files under src/
twaco check               # every gate, one exit code
```

Then add a server profile and deploy a change. The [quick start](documentation/QUICK_START.md)
walks through every step, from exports to a first deploy.

## A page spec

A page spec names the data and the elements. `twaco mashup new` builds the mashup from it:

```yaml
version: 1
rules: v1
page:
  name: Acme.Orders_MU
  template: blank
  data:
    orders: {service: Acme.Manager.GetOrders, on: load}
  slots:
    center:
      - toolbar: {id: tools, children: [{heading: {id: title, text: Orders}}]}
      - row:
          id: kpis
          children: [{block: {id: count, caption: Orders, value: 84, color: lime}}]
      - grid: {id: orders_grid, data: orders, columns: [{field: Name, title: Name}]}
```

[First page](documentation/FIRST_PAGE.md) builds one step by step.

## Use it with an AI agent

twaco is an MCP server, so Claude Code, Codex, Cursor or any MCP client can use its commands as
tools. From the solution's root:

```sh
twaco mcp configure claude-code --apply   # or codex, cursor; without --apply it shows the plan
```

Tools that change a server are dry runs unless the agent says otherwise. Results are short
summaries unless it asks for detail. `twaco mcp --tools core,entity` serves only the tool groups an
agent needs. See [MCP server](documentation/MCP_SERVER.md).

## Safe by default

- **Plans first.** Every command that changes a server shows a plan until you add `--apply`.
  `twaco call` runs reads at once and plans the rest.
- **Conflicts are refused.** `deploy` and `entity push` do not overwrite a change someone made on
  the server since your last deploy, unless you pass `--force`.
- **Changes are all or nothing.** Commands that change several files write them in one
  transaction. The next command finishes or undoes it after a crash.
- **Deletes are guarded and undoable.** `entity delete` refuses while something depends on the
  entity, and keeps a backup for `entity restore`.
- **Credentials stay out of Git.** Profiles live under `.twaco/profiles/` or your home folder and
  twaco never prints them.

## Documentation

| Document | What it covers |
| --- | --- |
| [Quick start](documentation/QUICK_START.md) | From a folder of exports to a first deploy |
| [First page](documentation/FIRST_PAGE.md) | Build one mashup from a page spec |
| [How twaco works](documentation/HOW_TWACO_WORKS.md) | The model, plans and the glossary |
| [Commands](documentation/COMMANDS.md) | Every command and flag |
| [Configuration](documentation/CONFIGURATION.md) | `twaco.toml` and server profiles |
| [All documentation](documentation/README.md) | The index by role, by task and by type |

## Contributing

Bug reports, fixes and new gates are welcome; read [CONTRIBUTING.md](CONTRIBUTING.md) first.
Report security issues privately, as [SECURITY.md](SECURITY.md) describes.

## License

[MIT](LICENSE). The maintainer made the twaco icon in `assets/icon`, under the same license.

ThingWorx is a trademark of PTC Inc. twaco is an independent project, not affiliated with,
sponsored or endorsed by PTC. The help center and Javadoc that `twaco help` and
`twaco javadoc` read are fetched from PTC's public site at run time and cached on your machine.
