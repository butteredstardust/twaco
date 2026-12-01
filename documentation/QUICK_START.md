# Quick start

For a new user with a folder of ThingWorx exports. Follow seven steps to go from the exports to a
checked, deployed change and a connected AI agent. Allow ten minutes. The first four steps need no
server.

```mermaid
flowchart LR
    install["1. Install"] --> repo["2. Repository of exports"]
    repo --> describe["3. twaco init"]
    describe --> extract["4. twaco extract"]
    extract --> profile["5. Connect a server"]
    profile --> change["6. Edit, check, deploy"]
    change --> agent["7. Connect an agent"]
```

## 1. Install twaco

Install twaco with the installer for your platform. [Install](INSTALL.md) lists the installers and
the build-from-source path. Then check the installation:

```sh
twaco --version
```

You see the version, the commit and the build date: `twaco <version> (<commit> <date>)`.

If it fails with "command not found", open a new terminal. The installer changes `PATH` for new
terminals only.

## 2. Start from a repository of exports

Use a Git repository that holds the solution's entities as Composer exports them. Keep one entity per
file, in folders named after their collection:

```text
my-solution/
  Projects/Acme.Dashboards.xml
  Things/Acme.Dashboards.Manager.xml
  ThingShapes/Acme.Dashboards.Management_TS.xml
  ThingTemplates/...
  DataShapes/...
  Mashups/...
```

Composer's **Export > To Source Control** writes this layout, one folder per project
(`<Project>/Things/...`). twaco takes either layout. The entities' own `projectName` decides which
project each belongs to, so several projects can share one repository.

## 3. Describe the solution

Run this command in the repository root. It reads the entities, proposes a `twaco.toml` and writes
nothing:

```sh
cd my-solution
twaco init
```

You see the proposed `twaco.toml`. A closing line says that nothing is written and names the files
`init --write` creates. Read the proposal. When it looks right, write it:

```sh
twaco init --write
twaco projects
```

`init --write` does this:

- It creates `twaco.toml`.
- It adds or refreshes marked AI guidance in `AGENTS.md` and `CLAUDE.md`, and creates them when
  absent. Text outside the markers stays intact.
- It adds twaco's local state to `.gitignore`, only inside a Git work tree: profiles, backups, the
  crash journal, locks and generated declarations. [Configuration](CONFIGURATION.md#server-profiles) lists every line.

You see `wrote .../twaco.toml with 1 project(s)`. `twaco projects` then lists the deploy order and the
entity count.

For a solution that already has its `twaco.toml`, `twaco init --agents` adds or refreshes the agent
guidance and the `.gitignore` lines alone.

Add `depends_on` to a project in `twaco.toml` when it must deploy after another project.
[Configuration](CONFIGURATION.md) lists every setting.

## 4. Put the scripts in files

```sh
twaco extract --all
twaco check
```

You see one line per extracted part, then a total such as `31 part(s) from 8 entity file(s)`.
Every service script is a file under `src/`:

```text
src/Acme.Dashboards.Management_TS/services/GetDashboards/
  definition.xml     the service's signature: parameters, result, description
  script.js          its code
```

DataShapes, mashups and DataTable configuration get sidecars too. Commit the result. From this point,
edit the sidecars, not the XML.

`twaco check` runs every gate. It exits 0 when no blocking gate fails. A `[[check]]` hook marked
`gate = false` only reports.

You see one line per gate, each marked `ok`, `FAIL` or `skip`.

If it fails on an existing repository, the first run can report formatting and script-trap findings.
Run `twaco check --detail` to list them. Fix them, or read [Gates](GATES.md) for what each gate
means.

## 5. Connect a server

Create `.twaco/profiles/default.toml` in the solution. Step 3 added this folder to `.gitignore`.

```toml
url = "http://localhost:8080/Thingworx"
username = "Administrator"
password = "..."
```

Or put the file in `~/.twaco/profiles/default.toml` to share it between solutions. Or set `TWACO_URL`,
`TWACO_USERNAME` and `TWACO_PASSWORD`. Then check the connection and compare every entity with the
server:

```sh
twaco doctor
twaco entity status --all
```

`doctor` shows what resolved, whether the server answers and which ThingWorx version it runs.
`entity status` compares every entity with the server and prints a count for each state. The
[baseline states](HOW_TWACO_WORKS.md#the-three-way-baseline) explain each one.

WARNING: Keep `.twaco/backups/` out of Git. A backup holds the server's copy of an entity as the
server holds it, a database Thing's password included.

Commit `.twaco/baselines/` when it appears. It holds one file per server profile. The file records
what you last deployed or pushed there, or adopted with `entity status --record`. A teammate's
deploy then tells your change from theirs.

If `doctor` warns that other users can read the profile, run `chmod 600` on the file.

If `doctor` reports `FAIL server`, check the URL, the port and the credentials. Offline commands
keep working.

## 6. Make a change

Edit `src/<Entity>/services/<Service>/script.js`. Then run:

```sh
twaco sync <Entity>                     # write the script back into the entity's XML
twaco check                             # the gates
twaco deploy --only <Entity>            # the plan: what would be imported, and any conflict
twaco deploy --only <Entity> --apply    # import it
twaco call <Thing> <Service> '{"name": "x"}' --with-logs
```

The deploy plan lists what twaco imports. `--apply` imports it and reads each entity back.
`call --with-logs` prints the result, then what the call wrote to ScriptLog and ApplicationLog.

The gates check structure, never behaviour. Call the service, including the inputs that should fail.

If `deploy` refuses with a conflict, someone changed the entity on the server since your last deploy.
Run `twaco entity diff <Entity>` to see what differs. [Deploy](DEPLOY.md) explains how to recover.

## 7. Connect an agent

From the solution's root, run:

```sh
twaco mcp configure claude-code
twaco mcp configure claude-code --apply
```

The first command shows the entry that twaco would add to the client's file. The second writes it.
Use `codex` or `cursor` instead of `claude-code` for those clients. `AGENTS.md` points the agent at
`twaco guide workflow`. [MCP server](MCP_SERVER.md) describes the other options.

## Next

- [First page](FIRST_PAGE.md): build one mashup from a page spec, offline.
- [Deploy](DEPLOY.md): the change loop, deploys and conflicts.
- [Collaboration](COLLABORATION.md): take in a designer's Composer work.
- [Documentation index](README.md): every page, by role, by task and by type.
