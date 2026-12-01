# First page

For a UI developer. Build one mashup from a page spec, change the spec, and see twaco keep a hand
edit. Allow ten minutes. The tutorial needs no server, because building reads services from your
local solution.

WARNING: Work in a copy of the bench solution, or in a repository you can reset. Every step with
`--apply` writes files.

```mermaid
flowchart TD
    spec["page.yaml"] --> gen["Generate widgets from the spec"]
    base[(".page-baseline.json")] --> merge{"Three-way merge"}
    gen --> merge
    xml["Mashup XML and sidecars<br/>(hand edits)"] --> merge
    merge -- "independent changes" --> write["Write all files together<br/>under the workspace lock"]
    merge -- "competing change" --> refuse["Report widget, property and spec line<br/>Write nothing"]
```

Each build compares the spec you wrote, the baseline of the last build and the current mashup.
Independent changes merge. A competing change stops the build and writes nothing.

Before you start, install twaco. See [Install](INSTALL.md).

## 1. Copy the bench solution

The bench solution is a small offline solution in the twaco source repository, in
`tests/fixtures/mashup/pages/bench_solution`. It holds only DataShapes, StateDefinitions and two
Things. Copy it to a scratch folder:

```sh
cp -R <twaco-source>/tests/fixtures/mashup/pages/bench_solution ~/scratch/bench
cd ~/scratch/bench
```

To use your own repository instead, change the service and field names in the next step to a service
and fields that your solution declares.

## 2. Write the page spec

Save this file as `../alerts.page.yaml`, beside the solution folder. It names one service, one data
source and two elements: a toolbar with a heading, and a grid.

```yaml
version: 1
rules: v1
page:
  name: Acme.Alerts_MU
  template: blank
  data:
    assets: {service: Acme.Cards.SearchAssets, on: load}
  slots:
    center:
      - toolbar: {id: tools, children: [{heading: {id: title, text: Assets}}]}
      - grid:
          id: assets_grid
          data: assets
          columns: [{field: ThingName, title: Device}, {field: Status}]
```

Every authored node has an ID: `tools`, `title` and `assets_grid`. twaco maps each node ID to a
generated widget name and records the map in the baseline. [Page specs](PAGE_SPECS.md) lists every
element.

## 3. Plan the mashup

```sh
twaco mashup new Acme.Alerts_MU --spec ../alerts.page.yaml
```

You see the plan:

```text
planned Acme.Alerts_MU: 3 nodes, 0 hand edits kept, 0 conflicts
  assets_grid: created
  title: created
  tools: created
would write 5 files (nothing is written until --apply)
run again with --apply to write it
```

If the solution has more than one project, add `--project <name>`.

## 4. Create the mashup

```sh
twaco mashup new Acme.Alerts_MU --spec ../alerts.page.yaml --apply
```

You see the same list with `built` in place of `planned`. twaco writes these files:

```text
Mashups/Acme.Alerts_MU.xml                  the mashup, as ThingWorx imports it
src/Acme.Alerts_MU/page.yaml                a copy of your spec: edit this file from now on
src/Acme.Alerts_MU/.page-baseline.json      what the last build generated
src/Acme.Alerts_MU/mashup/content.json      the mashup content sidecar
src/Acme.Alerts_MU/mashup/custom.css        the mashup CSS sidecar
```

Commit `page.yaml` and `.page-baseline.json` with the XML and the sidecars. The baseline lets the
next build tell your edit from a generated change.

Check that the page matches its spec. A second build plans no change:

```sh
twaco mashup build Acme.Alerts_MU
```

You see `nothing to write`.

## 5. Change the spec

Open `src/Acme.Alerts_MU/page.yaml` and add a column to the grid:

```yaml
          columns: [{field: ThingName, title: Device}, {field: Status}, {field: Model, title: Model}]
```

Plan the rebuild, then apply it:

```sh
twaco mashup build Acme.Alerts_MU
twaco mashup build Acme.Alerts_MU --apply
```

You see `assets_grid: changed` and the other nodes `unchanged`. The plan says `would write 3 files`.

## 6. Make a hand edit

Find the generated name of the heading widget:

```sh
twaco mashup describe Acme.Alerts_MU
```

You see the widget tree. The heading is the `ptcslabel` widget. Set one of its properties:

```sh
twaco mashup set Acme.Alerts_MU ptcslabel-498944 --prop LabelText=Devices --apply
```

Use the `ptcslabel` name that `describe` shows. twaco can print a `ResponsiveLayout` warning for the
label. The warning does not stop the edit.

Change the spec again. Add a `{field: Category}` column to the grid, then run:

```sh
twaco mashup build Acme.Alerts_MU --apply
```

You see `1 hand edits kept` and `hand edit kept: ptcslabel-498944.LabelText`. The build adds the
column and keeps your edit.

## 7. Resolve a conflict

Change the text that your hand edit also changed. In `page.yaml`, replace `text: Assets` with
`text: Alerts`. Then plan a build:

```sh
twaco mashup build Acme.Alerts_MU
```

You see a conflict, and twaco writes nothing:

```text
planned Acme.Alerts_MU: 3 nodes, 0 hand edits kept, 1 conflicts
  Acme.Alerts_MU: content/widgets/title/Properties/LabelText: the mashup has "Devices", the spec
  generates "Alerts"; change src/Acme.Alerts_MU/page.yaml:10 (text) or resolve the hand edit
```

The report names the widget, the property and the spec line. There is no force option. Make the spec
and the mashup agree, then plan again. For example, set `text: Devices` in `page.yaml`. A build with
`--apply` then accepts the identical change.

## Rules that apply to every build

- Build keeps a hand edit where the generation does not change that value.
- Build merges independent edits and reports competing changes with the widget, property and spec line.
- A conflict writes nothing. Reconcile the edits and plan again.
- An existing mashup can adopt a spec only when the spec's generated values already match the
  mashup's current values.
- All local output files apply together under the workspace lock.
- Build changes local files only. Deploy is a separate command.
- Add `--json` to `new` and `build` for a structured plan.
- MCP offers `mashup_new` with `spec`, and `mashup_build`. Both plan unless `dry_run` is `false`.

## Next

- [Page specs](PAGE_SPECS.md#element-reference): every element, and how to derive a spec from an
  existing mashup.
- [Deploy](DEPLOY.md): send the mashup to a server.
- [MCP server](MCP_SERVER.md): build pages through an agent.
