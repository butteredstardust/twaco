# Permissions

For a developer who controls who may use what in a solution. Read this page to write a permission
policy, check the entity XML against it, push permissions to a server, test services as users, create
application keys and explain access.

On this page:

- [Permissions the import leaves behind](#permissions-the-import-leaves-behind)
- [A permission policy](#a-permission-policy)
- [Audit a policy](#audit-a-policy)
- [Apply a policy to the entity XML](#apply-a-policy-to-the-entity-xml)
- [Use helper mode](#use-helper-mode)
- [Testing services as users](#testing-services-as-users)
- [Application keys](#application-keys)
- [Explain access](#explain-access)

## Permissions the import leaves behind

WARNING: An import only adds permissions. A grant that you remove from the entity XML stays on the
server after the next deploy.

WARNING: A principal that the server already lists keeps its own allow or deny, whatever the XML
says. A deny written in the repository can therefore be silently ignored.

Deploy reports such an entity as not kept. It says when the permissions are the only difference.

```sh
twaco permissions diff --all                 # what differs, set by set; exit 1 when anything does
twaco permissions push Acme.App.Manager      # a plan
twaco permissions push Acme.App.Manager --apply
```

`diff` compares each set that the entity XML declares with the server's. It uses the platform's
`Get...PermissionsAsJSON` services. It names these differences:

- every grant that only the server has;
- every grant that only the repository has;
- every allow or deny that differs.

Order is not a difference.

`push --apply` does these steps:

1. It writes each differing set whole through `Set...PermissionsAsJSON`. This replaces the set.
2. It reads the set back.
3. It records the baseline of every pushed entity that then matches the server. The next deploy
   needs no `--force`.

A set that the XML has no block for is never compared or written. A ThingShape's
`InstanceRunTimePermissions` is a set of its own. A ThingTemplate's three `Instance...Permissions`
(what its Things get) are sets of their own too. twaco compares and pushes them the same way.

## A permission policy

Write who may use what once, in the project's `permissions.toml`
([Configuration](CONFIGURATION.md#permissionstoml-who-may-use-a-project)). twaco then checks the
entity XML against it.

The diagram shows how the policy, the entity XML and the server relate. `audit` also reads both
files, and writes nothing.

```mermaid
flowchart LR
    init["permissions init"] --> policy["permissions.toml"]
    policy --> apply["permissions apply"]
    apply --> xml["entity XML"]
    xml --> deploy["deploy<br/>(adds grants)"]
    deploy --> diff["permissions diff"]
    diff --> push["permissions push<br/>(removes grants)"]
    policy -.-> audit["permissions audit"]
    xml -.-> audit
```

For a project that already has permissions, start from a draft:

```sh
twaco permissions init                  # print a draft for each project without a policy
twaco permissions init --apply          # write them; `permissions apply` then has nothing to do,
                                        # except what the drafts' notes name
twaco permissions init --from-helper    # the grants of the helper's tables, not the entity XML
```

A draft names each rule's roles outright and lists resources one by one. `includes` and patterns
such as `Get*` make it shorter. Roles come from the permission helper when the project has one.

- An entity is left `unmanaged`, with a note, when its run-time block holds a deny or a principal
  that is not a group.
- An entity is also left `unmanaged` when its visibility block denies a role's unit.
- When the helper's tables disagree with the entity XML, a note says `apply` will rewrite them.
- `--from-helper` brings a matrix that someone edited in the helper's mashup back into the
  repository.

## Audit a policy

```sh
twaco permissions audit                 # every project with a policy; exit 1 on any error
twaco permissions audit --detail        # and every grant behind a finding
```

Without a server, the audit reports:

- **errors:** run-time and visibility blocks that differ from the policy; services of a `strict`
  entity that no rule names; a group or user in a visibility block (the server answers HTTP 500);
  an Organization in run-time permissions; a principal that `[visibility] remove` names.
- **warnings:** principals under one of the solution's projects that no entity defines, such as an
  organizational unit that an Organization does not declare; rules and patterns that match nothing.
- **notes:** explicit denies.

With `--server` (and `--profile`), the audit also reads the server. It writes nothing. It checks
these items:

- each entity's permission sets against the repository's, as `permissions diff` compares them;
- in helper mode, the helper's three tables on the server against the repository's;
- each `[[platform]]` grant and membership. This is what the Solution Framework's `DeployComponent`
  does on entities that the project does not own, which an import cannot carry. An entry whose
  `requires` project is not on the server is skipped, with a note;
- each role's organizational unit. It must exist and hold the role's group, or the role sees
  nothing.

```sh
twaco permissions audit --server --profile production
twaco permissions push --platform                # what is missing
twaco permissions push --platform --apply        # add it, read it back; nothing is removed
```

`push --platform` adds the `[[platform]]` grants and memberships that the server lacks, one at a
time (`AddRunTimePermission`, `AddMember`), as `DeployComponent` does. Every block on the server
shares those entities, so the command never removes anything.

## Apply a policy to the entity XML

`permissions apply` writes the policy into the entity XML. It writes these blocks:

- the run-time block of each Thing;
- the instance run-time block of each ThingShape and ThingTemplate;
- the role principals of each visibility block.

The command refuses to run while a strict entity has a service that no rule names.

- It rewrites only the blocks whose grants differ. It keeps the export's layout and the file's line
  ending.
- What a block keeps stays in its order. New principals follow in the order of the roles.
- It writes every changed file in one transaction.

```sh
twaco permissions apply                 # the plan: files, grants added and removed
twaco permissions apply --apply
twaco deploy --apply                    # an import adds grants ...
twaco permissions push --all --apply    # ... and only a push removes them on the server
```

## Use helper mode

A project with a Solution Framework permission helper Thing is in helper mode. A project without
one is in plain mode.

- The helper's template ships in `PTCDTS.Base`. A server with only the common blocks can therefore
  have a helper.
- Nothing needs the Solution Framework itself.
- In helper mode, the audit also compares the helper's three tables and the columns of its two
  DataShapes with the policy.
- In helper mode, `apply` writes those tables, so the helper's mashup shows what the entity XML
  grants.
- A change made in that mashup shows up in the audit. Carry it into `permissions.toml`.

## Testing services as users

A permission policy says who may call what. `twaco test` checks that the server agrees.

The test users are declared in `twaco.toml`, each with its groups
([Configuration](CONFIGURATION.md#test-and-testuser-test-users)). They share one password, the
profile's `test_password`. A profile must say `allow_test_users = true` before twaco creates an
account on its server or runs a case there.

```sh
twaco users list                 # each test user: present, signs in, in its groups
twaco users seed --apply         # create what is missing; nothing that exists is changed
twaco test                       # read and check tests/*.toml, list the calls
twaco test --apply               # run them; exit 1 when one fails
twaco test dashboards --apply    # only the cases whose name, service or file says dashboards
twaco users delete --apply       # remove the test users
```

### Write a case

A case names a service, the test users or groups that it runs as, and the status that it expects:

- 200 for a call that the role may make;
- 401 for a call that it may not make;
- 404 for a user who cannot see the entity at all.

A new user in no group gets 404 from most of the platform's resources too, `EntityServices` and
`CurrentSessionInfo` included. A wrong name or password is always 401.

```toml
[[case]]
name = "a viewer reads the dashboards"
service = "Acme.App.Manager.GetDashboards"   # Thing.Service, or Collection/Name.Service
as = ["Acme.App.Viewers_UG", "nobody"]       # a group means each test user in it
expect = 200
params = { limit = 10 }
rows = 2                                      # optional, with expect = 200
first = { name = "Overview" }                 # optional: these fields of the first row
```

WARNING: A case calls its service as written. A service that creates something creates it, as the
user that the case runs as.

- The cases run in file and case order. A case can therefore clean up after the one before it.
- `seed` needs the groups on the server. Deploy first.
- `seed` never resets a password.
- `users list` reports a user that cannot sign in with `test_password`.

### Call one service by hand

Run `twaco call <target> <service> [<json>] --as <test user>` (or `<target>.<service>`). It signs
in as that `[[test.user]]` with `test_password`. The profile needs `allow_test_users`.

- A user in no group that can see the entity gets 404.
- A wrong password gets 401.
- No other account can be named.

### Call in another language

Add `--lang <code>` to make that call in another language. Use `--lang de`, or a preference list
such as `--lang fr,de`. The first language with a localization table wins. A language without one
falls back to Default.

ThingWorx ignores `Accept-Language`. It takes a call's language only from the calling user's stored
preference. twaco therefore does these steps:

1. It reads the test user's preference with the profile's own account.
2. It sets the preference.
3. It makes the call.
4. It puts the old preference back, even when the call fails.

`--lang` works only with `--as`, so your own account's language never changes. If putting the
preference back fails, the error says what it was and how to restore it. MCP: `call` with `as` and
`lang`.

## Application keys

An application key lets a script or another tool call the server as a user without its password. It
travels as an `appKey` header on each request, or as `?appKey=` in a request's URL.

WARNING: An application key does not open a mashup in a browser. `Runtime/index.html?appKey=...`
loads the page. The server starts no session for it, and the Runtime sends the key with none of its
own calls. The server therefore refuses every call (ThingWorx 10.2).

```sh
twaco appkey create Acme.Kiosk_AK --user kiosk --expires 90d --project Acme --save default --apply
twaco appkey show Acme.Kiosk_AK --show
twaco appkey delete Acme.Kiosk_AK --apply
```

### Create a key

`create` plans until `--apply`.

- It always sends an expiration. The default is `30d`. `--expires` sets another one (`12h`, a date
  at midnight UTC, or a timestamp). Without an expiration, the server expires a key after a day.
- `--whitelist 10.0.0.0/8,127.0.0.1` limits where the key may be used from.
- twaco creates keys through the server, not as repository entities, because a re-import of a key's
  XML never changes its expiration.

### Show and save a key

The key is a credential. twaco prints it only with `--show`.

- `--save <profile>` writes it as that profile file's `app_key` instead. It replaces an old key and
  keeps the file's other lines and permissions. The profile file must already exist.
- A key that was made and not saved is not lost. `appkey show <name> --save <profile>` reads it
  again.
- A profile that holds only `url` and `app_key` signs twaco in with the key (an `appKey` header).
- A profile that also has a username and password keeps signing in with them. Saving a key into it
  never changes who it acts as.

### Delete a key

`appkey delete` is `entity delete ApplicationKeys/<name>`, with its plan and backup.

MCP: `appkey` (create, show). Delete with `entity_delete`.

## Explain access

`twaco access explain ann Things/Acme.Pump01 Reset` answers whether a user can call a service. The
answer is allowed, denied or unknown, with the reasons.

- The run-time half is the server's own check (`CheckPermissionForUser`, the same rule that the
  call would meet). It names the grant that it found.
- The visibility half is the entity's visibility grants against the user's organizations. A member
  of Administrators and the entity's owner see the entity whatever the grants say. A deny for one of
  the user's organizations wins over an allow.
- A grant to an organizational unit is not resolved to its members. Visibility that an entity takes
  from its template is not read. Either case makes the answer "unknown", never "allowed".

The command never invokes the service, so it is safe for any service. To try a service, use
`twaco call --as <test user>`.

## Related

- [Configuration](CONFIGURATION.md): `permissions.toml` and the test users.
- [Deploy](DEPLOY.md): import the entity XML.
