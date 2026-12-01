# Releases

For a developer who ships the repository as release artifacts. Read this page to build one XML
bundle, a source-control zip or an extension package, offline.

On this page:

- [Build a release artifact](#build-a-release-artifact)
- [Build a changed-only bundle](#build-a-changed-only-bundle)
- [Build an extension package](#build-an-extension-package)
- [Import a bundle of packages](#import-a-bundle-of-packages)

## Build a release artifact

`twaco package` builds release artifacts from the repository, offline.

```sh
twaco package bundle --out dist/acme.xml                    # one importable XML
twaco package bundle --project Acme.Core --backend-only --out dist/core-backend.xml
twaco package source-control --out dist/acme-sc.zip         # <Project>/<Collection>/<Name>.xml
twaco package extension --project Acme.Core --out dist/acme-core.zip
twaco package extension --out dist/acme-extensions.zip      # every project, a zip of zips
```

## Build a changed-only bundle

`twaco bundle --changed-since <git-rev> --out <file>` writes one importable document. It holds only
the entities whose XML or sidecar changed since that revision. [Deploy](DEPLOY.md) describes the
option.

## Build an extension package

An extension package is a ThingWorx extension zip. It holds `metadata.xml` and then every entity.
twaco builds `metadata.xml` from `[package]` and each project's `depends_on`.

- With `--editable`, the entities stay editable once installed.
- Without `--editable`, the entities are locked, as a shipped extension's entities are.
- Entity files go in byte for byte, except for that one attribute.

Run `twaco ext import <zip>` to have a server validate a project's package before anyone installs
it. To build an extension from Java or widget source, see [Extensions](EXTENSIONS.md).

## Import a bundle of packages

A zip that holds only extension zips is a bundle. It has no `metadata.xml` of its own. The import
follows these rules:

- The import sends each package in `dependsOn` order.
- It skips a package that the server holds at the same or a newer version.
- The first failure stops the run. The error names what was not sent.
- A queued package does not satisfy its dependents until restart. The report says
  `waits for restart (needs X)` for them.

A plan validates the packages whose dependencies are already installed at the required versions.
When a dependency needs an earlier package's planned install or upgrade, the plan reports
`would import after Acme.Base 10.2.0 (server validation waits for it)` and continues planning. Only
`--apply` installs those prerequisites, so that the server can validate their dependents.

Name rules:

- A version uses numeric dotted segments.
- An inner zip name is a root filename. It has no Windows separators or drive syntax.

A transient Windows "registering CSS resources" failure announces one retry. The retry waits about
three seconds. This also holds when the retry fails.
