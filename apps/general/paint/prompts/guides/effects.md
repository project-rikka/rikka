# Effects for `adjust`

`params` with their range =default; omitted ones keep the default. `{…}` groups nested parameters, `a|b` names groups that share them. Colors are "#rrggbb", curves are [[input, output], …] in 0–1, levels in 0–255.

{{effects}}

Example: `{"op": "adjust", "effect": "curves", "params": {"rgb": [[0, 0], [0.25, 0.22], [0.75, 0.79], [1, 1]]}}`

A step's `mask` is one of `rect` or `ellipse` [x, y, width, height] or `path` (SVG data, with `fill_rule`), plus `feather` px and `invert`; it replaces the selection for that step.
