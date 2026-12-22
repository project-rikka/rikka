+++
name = "Edit"

[params]
name = "What this does, in the person's language: \"Turn toward the camera\"."
steps = "In order; each sees what the earlier ones did."
view = "true for the playhead's frame, or Render's `frames`, `camera`, `width`, to show the result in the reply."
+++

Changes the scene as one undo step: all steps land, or none and the reply says what is wrong.

- Items, liquids, sound tracks and material graphs made by a step are used by their `name` in later ones.
- Setting a value without `frame` changes its rest; a value that has keys is keyed at the playhead. With `frame` it is keyed there; a key already at that frame is replaced. A lone key holds for the whole scene: key where a move starts as well as where it ends.
- `curve` eases from the previous key: a name such as `sineInOut` (`linear`; `Guide` lists them) or [x1, y1, x2, y2] in 0–127. Figures use tags instead.
- `keys` steps take `lanes` as Inspect names them (every lane), within `from` and `to`, both included.
- `item.set` also moves the `stage`. Attached items are placed relative to their holder.
- `look.graph` edits name a node by its id, the `name` an earlier edit gave it, or `output` for the graph's output; the names hold for the whole call, in `look.key` too.
- Physics runs in renders; view a few frames of the motion to judge cloth.
