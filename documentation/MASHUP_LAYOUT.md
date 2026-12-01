# Mashup layout

For a developer who adds widgets with `mashup add` and wants to know why rows and columns get the sizes they get. Read this page to predict where twaco puts a widget, why a row keeps a minimum height and why the page scrolls instead of each row.

On this page:

- [Place a widget](#place-a-widget)
- [Add a footer row and a compact date](#add-a-footer-row-and-a-compact-date)
- [Add widgets in order](#add-widgets-in-order)
- [Share a row between panels](#share-a-row-between-panels)
- [Build a two-column form](#build-a-two-column-form)
- [Build a card of label/value rows](#build-a-card-of-labelvalue-rows)
- [Why rows keep a floor and the page scrolls](#why-rows-keep-a-floor-and-the-page-scrolls)
- [Layout rules: v1 and legacy](#layout-rules-v1-and-legacy)
- [Build a layout by hand](#build-a-layout-by-hand)
- [Cap the width of a fixed-size control](#cap-the-width-of-a-fixed-size-control)

WARNING: Every `mashup add` plans by default and writes only with `--apply`.

## Place a widget

For a tab container, the catalogue's property names and style value are:

```sh
twaco mashup add Acme.App.Orders_MU ptcstabset --in center \
  --prop NumberOfTabs=3 --prop Tab1Name=Overview --prop Tab2Name=Details \
  --prop Tab3Name=History --prop TabStyle=contained-tabs --apply
```

To place controls into an existing row, use `--in <row>` for the first, then chain
`--right-of <new id>` using each returned widget id. For example, add a button with
`--in <row>` and place the next button with `--right-of <id returned by that add>`.


```sh
twaco mashup add Acme.App.Orders_MU grid --apply
twaco mashup add Acme.App.Orders_MU grid --right-of ptcschartbar-3 --apply
twaco mashup add Acme.App.Orders_MU button --below ptcsgrid-7 --label Save --apply
```

`mashup add` plans a catalogue widget insertion until `--apply`. Without a placement it adds to
`center`; `--in` names a responsive container, and the four beside flags name the widget to place
next to. A matching row or column accepts the sibling directly. When its direction differs, twaco
makes a row or column and gives both widgets their own containers; it also wraps existing leaf
siblings where that is needed to preserve responsive layout. Control rows are fixed to their measured
content height; side-by-side controls are placed directly in one row, from the left, as the design
kits do. One data widget that can fill (such as a grid, chart or collection) fills the remaining row
and column space; its fixed Width and Height are removed. A column with no such widget lets its last
control row grow: Runtime centres every container's box, so a column of only fixed rows would
spread them out. `--below` (or `--above`) a control in its own row adds a row to the enclosing
column. A later `mashup set` or `mashup remove` only grows a fixed row that no longer fits its
content; it never reshapes a layout made in Composer. `mashup add <mashup> container` makes a
panel (a card): a column named `panel-N` whose content stacks, two widgets placed side by side in it
share one row, and the row holding a panel of fixed rows is sized to fit it. `--label` selects the first available LabelText, Label, Text or Title
property; `--prop Name=value` changes a catalogue property with its expected type. Structured
properties take JSON, including a grid's column format:

## Add a footer row and a compact date

`mashup add <mashup> button --in <column> --bottom` puts a widget in a footer row at the foot of a
column, as the kits place a filter panel's Apply; `--right-of` that button adds Clear beside it. The
footer stays the column's last row, so widgets added later go above it. In a column of controls it is
the row that grows, its controls at its bottom; beside a grid or a chart it is fixed to its controls.
A compact date, as the kits show in a two-field range, is `--prop FormatToken=DD-MM-YY` on the
date picker; the default format is Composer's.

## Add widgets in order

Every add beside an anchor lands immediately next to it, so five `--right-of A` adds come out
reversed. To add a series in order, chain from the widget just added: the add prints
`next: --right-of <id> keeps order` (in `notes` with `--json`, and in MCP), and `--end` appends
at the far end of the row instead.

## Share a row between panels

Generated panels placed `--right-of` each other share the row's width equally, unless a panel
has an explicit width. A filling chart, grid, tree, collection or contained mashup inside a panel
keeps its enclosing generated rows growing, even when added after the split row was created.
Rows of controls and cards use their content height beside a filling row; the filling row takes
the remaining height and keeps its measured floor. On a short page the enclosing page scrolls,
rather than shrinking every generated row into a separate scroller. Explicit container geometry
set with `mashup set` is retained. Removing a stacked panel unwraps a generated column left with
one generated child, provided the wrapper has no authored properties, styling or references.

## Build a two-column form

For a two-column form, use `--right-of` for the second field, then
`--below <widget> --in-column` to stack within either field's column. Repeat it beneath each
new field to keep that column flat. Without `--in-column`, `--below` places the new row beneath
the whole generated control row. Targeting a panel directly inside a generated split row also
places the new row beneath that whole row; the plan says `below row <id>`. The explicit option uses
the same natural row heights and short-page scrolling rules as other placements. A textarea in
a stack of controls keeps its floor (normally 100px), taking no spare page height; the form's
enclosing rows keep that compact height too, so a following Save button sits beneath the fields.
For example, starting with a blank mashup (the comments name the ids returned by each add):

```sh
twaco mashup new Acme.Form_MU --apply
twaco mashup add Acme.Form_MU label --label Form --apply                          # ptcslabel-3
twaco mashup add Acme.Form_MU textfield --below ptcslabel-3 --label "Field 01" --apply # ptcstextfield-4
twaco mashup add Acme.Form_MU textfield --right-of ptcstextfield-4 --label "Field 02" --apply # ptcstextfield-7
twaco mashup add Acme.Form_MU textarea --below ptcstextfield-4 --in-column --label Description --apply # ptcstextarea-8
twaco mashup add Acme.Form_MU datepicker --below ptcstextfield-7 --in-column --label Date --apply # ptcsdatepicker-13
twaco mashup add Acme.Form_MU datepicker --below ptcsdatepicker-13 --in-column --label Date --apply # ptcsdatepicker-16
twaco mashup add Acme.Form_MU checkbox --below ptcsdatepicker-16 --in-column --label Checkbox --apply
```

The left column contains Field 01 and Description; the right contains Field 02, Date, Date and
Checkbox. Use the ids your command returns in an existing mashup. MCP `mashup_add` takes
`below: "<widget>"` with `in_column: true`; `in_column` requires `below`.

## Build a card of label/value rows

A card of label/value rows, as the design kits draw one ("● Objective ........ 12"), takes three
more steps. `--right-of <widget> --end` puts a widget at the far end of the anchor's row: the row
splits into a start group (what was there) and an end group (the new widget), spread apart and
centred. A split text row in a card keeps a 25px minimum and can grow for larger text or margins;
with 19px body text and a separator, its pitch is 26px. The extra space belongs to the row,
not the labels' margins. In a column that also holds a grid or a chart, such a row
(a toolbar with View Details at the start and Form at the end) is fixed to its controls' height
instead, so the grid takes the spare height, as the kits' toolbars do. `mashup add <mashup> separator --below <widget>` adds
the kits' 1px rule (`#C2C7CE`) between rows. The row holding such cards becomes a `range` row whose
minimum is the cards' measured height (a `label` row is 19px on 10.2, a `sub-header` 27px, a
`header` 33px, before margins). Generated title rows use the same natural label height plus
its top and bottom margins: a default label with 5px margins takes 29px, a sub-header 37px,
a header 43px. Inline label font size and line height count too. The cards' own vertical margins,
padding and borders also count in the enclosing row's minimum, so their inner rows fit without squeezing.
Explicit widget and row sizes are preserved. `--prop` values count in that measure, so set a
dot's size and margins there:

```sh
twaco mashup add Acme.App.Kpi_MU shape --below ptcslabel-4 --prop Width=12 --prop Height=12 --prop "Margin=0 5" --apply
twaco mashup add Acme.App.Kpi_MU label --right-of shape-5 --label Objective --prop "Margin=0 5" --apply
twaco mashup add Acme.App.Kpi_MU label --right-of ptcslabel-6 --end --label 12 --prop "Margin=0 18 0 5" --apply
twaco mashup add Acme.App.Kpi_MU separator --below shape-5 --apply
```

## Why rows keep a floor and the page scrolls

Pages that twaco lays out keep working on short screens (a laptop at 1440x717, or a page shown in a
master). Runtime lets every row of a responsive container shrink to nothing and gives each one a
scrollbar of its own, so a squeezed page would grow a scrollbar in every row. The rows a placement
makes never shrink below their content (`flex-shrink` 0); instead the page, the outermost
container, scrolls once. A row holding a widget that fills (a chart, a grid, a contained mashup)
takes the spare height and keeps a floor: a `range` row whose minimum is Composer's drop height
for that widget, at most 300px (a chart with its legend draws cleanly at that size). A widget
whose catalogue has no height, such as a textarea, keeps a modest 100px floor. In a column with
at least two control rows or widgets, all known controls (labels, fields, buttons and textareas),
a textarea and its generated wrappers keep their floors with `flex-grow` 0. A compact generated
column also stops at its measured content height, keeping fields together at the top even beside
a taller column. Side-by-side fields on a blank page keep a vertical page wrapper, and default
`--below <textarea>` places Save below the whole split form; use `--in-column` to keep a new
control inside the textarea's column. The last ordinary
control row can absorb spare height with its controls at the top. Generated rows mixing labelled
inputs with controls align their boxes at the bottom (`align-items=flex-end`). Their direct
widgets get `Margin=0` when the margin is still the catalogue default; custom margins are
preserved. Use the container gap for spacing. A label-less action placed beside a textarea
(or its column) gets its own bottom-aligned column; the shared row uses `align-items=stretch`
so both columns have the same height. Label edits and
removals recompute this alignment. `mashup validate` warns about mixed rows using top alignment,
including authored rows. An explicit `--bottom` footer
keeps its buttons at the bottom. A lone textarea still fills its panel. Charts, grids, other data
fillers and unknown widgets keep the filling rules, even beside a title or buttons. Wrapping a filler
with `--below` or `--right-of` gives the new inner containers their floors too; a nested column
keeps the sum and a nested row the tallest child's height. A horizontal divider is a 1px rule
plus its margins, not a filler. A contained mashup's floor is measured from the child's own rows
instead. Beside such a row, the rows a placement makes take no spare height (`flex-grow` 0), so a row of cards keeps its natural height
and the chart or grid gets the rest. A chart is laid out by its row, so it draws to whatever its
row gets. Rows that were already there, fixed rows, template slots and a `flex-grow` or
`flex-shrink` you set yourself are left alone; to give more spare height to one of two growing
rows, set its `flex-grow` to 2 or 3.

## Layout rules: v1 and legacy

Two rule sets decide the sizing.

- New mashups use v1 by default. v1 propagates content height to the page and disables inner container scrolling, so tall grids keep their pagination visible.
- Pass `--rules legacy` (MCP `rules: "legacy"`) to `mashup new` to opt out.
- A mashup keeps its stored `twacoPageRules` marker for add, set and recipe edits. An absent marker means legacy.
- Copying with `--from` preserves the source rule set. Gadgets and masters keep their existing layout behavior.

See [Mashup recipes](MASHUP_RECIPES.md#layout-rules-of-the-mashup) for the effect on panels, filter panels and charts.

## Build a layout by hand

Three rules apply when you build a layout by hand. A container from `mashup add <mashup>
flexcontainer` grows like any responsive container (`flex-grow` 1), so a row of buttons beside a
grid takes an equal share of the height; give it `--prop flex-grow=0` to keep its controls' height.
A column whose children all have a fixed height spreads them out, because Runtime gives each a
share of the spare height rather than honouring `justify-content`; add a growing child below them
(or set the column's own height) to keep them together at the top. And `--right-of <widget>` or
`--left-of <widget>` on a lone widget turns its column container into a row, as the summary's
`flipped` says, so later `--in <that container>` adds land in that row too; place the next widget
`--below` the row, or give `--in` a container that is still a column. A template slot keeps the
size the template gives it: `list-page`'s toolbar is a fixed 50px row (`flex-size` `fixed`, equal
`flex-min-height` and `flex-max-height`), which clips a two-line description. Make it taller with
`mashup set <mashup> <toolbar container> --prop flex-min-height=72px --prop flex-max-height=72px`.

## Cap the width of a fixed-size control

When adding a fixed-size control, twaco caps its `Width` at the available pixel width of a fixed
or range-limited container, including through generated wrappers. Container padding, borders,
intermediate margins and the control's horizontal margins reduce that width. Smaller widths
stay as requested; `--prop Width=...` and `--prop Margin=...` are checked together before the
add is written. Percentage bounds and containers without an upper width bound need a Runtime
viewport to measure, so twaco does not guess their width.
