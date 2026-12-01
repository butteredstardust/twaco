# Mashups

For a developer who builds ThingWorx mashups in a twaco repository. Use this page to create a mashup, add widgets, bind data and events, validate the result and compare it with another mashup.

On this page:

- [Create a mashup](#create-a-mashup)
- [Copy an existing mashup](#copy-an-existing-mashup)
- [Add a contained mashup and manage parameters](#add-a-contained-mashup-and-manage-parameters)
- [Add widgets](#add-widgets)
- [Migrate legacy widgets](#migrate-legacy-widgets)
- [Set properties](#set-properties)
- [Add a collection](#add-a-collection)
- [Format state values](#format-state-values)
- [Add data sources](#add-data-sources)
- [Bind data](#bind-data)
- [Wire events](#wire-events)
- [Remove wiring and widgets](#remove-wiring-and-widgets)
- [Handle events from a contained mashup](#handle-events-from-a-contained-mashup)
- [Add function widgets](#add-function-widgets)
- [Validate a mashup](#validate-a-mashup)
- [Find widgets](#find-widgets)
- [Read a mashup's wiring](#read-a-mashups-wiring)
- [Find out why a widget is laid out as it is](#find-out-why-a-widget-is-laid-out-as-it-is)
- [Compare mashups](#compare-mashups)

WARNING: Mashup commands plan by default. They write only with `--apply`. See [Mashup recipes](MASHUP_RECIPES.md) for one-edit wiring and [Page specs](PAGE_SPECS.md) for layouts written as YAML.

## Create a mashup

Start new mashups with the [page-spec wireframe tool](PAGE_SPECS.md): YAML layout,
service bindings and token presets compiled by `mashup build`. Derive a spec with
`mashup spec` before restructuring an existing mashup.

```sh
twaco mashup new Acme.App.Orders_MU --project Acme.App                     # plan
twaco mashup new Acme.App.Orders_MU --project Acme.App --apply
twaco mashup new Acme.App.Main_MM --master --visibility Organization/Acme.App.Org --apply
twaco mashup new Acme.App.Navigation_MU --template sidebar --primary-menu data:Acme.App.Nav.Manager.GetPrimaryMenu --apply
```

`new mashup` is an alias for `mashup new`, with identical flags and plan/apply behavior.
Use `twaco mashup new Acme.Gadget --gadget --layout 2x2 --apply` for a fixed dashboard gadget.
The default is 1x1; supported sizes (columns x rows) are 1x1, 2x1, 4x1, 1x2, 2x2, 4x2,
1x4, 2x4 and 4x4: 240px cells with a 10px gap between them (a 2x2 gadget is 490x490, as
Composer makes it). Gadgets accept theme, visibility and parameters;
template, master, copy, menus, tabs and replacements are refused. Gadgets belong under
`Mashups` with a `<Mashups>` wrapper. Check/status diagnose legacy `MashupGadgets`
folders or wrappers; move them explicitly. Dependency extraction is available.
Authoring requires exact mashup names; missing short names receive suggestions only.

`mashup new` writes a ThingWorx 10.2 responsive mashup the way Composer makes one: the entity file
under the project's `Mashups` folder, and its `content.json` and `custom.css` sidecars, written by the
same sync as every other mashup, so a new mashup is already in sync. `--template` selects a named
layout (and `--layout` is a compatibility alias); `twaco mashup templates` lists the names,
aliases and slots. Slots are responsive container names usable with `mashup add --in <slot>`.
With `--primary-menu` or `--menu-entity`, the template's menu bar shows icons from the menu
items' `imageURL` (e.g. `cds:icon_*`) and fits its labels when expanded.

| Template | Slots | For |
| --- | --- | --- |
| blank | center | A free-form page |
| sidebar | sidebar, center | Navigation beside content |
| header-footer | header, center, footer | Framed application page |
| header-sidebar | header, body, sidebar, center | Navigation page with a header |
| sidebar-header | sidebar, main, header, center | Application shell: the menu the full height, a header above the page (the shape of the stock ThingWorx master templates) |
| form-dialog | title, fields, actions | Form editing dialog |
| form-2col | title, fields, form-columns, left, right, actions | Full-width fields above two equal form columns |
| confirm-dialog | close, message, actions | Confirmation dialog |
| list-page | title, toolbar, body | List and toolbar page |
| card | header, title, actions, body | Card content |
| master-detail | list, detail | Master and detail panes |
| kpi-tile | title, value | A compact KPI display |
| filter-panel | filter-column, filters, filter-footer, content | Filters beside results |
| tab-content | toolbar, body | Tab child without a title row or gutter |
| tabs | title, tabs | A tab set whose tabs each show a mashup (`--tab Label=Mashup`) |
| dashboard | title, tiles, tile-1..tile-4, panels, side, main | Four KPI tiles above a side panel and a main panel (1:3) |

`filter-panel` draws the kits' look: `filter-column` is a continuous 276px column on `#F7F7F7`.
Inside it, `filters` is a centered 240px controls column with left-aligned labels. It grows
above `filter-footer`, a bottom action slot with a top 1px divider and a 24px gutter.
Add Apply and Reset there; these labels default to primary and tertiary buttons respectively,
with 110px widths and no margins. Explicit `--prop` values win. `--in filters --bottom`
footers are supported. The filter column has the kit's native collapse tab;
`recipe collapsible --add-toggle` reuses it. Date pickers in `filters` or columns capped at
300px default to `DateOnly=true` and `FormatToken=DD-MM-YY`; explicit properties win.

```sh
twaco mashup add Acme.App.Metrics_MU button --in filter-footer --label Apply --apply
twaco mashup add Acme.App.Metrics_MU button --in filter-footer --label Reset --apply
```

Content is white with a 24px margin. `list-page` gives its toolbar the same grey band. Its shared content container has a 24px margin on every side. The container holds the title, toolbar and body. The kit's content looks the same: the kit stores `24 24 24 0` beside a sibling that supplies the left 24px. The colours are ordinary widget styles
in the root's StyleProperties, so `mashup set <mashup> <slot> --style background=...` changes them.
`dashboard` keeps the kits' 24px page margin around everything; `blank` has none, since it also serves
contained mashups and collection cells.

For two-column dialogs, use `mashup new Acme.Form_MU --template form-2col`.
The plan names both column widget ids. Add controls with `--in left` or `--in right` (or those ids).
Controls stack using the existing compact form placement rules.
Use `--in fields` for the full-width textarea, then add its divider with `--below <textarea-id>` as in form-dialog.
The two columns follow that area. `title` and `actions` keep the existing fixed dialog rows.

`--template tabs` takes `--tab "Label=Mashup"` once per tab (up to 16; a label may be a `[[token]]`, and a
bare `Label` leaves that tab empty). The host supplies a 24px page gutter. Use
`--template tab-content` for its children: a 48px toolbar and growing body, without a
second gutter or title row. Existing full-page children keep their own layout and receive
a warning; rebuild those as tab-content or remove their title/gutter explicitly.

`mashup new Acme.App.Details_MU --template tabs --tab History=Acme.App.History_MU`
and `mashup add-contained ... --in <tab-container>` use the kit's responsive contained
mashup in a growing row, with no child-derived minimum height on the tab. They keep the
inner mashup's responsive layout intact.

WARNING: A contained page template produces a warning. Check its own filling and scrolling at runtime.
Prefer a responsive content layout. The kit's History is itself responsive and scrolls, so scrolling alone is not grounds to rewrite it.

Each tab gets the container Composer gives it, holding the mashup in a
contained mashup with its parameters cached, so `mashup bind` can reach them; without `--tab` the tab set
has Composer's two empty tabs. A tabs page cannot be a master.

`sidebar`, `header-sidebar` and `sidebar-header` require `--primary-menu`; their optional `--secondary-menu` values
are INFOTABLE-returning services. Their menu-bar data bindings and page-loaded service events are
exactly those `mashup bind` and `mashup on` would create. The menu bar shows a tree of `MenuEntry`
rows: one root row (`linkType` `Menu`, a `menuId` such as `topMenu`) and items whose `parentMenuId` is
that id, with `linkType` and `linkTarget` `Mashup` and the mashup in `linkDestination`. Rows without
the root show nothing, and twaco cannot check that from the service definition. `--master` creates a master mashup (a page container fills the center)
for the pages it shows. The theme is ThingWorx's default unless `--theme` names a
StyleTheme in the solution; twaco never creates one. Nothing is granted visibility unless
`--visibility` names an `Organization/<name>` or an `OrganizationalUnit/<organization>:<unit>`.
`--project` may be left out when the solution has one project. A name that is already a mashup, or
files already in the way, are refused.

## Copy an existing mashup

Keep design kits in the solution: copy a reference page, retarget its calls, then set the dynamic
manager when it has one.

```sh
twaco mashup new Acme.App.Orders_MU --from Mashups/Acme.App.Reference_MU --apply
twaco mashup source retarget Acme.App.Orders_MU --from Acme.App.Reference.Manager --to Acme.App.Orders.Manager --apply
twaco mashup param set Acme.App.Orders_MU Manager --default Acme.App.Orders.Manager --apply
```

The copy preserves layout, styles, CSS, parameters, data sources and wiring; only the mashup's
identity changes. Retarget refuses incompatible collections, missing service contracts, consumed
result fields that are missing or change type, and an existing target section rather than merging
it. Its plan notes when a number or date chart axis receives a STRING field: Runtime can draw it
only when its values read as numbers or dates.

The text plan for a copy is a short summary: the new mashup and its source, counts for widgets,
data calls, bindings, events and parameters, and the files it would write. `--json` keeps the
complete copy plan.

## Add a contained mashup and manage parameters

A contained mashup receives only the parameters its container declares. Add one from a mashup in
the repository with `twaco mashup add-contained Acme.App.Board_MU Acme.App.Card_MU --set id=7
--apply`. It uses the same `--in`, `--right-of`, `--left-of`, `--above` and `--below` placement
rules as `mashup add`; without one it goes in `center`. Its visible child parameters become
container properties, so bind them as `ui:mashupcontainer-7.id`. IN parameters are binding
targets, OUT parameters are sources, and BOTH parameters support both directions. `Name` is the
MASHUPNAME target that selects the displayed child. A child cache that lacks a parameter is
refreshed as part of a binding plan and the plan names the refreshed container.

Composer stores one
parameter in four places: the mashup entity's `ParameterDefinitions`, the content root's
`_currentParameterDefs`, the base type on every binding property map that names it, and the
`MashupParameters` cache on every `mashupcontainer` showing that mashup. A missing cache entry
silently drops a binding.

Use `mashup param add`, `mashup param set`, and `mashup param remove` to keep those stores in
step. They plan by default, refresh every parent container in one transaction on `--apply`, and
refuse removals that still have bindings unless `--force` removes those bindings too. New mashups
may declare scalar parameters with repeatable `--param name:TYPE[:IN|OUT|BOTH]`; INFOTABLE
parameters need a DataShape and are added with `mashup param add --data-shape`.

## Add widgets

Widget searches match all query words in any order and treat alias hyphens as spaces:
`twaco widgets --search "date picker"` and `--search "picker date"` both find `ptcsdatepicker`.

`twaco widgets --platform` (or `--webapp <webapp folder>`) reads the installation's widget files
into `.twaco/widgets.json`: legacy widgets (`tree`, `collection`, `gauge`, ...) and installed
extensions then have contracts, so `twaco widgets tree` lists their properties, events and
services and `mashup validate`, `check` and page specs judge them. The reader handles JavaScript
definitions, compiled TypeScript IDE decorators such as `__decorate` and the widget template's
esbuild bundles, and TypeScript IDE sources in the webapp. It reads literal base types,
binding directions and defaults, plus decorated
events and services. Dynamically computed contracts are listed as unknown with the reason.
The embedded catalogue wins for the widgets it has and stays the default without a cache.

MCP exposes the same refresh through `widgets` with `platform: true` and optional `profile`,
or `webapp: "path/to/Thingworx"`. Refresh takes no `widget` or `search`, writes the local cache
under the workspace lock, and uses the CLI's read-only server operations.

Adding above or below a widget in a fixed-height title row creates a sibling row outside
that fixed row. The plan says which row was promoted. Adding below a panel in a template body row
also starts a new row, so chaining `--right-of`, `--below`, `--right-of` makes a 2 by 2 card
layout. `--in-column` keeps the explicit within-column placement.

For placement and row sizing, see [Mashup layout](MASHUP_LAYOUT.md).

## Migrate legacy widgets

Run `twaco mashup migrate Acme.Orders_MU --json` to plan replacements. Repeat with `--apply` to
write the entity and managed content sidecar in one transaction. Widget IDs and authored layout
are retained. Bindings, events and services follow renamed endpoints. Review warnings for
properties or connections dropped because the target has no compatible mapping.

Composer 10.2 supplies the declarative rules for the plan entries marked `source: "composer"`.
These include collections, numeric inputs, buttons, date pickers, lists, grids, upload controls,
sliders, and pie charts. A container converts only inside a dynamic panel. Migrations that
require Composer to generate or rewire widgets may be kept, and theme style callbacks are omitted.

Plans mark twaco's own alternatives `source: "twaco"`. They replace a numeric gauge with a KPI
dial, an LED display with a numeric Value Display, or a configured Menu entity driving the page
mashup with a Menu Bar. Legacy styling and display settings may be dropped. Radio button lists
and trees are kept because their data and selection contracts need a redesign. Kept widgets
are listed by name.

MCP uses `mashup_migrate` with `mashup` and `dry_run` defaulting to true.
After migration, run `mashup validate` and `mashup spec` to inspect the result. Migration refuses
new content validation errors; existing findings still need review.

`twaco widgets --search html` finds `ptcsrte`: set `ReadOnly=true` and
`HideToolbar=true` for display-only HTML. `--search collapsible` points at the existing
`mashup recipe collapsible`; these are discovery hints, with no authoring aliases or presets.
After `mashup add`, the result suggests `twaco mashup describe <mashup>` to inspect the
layout (after `--apply` for a plan). JSON and MCP return this in `next_steps`.

## Set properties

The catalogue also has the older Composer `shape`: a rectangle, rounded rectangle, circle or
ellipse (`ShapeType`) for status dots, badges and backgrounds. Its `Data` takes any scalar and its
`ShapeFormatter` colours it by state; `EnableDynamicFill` with `DynamicRangeMinimum` and
`DynamicRangeMaximum` fills it like a level gauge. It raises `Clicked` and `DoubleClicked`.

```sh
twaco mashup add Acme.App.Orders_MU grid --prop 'ColumnFormat={"formatInfo":[]}' --apply
```

Separate sections or cards with fixed empty containers, as the design kits do:

```sh
twaco mashup gap Acme.App.Orders_MU flexcontainer-2 24 --apply
```

`mashup gap <mashup> <container> <px>` plans by default and accepts `--json`.
It replaces only direct twaco spacers: fixed-height rows in a column, fixed-width columns
in a row, between children only. Sizes are 0 to 200px; zero removes the spacers.
The target needs at least two content children. A footer stays last, with no spacer after it.
Container properties stay unchanged. Run `gap` again after adding children; placement does
not insert gaps automatically. Choose a content widget as the placement anchor: placing
beside or below a spacer is refused.

Use `mashup set` to change existing widgets exactly by id or unambiguous display name. It accepts
several properties in one edit and plans unless `--apply`:

```sh
twaco mashup set Acme.App.Orders_MU flexcontainer-2 --prop flex-grow=2 --prop flex-direction=column --prop 'StyleProperties={"gap":"4px"}' --apply
twaco mashup set Acme.App.Orders_MU mashup-root --prop 'CustomMashupCss=.orders { color: red; }' --apply
```

The root accepts StyleProperties (which also hold per-widget styles, keyed by widget id),
CustomClass, DisableLegacyCustomClassStyles, CustomMashupCss, `Master` (the master mashup it
opens in) and any scalar property it already has; a parameter's default goes through
`mashup param set --default`. A chart's series fields (`DataField<N>`) and fixed axis bounds
(`YAxis<N>MinimumValue`, `YAxis<N>MaximumValue`) are accepted for the series and axes the chart
has, though the catalogue lists no default for them. Setting a container's `flex-size` also sets
the palette icon Composer saves with it. In a managed mashup, CustomMashupCss writes `mashup/custom.css`, not a
content.json key; sync then fills the XML copy.

`--style-from <mashup>:<widget>` copies the look of a widget in another mashup, such as a page of
a design kit, to this one. Composer keeps each widget's visual style on the mashup root, in
`StyleProperties.data` under the widget's id; the copy replaces only this widget's entry and keeps
the others. Both widgets must be of one type. A reference widget with no style entry is reported,
and nothing is written. `--prop` is optional with it, and the two go in one edit:

```sh
twaco mashup set Acme.App.Orders_MU ptcslabel-3 --style-from Acme.Kit.Page_MU:ptcslabel-12 --apply
```

`--style [<part>[@<state>]:]<property>=<value>` writes that entry directly, one CSS property at a
time, after any `--style-from` copy. The part and state default to `$`, the widget itself in its
normal state; others are the widget's own parts, such as a collection's `cell@hover`. An empty
value removes the property, and the entry goes when nothing is left. A card frame as the design
kits draw it:

```sh
twaco mashup set Acme.App.Orders_MU flexcontainer-4 --style background=#ffffff \
  --style border-style=solid --style border-width=1px --style border-color=#BEC6CA --apply
```

It knows the style names of the widgets the kits style (containers, labels, buttons, charts,
collections, grids and the rest of the ptcs set); another type takes `--style-from`.

Setting the root's `StyleTheme` takes 10.2's default theme or a StyleTheme in the solution, as
`mashup new --theme` does.
Managed mashups update `content.json` and the entity in one transaction; unmanaged mashups update
only their entity file. If sidecars and entity content disagree, resolve it first with `sync` or
`extract`.

A widget the catalogue does not have can come from one of the solution's `[[extension]]`
projects. twaco reads the project's mashup-builder source: a JavaScript
`TW.IDE.Widgets.<type> = function () {...}` with its `widgetProperties` and `widgetEvents`, or a
TypeScript `@TWWidgetDefinition` class in a file that imports `widgetIDESupport`, whose
`@property` and `@event` members it reads. The widget gets Composer's base properties and every
literal default the source declares; a default worked out at run time is left for Composer to
fill when it next opens the mashup. `--prop` sets a property with no default from JSON text, or
as a string when the text is not JSON; a property with a simple base type and no default is
read as that type, and Composer leaves it unset. Bindings and events on extension widgets are
set in Composer.

A widget of an extension installed on the server, whose source the repository does not have,
comes from the platform cache: `twaco types --platform` also saves the mashup builder's combined
extension code there, and `mashup add` reads its web-component configurations
(`TW.Widget.widgetWrapper.config`) and `TW.IDE.Widgets` definitions offline. A web-component
widget also gets `UseTheme`, as Composer gives it. The cache holds what the server of the
profile last given to `types --platform` had installed; run it again against the server the
mashup is for.

When `mashup add` or `mashup set` assigns `PrimaryNavMenu`, twaco counts that repository Menu's
items and raises `PrimaryNavMaxItems` if needed (catalogue default: 5). A larger explicit
limit stays intact. `menu item add` warns with the affected mashup and a fix command if its
menubar limit is too small. It edits only the Menu.

## Add a collection

Use a collection to render a cell mashup for every row of an existing service result. The cell
mashup declares the parameters it receives. The source call must already be in the parent mashup.

```sh
twaco mashup collection add Acme.App.Orders_MU Acme.App.OrderCell_MU \
  --data data:Acme.App.Orders.Manager.GetOrders --map Name=Title,Status=Status --uid Id --apply
```

The command adds the collection, records the field-to-parameter mapping as an object, and binds
the result to `Data` in one edit. It reports when nothing invokes the source call. `--data` is the whole result, `data:<Entity>.<Service>`, or a call's selected rows, `data:<Entity>.<Service>[SelectedRows]`, when another widget picks the rows to show. See
[Collections: the serialized contract](MASHUP_COLLECTIONS.md) for the stored properties and
runtime behaviour.

Cards as the design kits lay them out (framed, spread evenly across each row, the last row under
the first columns, without an initial selection) take `--preset cards`. `--columns 4` works out the
cell width that fits four on a row of a full-width collection in a 1440 px window (`--across
<px>` names another collection width). A narrower window shows fewer cards per row. `--menu`
names the cell menu's StateDefinition:

```sh
twaco mashup collection add Acme.App.Overview_MU Acme.App.KpiCard_MU \
  --data data:Acme.App.Plant.GetKpis --map title=Title,value=Value --uid id \
  --preset cards --columns 4 --menu Acme.App.CardMenu_ST --apply
```

`--width` and `--height` still set an exact size. With the preset and no `--height`, cells are the
kit card's 270 px tall at any width, since a card's content needs its height; the cell menu's row
adds 50 px below it.

A cell menu (the "⋮" on each cell) is a string StateDefinition whose states are the items. Point
the collection's `CellMenu` at it, then handle each item's `CellMenu:<item>` event; an item with
spaces fires its value with hyphens (`More Details` fires `CellMenu:More-Details`):

```sh
twaco new state Acme.App.CardMenu_ST --type string --state "==Edit=Edit" --state "==More Details=More Details" --apply
twaco mashup set Acme.App.Orders_MU ptcscollection-8 --prop CellMenu=Acme.App.CardMenu_ST --apply
twaco mashup on Acme.App.Orders_MU --event ui:ptcscollection-8.CellMenu:Edit --invoke data:Acme.App.Orders.Manager.Edit --apply
```

## Format state values

Copy a repository StateDefinition into a widget's STATEFORMATTING property or an existing grid
column. This writes Composer's inline snapshot, including its styles and catch-all state.

```sh
twaco mashup state-format set Acme.App.Overview_MU ptcskpidial-1 --state Acme.App.Level_ST --property TargetFormat --apply
twaco mashup state-format set Acme.App.Orders_MU ptcsgrid-1 --state Acme.App.Status_ST --column status --icon-only --apply
```

The judged field defaults to the column field or the KPI dial's `Value`; other widgets require
`--field`. Known service-result DataShapes are checked for missing fields and numeric types.
`--icon-only` hides the grid column's text. Commands plan unless `--apply` is given; an identical
snapshot writes nothing. `mashup validate` reports unknown definitions as errors and changed
snapshots as advisories. Refresh a snapshot by running `state-format set` again.

## Add data sources

```sh
twaco mashup source add Acme.App.Orders_MU Acme.App.Orders.Manager GetOrders --on-load --apply
twaco mashup param add Acme.App.Orders_MU Manager --type THINGNAME --default Acme.App.Orders.Manager --apply
twaco mashup source add Acme.App.Orders_MU Acme.App.Orders_TS GetOrders --entity-from mashup:Manager --apply
twaco mashup source list Acme.App.Orders_MU
```

A mashup calls a service through a data source. A Thing's call runs on that Thing; so does a
ThingTemplate's own or inherited service that twaco can resolve. A ThingShape's call, and a
ThingTemplate's with `--dynamic`, is dynamic: it runs on the Thing that a binding to
`data:<Entity>[EntityName]` names, usually a `THINGNAME` mashup parameter such as `Manager`.
`--entity-from` writes that binding in the same edit; twaco never creates the parameter for you.
Later, `mashup bind --from <address> --to data:<Entity>[EntityName]` binds or rebinds it from a
`THINGNAME` or `STRING` parameter, widget property or result field. A dynamic call with no entity
cannot run: `mashup on` refuses it as a handler and `mashup bind` warns. `mashup bind` still
creates a missing Thing call by itself; template and shape calls need `source add` first.

`--as <new>` names a second call of the same service. `--every <seconds>` polls the call;
`--cache` writes ThingWorx's call caching, keyed on declared service parameters
(`--cache-key`). `--on-load` also creates the call's `mashup:Loaded` event in the same edit.
`mashup source list` shows each call and what sets its entity (`fixed` for a
static one, `UNBOUND` when nothing does); `mashup source remove <mashup> <address> --cascade`
also removes the bindings and events proven to name the call, and the entity binding with the
section's last call.

`mashup source retarget <mashup> --from <Entity> --to <Entity>` changes every matching source
section in one edit, rewrites its data bindings and events, and preserves dynamic `EntityName`
bindings. It refuses a target that lacks a called service, a used parameter of the same base type,
or a consumed result field (numeric result types are interchangeable). When a retarget leaves a
number or date chart axis on a STRING field, the plan gives the `mashup set` command that changes
it to a label axis.

## Bind data

```sh
twaco mashup bind Acme.App.Orders_MU --from data:Acme.App.Orders.Manager.GetOrders --to ui:ptcsgrid-3.Data --apply
twaco mashup bind Acme.App.Orders_MU --from ui:ptcstextfield-4.Text --to data:Acme.App.Orders.Manager.SaveOrder.note --apply
twaco mashup bind Acme.App.Orders_MU --from mashup:OrderId --to data:Acme.App.Orders.Manager.SaveOrder.id --apply
```

`mashup bind` adds one binding until `--apply`. Addresses are the ones `mashup describe` shows:
`ui:<widget-id>.<Property>`, `mashup:<Parameter>`, and `data:<Entity>.<Service>` for a result or
`data:<Entity>.<Service>.<field-or-parameter>`. A mashup call with its own name is
`data:<Entity>.<Service>[as <alias>]`, and a selected row field is
`data:<Entity>.<Service>[SelectedRows].<field>` (`[as <alias>][SelectedRows]` for both). Reading
selected rows, from a service or from a grid, turns single row selection on in a grid that shows
them and could not select (Composer drops a grid with none), and says so. When the
mashup calls a service more than once, the address must name the call with `[as <alias>]`; an
alias another service's call already has is refused. Widgets are named by id, display name or a
type word only one widget matches, never by a loose catalogue search. The command checks property
direction and base types before it writes, and warns when the target already has another source. A missing call for a Thing is added to a `Things_<Entity>` data source;
templates and shapes need the runtime entity binding Composer creates, so twaco asks you to add
that call there once. The entity and managed content sidecar change in one transaction.

A `SelectedRows` field bound to a text field or another non-grid widget stays empty until a row
is selected, even when the service returns just one record. twaco warns and names the replacement
address. For a record form fed by a one-row service such as `GetRecord(id)`, bind fields from
`data:<Entity>.<Service>.<field>` (for example, `data:Acme.Records.GetRecord.title`): this reads
the first row of the result through ThingWorx All Data. `[SelectedRows]` is for rows a user
selects in a grid.

## Wire events

Page specs express a refresh chain as `{on: save.done, invoke: rows}` and a failure notification
as `{on: save.error, show: failed}`. Here `save` and `rows` are data declarations and `failed`
is `status_message: {id: failed, message: Save failed, message_type: error}`. Message text accepts
`{bind: ...}`; its type is `info`, `warning` or `error`. Commands use `mashup add statusmessage`
with `--prop Message=... --prop MessageType=error`, then `mashup on` to its `ShowMessage` service.
The `.done` and `.error` aliases work on command data addresses too.

For several calls writing to one widget, use `page.bindings: [{from: start.result,
to: output.LabelText}, {from: stop.result, to: output.LabelText}]`, or one `mashup bind` command
per pair. Derived specs retain every source and Data-to-Data event.

Use `rich_text: {id: header, content: '<h2>Acme</h2>', read_only: true, show_toolbar: false,
font_size: 18, size: {fixed: 56}}` for a native rich text editor or header. Content is bindable;
font size accepts a catalogue size as a number or `Npx`. `size: fill` grows its placement;
the default native height is 280px. Command parity is `mashup add ptcsrte --prop Data=...
--prop ReadOnly=true --prop HideToolbar=true --prop DefaultFontSize=18 --prop Height=56`.
See [Page specs](PAGE_SPECS.md) for the complete data, event and element mappings.

```sh
twaco mashup on Acme.App.Orders_MU --event ui:ptcsbutton-6.Clicked --invoke data:Acme.App.Orders.Manager.SaveOrder --apply
twaco mashup on Acme.App.Orders_MU --event mashup:Loaded --invoke data:Acme.App.Orders.Manager.GetOrders --apply
twaco mashup on Acme.App.Orders_MU --event data:Acme.App.Orders.Manager.SaveOrder.ServiceInvokeCompleted --invoke data:Acme.App.Orders.Manager.GetOrders --apply
```

`mashup on` makes one event run a service, until `--apply` only a plan. A widget address may drop its `ui:` prefix (`ptcsbutton-6.Clicked`) when exactly one widget has that id or display name; the same holds for `mashup bind` and the recipes' addresses. The event is a widget's
(`ui:<widget>.<Event>`, one its catalogue contract lists, such as a button's `Clicked`), the
page's `mashup:Loaded`, or a call's `ServiceInvokeCompleted`, `Data_Error`, `AllDataChanged` or
`SelectedRowsChanged` for a call the mashup already has. It runs a data service, added as a call
when a Thing's service is not called yet, or a widget's own service such as a grid's `Reset`.
Widgets whose contract the catalogue does not know are refused. `mashup describe` lists the
result as `trigger -> handler`.

Use `data:<Entity>.<Service>[as <alias>].Data_Error` to react to a service failure. The inspected
10.2 Runtime emits `Data_Error` and registers it through the normal Data event path, although
Composer's service event list omits it. `ServiceInvokeFailed` and `ServiceInvokeError` are not
the emitted names. `ServiceInvokeCompleted` fires on success; `AllDataChanged` also fires after
a failure clears the result, so use completion when chaining a save to a close or reload.
twaco derives this event support from local platform source and isolated runtime callbacks.
No live server test confirms it. Composer's binding validator can remove this unlisted event on a
service returning NOTHING when you save the mashup. Review the exported wiring after Composer
edits. Recheck it when you upgrade ThingWorx.

## Remove wiring and widgets

```sh
twaco mashup unbind Acme.App.Orders_MU --from ui:ptcstextfield-4.Text --to data:Acme.App.Orders.Manager.SaveOrder.note --apply
twaco mashup off Acme.App.Orders_MU --event ui:ptcsbutton-6.Clicked --invoke data:Acme.App.Orders.Manager.SaveOrder --apply
twaco mashup remove Acme.App.Orders_MU ptcsbutton-6 --cascade --apply
```

`mashup unbind` and `mashup off` remove exactly the one binding or event handler the two
addresses select. `mashup validate` reports a binding whose widget was removed in Composer as
`unknown-widget` and prints the `unbind` command for it; unbind matches the widget id the binding
names even though the widget is gone, and still refuses an id no binding names. `mashup remove` removes a widget and its descendants. It normally refuses if
bindings, events, data-call configuration, or extension JSON names that subtree. `--cascade`
removes only the proven bindings and events; it still refuses unknown references and reports data
calls made orphaned for you to review rather than deleting a call it cannot prove is unused. All
three commands plan until `--apply` and change the entity and managed `content.json` together.

## Handle events from a contained mashup

```sh
twaco mashup event add Acme.App.OrderCard_MU saved --when ui:ptcsbutton-6.Clicked --apply
twaco mashup on Acme.App.Orders_MU --event ui:mashupcontainer-7.saved --invoke data:Acme.App.Orders.Manager.GetOrders --apply
```

ThingWorx gives a contained mashup no events of its own, so real mashups signal with a value:
`mashup event add` adds a NUMBER parameter (BOTH, refreshed in every parent's copy) that an
expression sets to the time whenever `--when` fires. A parent reacts with `mashup on --event
ui:<container>.<name>`, which feeds the container's parameter into an events router (reused by a
second handler) whose `Changed` runs the handler. Any BOTH or OUT parameter of the mashup can be
reacted to the same way; an IN parameter cannot.

## Add function widgets

```sh
twaco mashup add Acme.App.Orders_MU expression --input note:STRING --input minimum:NUMBER=1 --prop "Expression=Output = note === '';" --prop OutputBaseType=BOOLEAN --apply
twaco mashup bind Acme.App.Orders_MU --from ui:ptcstextfield-3.Text --to ui:expression2-7.note --apply
twaco mashup bind Acme.App.Orders_MU --from ui:expression2-7.Output --to ui:ptcsbutton-6.Disabled --apply
twaco mashup on Acme.App.Orders_MU --event ui:ptcstextfield-3.Changed --invoke ui:expression2-7.Evaluate --apply
```

Expressions, validators, events routers, navigation functions, status messages and auto-refresh
draw nothing: `mashup add` puts them beside the layout, under the mashup itself, and refuses a place
in it. An expression's or validator's inputs are declared with `--input name:TYPE` and become its
bindable targets. `--input name:TYPE=default` writes a typed default; BOOLEAN, NUMBER, INTEGER,
LONG and JSON defaults use their matching JSON values, while STRING stays text. An expression's
`Output` has the base type its `OutputBaseType` says. An events
router's inputs are `Input1` to `Input<NumberOfInputs>`, of its `DataType`. A navigation function's
bindable properties include the parameters of the mashup it opens. The legacy `expression` and
`validator` stay readable in existing mashups; adding either adds `expression2` or `validator2`.

## Validate a mashup

```sh
twaco mashup validate Acme.App.Orders_MU
twaco mashup validate --all --json
```

`mashup validate` reads the repository and reports what ThingWorx would load but not honour, or
what the next edit would trip over: content that is not a mashup twaco can edit, a container holding
both containers and widgets, bindings and events naming a widget, data source or call the mashup no
longer has (Composer leaves these behind when a call is removed), a binding against a catalogue
widget's contract (the wrong direction, a property it lacks, such as a misspelt expression input),
an event or service a widget lacks, a binding with several property maps, the bound service's
declared fields, and the contained-mashup drift `twaco check` also reports. It reports an advisory,
not an error, when a number or date chart axis is configured on a STRING field: the chart renders
only values that read as numbers or dates, so set the axis to `label` when that is not the data
contract. An obsolete collection cell-parameter map is also advisory, because Runtime ignores it.
What it cannot judge, extension and legacy widgets, properties and events a widget makes per
configured action, it leaves alone. It exits 1 only when it finds an error; advisory-only output
exits 0.

## Find widgets

```sh
twaco widgets --search chart
twaco widgets grid
```

`widgets` reads the embedded ThingWorx 10.2 catalogue, so it needs neither a solution nor a
server. Search by type, Composer label or alias; name one widget to see the properties that can
bind, their base types and directions, and its events and services. `--json` gives the same data
to automation. A container with no binding contract is marked so it can be placed without being
mistaken for a bindable widget.

A word for a widget Composer has but the catalogue lacks (`gauge`, `webframe`) finds nothing, and
says so with the closest native widget: the KPI dial `ptcskpidial` for a gauge, a Link or a popup
for a Web Frame. `mashup add` names it in its refusal too.

## Read a mashup's wiring

```sh
twaco mashup describe Acme.App.Orders_MU
twaco mashup describe Acme.App.Orders_MU --json
```

`mashup describe` answers "which services drive this page, and is anything left unset" without the
mashup's XML: the widget tree with each container's direction, the mashup's parameters, every
service it calls with what sets each declared parameter (a binding's source, `static`, or
`unbound`, which falls back to the service's default) and what runs it, then every binding and
event. It reads the sidecar `content.json` when there is one. Addresses are written as
`ui:<widget>.<Property>`, `data:<Entity>.<Service>[.<Parameter>]` and `mashup:<Parameter>`; a call
the mashup names differently from its service is `data:<Entity>.<Service>[as <name>]`, a source of
selected rows `data:<Entity>.<Service>[SelectedRows].<field>`, and the entity a shape's data source
runs on `data:<Entity>[EntityName]`. A property map after a binding's first is listed as ignored,
since the runtime applies only the first.

## Find out why a widget is laid out as it is

```sh
twaco mashup why Acme.App.Orders_MU toolbar
twaco mashup why Acme.App.Orders_MU container-10 --json
```

`mashup why` prints what the layout rules decide for one widget (named by id, display name or a
unique type): size, gutter, align, justify, surface, whether a row of cards is equal, and the
properties a rule sets. Each decision shows its value, the rule that made it (`size.toolbar-50`),
whether it came from the rule table or from a setting someone made by hand (which always wins),
what the mashup holds now and whether that agrees, and the `twaco mashup set` command that
overrides it. A container twaco did not record how it made (no template slot) is explained as
`inferred`: the rules' answer now, not provenance. A widget that decides nothing shows the container
it sits in. The same rules drive `mashup add`, the recipes and `mashup validate`, which reports a
template slot whose fixed size, or a row of cards that, contradicts its rule as an advisory
(`layout-slot-size`, `layout-siblings`), never an error. MCP: `mashup_why`.

## Compare mashups

```sh
twaco mashup diff Acme.App.Orders_MU Acme.App.OrdersNext_MU --tier layout
```

`mashup diff` compares repository mashups without treating Composer's allocated widget and UUID
identifiers as a change. Widgets pair by aligning sibling types and looking through one added or
removed wrapper level when its children fit better. The wrapper is one layout difference, with
the widgets and wiring below it still paired. Sibling order counts; bindings and events pair by
both endpoints after widget IDs are paired, while calls and parameters compare without order.
A missing binding or event is one executable difference naming its widgets and services.
What Composer saves but nothing shows is not a difference: editor state (`_baseVersion`,
`isLocked`, `DisplayName`, `iconClass`, `LastContainer`), a property only one side writes at its
empty or default value, numbered chart settings past the chart's series, axis or reference-line
count, caching switched off, and the styles of widgets that no longer exist. It reports
executable wiring, layout and visual differences separately;
`--tier executable`, `layout`, `visual` or `all` selects what controls its exit status. `--json`
returns the same deterministic report as MCP `mashup_diff`.
