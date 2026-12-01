# Extensions

For a developer who uses Java extensions in a solution, or who builds and deploys an extension.
Read this page to make the solution see an extension's services, check and build an extension, and
send it to a server.

On this page:

- [Make the solution see an extension's services](#make-the-solution-see-an-extensions-services)
- [Check an extension](#check-an-extension)
- [Create an extension and add parts](#create-an-extension-and-add-parts)
- [Create a widget project](#create-a-widget-project)
- [Build an extension](#build-an-extension)
- [Deploy an extension to a server](#deploy-an-extension-to-a-server)
- [Use IntelliJ IDEA](#use-intellij-idea)
- [Manage extensions on the server](#manage-extensions-on-the-server)

## Make the solution see an extension's services

Use this task when a solution calls services that a Java extension supplies.

WARNING: Extension source is analysis input only. It is never a workspace entity. twaco cannot
rename, sync, format, deploy or otherwise write it.

1. Add an `[[extension]]` entry in `twaco.toml`. Name the source checkout. The checkout may sit
   beside the solution (`root = "../Acme_Extension"`).
2. Run `twaco check`.

twaco reads the extension metadata and the Java annotations. This includes inherited members whose
superclass is in that checkout. `impact <template> --member <service>`, `catalog` and mashup
binding checks then see those services. `catalog` marks them `[extension <name>]`. See
[Configuration](CONFIGURATION.md#extension) for the entry and its failure behavior.

## Check an extension

Run `twaco ext check` (MCP `ext_check`) in the extension's own folder. The folder needs no
`twaco.toml`. The command checks the extension before Gradle builds it or the server refuses it.

```sh
twaco ext check                       # this folder
twaco ext check ../Acme_Extension --json
```

The command reports these findings:

- a class that `metadata.xml` names and the source lacks;
- a ThingTemplate whose `thingPackage` is not declared;
- a JarResources file that is in neither `lib/` nor `twx-lib/` and is not the jar that the build
  makes;
- a Widget that lacks its `ide.js` or `runtime.js`;
- a `packageVersion` that `extension.properties` contradicts;
- two services, properties or events of one name (inherited ones included);
- a base type that ThingWorx does not have.

Notes say what may be fine but cannot be proven:

- a class that is only in a jar;
- a DataShape that the extension does not ship;
- a class with ThingWorx members that nothing declares.

The command exits non-zero when it finds something.

## Create an extension and add parts

`twaco ext new` and `twaco ext add` (MCP `ext_new`, `ext_add`) plan until you pass `--apply`.

```sh
twaco ext new Acme_Pumps --vendor Acme --sdk ~/sdk/ThingWorx-Extension-SDK-10-2-0.zip --apply
cd Acme_Pumps
twaco ext add thing-template Acme.Pump_TT --base-template GenericThing --apply
twaco ext add thing-shape Acme.Valve_TS --apply
twaco ext add widget gauge --apply
twaco ext add jar ../vendor/client-1.2.jar --apply
twaco ext build                       # build/distributions/Acme_Pumps.zip, and what it holds
```

`ext new` writes these files:

- the Gradle build;
- `extension.properties`;
- `configfiles/metadata.xml`;
- a `.gitignore` that keeps `build/` and `twx-lib/` out of git;
- the Java package folder;
- the SDK's jars in `twx-lib/` (from `--sdk` or `TWACO_SDK`).

The package version lives only in `metadata.xml`. The build reads it from there. Applied with
Gradle installed, `ext new` also adds the Gradle wrapper (`gradle wrapper`). The project then builds
with `gradlew build` where Gradle is not installed.

`ext add` does one of these things:

- It writes the Java class. A template extends `Thing` under its base template and gets a
  ThingPackage.
- It writes the widget's `ide` and `runtime` JS and CSS.
- It copies the jar into `lib/`.

It then adds the `metadata.xml` entry without reformatting the file. The first Java class also
lists the jar that the build makes. Each applied run ends with `ext check`.

## Create a widget project

A widget project follows the ThingWorx widget template (ptc-iot-sharing/ThingworxDemoWebpackWidget).
`package.json` is the source of truth. The build writes the package zip under `zip/`.

```sh
twaco ext new AcmeDial --widget --vendor Acme --apply
cd AcmeDial
twaco ext build                       # npm install (the first time), npm run build: zip/AcmeDial-prod-v1.0.0.zip
```

`ext new --widget` writes these files:

- `package.json`. `packageName` names the package and its widget. `version`, `author`,
  `description` and `minimumThingWorxVersion` fill the generated `metadata.xml`.
- TypeScript IDE and runtime widgets in `src/ide/` and `src/runtime/`. They use the
  `typescriptwebpacksupport` decorators (`@TWWidgetDefinition`, `@property`, `@event`, `@service`).
- Their CSS.
- `src/static/` (copied beside the bundles) and `Entities/` (shipped in the package).
- `tsconfig.json`.
- `build.mjs`.

`build.mjs` does these steps:

1. It bundles `<name>.ide.bundle.js` and `<name>.runtime.bundle.js` with esbuild. It keeps class
   names, because the decorators register widgets by them.
2. It writes `metadata.xml`.
3. It zips all of it.

`npm run buildDev` builds without minifying, with inline source maps. `npm run check` type-checks.

twaco reads other widget projects the same way:

- A project made from the template itself, built by webpack.
- A project on webpack 4 that Node 17 or later refuses (`ERR_OSSL_EVP_UNSUPPORTED`). twaco builds it
  again with `NODE_OPTIONS=--openssl-legacy-provider`.
- A gulp project that keeps its `metadata.xml` at the root and copies it into the zip. Its
  `package.json` has a `build` script. `ext check` reports a `packageVersion` that disagrees with
  `package.json`'s `version`, and `--bump` writes both.

gulp and webpack are the project's own devDependencies. The first build installs them.

## Build an extension

`twaco ext build [<root>]` (MCP `ext_build`) builds these project kinds:

- A `package.json` project: its `build` script. twaco uses npm, yarn or pnpm, as the lock file says.
  It installs the dependencies the first time.
- A Java project: the Gradle wrapper, Gradle or Ant. Gradle runs with `--no-daemon`, so no process
  holds twaco's output.
- A project with neither a build nor Java sources: twaco packs it. It packs `metadata.xml` at the
  root, `ui/`, `Entities/`, `Localization/` and `lib/*.jar` under `lib/common/`.

The command then reads the zip back. It lists the widgets and entities. It also lists each file that
`metadata.xml` names and the zip lacks. It exits non-zero when one is missing.

## Deploy an extension to a server

Run `twaco ext deploy` (MCP `ext_deploy`) from the solution. It sends an `[[extension]]` to the
server.

```sh
twaco ext deploy                      # check, build, and have the server validate the package
twaco ext deploy Acme --apply         # install it, then confirm the server lists its entities
twaco ext deploy --bump patch --apply # the server has this version: raise it, build, install
```

The command does these steps:

1. It runs `ext check`.
2. It runs the project's build as `ext build` does. `--no-build` skips this step.
3. It takes the newest package zip under `build/` or `zip/`.
4. It makes sure that the zip holds the package and version that the project declares, and every
   file that its `metadata.xml` names.

The server skips a version that it has. A deploy of a change therefore needs `--bump`. On `--apply`,
`--bump` writes the raised version where the project keeps it:

- `metadata.xml`'s `packageVersion`;
- `extension.properties`, when it names one;
- a widget project's `package.json` `version`.

It puts the version back in these cases:

- the build fails;
- the install fails and the server's package list lacks the new version.

When you upgrade a package with Java code, the server queues it for its next restart. twaco says so.
A removed Java extension cannot be installed again until that restart.

## Use IntelliJ IDEA

Run `twaco ext intellij --apply`. It adds these groups to the newest IntelliJ configuration, or to
`--dir <config>`:

- a **ThingWorx** live template group;
- a **twaco** External Tools group.

Restart IntelliJ to load them.

The templates write the annotations that twaco reads: `twxservice` (definition, result and method),
`twxparam`, `twxprops` and `twxprop`, `twxevents`, `twxsubs`, `twxconfig` and `twxlog`. You pick the
base type from a list.

The tools run these commands:

- `ext check`. Its findings link to their lines.
- `ext add` for each kind. It asks for the name. `ext add jar` works on the selected jar.
- `ext deploy`. Set its working directory to the solution that names the extension.

The same files are under `editors/intellij/` for import by hand.

## Manage extensions on the server

Use `twaco ext list`, `show`, `import` and `remove`. `import` without `--apply` only has the server
validate the package. It installs nothing.

To build an extension package from the repository, see [Releases](RELEASES.md).
