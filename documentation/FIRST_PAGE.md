# First page

Builds one mashup from a page spec.

## Build a mashup from a page spec

Write a [page spec](PAGE_SPECS.md) with the mashup name, template and authored node IDs, then:

```sh
twaco mashup new Acme.Alerts_MU --spec alerts.page.yaml
twaco mashup new Acme.Alerts_MU --spec alerts.page.yaml --apply
# Edit src/Acme.Alerts_MU/page.yaml, then review and apply the rebuild:
twaco mashup build Acme.Alerts_MU
twaco mashup build Acme.Alerts_MU --apply
```

Use `--project <name>` on new in a multi-project solution. Add `--json` for structured plans.
MCP equivalents are `mashup_new` with `spec` and `mashup_build`; both plan unless `dry_run:false`.
Commit page.yaml and .page-baseline.json with the XML and mashup sidecars. Build keeps hand
edits where generation is unchanged, merges independent edits, and reports competing changes
with the widget/property and spec line. Conflicts write nothing; reconcile the edits and plan
again. Existing mashups can adopt only specs whose generated values already match their current
values. All local output files apply together under the workspace lock; deployment is separate.

## Build a page from a spec

Write a YAML page spec with `version: 1`, `rules: v1`, a page name, template,
data services and slot elements. Start with the [worked examples](PAGE_SPECS.md#worked-examples).
Services resolve from your local solution; building needs no server.

```sh
twaco mashup new Acme.Alerts_MU --project Acme --spec alerts.page.yaml
twaco mashup new Acme.Alerts_MU --project Acme --spec alerts.page.yaml --apply
twaco mashup build Acme.Alerts_MU
```

Creation copies the spec to `src/Acme.Alerts_MU/page.yaml`. Edit it and plan another build;
add `--apply` to write local changes. Commit the spec and `.page-baseline.json` beside the
mashup sidecars. Builds retain independent hand edits and report conflicts without writing.
Use your normal deploy workflow after reviewing the generated files. MCP offers the same
operations through `mashup_new` (`spec`) and `mashup_build`, with `dry_run: true` by default.
