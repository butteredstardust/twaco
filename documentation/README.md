# Documentation

This folder holds every user and contributor page of twaco, grouped here by role, task and type.

## Start here

- [Install](INSTALL.md): update twaco and set up shell completions.
- [Quick start](QUICK_START.md): from a folder of exports to a first deploy.
- [First page](FIRST_PAGE.md): build one mashup from a page spec.
- [How twaco works](HOW_TWACO_WORKS.md): the model, the baseline and the plan-then-apply rule.

## By task

`twaco guide tasks` is the short task-to-command index, also shown near the top of
`twaco --help` and available through MCP `guide` with `topic: "tasks"`.
`twaco <family> --help` lists every subcommand of a family: start with `twaco new --help`
for entity creation or `twaco mashup --help` for mashup authoring.

What twaco can do to each part of a solution, without opening Composer. Repository changes plan
until `--apply`; `sync` and `deploy` take them to the server.

| Part | Create | Read | Change | Delete |
| --- | --- | --- | --- | --- |
| Service | `thing service add` | `catalog <Entity>.<Service> --body`, `trace` | edit `script.js` + `sync`; `rename service`, `rename param`, `move service`, `copy service` | `thing service remove` |
| Property | `thing property add` | `catalog <entity>`, `impact --member` | `thing property set`; `rename property`, `move property`, `copy property` | `thing property remove` |
| Subscription | `thing subscription add` | the entity's XML | remove and add | `thing subscription remove` |
| Thing, ThingTemplate, ThingShape | `new thing`, `new thing-template`, `new thing-shape` | `catalog`, `impact`, `entity get` | `thing shape add\|remove`, `retemplate`, `reproject`, `rename entity` | `entity delete` |
| DataShape | `new data-shape` | `src/<DataShape>/fields.json` | edit `fields.json` + `sync` (its DataTables and Streams follow); `rename field` | `entity delete` |
| DataShape fields | `data-shape field add` | `impact --member`, `fields.json` | `fields.json` + `sync` | `data-shape field remove` |
| DataTable, Stream, ValueStream | `new data-table`, `new stream`, `new value-stream` | `datatable.json`, `db query` | `datatable.json` + `sync`; `datatable copy` for rows | `entity delete` |
| Mashup | `mashup new` (14 templates), `mashup add-contained` | `mashup describe`, `why`, `diff`, `validate` | `mashup add`, `bind`, `on`, `param`, `event`, `recipe` | `entity delete` |
| Timer, Scheduler | `new timer`, `new scheduler` | the entity's XML | `timer set`, `scheduler set` | `entity delete` |
| Style, theme, state, menu, media | `new style`, `new theme`, `new state`, `new menu`, `new media` | the entity's XML | `style set`, `state set`, `menu item add\|remove`, `media set` | `entity delete` |
| Network (asset hierarchy) | `new network`, `network import` | `network list`, `network show` | `network add`, `network move` | `network remove` (connections, never the Things) |
| AI agent, MCP namespace | `new ai-agent`, `new mcp-namespace` | `impact`, `check` (`ai references`) | `mcp-namespace add\|remove`, `agent allow\|disallow`, `agent taxonomy`, `agent skill`, `agent set` | `entity delete` |
| Building block | `new building-block` | `block list`, `block show` (`--server`: the framework's state), `projects`, `docs` | `block version`, `rename prefix`; `deploy` runs its deploy step | `entity delete` of its entities |
| Java extension | `ext new` | `ext check`, `ext list`, `ext show` | `ext add thing-template\|thing-shape\|resource\|widget\|jar`, `ext build`, `ext deploy` | `ext remove` |
| Widget extension | `ext new --widget` | `ext check`, `ext list`, `ext show` | edit `src/`, then `ext build`, `ext deploy` | `ext remove` |
| Permissions | `permissions init` (drafts `permissions.toml` from the entities) | `permissions audit`, `permissions diff` | `permissions apply`, then `permissions push` | drop it from the policy, then `apply` and `push` |
| Localization token | `localization new`, `localization set` | `localization status` | `localization set`, `localization push` | `localization remove` |
| Test user | `users seed` | `users list` | | `users delete` |
| Application key | `appkey create` | `appkey show` | | `appkey delete` |
| File repository | `repo put`, `repo mkdir` | `repo ls`, `repo get`, `repo status` | `repo mv`, `repo push`, `repo pull` | `repo rm` |
| Server entity | `entity push`, `deploy`, `import` | `entity status`, `entity diff`, `entity get`, `search`, `export` | `entity push`, `entity carry` (permissions after a rename) | `entity delete`, then `entity restore` to undo |

| To do this | Read |
| --- | --- |
| Lay out the repository, edit sidecars, lint scripts | [Repository](REPOSITORY.md) |
| Run and understand the gates | [Gates](GATES.md) |
| Check status, deploy, back up, push localization tables | [Deploy](DEPLOY.md) |
| Take in a designer's or another developer's work | [Collaboration](COLLABORATION.md) |
| Rename, move, copy or delete entities | [Refactoring](REFACTORING.md) |
| Create or change entities | [Entities](ENTITIES.md) |
| Build and ship Java or widget extensions | [Extensions](EXTENSIONS.md) |
| Create mashups and bind them | [Mashups](MASHUPS.md), [Mashup recipes](MASHUP_RECIPES.md), [Mashup layout](MASHUP_LAYOUT.md) |
| Set permissions, test users and application keys | [Permissions](PERMISSIONS.md) |
| Call services, read logs, search the server | [Server tools](SERVER_TOOLS.md) |
| Build release packages | [Releases](RELEASES.md) |

## By role

- Backend developer: [Repository](REPOSITORY.md), [Deploy](DEPLOY.md), [Refactoring](REFACTORING.md), [Entities](ENTITIES.md), [Permissions](PERMISSIONS.md), [Server tools](SERVER_TOOLS.md).
- UI developer: [First page](FIRST_PAGE.md), [Mashups](MASHUPS.md), [Mashup recipes](MASHUP_RECIPES.md), [Mashup layout](MASHUP_LAYOUT.md), [Page specs](PAGE_SPECS.md), [Mashup collections](MASHUP_COLLECTIONS.md).
- Extension author: [Extensions](EXTENSIONS.md), [Releases](RELEASES.md), [Configuration](CONFIGURATION.md).
- Team lead: [Collaboration](COLLABORATION.md), [Gates](GATES.md), [Permissions](PERMISSIONS.md), [Releases](RELEASES.md).
- Agent user: [MCP server](MCP_SERVER.md), [Knowledge](KNOWLEDGE.md), [Collaboration](COLLABORATION.md).
- Contributor: [Architecture](ARCHITECTURE.md), [Testing](TESTING.md), [Mutation classes](MUTATION_CLASSES.md), [AGENTS.md](../AGENTS.md), [CONTRIBUTING.md](../CONTRIBUTING.md).

## Reference

- [Commands](COMMANDS.md)
- [Configuration](CONFIGURATION.md)
- [Gates](GATES.md)
- [Page specs](PAGE_SPECS.md)
- [Mashup recipes](MASHUP_RECIPES.md)
- [Mashup collections](MASHUP_COLLECTIONS.md)
- [MCP server](MCP_SERVER.md)
- [Knowledge](KNOWLEDGE.md)

## Contributors

- [Architecture](ARCHITECTURE.md)
- [Command facade](COMMAND_FACADE.md)
- [Transactions](TRANSACTIONS.md)
- [Mutation classes](MUTATION_CLASSES.md)
- [MCP schemas](MCP_SCHEMAS.md)
- [Testing](TESTING.md)
- [AGENTS.md](../AGENTS.md)
- [CONTRIBUTING.md](../CONTRIBUTING.md)

## By type

- Tutorial: [Quick start](QUICK_START.md), [First page](FIRST_PAGE.md).
- How-to: [Install](INSTALL.md), [Repository](REPOSITORY.md), [Deploy](DEPLOY.md), [Collaboration](COLLABORATION.md), [Refactoring](REFACTORING.md), [Entities](ENTITIES.md), [Extensions](EXTENSIONS.md), [Mashups](MASHUPS.md), [Permissions](PERMISSIONS.md), [Server tools](SERVER_TOOLS.md), [Releases](RELEASES.md), [Testing](TESTING.md).
- Reference: [Commands](COMMANDS.md), [Configuration](CONFIGURATION.md), [Gates](GATES.md), [Page specs](PAGE_SPECS.md), [Mashup recipes](MASHUP_RECIPES.md), [Mashup collections](MASHUP_COLLECTIONS.md), [MCP server](MCP_SERVER.md), [Knowledge](KNOWLEDGE.md), [MCP schemas](MCP_SCHEMAS.md), [Mutation classes](MUTATION_CLASSES.md).
- Explanation: [How twaco works](HOW_TWACO_WORKS.md), [Mashup layout](MASHUP_LAYOUT.md), [Architecture](ARCHITECTURE.md), [Command facade](COMMAND_FACADE.md), [Transactions](TRANSACTIONS.md).
- Short list: [User guide](USER_GUIDE.md), a one-page list of the how-to pages.
