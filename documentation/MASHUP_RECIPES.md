# Mashup recipes

For a developer who builds a mashup with twaco. A recipe writes in one edit the wiring and layout that real mashups repeat. Use it to add a status card, a search toolbar, a chart, a grid, a confirmation or a popup without writing each widget, binding and event by hand.

On this page:

- [How recipes work](#how-recipes-work)
- [Recipe table](#recipe-table)
- [MCP argument names](#mcp-argument-names)
- [Recipe sections](#recipe-sections), one section for each recipe in table order

## How recipes work

WARNING: Every recipe plans by default. No file changes until you add `--apply`. MCP `mashup_recipe` sets `dry_run` to true by default; send `dry_run: false` to apply.

Use these options on every recipe:

- `--apply` writes the change.
- `--json` prints structured output.
- `--detail` lists the properties before and after (panel).

The command shape is `twaco mashup recipe <recipe> <mashup> [<widget>] [<button>] [recipe flags]`.

### Layout rules of the mashup

Ordinary new mashups use the v1 page-spec layout rules by default:
`twaco mashup new Acme.Dashboard_MU --template dashboard --apply`
(or `--template blank`).

- v1 propagates content height to the page and disables inner container scrolling. Tall grids keep their pagination visible.
- Filter-panel fields start at the top. Apply and Reset sit in `filter-footer` below the growing fields area.
- Panel recipes in v1 use automatic height and cannot shrink below their contents.
- Pass `--rules legacy` (MCP `rules: "legacy"`) to opt out at creation.
- Existing mashups keep their stored `twacoPageRules` for add, set and recipe edits. An absent marker means legacy.
- Copying with `--from` preserves the source rule set.
- Gadgets and masters keep their existing layout behavior.

See [MASHUP_LAYOUT.md](MASHUP_LAYOUT.md) for the sizing rules.

### Notes that every recipe can print

- A recipe warns when a call it binds has no event that runs it, including after a retry. The note prints `twaco mashup on <mashup> --event mashup:Loaded --invoke data:<Entity>.<Service> --apply`. A button or another event that already invokes the call suppresses this warning.
- Plans, applies, JSON and MCP notes suggest these items. Review the suggested StateDefinition or master before you apply it.
  - Status, state and severity column icon formatting.
  - Explicit date formatting.
  - `--menu` for cards without a menu.
  - Attaching a new page when the solution contains a master.

### Other pages that use recipes

- The page-spec `side_panel`, `list`, `collection` and `empty` elements run the side-panel, picker and empty-state recipes and `mashup collection add`.
- The page-spec `card_grid`, `card` with `align`, `text_field` `variant`, `heading`, `block` and `style` elements use the same code as the card-grid, section and input-variant recipes.
- The same properties and styles implement page-spec trend-tile sparklines.

See [PAGE_SPECS.md](PAGE_SPECS.md#element-reference).

## Recipe table

| Recipe | What it builds | Command shape |
|---|---|---|
| [panel](#panel) | Grey or white-card column with managed CSS | `panel <container> [--compact 768\|960] [--fit fill\|content] [--style grey\|card]` |
| [card](#card) | One small status card in an empty column | `card <container> --title <caption> [--say <value>] [--status <text>] [--kind info\|ok\|warning\|error]` |
| [slider-action](#slider-action) | Button centre aligned to a slider track | `slider-action <slider> <button>` |
| [toolbar](#toolbar) | Search row with optional buttons, or a grey band | `toolbar <container> --then <call> --search-param <param> [--hint] [--width] [--run-on] [--button Label=handler]...` or `toolbar <container> --band` |
| [label-pairs](#label-pairs) | Caption/value labels from a call's DataShape | `label-pairs <container> --data <call> [--field name[:Caption]]... [--title] [--columns n] [--replace] [--row first\|selected] [--layout inline\|stacked] [--status <field> --status-state <name>]` |
| [collapsible](#collapsible) | Container that collapses and expands | `collapsible <container> [--toggle <button> \| --add-toggle --in <container>] [--tab inside\|outside\|none] [--start collapsed]` |
| [enable-when](#enable-when-and-show-when) | Expression into `Disabled` (negated) | `enable-when <widget> --if <condition> [--input name=<address>]...` |
| [show-when](#enable-when-and-show-when) | Expression into `Visible` | `show-when <widget> --if <condition> [--input name=<address>]...` |
| [text](#text) | STRING expression into a label's text | `text <label> --expr <expression> [--input name=<address>]...` |
| [message](#message) | Status messages on success and failure of a call | `message --after <call> [--say <text> \| --from <address>] [--kind info\|warning\|error] [--on-failure <text>]` |
| [confirm](#confirm) | Confirmation the click opens | `confirm <button> --then <handler> [--title] [--say] [--action-label] [--cancel-label]` |
| [popup](#popup) | Navigation function that opens a mashup | `popup <widget>\|--on <event> --mashup <name> [--window] [--size WxH] [--title] [--pass name=<address>]... [--reload <handler>]` |
| [close-after](#close-after) | Popup closes itself after a call succeeds | `close-after --after <call>` |
| [auto-refresh](#auto-refresh) | Call runs again at an interval | `auto-refresh --then <call> (--every <seconds> \| --interval <address>)` |
| [validate](#validate) | Validator that runs a handler or shows a message | `validate <widget>\|--on <event> --if <condition> [--input name=<address>]... --then <handler> [--else-say <text>]` |
| [chart](#chart) | Chart bound to a service result | `chart <chart> --data <call> --x <field> [--value <field>] [--kind] [--title] [--x-title] [--y-title] [--stacked] [--series field:kind[:axis]]...` |
| [sparkline](#sparkline) | 40px line chart under existing content | `sparkline <container> --data <call> --x <field> --value <field>` |
| [columns](#columns) | Listed grid columns in order | `columns <grid> --column field[:Title[:width[:format]]]... [--date-format] [--data] [--status field=StateDefinition] [--editable-column]... [--column-editor field=editor]... [--preserve-whitespace field]... [--auto-select-first]` |
| [pagination](#pagination) | Centred local pager for a grid | `pagination <grid> --data <call>` |
| [picker](#picker) | Dropdown or list filled from a service result | `picker <dropdown\|list> --data <call> --x <field> [--value <field>] [--selected <address>] [--no-none-row] [--auto-select-first] [--multiple]` |
| [tracker](#tracker) | Interactive progress tracker | `tracker <widget\|new> --data <call> [--field-map Property=field]... [--initial-step n] [--step-size small\|medium\|large] [--host <widget>]` |
| [tree](#tree) | Tree selector bound to a service result | `tree <treeselector> --data <call> [--field-map Property=field]...` |
| [set-on-click](#set-on-click) | Expression bound into a mashup parameter on click | `set-on-click <button> --param <name> --expr <expression> [--input name=<address>]...` |
| [nested-menu](#nested-menu) | Nested navigation menu | `nested-menu <menubar> --menu <Root> [--no-auto-collapse] [--width <px>]` |
| [navigate-on-click](#navigate-on-click) | Navigation from a clicked row field | `navigate-on-click <collection\|grid> --field <field> [--window replace\|new\|popup\|modal-popup]` |
| [side-panel](#side-panel) | Grey left column with a title and a tab strip | `side-panel <empty column> --title <text> [--info <tip>] [--tab <name>]` |
| [empty-state](#empty-state) | Empty text of a collection, grid or list | `empty-state <collection\|grid\|list> --say <text> [--data <address>]` |
| [section](#section) | Framed card with a title row | `section <empty column> --title <text> [--align start\|center]` |
| [card-grid](#card-grid) | Gallery of equal cells | `card-grid <empty column> --per-row <n> --cells <n>` |
| [input-variant](#input-variant) | Native style parts on a text field | `input-variant <text field> --variant rounded\|focus-background\|focus-glow\|focus-underline` |
| [component](#component) | Component widget from a catalogue name | `component <mashup> <name> <container> --set id=<id> [--set prop=value]...` |

NOTE: The table lists the 31 names in the `RECIPES` list of the code. Run `twaco mashup recipe --help` to see the flags of your build.

## MCP argument names

The MCP tool `mashup_recipe` takes `recipe`, `mashup` and `widget`. Most arguments keep the CLI flag name with `-` written as `_`. These arguments differ.

| CLI flag | MCP argument |
|---|---|
| `--if` | `condition` |
| `--expr` | `expression` |
| `--mashup` (popup) | `target` |
| `--column` | `columns` |
| `--editable-column` | `editable_columns` |
| `--column-editor` | `column_editors` |
| `--preserve-whitespace` | `preserve_whitespace` |
| `--field-map` | `field_maps` |
| `--input` | `inputs` |
| `--button` (toolbar) | `buttons` (array of `Label=handler`) |
| `--field` (label-pairs) | `fields` (array); navigate-on-click keeps `field` |
| `--columns` (label-pairs) | `label_columns`; `columns` stays the grid-column array |
| `--in` (collapsible) | `in_container` |
| `--set` (component) | `settings`; the component recipe also uses `kind` and `widget` |
| `--per-row` | `per_row` |

## Recipe sections

### panel

Style an existing responsive column as a full-width grey (`#F7F7F7`) panel with 24/24/12 gutters. The panel grows by default.

Options:

- `--fit fill|content`: `fill` (default) grows to fill the available height. `--fit content` keeps the natural content height.
- `--style grey|card`: `grey` (default) keeps the existing defaults. `card` selects the white card (below).
- `--compact 768|960`: sets an inclusive viewport breakpoint for 12px gutters. Omitting it removes the owned media query. It does not stack children or inset absolutely positioned leaves.
- `--detail`: lists before and after properties, wrapper styles and the CSS block.

```sh
twaco mashup recipe panel Acme.Detail_MU details --compact 768 --detail
twaco mashup recipe panel Acme.Detail_MU details --compact 768 --apply
```

Behavior:

- Default descendant wrappers without a background inherit the panel colour. Explicit backgrounds (including white), descendant margins, borders and leaf styles survive. Contained mashups are boundaries.
- The grey preset keeps the kit's `#F7F7F7` background and `24 24 12` margins.
- For a details header above tabs, use `--fit content`. The panel uses `flex-grow: 0`, basis `auto`, and managed `height: auto` at both normal and compact widths. The choice appears in plan notes and JSON/MCP.
- The panel appends a `twaco-panel-<widget-id>` class token and owns one delimited CSS block in `custom.css`. Existing classes and other CSS survive.
- The class lands on the panel's bounding box. On 10.2 the box computes to `flex: 1 1 auto` with 24/24/12 margins, a width of its parent minus 48px and a height minus 36px. Without the class the margins make every row scroll by 36px.
- With `--compact 768` the gutters are 12px at 768px and below and 24px at 769px.
- The recipe refuses roots, static containers, non-column targets, named non-default styles, width constraints, malformed styles or markers, and bindings to overwritten properties.
- Plans list affected files, including changed CSS. Apply writes XML, content and CSS in one transaction. Repeated application is unchanged.
- Panel recipes preserve existing CRLF when they add or replace managed CSS. Only whole, trimmed marker lines delimit a managed block.

`--style card` uses the measured padded focus-card surface:

- Background `#ffffff` and a solid `1px #BEC6CA` border, radius `initial`.
- `12px` top and bottom padding, `24px` left and right padding.
- An 8px margin on every side (16px between cards, like the kit).
- The managed box is 16px narrower and shorter than its slot (the margins). It has border-box sizing, flex growth and min-height 0, so rows do not scroll.
- Default inner wrappers inherit the white background.
- The kit export also has two unpadded focus cards. This preset chooses the three padded focus-card variants.
- The reference trend cards share the surface but leave padding empty and use asymmetric sibling margins (`0 16 0 0` and `0 0 0 8`). The reusable preset does not apply those page-specific offsets.

MCP: `recipe: "panel"`, `widget`, optional `compact`, `fit`, `style: "card"`.

### card

Turn an empty column into one small status card: a caption, a value and a coloured status chip in one bordered box. Cards added to one row share its width because they have equal flex.

- `--title` is required.
- `--say` and `--status` take text or a `data:` or `ui:` address that is bound to the label.
- `--kind info|ok|warning|error` (default `info`) sets the chip colour.

```sh
twaco mashup recipe card Acme.Line_MU flexcontainer-9 --title "01 / CUTTING" --say "162 U/H" --status RUNNING --kind ok --apply
```

### slider-action

Align a button to a horizontal slider track. Operands: `<slider> <button>`.

Requirements:

- The slider is a horizontal `ptcsslider` followed by a `ptcsbutton`.
- Both are flow-sized direct children of an existing responsive row.

The recipe writes:

- Row `align-items:flex-end`.
- Range sizing with no maximum height.
- Slider Margin `"0"`.
- Button Margin `"0 0 18 12"` when `DisplayMinMaxLabels` is true or absent, or `"0 0 0 12"` when false. The 18px bottom offset compensates for the min/max label row. The 12px offset gives the horizontal gap.

Behavior:

- On 10.2 the button centre matches the slider track centre with the default 34px button. A non-default button height still assumes 34px, as the plan states.
- Dimensions, slider options, labels, values, button type and wiring survive. No CSS is emitted.
- The recipe refuses vertical or filled controls, extra or reversed siblings, separate parents, non-row parents, malformed styles, stale sidecars, bound overwritten properties and unrelated flags.

```sh
twaco mashup recipe slider-action Acme.Controls_MU ptcsslider-8 ptcsbutton-9 --apply
```

MCP: `recipe: "slider-action"`, `widget` (the slider) and `button`.

### toolbar

The toolbar recipe has two forms.

#### Search toolbar

Fill an empty responsive flexcontainer with a fixed 48px row. The left group holds a search field. The right group holds optional buttons. The groups centre their children vertically; the right group uses `flex-end`. The row uses the same grey band as the band form.

The search field has a search icon, a clear button, the `Search...` hint, width 240 and margin `5 12 5 5`.

Prerequisite: add the data call to the mashup first. `--search-param` must name one of its STRING input parameters. Refusals list those parameters. The field's Text feeds that parameter.

Options:

- `--then` and `--search-param` are required.
- `--hint` (default `Search...`) and `--width` (default 240) override the field.
- `--run-on change|enter|both` defaults to `both`.
  - Changed runs the call on each keystroke, without debounce.
  - EnterKeyPressed runs the call on Enter.
  - Clearing with the clear button fires Changed once (checked on 10.2; Enter does not fire Changed again).
  - In `enter` mode, clearing does not run the call until Enter is pressed.
- Repeat `--button "Label=<handler>"` to add transparent buttons in order, with centred labels and zero margin as in the reference export. Handlers use the `mashup on` grammar. With no buttons, the right group stays empty. The export's extra controls are omitted.

Plans include the properties, bindings, events and keystroke and clear notes.

```sh
twaco mashup recipe toolbar Acme.App.Assets_MU toolbar --then data:Acme.App.Manager.SearchAssets --search-param query --button "Reload=mashup:Refresh" --apply
```

MCP: `recipe: "toolbar"`, `widget` (the container), `then`, `search_param`, optional `hint`, `width`, `run_on`, and `buttons` (an array of `Label=handler`).

#### Band form

Use `--band` to style an existing responsive row as the kit's date-picker band.

- The band is `#F7F7F7`, with no border or padding, and a fixed 48px height.
- The form keeps existing controls and does not need a search call.
- Add a date picker and buttons into the row with `mashup add --in`.
- `--end` also works inside rows that templates create, including their toolbar slots.

```sh
twaco mashup recipe toolbar Acme.App.History_MU <row> --band
```

MCP: `band: true`.

### label-pairs

Fill an empty responsive container with caption and value labels from the DataShape of an existing data call.

Default behavior:

- Use all fields in DataShape order.
- Split field names into captions.
- Give each pair its own column in a wrapping row, matching the measured detail-panel pattern.
- Inline captions and values use `LabelType=body`. Stacked captions use `label`.

Options:

- `--data` is required.
- Repeat `--field name[:Caption]` to pick, order and rename fields.
- `--columns n` (above zero) places pairs across n columns in order, then continues in the first column. There are never more columns than pairs.
- `--title` adds a heading above the wrapping row.
- `--replace <widget>` removes a widget inside or beside the destination, its descendants, and their bindings and event handlers, in the same edit.
- `--row first|selected` chooses the bound row (see below).
- `--layout inline|stacked` chooses the caption layout.
- `--status <field>` adds a circle per pair. `--status-state <name>` names the repository StateDefinition.

```sh
twaco mashup recipe label-pairs Acme.App.Asset_MU details --data data:Acme.App.Manager.GetAssets --field assetName:Name --field status:Status --title Details --columns 3 --replace ptcspropertydisplay-8 --apply
```

Destination rules:

- An unknown `--replace` reference refuses.
- A non-empty destination refuses unless it already matches the recipe or the replacement is its only child. There is no append mode.
- Repeating an identical recipe preserves bytes. A different recipe still needs an empty destination or `--replace`.
- Plans list added widgets with properties, bindings and removals. No files change without `--apply`.

Row choice:

- `--row first` binds scalar fields through All Data (`data:Acme.Records.GetRecord.title`).
- `--row selected` binds `[SelectedRows]` and follows selection.
- By default the recipe uses `selected` when a selecting grid, list, dropdown or collection receives this exact call's All Data. Otherwise it uses `first`. The plan names the choice and the reason.
- Service names and offline signatures do not establish cardinality. Named calls keep `[as alias]`.
- Empty results have no first row. Generated value labels start empty rather than displaying a placeholder.
- WARNING: A manually requested `[SelectedRows]` binding stays a warning when no selecting widget receives the same call's All Data. Bind the field from All Data to read the first row. Or bind the result to a grid, list, collection or dropdown and turn on that widget's AutoSelectFirstRow.
- Use `recipe columns <mashup> <grid> --column Name --auto-select-first` when the grid drives `label-pairs --row selected`. It sets `DefaultSelectedRows: "1"` and single-row selection. The picker flag of the same name keeps its native dropdown behavior.

Layout and status:

- `--layout inline` (default) puts captions left and values right, one line per pair, with a 1px divider between lines in each column (kit colour `#C2C7CE`).
- `--layout stacked` keeps captions above values.
- The kit export's inline margins are caption `0 5`, value `0 18 0 5` and circle `0 5`. Circles are 12 by 12 and rows have no fixed height.
- `--status field --status-state Acme.Status` binds the status field to the shape's `Data` and uses the repository StateDefinition's inline snapshot in `ShapeFormatter`. Example: `--status Severity --status-state Acme.Status_ST` keeps its offline StateDefinition mapping for status dots.
- Supply both options so the colour meaning is explicit. The kit's dots use static colours.
- Columns keep the same distribution in either layout.
- The wrapping row uses range sizing with no maximum height. On 10.2.1 the plan also names CSS height overrides (see `twaco guide quirks`).

MCP: `row`, `layout`, `status`, `status_state`, `fields` (array), `title`, `label_columns` and `replace`. `columns` stays the grid-column array.

### collapsible

Collapse a container that has a sibling in its parent. Keep the toggle outside the collapsing container so the toggle stays available to reopen it.

```sh
twaco mashup recipe collapsible Acme.App.Main_MM sidebar --add-toggle --in header --tab none --apply
twaco mashup recipe collapsible Acme.App.Main_MM sidebar --toggle ptcsbutton-19 --tab outside --start collapsed --apply
```

The recipe:

- Enables expand and collapse.
- Starts expanded unless you give `--start collapsed`.
- Wires `Clicked` to `ToggleExpandCollapse`.

Options:

- `--toggle <button>` uses an existing button.
- `--add-toggle --in <container>` adds an icon button and reuses it on an identical rerun.
- `--tab inside|outside` shows the native tab with chevrons (default `outside`). `--tab none` hides it.

The container services `Expand` and `Collapse` also work with `mashup on --invoke`. Plans are read-only until `--apply`.

MCP: `recipe: "collapsible"`, `widget` (the container), `toggle`, `add_toggle`, `in_container`, `tab`, `start`.

### enable-when and show-when

Write an expression of `--if`, fed by each `--input name=address`, into the widget's `Disabled` property (enable-when, negated) or `Visible` property (show-when). The expression runs on load and whenever an input changes.

```sh
twaco mashup recipe enable-when Acme.App.Edit_MU ptcsbutton-6 --if "note !== ''" --input note=ui:ptcstextfield-3.Text --apply
```

MCP: `condition` and `inputs`.

### text

Write a STRING expression (`--expr`) into a label's text. The expression reads its `--input name=address` values.

MCP: `expression` and `inputs`.

### message

Write status messages for a data call.

- A success message (`--say` text or bound `--from`; `--kind info|warning|error`) runs on the `--after` call's `ServiceInvokeCompleted`.
- `--on-failure <text>` adds a separate error status message on `Data_Error`. You can use a failure message alone.
- Give at least one of `--say`, `--from` or `--on-failure`.

```sh
twaco mashup recipe message Acme.App.EditOrder_MU --after data:Acme.App.Orders.Manager.SaveOrder --say "Saved" --on-failure "Save failed; try again" --apply
```

Repeating `message` with the same service call, message type and text (or `--from` binding) writes nothing. `--on-failure` independently reuses the matching `Data_Error` error message. See [Retries](#retries-that-write-nothing).

### confirm

Write a confirmation that the click opens. Its action runs `--then`.

- `--then` is required.
- `--title` and `--say` set the dialog text.
- `--action-label` and `--cancel-label` set the button text.

```sh
twaco mashup recipe confirm Acme.App.Orders_MU ptcsbutton-6 --then data:Acme.App.Orders.Manager.DeleteOrder --title "Delete order?" --action-label Delete --cancel-label Keep --apply
```

MCP: `action_label` and `cancel_label`.

### popup

Write a navigation function that opens `--mashup`.

- `--mashup` is required (MCP `target`).
- `--on <event>` replaces the widget operand.
- `--window modal-popup|popup|replace|new` (default `modal-popup`).
- `--size WxH` and `--title` set the window.
- Repeat `--pass name=address` to give values to its parameters.
- `--reload <handler>` runs when the popup closes.

```sh
twaco mashup recipe popup Acme.App.Orders_MU ptcsbutton-6 --mashup Acme.App.EditOrder_MU --pass orderId=data:Acme.App.Orders.Manager.GetOrders[SelectedRows].id --reload data:Acme.App.Orders.Manager.GetOrders --apply
```

### close-after

Close the mashup (when it is a popup) once the `--after` call succeeds. A failure leaves the form open.

```sh
twaco mashup recipe close-after Acme.App.EditOrder_MU --after data:Acme.App.Orders.Manager.SaveOrder --apply
```

### auto-refresh

Run `--then` every `--every` seconds, or at a bound `--interval` address.

### validate

Write a validator of `--if` that evaluates only when its event fires (`AutoEvaluate=false`). A true result runs `--then`. A false result shows `--else-say`.

```sh
twaco mashup recipe validate Acme.App.Edit_MU ptcsbutton-6 --if "note !== ''" --input note=ui:ptcstextfield-3.Text --then data:Acme.App.Orders.Manager.SaveOrder --else-say "A note is required" --apply
```

### chart

Bind `--data` into the chart and name its category field `--x`. For a pie chart, `--x` is the label field and `--value` is the value field. Every other numeric column of the result becomes a series.

Options:

- `--kind bar|column|linechart|areachart`: bar or column on a bar chart, linechart or areachart on a line chart.
- `--title`, `--x-title` and `--y-title` override the labels (MCP `title`, `x_title`, `y_title`). The combo Y title applies to all its Y axes. Pie charts have no axis labels.
- `--stacked` sets the bar widget's real `SeriesDisplay` property to `auto` (the kit's stacked bar), rather than `grouped`. The option refuses other chart types.
- `--series field:kind[:axis]` is repeatable and makes a combo chart.

The recipe clears catalogue chart names (`Label`) and axis placeholders, including combo `YAxis1Label` through `YAxis100Label`. Existing authored names survive.

Combo charts:

```sh
twaco mashup recipe chart Acme.App.Dash_MU chart --data data:Acme.Manager.GetRows --x Name --series Count:bar --series Total:line:secondary --apply
```

The recipe binds the call but does not run it. twaco prints `is bound but has no trigger; run twaco mashup on ...`. Run the printed `twaco mashup on` command to add the trigger.

- The series order sets the DataField and SeriesType slots.
- `secondary` uses the right Y axis with the field name as its label. An omitted axis means primary.
- Only bar and line, and primary and secondary, are accepted.
- Legend groups are disabled. The legend sits at the top and right under v1 rules (legacy keeps the bottom).
- Without `--series`, the automatic numeric-column selection applies.

### sparkline

Add a 40px line chart after the container's existing value content. It binds All Data directly, hides axes, rulers and legend, and clears the chart theme's height floor and padding.

```sh
twaco mashup recipe sparkline Acme.App.Dash_MU tile --data data:Acme.Manager.GetRows --x Name --value Count --apply
```

The recipe binds the call but does not run it. twaco prints `is bound but has no trigger; run twaco mashup on ...`. Run the printed `twaco mashup on` command to add the trigger.

### columns

Show only the listed `--column field[:Title[:width[:format]]]` fields, in order. Unlisted DataShape fields are excluded from the layout. The recipe uses `--data` or the grid's existing binding. Without a known DataShape, only the listed columns are written and unlisted fields stay visible.

```sh
twaco mashup recipe columns Acme.App.Orders_MU ptcsgrid-5 --data data:Acme.App.Orders.Manager.GetOrders --column id:Order:100 --column title:Title --column start:Started:180 --apply
```

Dates:

- DATETIME fields use the localized default date and time format. New DATETIME columns use `yyyy-MM-dd HH:mm:ss`, without milliseconds. Existing column formats are preserved.
- `--date-format dd-MM-yyyy` sets the format for listed DATETIME fields. A fourth column component takes precedence. The remainder may contain colons, for example `start:Started:180:yyyy-MM-dd HH:mm`.
- The pattern is stored as `ColumnFormat.FormatOptions.FormatString`. Verify 10.2 rendering at runtime.
- `--columns <n>` belongs to label-pairs. A non-number value on the columns recipe explains the repeatable `--column` flag.

Status and header:

- `--status Severity=Acme.Status_ST` copies the repository StateDefinition into the column formatter and keeps the kit's icon and text (`FormatString=full`). List the field with `--column`.
- Column recipes remove header dividers with the kit's `--ptcs-header-vert-divider-width: 0px`. Other widget styles survive.

Selection:

- `--auto-select-first` sets `DefaultSelectedRows: "1"` and single-row selection.

Editing:

- Repeat `--editable-column <field>` to make listed columns, and so the grid, editable.
- `--column-editor <field>=<editor>` chooses an editor allowed by the field's base type. STRING defaults to `textfield`. TEXT defaults to `textarea`. Dropdown editors need a source and are not supported by this recipe.
- Repeat `--preserve-whitespace <field>` to keep newlines and spaces when shown (`preserveWhiteSpaces: true`; false by default).
- Both options need a listed `--column` field. Neither makes the column editable.
- Editable columns need `textarea` to keep newlines while editing. Other editors produce a plan note. An editor on a noneditable column also produces a note.

For a TEXT `Notes` field:

```sh
twaco mashup recipe columns Acme.App.Orders_MU ptcsgrid-5 --data data:Acme.App.Orders.Manager.GetOrders --column Notes --editable-column Notes --column-editor Notes=textarea --preserve-whitespace Notes --apply
```

MCP: `columns`, `editable_columns`, `column_editors` (each `field=editor`), `preserve_whitespace` (field names).

### pagination

Add a centred pager, bind the result count, and slice the result into grid Data with expression widgets.

- The pager pages locally and defaults to 10 rows.
- It resets to page 1 when results or page size change.
- Repeating the recipe reuses the same pager.
- Verify client expression evaluation at runtime.

### picker

Fill a dropdown or list from `--data`. The picker shows `--x`, takes its value from `--value` and binds its selection from `--selected`.

- `--no-none-row` removes the "(None)" row.
- `--auto-select-first` selects the first row.
- `--multiple` makes a list select several rows. Its `SelectedItems` can feed another list.

### tracker

Add a progress tracker, either an existing widget or `new` in `center`, bound to `--data`.

The recipe writes:

- `IsInteractive=true`.
- `CurrentStepNumber=1`. Override with `--initial-step <n>`, including 0 for comparison.
- `MinStepSpacing=24`, which reduces the default 90px spacing.
- `StepSize=large`. `--step-size small|medium|large` defaults to `large`.
- Field maps inferred from the result DataShape.
- No stored `CurrentStepMashup`, because it is an output.

The catalogue has no initial-selection flag and no explicit fit option. Five large steps scroll horizontally at 617px with the default spacing. Verify the initial selection and the tighter layout at runtime. The widget handles empty or delayed data. The recipe fabricates no initial mashup output.

Field mapping:

- Matching ignores case and separators.
  - number, step, stepNumber map to `StepNumberField`.
  - name, title, label, description map to `StepLabelField`.
  - state, status map to `StepStateField`.
  - interactive, isInteractive, enabled map to `StepInteractiveField`.
  - mashup, mashupName, stepMashup map to `StepMashupNameField`.
- The number and label maps are required. The other three stay unset when no field matches.
- The recipe refuses missing required or ambiguous matches together, and lists the property names and available fields. Repeat `--field-map StepLabelField=caption` to resolve them.
- Number fields must be numeric. Labels and states must be text. Interactive flags must be BOOLEAN. Mashup names must be STRING or MASHUPNAME.
- The service's DataShape must be in the repository.
- To place the tracker in another slot, add the progress tracker there with `mashup add` first and give its widget id to the recipe.

Host wiring:

- `--host <mashupcontainer>` is an alternative wiring sequence for runtime comparison.
- It seeds host.stepNumber to the same initial step.
- It wires host.stepNumber to tracker.CurrentStepNumber, then tracker.CurrentStepNumber to host.stepNumber, then tracker.CurrentStepMashup to host.Name, before it binds Data.
- Keep the host's default first-step Name. Declare a bindable NUMBER `stepNumber` parameter on each child. Next and Back in the child update it.
- Stored binding order alone cannot guarantee asynchronous event order.

```sh
twaco mashup recipe tracker Acme.App.Wizard_MU new --data data:Acme.App.Wizard.Manager.GetSteps --field-map StepLabelField=caption --apply
twaco mashup recipe tracker Acme.Wizard_MU tracker --data data:Acme.Manager.GetSteps --initial-step 1 --step-size small --host host --apply
```

MCP: `field_maps` (an array of `Property=field` strings), `initial_step`, `step_size` and `host`.

### tree

Bind Data and infer all four catalogue FIELDNAME properties of a tree selector. IDField, NameField and ParentIDField are required. ColorField is optional.

- Common aliases: id, nodeId, itemId, identifier; name, nodeName, label, title, displayName; parentId, parent; color, colour, nodeColor.
- Matching ignores case and separators.
- Missing required or ambiguous maps list the available fields and need `--field-map Property=field` overrides.
- IDs and parents accept STRING, TEXT, GUID or numeric fields. Names and colours accept STRING or TEXT.
- Bind SelectedItem to an ID parameter, or SelectedData fields to detail widgets, and run the data call on load.

```sh
twaco mashup recipe tree Acme.Wizard_MU tree --data data:Acme.Manager.GetNodes --field-map NameField=caption --apply
```

MCP: recipe `tree` with `field_maps`.

### set-on-click

Bind an expression of `--expr`, fed by `--input name=address`, into the existing `--param` mashup parameter. The button's click evaluates the expression. The recipe uses the type of that parameter. There is no evaluation on load or on input changes.

For Next and Back:

1. Use separate buttons and expressions such as `CurrentStep + 1` and `CurrentStep - 1`.
2. Feed the parameter back with `--input CurrentStep=mashup:CurrentStep`.

Automatic evaluation and initial output are disabled, so the feedback waits for each click. Existing button handlers stay wired.

```sh
twaco mashup recipe set-on-click Acme.App.Wizard_MU ptcsbutton-6 --param CurrentStep --expr "CurrentStep + 1" --input CurrentStep=mashup:CurrentStep --apply
```

Repeating `set-on-click` with the same trigger, expression, input bindings and destination parameter changes nothing. See [Retries](#retries-that-write-nothing).

MCP: `param`, `expression` and `inputs`.

### nested-menu

Turn a menu bar into an accordion over a Root Menu of sub-Menus (`menu nest` builds them), in a column fixed at `--width`.

- `--menu <Root>` is required.
- `--no-auto-collapse` turns off automatic collapsing.
- `--width <px>` (default 300).

### navigate-on-click

A click opens the mashup that the selected row's field names. The plan warns when the widget selects its first row on load.

- `--field <field>` is required (MCP keeps `field`).
- `--window replace|new|popup|modal-popup` (default `replace`).

### side-panel

Make the kit's grey left column from an empty column. The column is 276px wide. It holds a title row with an optional help icon over a one-tab strip. Add content to the tab's container (`mashup describe` shows it).

- `--title` sets the title, `--info "Tip"` sets the help icon tooltip.
- `--tab <name>` names the tab (default `Filters`).

```sh
twaco mashup recipe side-panel Acme.App.Compare_MU <empty column> --title Compare --info "Tip" --tab Filters --apply
```

### empty-state

Set the empty text of a collection or grid with `--say "No results."`. A list has no empty text, so the recipe adds an eye-icon notice that shows while `--data <the rows the list shows>` is empty.

```sh
twaco mashup recipe empty-state Acme.App.Results_MU <widget> --say "No results." --apply
```

When you pass `--data`, the recipe binds the call but does not run it. twaco prints `is bound but has no trigger; run twaco mashup on ...`. Run the printed `twaco mashup on` command to add the trigger.

### section

Make the kit's framed card in a cell: a fixed 40px title row over a body row that holds the content.

- `--title` sets the title, for example `--title "Standard Input"`.
- `--align start|center` (default `start`) aligns the body; `--align center` centres it on both axes.

### card-grid

Make the kit's gallery: rows of equal height that hold equal growing cells. The last row is padded.

```sh
twaco mashup recipe card-grid Acme.App.Gallery_MU <empty column> --per-row 3 --cells 6 --apply
```

- `--per-row` sets the cells in one row.
- `--cells` sets the cells in all rows. Fill each cell with the section recipe.

### input-variant

Apply one of the kit's text field looks to a text box as native style parts: `--variant rounded|focus-background|focus-glow|focus-underline`.

`mashup set --style` takes the page specs' colour names (`primary`, `ink`, `lime`, `pink`, `purple`, `orange`, `mint`) and `font-family=mono`.

### component

Add a component with the same component definition as page specs. Values may be JSON. Operands: `<mashup> <name> <container>`. Repeat `--set name=value` for component props; include the id. MCP uses `kind`, `widget` and `settings`.

## Retries that write nothing

- Repeating `set-on-click` with the same trigger, expression, input bindings and destination parameter reuses the existing expression and wiring.
- Repeating `message` with the same service call, message type and text (or `--from` binding) writes nothing. `--on-failure` independently reuses the matching `Data_Error` error message.
- These retries preserve both the entity and content sidecar byte for byte.
- Different arguments still add their own wiring, so Next and Back expressions or distinct error messages stay independent.

## Related pages

- [MASHUPS.md](MASHUPS.md) for adding widgets, templates, contained mashups and the `PrimaryNavMenu` limit.
- [PAGE_SPECS.md](PAGE_SPECS.md#tokens-and-themes) for tokens, themes and style advice.
