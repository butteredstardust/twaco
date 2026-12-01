# Permissions

Explains the permission policy, test users, application keys and access checks.

## Permissions the import leaves behind

An import only adds permissions. A grant removed from the entity XML stays on the server after the
next deploy, and a principal the server already lists keeps its own allow or deny whatever the XML
says, so a deny written in the repository can be silently ignored. Deploy reports such an entity as
not kept, and says when its permissions are the only difference.

```sh
twaco permissions diff --all                 # what differs, set by set; exit 1 when anything does
twaco permissions push Acme.App.Manager      # a plan
twaco permissions push Acme.App.Manager --apply
```

`diff` compares each set the entity XML declares with the server's, through the platform's
`Get...PermissionsAsJSON` services, and names every grant the server alone has, every grant the
repository alone has, and every allow/deny that differs. Order is not a difference. `push --apply`
writes each differing set whole through `Set...PermissionsAsJSON`, which replaces the set, reads it
back, and records the baseline of every pushed entity that then matches the server, so the next
deploy needs no `--force`. A set the XML has no block for is never compared or written. A
ThingShape's `InstanceRunTimePermissions`, and a ThingTemplate's three `Instance...Permissions`
(what its Things get), are sets of their own and are compared and pushed the same way.

## A permission policy

Write who may use what once, in the project's `permissions.toml`
([Configuration](CONFIGURATION.md#permissionstoml-who-may-use-a-project)), and let twaco check
the entity XML against it. For a project that already has permissions, start from a draft:

```sh
twaco permissions init                  # print a draft for each project without a policy
twaco permissions init --apply          # write them; `permissions apply` then has nothing to do,
                                        # except what the drafts' notes name
twaco permissions init --from-helper    # the grants of the helper's tables, not the entity XML
```

A draft names each rule's roles outright and lists resources one by one; `includes` and
patterns such as `Get*` make it shorter. Roles come from the permission helper when the project
has one. An entity whose run-time block holds a deny or a principal that is not a group, or whose
visibility block denies a role's unit, is left `unmanaged`, with a note. When the helper's
tables disagree with the entity XML, a note says `apply` will rewrite them. `--from-helper` is how a matrix someone edited in the helper's mashup
comes back into the repository.

```sh
twaco permissions audit                 # every project with a policy; exit 1 on any error
twaco permissions audit --detail        # and every grant behind a finding
```

Without a server, the audit reports:

- **errors:** run-time and visibility blocks that differ from the policy; services of a `strict`
  entity that no rule names; a group or user in a visibility block (the server answers HTTP
  500); an Organization in run-time permissions; a principal `[visibility] remove` names.
- **warnings:** principals under one of the solution's projects that no entity defines, such as
  an organizational unit an Organization does not declare; rules and patterns that match nothing.
- **notes:** explicit denies.

With `--server` (and `--profile`), the audit also reads the server, and writes nothing:

- each entity's permission sets against the repository's, as `permissions diff` compares them;
- in helper mode, the helper's three tables on the server against the repository's;
- each `[[platform]]` grant and membership: what the Solution Framework's `DeployComponent` does
  on entities the project does not own, which an import cannot carry. An entry whose `requires`
  project is not on the server is skipped, with a note;
- each role's organizational unit: it must exist and hold the role's group, or the role sees
  nothing.

```sh
twaco permissions audit --server --profile production
twaco permissions push --platform                # what is missing
twaco permissions push --platform --apply        # add it, read it back; nothing is removed
```

`push --platform` adds the `[[platform]]` grants and memberships the server lacks, one at a time
(`AddRunTimePermission`, `AddMember`), as `DeployComponent` does. Those entities are shared by
every block on the server, so it never removes anything.

`permissions apply` writes the policy into the entity XML: the run-time block of each Thing, the
instance run-time block of each ThingShape and ThingTemplate, and the role principals of each
visibility block. Only blocks whose grants differ are rewritten, in the export's layout and the
file's line ending; what a block keeps stays in its order, and new principals follow in the
order of the roles. Every changed file is written in one transaction. It is refused while a
strict entity has a service no rule names.

```sh
twaco permissions apply                 # the plan: files, grants added and removed
twaco permissions apply --apply
twaco deploy --apply                    # an import adds grants ...
twaco permissions push --all --apply    # ... and only a push removes them on the server
```

A project with a Solution Framework permission helper Thing is in helper mode. The helper's
template ships in `PTCDTS.Base`, so a server with only the common blocks can have one; a project
without one is in plain mode. Nothing needs the Solution Framework itself. In helper mode the
audit also compares the helper's three tables and the columns of its two DataShapes with the
policy, and `apply` writes them, so the helper's mashup shows what the entity XML grants. A
change made in that mashup shows up in the audit; carry it into `permissions.toml`.

## Testing services as users

A permission policy says who may call what; `twaco test` checks that the server agrees. The test
users are declared in `twaco.toml`, each with its groups ([Configuration](CONFIGURATION.md#test-and-testuser-test-users)),
and share one password, the profile's `test_password`. A profile must say
`allow_test_users = true` before twaco creates an account on its server or runs a case there.

```sh
twaco users list                 # each test user: present, signs in, in its groups
twaco users seed --apply         # create what is missing; nothing that exists is changed
twaco test                       # read and check tests/*.toml, list the calls
twaco test --apply               # run them; exit 1 when one fails
twaco test dashboards --apply    # only the cases whose name, service or file says dashboards
twaco users delete --apply       # remove the test users
```

A case names a service, the test users or groups it runs as, and the status it expects: 200 for
a call the role may make, 401 for one it may not, 404 for a user who cannot see the entity at all.
A new user in no group is answered 404 by most of the platform's resources too, `EntityServices`
and `CurrentSessionInfo` included; a wrong name or password is always 401.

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

A case calls its service as written: one that creates something creates it, as the user it runs
as. The cases run in file and case order, so a case can clean up after the one before it. `seed`
needs the groups on the server, so deploy first; it never resets a password, and `users list`
reports a user that cannot sign in with `test_password`.

For one call by hand, `twaco call <target> <service> [<json>] --as <test user>` (or
`<target>.<service>`) signs in as that `[[test.user]]` with `test_password` (the profile needs `allow_test_users`). A user in no group
that can see the entity gets 404; a wrong password gets 401. No other account can be named.

Add `--lang <code>` to make that call in another language: `--lang de`, or a preference list
`--lang fr,de` (the first language with a localization table wins; one without falls back to
Default). ThingWorx ignores `Accept-Language` and takes a call's language only from the calling
user's stored preference, so twaco reads the test user's preference with the profile's own
account, sets it, makes the call, and puts the old one back, even when the call fails. It works
only with `--as`, so your own account's language never changes. If putting it back fails, the
error says what it was and how to restore it. MCP: `call` with `as` and `lang`.

## Application keys

An application key lets a script or another tool call the server as a user without its password:
an `appKey` header on each request, or `?appKey=` in a request's URL. It does not open a mashup in a
browser: `Runtime/index.html?appKey=...` loads the page, but the server starts no session for it and
the Runtime sends the key with none of its own calls, so every one is refused (ThingWorx 10.2).

```sh
twaco appkey create Acme.Kiosk_AK --user kiosk --expires 90d --project Acme --save default --apply
twaco appkey show Acme.Kiosk_AK --show
twaco appkey delete Acme.Kiosk_AK --apply
```

`create` plans until `--apply`. It always sends an expiration, `30d` unless `--expires` says
otherwise (`12h`, a date at midnight UTC, or a timestamp): without one the server expires a key
after a day. `--whitelist 10.0.0.0/8,127.0.0.1` limits where it may be used from. The key itself
is a credential and twaco prints it only with `--show`; `--save <profile>` writes it as that
profile file's `app_key` instead, replacing an old one and keeping the file's other lines and
permissions, and the profile file must already exist. A key that was made but not saved is not
lost: `appkey show <name> --save <profile>` reads it again. Re-importing a key's XML never changes
its expiration, so twaco creates keys through the server rather than as repository entities.
`appkey delete` is `entity delete ApplicationKeys/<name>`, with its plan and backup. A profile that holds
only `url` and `app_key` signs twaco in with the key (an `appKey` header); one that also has a
username and password keeps signing in with them, so saving a key into it never changes who it
acts as. MCP: `appkey` (create, show); delete with `entity_delete`.

## Explain access

- **Can this user call this service:** `twaco access explain ann Things/Acme.Pump01 Reset`
  answers allowed, denied or unknown, with the reasons. The run-time half is the server's own
  check (`CheckPermissionForUser`, the same rule the call would meet), with the grant it found;
  visibility is the entity's visibility grants against the user's organizations: a member of
  Administrators and the entity's owner see it whatever they say, and a deny for one of the
  user's organizations wins over an allow. A grant to an organizational unit is not resolved
  to its members, and visibility an entity takes from its template is not read: either makes
  the answer "unknown", never "allowed". The service is never
  invoked, so it is safe for any service; `twaco call --as <test user>` is the way to try one.
