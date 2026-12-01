# Mashup recipes

Lists the recipes of `twaco mashup recipe` and what each one writes.

## Recipes

Ordinary new mashups use the v1 page-spec layout rules by default:
`twaco mashup new Acme.Dashboard_MU --template dashboard --apply`
(or `--template blank`). v1 propagates content height to the page and disables inner
container scrolling, so tall grids keep their pagination visible. Filter-panel fields
start at the top, with Apply/Reset in `filter-footer` below the growing fields area.
Panel recipes in v1 use automatic height and cannot shrink below their contents.
Pass `--rules legacy` (MCP `rules: "legacy"`) to opt out at creation. Existing mashups
keep their stored `twacoPageRules` for add, set and recipe edits; an absent marker
means legacy. Copying with `--from` preserves the source rule set. Gadgets and masters
keep their existing layout behavior.

`recipe columns <mashup> <grid> --column Name --auto-select-first` sets
`DefaultSelectedRows: "1"` and single-row selection; use it when the grid drives
`label-pairs --row selected`. The existing picker flag keeps its native dropdown behavior.
`label-pairs --status Severity --status-state Acme.Status_ST` keeps its offline
StateDefinition mapping for status dots.

For combo charts, repeat `--series Count:bar --series Total:line:secondary` on
`recipe chart <mashup> <chart> --data data:Acme.Manager.GetRows --x Name`.
The series order sets DataField/SeriesType slots, and secondary uses the right Y axis
with the field name as its label. Legend groups are disabled and the legend sits
at the top/right under v1 rules (legacy keeps the bottom). An omitted axis means primary; only bar/line and primary/secondary
are accepted. Without `--series`, existing automatic numeric-column selection remains.

`recipe sparkline <mashup> <container> --data data:Acme.Manager.GetRows --x Name --value Count`
adds a 40px line chart after the container's existing value content. It binds All Data
directly, hides axes, rulers and legend, and clears the chart theme's height floor and
padding. The same properties and styles implement page-spec trend-tile sparklines.

`recipe side-panel <mashup> <empty column> --title Compare [--info "Tip"] [--tab Filters]`
makes the kit's grey left column: 276px wide, a title row with an optional help icon over a
one-tab strip; add the content to the tab's container (`mashup describe` shows it).
`recipe empty-state <mashup> <widget> --say "No results."` sets a collection's or grid's
empty text; for a list (which has none) it adds an eye-icon notice shown while
`--data <the rows the list shows>` is empty. `recipe picker ... --multiple` makes a list select
several rows; its `SelectedItems` can feed another list. The page-spec `side_panel`, `list`,
`collection` and `empty` elements run these recipes and `mashup collection add`.

`recipe card-grid <mashup> <empty column> --per-row 3 --cells 6` makes the kit's gallery: rows of
equal height holding equal growing cells (the last row is padded). `recipe section <mashup> <empty
column> --title "Standard Input" [--align center]` makes the kit's framed card in a cell: a fixed
40px title row over a body row that holds the content, centred with `--align center`.
`recipe input-variant <mashup> <text field> --variant rounded|focus-background|focus-glow|focus-underline`
styles the text box through native style parts. `mashup set --style` takes the page specs' colour
names (`primary`, `ink`, `lime`, `pink`, `purple`, `orange`, `mint`) and `font-family=mono`.
The page-spec `card_grid`, `card` with `align`, `text_field` `variant`, `heading`, `block` and `style`
elements use the same code.


```sh
twaco mashup recipe enable-when Acme.App.Edit_MU ptcsbutton-6 --if "note !== ''" --input note=ui:ptcstextfield-3.Text --apply
twaco mashup recipe popup Acme.App.Orders_MU ptcsbutton-6 --mashup Acme.App.EditOrder_MU --pass orderId=data:Acme.App.Orders.Manager.GetOrders[SelectedRows].id --reload data:Acme.App.Orders.Manager.GetOrders --apply
twaco mashup recipe close-after Acme.App.EditOrder_MU --after data:Acme.App.Orders.Manager.SaveOrder --apply
twaco mashup recipe message Acme.App.EditOrder_MU --after data:Acme.App.Orders.Manager.SaveOrder --say "Saved" --on-failure "Save failed; try again" --apply
twaco mashup recipe validate Acme.App.Edit_MU ptcsbutton-6 --if "note !== ''" --input note=ui:ptcstextfield-3.Text --then data:Acme.App.Orders.Manager.SaveOrder --else-say "A note is required" --apply
twaco mashup recipe confirm Acme.App.Orders_MU ptcsbutton-6 --then data:Acme.App.Orders.Manager.DeleteOrder --title "Delete order?" --action-label Delete --cancel-label Keep --apply
twaco mashup recipe columns Acme.App.Orders_MU ptcsgrid-5 --data data:Acme.App.Orders.Manager.GetOrders --column id:Order:100 --column title:Title --column start:Started:180 --apply
twaco mashup recipe tracker Acme.App.Wizard_MU new --data data:Acme.App.Wizard.Manager.GetSteps --field-map StepLabelField=caption --apply
twaco mashup recipe set-on-click Acme.App.Wizard_MU ptcsbutton-6 --param CurrentStep --expr "CurrentStep + 1" --input CurrentStep=mashup:CurrentStep --apply
```

For a details header above tabs, use `mashup recipe panel Acme.App.Details_MU <container>
--fit content`: the panel uses `flex-grow: 0`, basis `auto`, and managed `height: auto`
at both normal and compact widths. The default `--fit fill` grows to fill the available
height. The choice appears in plan notes and JSON/MCP. The grey preset keeps the kit's
`#F7F7F7` background and `24 24 12` margins.

Adding above or below a widget in a fixed-height title row creates a sibling row outside
that fixed row; the plan says which row was promoted. Below a panel in a template body row
also starts a new row, so chaining `--right-of`, `--below`, `--right-of` makes a 2 by 2 card
layout. `--in-column` retains the explicit within-column placement.

`mashup new Acme.App.Details_MU --template tabs --tab History=Acme.App.History_MU`
and `mashup add-contained ... --in <tab-container>` use the kit's responsive contained
mashup in a growing row, with no child-derived minimum height on the tab. They keep the
inner mashup's responsive layout intact. A contained page template produces a warning:
check its own filling/scrolling at runtime; prefer a responsive content layout. The kit's
History is itself responsive and scrolls, so scrolling alone is not grounds to rewrite it.

Use `mashup recipe toolbar Acme.App.History_MU <row> --band` to style an existing responsive
row as the kit's date-picker band: `#F7F7F7`, no border or padding, fixed 48px. Add a date
picker and buttons into that row with `mashup add --in`. This form retains existing
controls and does not require a search call. The search toolbar recipe uses the same grey band.
`--end` also works inside rows created by templates, including their toolbar slots.

For stacked bars, add `--stacked` to `mashup recipe chart`: it sets the bar widget's real
`SeriesDisplay` property to `auto` (the kit's stacked bar), rather than `grouped`. The option
refuses other chart types. All these commands plan by default; add `--apply` to write.

`columns` accepts repeatable `--column field[:Title[:width[:format]]]` entries.
New DATETIME columns use `yyyy-MM-dd HH:mm:ss`, without milliseconds; existing
column formats are preserved. `--date-format dd-MM-yyyy` sets the format for listed
DATETIME fields, with a fourth column component taking precedence (the remainder
may contain colons, for example `start:Started:180:yyyy-MM-dd HH:mm`). The pattern
is stored as `ColumnFormat.FormatOptions.FormatString`; 10.2 rendering remains a
live verification step. `--columns <n>` belongs to label-pairs; a non-number value
on the columns recipe explains the repeatable `--column` flag.

`columns --status Severity=Acme.Status_ST` copies the repository StateDefinition into
the column formatter, preserving the kit's icon and text (`FormatString=full`). The field
must be listed with `--column`. Column recipes also remove header dividers using the kit's
`--ptcs-header-vert-divider-width: 0px`, preserving other widget styles.

`recipe pagination <mashup> <grid> --data data:Acme.Manager.GetRows` adds a centred pager,
binds the result count, and slices the result into grid Data with expression widgets. It
pages locally, defaults to 10 rows, and resets to page 1 when results or page size change.
Repeating it reuses the same pager. Verify client expression evaluation in Runtime.

Recipes warn when a call they bind has no event that runs it, including after a retry.
The note prints `twaco mashup on <mashup> --event mashup:Loaded --invoke data:<Entity>.<Service> --apply`.
A button or another event that already invokes the call suppresses this warning.

Plans, applies, JSON and MCP notes suggest status/state/severity column icon formatting,
explicit date formatting, `--menu` for cards without a menu, and attaching a new
page when the solution contains a master. Review the suggested StateDefinition or
master before applying it.

For two-column dialogs, use `mashup new Acme.Form_MU --template form-2col`.
The plan names both column widget ids; add controls with `--in left` or `--in right`
(or those ids). Controls stack using the existing compact form placement rules.
Use `--in fields` for the full-width textarea, then add its divider with
`--below <textarea-id>` as in form-dialog. The two columns follow that area;
`title` and `actions` retain the existing fixed dialog rows.

`tracker` now seeds `CurrentStepNumber=1` (override with `--initial-step <n>`, including
0 for comparison) and removes stored `CurrentStepMashup`, which is an output.
The catalogue has no initial-selection flag or explicit fit option. `MinStepSpacing=24`
reduces the default 90px spacing; `--step-size small|medium|large` defaults to large.
Five large steps were reported to scroll horizontally at 617px with the old spacing.
Initial selection and the tighter layout are candidates awaiting live verification;
empty or delayed data is left to the widget, with no fabricated initial mashup output.

Optional `--host <mashupcontainer>` seeds host.stepNumber to the same initial step and wires host.stepNumber to tracker.CurrentStepNumber,
then tracker.CurrentStepNumber to host.stepNumber, then tracker.CurrentStepMashup to
host.Name, before binding Data. Keep the host's default first-step Name and declare a
bindable NUMBER `stepNumber` parameter on each child. Next/Back in the child update it.
This is an alternative wiring sequence for runtime comparison; stored binding order
alone cannot guarantee asynchronous event order.

```sh
twaco mashup recipe tracker Acme.Wizard_MU tracker --data data:Acme.Manager.GetSteps --initial-step 1 --step-size small --host host --apply
twaco mashup recipe tree Acme.Wizard_MU tree --data data:Acme.Manager.GetNodes --field-map NameField=caption --apply
```

`tree` binds Data and infers all four catalogue FIELDNAME properties. IDField,
NameField and ParentIDField are required; ColorField is optional. Common aliases include
id/nodeId/itemId/identifier, name/nodeName/label/title/displayName, parentId/parent,
and color/colour/nodeColor. Matching ignores case and separators. Missing required or
ambiguous maps list available fields and require `--field-map Property=field` overrides.
IDs and parents accept STRING/TEXT/GUID or numeric fields; names and colors accept
STRING/TEXT. Bind SelectedItem to an ID parameter, or SelectedData fields to detail
widgets, and run the data call on load. MCP uses recipe `tree` with `field_maps`;
tracker also accepts `initial_step`, `step_size`, and `host`. Plans remain the default.

`mashup recipe toolbar` fills an empty responsive flexcontainer with a fixed 48px row,
a search field in the left group and optional buttons in the right group. The groups center
their children vertically; the right group uses `flex-end`. The field has a search icon,
clear button, `Search...` hint, width 240 and margin `5 12 5 5`. Override the hint and width
with `--hint` and `--width`.

```sh
twaco mashup recipe toolbar Acme.App.Assets_MU toolbar --then data:Acme.App.Manager.SearchAssets --search-param query --button "Reload=mashup:Refresh" --apply
```

Add the data call to the mashup first. `--search-param` must name one of its STRING input
parameters; refusals list those parameters. The field's Text feeds that parameter.
`--run-on change|enter|both` defaults to both: Changed runs the call on each keystroke,
without debounce, and EnterKeyPressed runs it on Enter. Clearing with the clear button
fires Changed once (checked on 10.2; Enter does not fire Changed again). In enter mode, clearing
does not run the call until Enter is pressed.

Repeat `--button "Label=<handler>"` to add transparent buttons in order, with centered
labels and zero margin as in the reference export. Handlers use the `mashup on` grammar.
With no buttons, the right group stays empty. The export's extra controls are omitted.
Plans include the properties, bindings, events and keystroke/clear notes. Use `--json` for
structured output and `--apply` to write. MCP uses `mashup_recipe`, `recipe: "toolbar"`,
`widget` for the container, `then`, `search_param`, optional `hint`, `width`, `run_on`,
and `buttons` (an array of `Label=handler`); `dry_run` defaults to true.

`mashup recipe card` turns an empty column into one small status card: a caption, a value and
a coloured status chip in one bordered box, with equal flex so cards added to one row share its
width. `--say` and `--status` take text or a `data:` or `ui:` address that is bound to the label.

```sh
twaco mashup recipe card Acme.Line_MU flexcontainer-9 --title "01 / CUTTING" --say "162 U/H" --status RUNNING --kind ok --apply
```

## Recipe notes

`mashup recipe panel` styles an existing responsive column as a full-width grey
(`#F7F7F7`) panel with 24/24/12 gutters. It grows by default (`--fit fill`);
`--fit content` keeps it at natural content height. Default descendant wrappers
without a background inherit it; explicit backgrounds (including white), descendant
margins, borders and leaf styles survive. Contained mashups are boundaries.

```sh
twaco mashup recipe panel Acme.Detail_MU details --compact 768 --detail
twaco mashup recipe panel Acme.Detail_MU details --compact 768 --apply
twaco mashup recipe slider-action Acme.Controls_MU ptcsslider-8 ptcsbutton-9 --apply
```

`--style card` uses the measured padded focus-card surface: `#ffffff`, solid `1px #BEC6CA`
border, radius `initial`, `12px` top/bottom and `24px` left/right padding and an 8px margin on every side (16px between cards, like the kit).
The managed box is 16px narrower and shorter than its slot (the margins), with border-box sizing,
flex growth and min-height 0, so rows do not scroll. Default inner wrappers inherit its white
background. The export also has two unpadded focus cards; this preset chooses the three padded
focus-card variants. The reference trend cards share the surface but leave padding empty and
use asymmetric sibling margins (`0 16 0 0` and `0 0 0 8`); those page-specific offsets
are not applied by this reusable preset. `--style grey` keeps the existing defaults.
MCP uses `style: "card"`.

Panel appends a `twaco-panel-<widget-id>` class token and owns one delimited CSS
block in `custom.css`. Existing classes and other CSS survive. `--compact 768|960`
is an inclusive viewport breakpoint for 12px gutters; omitting it removes the
owned media query. It does not stack children or inset absolutely positioned leaves.
Checked live on 10.2: the class lands on the panel's bounding box, which computes to
`flex: 1 1 auto` with 24/24/12 margins, a width of its parent minus 48px and a height
minus 36px (without it the margins made every row scroll by 36px); with
`--compact 768` the gutters are 12px at 768px and below and 24px at 769px.
Panel refuses roots, static containers, non-column targets, named non-default
styles, width constraints, malformed styles/markers and bindings to overwritten
properties. Plans list affected files, including changed CSS; `--detail` lists
before/after properties, wrapper styles and the CSS block. Apply writes XML,
content and CSS in one transaction; repeated application is unchanged.

`slider-action` requires exactly a horizontal `ptcsslider` followed by a
`ptcsbutton`, as flow-sized direct children of an existing responsive row. It sets
row `align-items:flex-end`, range sizing with no maximum height, slider Margin
`"0"`, and button Margin `"0 0 18 12"` when `DisplayMinMaxLabels` is true or absent,
or `"0 0 0 12"` when false. The 18px bottom offset compensates for the min/max
label row; 12px gives the horizontal gap. On 10.2 the button centre matches the
slider track centre with the default 34px button. Non-default button height still
assumes 34px, as stated in the plan. Dimensions, slider options, labels, values,
button type and wiring survive; no CSS is emitted. Vertical or filled controls,
extra/reversed siblings, separate parents, non-row parents, malformed styles,
stale sidecars, bound overwritten properties and unrelated flags are refused.
MCP `mashup_recipe` takes `recipe:"panel"`, `widget`, optional `compact`, or
`recipe:"slider-action"`, `widget` (slider) and `button`; `dry_run` defaults true.

`mashup recipe label-pairs` fills an empty responsive container with caption/value labels
from an existing data call's result DataShape. By default it uses all fields in DataShape order,
splits field names into captions, and gives each pair its own column in a wrapping row, matching
the measured detail-panel pattern. Repeat `--field name[:Caption]` to pick, order and rename
fields. With `--columns n` (above zero), pairs go across the n columns in order, then continue in
the first column; there are never more columns than pairs. `--title` adds a heading above the
wrapping row. Inline captions and values use `LabelType=body`; stacked captions use `label`.

```sh
twaco mashup recipe label-pairs Acme.App.Asset_MU details --data data:Acme.App.Manager.GetAssets --field assetName:Name --field status:Status --title Details --columns 3 --replace ptcspropertydisplay-8 --apply
```

`--replace` removes a widget inside or beside the destination, its descendants, and their
bindings and event handlers in the same edit. Unknown references refuse. A non-empty destination
refuses unless it already matches the recipe or the replacement is its only child; there is no append mode. Plans list added
widgets with properties, bindings and removals. No files change without `--apply`.

`--row first` binds scalar fields through All Data (`data:Acme.Records.GetRecord.title`).
`--row selected` binds `[SelectedRows]` and follows selection. By default the recipe uses selected
when a selecting grid, list, dropdown or collection receives this exact call's All Data; otherwise
it uses first. The plan names the choice and reason. Service names and offline signatures do not
establish cardinality. Named calls keep `[as alias]`. Empty results have no first row; generated
value labels start empty rather than displaying a placeholder.

`--layout inline` is the default: captions left, values right, one line per pair, with a 1px divider
between lines in each column (kit color `#C2C7CE`). `--layout stacked` retains captions above values. The kit export's
inline margins are caption `0 5`, value `0 18 0 5`, circle `0 5`; circles are 12 by 12 and rows have
no fixed height. `--status field --status-state Acme.Status` adds a circle per pair, binding the
status field to the shape's `Data` and using the repository StateDefinition's inline snapshot in
`ShapeFormatter`. Supply both options so the color meaning is explicit; the kit's dots themselves
use static colors. Columns keep the same distribution in either layout. Repeating an identical
recipe preserves bytes; a different recipe still requires an empty destination or `--replace`.

A manually requested `[SelectedRows]` binding remains a warning when no selecting widget receives
the same call's All Data. Bind the field from All Data to read the first row, or bind the result to
a grid/list/collection/dropdown and turn on that widget's AutoSelectFirstRow.

The wrapping row uses range sizing with no maximum height; on 10.2.1 the plan also names CSS height
overrides (see `twaco guide quirks`). MCP `mashup_recipe` uses `row`, `layout`, `status`, `status_state`,
`fields` (array), `title`, `label_columns` and `replace`; `columns` remains the grid-column array.
MCP plans by default with `dry_run: true`.

The chart recipe clears catalogue chart names (`Label`) and axis placeholders, including combo
`YAxis1Label` through `YAxis100Label`. Existing authored names survive. `--title`, `--x-title` and
`--y-title` override these labels (MCP `title`, `x_title`, `y_title`); the combo Y title applies to
all its Y axes. Pie charts have no axis labels.

`mashup recipe` writes, in one edit, the wiring real mashups repeat, from the same pieces `mashup add`,
`bind` and `on` use:

| Recipe | What it writes |
|---|---|
| enable-when, show-when | an expression of `--if`, fed by each `--input name=address`, into the widget's `Disabled` (negated) or `Visible`, evaluated on load and whenever an input changes |
| text | a STRING expression (`--expr`) into a label's text |
| message | a success status message (`--say` or bound `--from`; `--kind info|warning|error`) on the `--after` call's `ServiceInvokeCompleted`; optional `--on-failure <text>` adds a separate error status message on `Data_Error`. A failure message may be used alone |
| confirm | a confirmation (`--title`, `--say`) the click opens; its action runs `--then`; `--action-label` and `--cancel-label` set its button text |
| popup | a navigation function opening `--mashup` (`--window`, `--size WxH`, `--title`), each `--pass name=address` into its parameters, `--reload` run when it closes |
| close-after | the mashup closes itself (when it is a popup) once the `--after` call succeeds; failure leaves the form open |
| auto-refresh | `--then` run every `--every` seconds, or at a bound `--interval` |
| validate | a validator of `--if` that evaluates only when its event fires (`AutoEvaluate=false`): true runs `--then`, false shows `--else-say` |
| chart | `--data` bound into the chart and its category field `--x` named (a pie: `--x` label and `--value` fields); every other numeric column of the result becomes a series; `--kind` bar/column or linechart/areachart |
| columns | only the listed `--column field[:Title[:width]]` fields visible, in order; unlisted DataShape fields excluded from the layout; DATETIME fields use the localized default date/time format. Uses `--data` or the grid's existing binding; without a known DataShape only the listed columns are written and unlisted fields stay visible |
| picker | a dropdown or list filled from `--data`, showing `--x`, valued by `--value`, its selection bound from `--selected` |
| tracker | a progress tracker (existing widget or `new` in `center`) bound to `--data`, with `IsInteractive=true`, `CurrentStepNumber=1`, `MinStepSpacing=24`, `StepSize=large` and field maps inferred from its result DataShape (number and label required); `--field-map Property=field` overrides any map |
| set-on-click | an expression of `--expr`, fed by `--input name=address`, evaluated by the button's click and bound into the existing `--param` mashup parameter, using that parameter's type; no evaluation on load or input changes |

For `columns`, repeat `--editable-column <field>` to make listed columns and the grid editable.
`--column-editor <field>=<editor>` chooses an editor allowed by that field's base type;
STRING defaults to `textfield`, TEXT to `textarea`. Dropdown editors need a source and are
not supported by this recipe. Repeat `--preserve-whitespace <field>` to keep newlines and spaces
when shown (`preserveWhiteSpaces: true`; false by default). Both options require a listed
`--column` field and neither makes it editable. Editable columns need `textarea` to keep newlines
while editing; other editors produce a plan note. An editor on a noneditable column also produces
a note. MCP uses lists `column_editors` (each `field=editor`) and `preserve_whitespace` (field names).
For a TEXT `Notes` field:

```sh
twaco mashup recipe columns Acme.App.Orders_MU ptcsgrid-5 --data data:Acme.App.Orders.Manager.GetOrders --column Notes --editable-column Notes --column-editor Notes=textarea --preserve-whitespace Notes --apply
```

`tracker` matches field names ignoring case and separators: number/step/stepNumber for
`StepNumberField`, name/title/label/description for `StepLabelField`, state/status for
`StepStateField`, interactive/isInteractive/enabled for `StepInteractiveField`, and
mashup/mashupName/stepMashup for `StepMashupNameField`. The number and label maps are required; the other three stay unset when
no field matches. Missing required or ambiguous matches are refused together, with the property names and available fields listed;
use repeatable `--field-map StepLabelField=caption` overrides to resolve them. Number fields must
be numeric, labels and states text, interactive flags BOOLEAN, and mashup names STRING or
MASHUPNAME. The service's DataShape must be in the repository. For placement in another slot,
add the progress tracker there with `mashup add` first and give its widget id to the recipe.

`set-on-click` needs an existing mashup parameter. For Next and Back, use separate buttons and
expressions such as `CurrentStep + 1` and `CurrentStep - 1`; feed the parameter back with
`--input CurrentStep=mashup:CurrentStep`. Automatic evaluation and initial output are disabled,
so that feedback waits for each click. Existing button handlers remain wired.

Repeating `set-on-click` with the same trigger, expression, input bindings and destination
parameter is a no-op: it reuses the existing expression and wiring. Repeating `message` with
the same service call, message type and text (or `--from` binding) also writes nothing;
`--on-failure` independently reuses the matching `Data_Error` error message. These retries
preserve both the entity and content sidecar byte for byte. Different arguments still add
their own wiring, so Next and Back expressions or distinct error messages remain independent.

MCP uses the same `mashup_recipe` tool: `action_label`/`cancel_label`, `field_maps` (an array of
`Property=field` strings), and `param`/`expression`/`inputs` correspond to these CLI options.
`dry_run` defaults to true; use `dry_run: false` to apply.

## Collapsible sidebars

```sh
twaco mashup recipe collapsible Acme.App.Main_MM sidebar --add-toggle --in header --tab none --apply
twaco mashup recipe collapsible Acme.App.Main_MM sidebar --toggle ptcsbutton-19 --tab outside --start collapsed --apply
```

The container must have a sibling in its parent. Keep the toggle outside the collapsing
container so it remains available to reopen it. The recipe enables expand/collapse, starts
expanded unless `--start collapsed` is given, and wires `Clicked` to `ToggleExpandCollapse`.
`--add-toggle --in <container>` adds an icon button and reuses it on an identical rerun.
`--tab inside|outside` shows the native tab with chevrons (default: outside); `--tab none`
hides it. The container services `Expand` and `Collapse` also work with `mashup on --invoke`.
Plans are read-only until `--apply`. MCP uses `mashup_recipe` with recipe `collapsible`,
`widget` for the container, and `toggle`, `add_toggle`, `in_container`, `tab`, `start`.

When `mashup add` or `mashup set` assigns `PrimaryNavMenu`, twaco counts that repository Menu's
items and raises `PrimaryNavMaxItems` if needed (catalogue default: 5). A larger explicit
limit stays intact. `menu item add` warns with the affected mashup and a fix command if its
menubar limit is too small; it edits only the Menu.

## Panel recipe and line endings

Panel recipes preserve existing CRLF when adding or replacing managed CSS; only whole,
trimmed marker lines delimit a managed block.

## Tokens and themes (to merge into PAGE_SPECS)

Design tokens resolve locally. `twaco mashup tokens` lists `convergence` (default), `clean`
and `brutalist`; `twaco mashup tokens brutalist --json` shows resolved names and native theme
props. Presets contain twaco's own values. Convergence retains the existing colour names and
`mono`/`sans` values.

A spec's top-level `tokens: brutalist` or `tokens: ./tokens.yaml` overrides `[mashup] tokens`
in twaco.toml, then convergence. Spec paths are relative to the spec; config paths are relative
to twaco.toml. Command styling uses the config setting or convergence.

```yaml
version: 1
name: Acme
extends: brutalist
colors:
  accent: '#52A4E8'
roles:
  primary: accent
fonts:
  sans: Arial, sans-serif
radius:
  default: none
shadow:
  hard: 4px 4px 0 ink
vars:
  e-chart-tick-label-color: '${colors.paper}'
```

Token files are strict version 1 YAML. Sections are `colors`, `roles`, `fonts`, `radius`,
`border`, `shadow`, `space`, `chart` (a colour list), `vars`, and optional `block` defaults
(`border`, `shadow`, `radius`). Colour scales such as `primary-50` and `grey-900` are optional.
Roles (`primary`, `success`, `warning`, `danger`, `info`, `background`, `surface`,
`surface-alt`, `text`, `text-muted`, `heading`, `line`, `on-primary`, `on-dark`, `selected`) name
colours or hex values; `border` takes `width` and `color` for the `border:` style shorthand and
`line` for the native line thickness of inputs and grids. Qualified references use `${colors.ink}`, `${roles.text}`,
`${fonts.mono}`, etc. Unknown references and circular inheritance are refused with known names.
Inheritance accepts presets or another file relative to the extending file.

```sh
twaco new theme Acme.Page_TH --tokens brutalist
twaco new theme Acme.Page_TH --from Acme.Base_TH --tokens ./tokens.yaml --prop global-color-core-primary=#CCFF00 --apply
```

Themes overlay base props, token props, then `--prop`. The mapping sets native ptcs globals
(colours, text colours, fonts, radii), the primary button text and chart text and series; other
widget variables follow those globals through the platform's theme engine. Layout containers
stay borderless and lines keep their native thickness unless `vars` sets them, and a token set
to `inherit` writes no variable, so the platform value stays. `vars` overrides the mapping. Variable names must use lowercase hyphens:
`backgroundColor` is refused with a `global-color-bg-primary` hint. Well-formed names outside
twaco's mapping are allowed and reported in the plan.

`page.theme` names an existing StyleTheme. Tokens resolve style values and do not create a theme.
With explicit tokens and the default theme, the build plan prints a `new theme --tokens` reminder.
Generate and select the theme to restyle widgets natively, including chart axis and legend text.
Custom CSS is separate from tokens; use native theme variables for ptcs styling.

Colour properties take colour or role names, `font-family` takes font names, `border-radius`
takes radius names, and `box-shadow` takes shadow names. For example:

```yaml
tokens: brutalist
# inside page.slots:
# - block: {id: oee, color: pink, caption: OEE, value: 84, size: xl,
#           style: {border: ink, shadow: hard, radius: none}}
```

Style maps accept `background`, `color`, `border`, `font`, `shadow`, `radius`. A border colour
uses the token border width and a solid line. Brutalist blocks default to ink borders and hard
shadows; `size: xl` sets the value to 48px. A label with `band: true` grows to the full row width.
Derived specs retain explicit `tokens:` and keep derived hex colours as hex.

Command parity: set `[mashup] tokens = "brutalist"` in twaco.toml, then use
`twaco mashup set Acme.Page_MU <widget> --style box-shadow=hard --apply`. MCP provides
`mashup_tokens` and `entity_new` with `kind: "theme", tokens: "brutalist"`.

`mashup validate` and `mashup set --style` advise on style settings the runtime is likely to
ignore. A value ending in `!important`, a placement property (`position`, `top`, `transform`,
`flex`) on a widget's own part, and a part the widget does not have are named. A container's own
`--style flex...` is refused: use `--prop flex-grow`, `flex-basis` or `flex-min-height`.
`mashup set <mashup> mashup-root --style` names the page container to style instead. These notes
come from comparing built pages with the kits, not from a specification.
