# Animation

`animate.key` sets `keys` [{`at`, `value`, `ease`}] on one property; `value` is a number, [x, y] or a color, the value there when omitted. `ease` shapes the change leaving the key: {{interpolations}} or an easing.

Properties: `position`, `anchor`, `zoom`, `aspect`, `rotation`, `opacity`, with 3D `depth`, `tilt_x`, `tilt_y`; shapes `width`, `height`, `corner`, `fill`, `stroke`, `stroke_width`; lines `end`, `stroke`, `stroke_width`; text `size`, `color`, `spacing`, `reveal`; sound `volume`, `pan`; cameras `interest`, `dolly`, `zoom`, `roll`, `pan`, `tilt`, `angle`; effect knobs `effect.<slot>.<setting>` such as `effect.1.radius`.

`animate.preset`: `way` in or out takes {{animations}}; loop takes {{loops}}; `none` removes it. `length` 15 frames, or a loop's period; `strength` 100 is the kind's default; `direction` {{directions}}; `letters` animates text letter by letter, true or a delay in frames.

`animate.tween`: `on` keys every placement value at both ends, false flattens it at the playhead; `reverse` swaps the ends.

Easings: {{easings}}.
