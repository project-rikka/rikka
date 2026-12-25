# Retouching

Decide the look, measure, then apply a whole pass of `adjust` steps in one call, global before local.

- White balance: in `white_balance`, lower `temperature` cools and `tint` runs from − magenta to + green.
- Range: `levels` input at the measured 1st and 99th luma percentiles stretches a flat picture; `exposure` is in stops; `shadows_highlights` opens shadows and holds highlights.
- Color: `hue_saturation` works on one hue family; `selective_color`, `color_balance` and `gradient_map` grade.
- Local: a feathered selection or a step's `mask` confines a step. `select.wand` picks color regions (`mode` global for every similar pixel), refined by `select.expand`, `contract` or `smooth`.
- Values that still look natural: exposure ±1, saturation ±25, vibrance up to 40, shadows and highlights 10–50, `smart_sharpen` amount 80–150 at radius 0.5–1.5, `clarity` 10–30, feather 10–60 px by the size of the area.

The selection limits `adjust` and the painting `draw` steps, not objects, until `select.none` clears it.
