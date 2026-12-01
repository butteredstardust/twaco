# Releases

Explains how to build release artifacts from the repository.

## Releases

`twaco package` builds release artifacts from the repository, offline:

```sh
twaco package bundle --out dist/acme.xml                    # one importable XML
twaco package bundle --project Acme.Core --backend-only --out dist/core-backend.xml
twaco package source-control --out dist/acme-sc.zip         # <Project>/<Collection>/<Name>.xml
twaco package extension --project Acme.Core --out dist/acme-core.zip
twaco package extension --out dist/acme-extensions.zip      # every project, a zip of zips
```

`twaco bundle --changed-since <git-rev> --out <file>` writes one importable document with only the
entities whose XML or sidecar changed since that revision. [Deploy](DEPLOY.md) describes the option.

An extension package is a ThingWorx extension zip: `metadata.xml` from `[package]` and each
project's `depends_on`, then every entity. With `--editable`, its entities stay editable once
installed; without it they are locked, as a shipped extension's are. Entity files go in byte
for byte except that one attribute. `twaco ext import <zip>` has a server validate a project's
package before anyone installs it. A zip that holds only extension zips (no `metadata.xml` of its
own) is a bundle: each package is imported in `dependsOn` order, those the server holds at the same
or a newer version are skipped, and the first failure stops the run and names what was not sent.
A plan validates packages whose dependencies are already installed at the required versions.
When a dependency needs an earlier package's planned install or upgrade, it reports
`would import after Acme.Base 10.2.0 (server validation waits for it)` and continues planning.
Only `--apply` installs those prerequisites so the server can validate their dependents.
A queued package does not satisfy its dependents until restart; they are reported as
`waits for restart (needs X)`. Versions must use numeric dotted segments, and inner zip names
must be root filenames without Windows separators or drive syntax.
A transient Windows "registering CSS resources" failure announces one retry before waiting
about three seconds, including when the retry fails.
