+++
name = "Edit"

[params]
document = "Tab name; the active tab when omitted."
name = "The history entry, in the person's language: \"Warm up the sky\"."
steps = "In order; each sees what the earlier ones did."
view = "true, or View's `region`, `width`, `layer`, `grid`, `selection`, `compare`, to show the result in the reply."
+++

Changes a picture as one undo step: all steps land, or none and the reply says what is wrong with each.

- Layers are named by index or exact name, also ones made earlier in the call. An omitted `layer` is the layer made, placed, moved or merged last in this call, else the chosen one; `layer.set` does not change it.
- `draw.text`, `rectangle`, `ellipse`, `path`, `line` and `arrow` make objects: they float above the layer's pixels, ignore the selection and stay editable. Give one an `as` name to use it later in the call; the reply gives the ids for later calls. The other `draw` steps paint pixels inside the selection.
- Shapes take `fill`, `stroke` or both (`width` 4). `"none"` removes one in `object.set`; `wrap` 0 stops wrapping.
- `draw.text` sits `at` a point (`anchor` top_left) or `inside` a box (center). The reply gives the ink box.
- `layer.place` fits `inside` by default: whole, never enlarged. `layer.transform` keeps only what stays on the canvas.
- The Background cannot move, fade, blend or be transformed until `layer.from_background`.
- `adjust` runs on pixel layers; its effects and `params` are in the `effects` guide.
- `canvas.crop`, `resize` and `rotate` clear the selection.
