# Stages, items, screens and liquids

- `item.set` takes `position` in metres, `rotation` [x, y, z] in degrees, `scale`, `visible`; a camera item takes `fov` instead of the last two; a board `width` and `height`. `name` renames an item and everything that names it.
- `item.attach` keeps the item's `position` and `rotation`, now read in the holder's frame; `hand` fits the item into the palm instead. Attach at a `frame` to hand it over mid-scene.
- Bones are named as Inspect `bones` lists them.

## Screens

`item.screen` shows one of `camera` (a camera item), `video`, `picture` or `mirror` on a `surface`, named by its material, or on the only one; `off` gives the surface back. A video brings its sound along on a track of its own. `start` is the frame a video begins on. Make a screen from a board: `item.add_board`, then `item.screen`. Mirrors need a flat surface.

## Liquids

`liquid.add` pours from `launch` toward `target`, points in metres, or offsets from a bone given by `launch_on` and `target_on`; `none` returns them to the stage. `shape`: `stream`, `shower`, `drip`, `blob` (one drop of `size`), or `surface`, weeping from a `figure`'s skin. `aim` `ballistic` arcs onto the target, `direction` only heads for it. `preset`: water, slime, lotion, honey, milk, blood. It pours from the `start` frame for `length` frames (60).

`values`: `rate` and `volume` 0–2 litres, `speed` 0–20 m/s, `arc` 0–5, `width` 0.001–0.2 m, `spread` 0–120°.
