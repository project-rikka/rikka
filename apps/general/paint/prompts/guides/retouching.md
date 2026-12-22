# Retouching

Plan the look, measure, apply a whole pass as `adjust` steps of one call, verify, refine. Global before local:
1. White balance: neutralise a measured cast with `white_balance` (lower `temperature` cools; `tint` − magenta, + green) or `color_balance` midtones, unless the mood wants it.
2. Range: `levels` input at the luma 1st and 99th percentiles stretches a flat picture; `exposure` in stops; `shadows_highlights` opens shadows 20–50 or holds highlights 10–40.
3. Contrast: a gentle S in `curves`.
4. Color: `vibrance` before saturation; `hue_saturation` for one hue family; `selective_color` or `color_balance` to grade; `gradient_map` to tone.
5. Local: a feathered selection or a step `mask` confines a step to a sky or a face. Feather 10–60 px, by its size. `select.wand` picks color regions (`mode` global for every similar pixel), refined by `select.expand`, `contract` or `smooth`.
6. Detail last: `reduce_noise`, then `smart_sharpen` (amount 80–150, radius 0.5–1.5) or `clarity` 10–30.

Natural limits: exposure ±1 stop, saturation ±25, vibrance up to 40, sharpening radius under 2 px. Keep luma p1 above 2 and p99 below 253 unless deep blacks or pure whites are wanted. Creative effects such as `oil_paint`, `mosaic` or `glow` only when asked.

The selection limits `adjust` and the painting `draw` steps, not objects, until `select.none` clears it.
