# Shapes

- Choose the step by the form. `shape.cover` for clothes close to the body. `shape.loft` for anything with changing outlines: skirts, sleeves, boots, bags, heads. `shape.tube` for cords, straps, handles, horns, tails. `shape.revolve` for round things: buttons, bottles, wheels. `shape.box` with `round` and `shape.plate` for hard parts. `shape.strands` for hair.
- A loft follows its sections smoothly: 3–6 sections describe a sleeve or skirt, `rows` sets the density. `roundness` 2 is an ellipse, 3–4 a rounded box, 1 a diamond. Turn single sections with `turn`.
- Density: what bends needs rows across the bend, three or more at elbows, knees and the waist. Whole figures: 15,000–40,000 triangles for VRChat and VRM; 24 sides around a torso, 12–16 around a limb, 6–8 for cords and locks.
- Quads in even loops deform well. Avoid long thin faces, poles on joints and points in the middle of nowhere.
- Shape with few points first, then `mesh.subdivide` once. `mesh.move` with a `radius` sculpts softly; `mesh.pin` bends forms and keeps their volume; `mesh.smooth` with `along_surface` evens faces.
- Symmetric things: build one side with `mirror`, or finish with `mesh.symmetrize`.
- Sheets are thin and one-sided. Give hems, collars and cuffs a real edge with `mesh.thicken` (0.002–0.004), or make the material `double_sided`.
- Holes for arms and necks: `mesh.delete` the faces, then `mesh.rim` for sleeves, collars and hems that grow out of the opening.
- `shape.combine` needs closed parts; expect to repair and shade afterwards.
- Hard edges come from `mesh.bevel` (0.001–0.003) and `mesh.shade` 30–40, not from sharp corners.

## Modifiers

`modifier.set` keeps a change adjustable: the part then has an edited mesh and a finished one that is made from it. Every other step edits the former and measures, checks and paints the latter. Use modifiers for what you or the person may want to change later, the plain `mesh.*` steps for the rest. `does` takes `kind` and only the values that differ:
- `mirror` axes "x", cut "", merge 0.0005: model one half, weights follow to the other side's bones. Best first in the order.
- `subdivide` levels 1, smooth. `thicken` thickness 0.003, offset -1 (inwards) to 1, even, rim. `bevel` width 0.002, segments 2, angle 30 or null for edges with a bevel weight, profile, harden.
- `repeat` count 2, offset [1, 0, 0], relative (in sizes of the part), merge. `combine` part, how `difference`, `union` or `intersection`. `wrap` part, offset 0.002, outside_only.
- `weld` distance. `simplify` share 0.5, symmetric. `triangulate`. `sharpen-edges` angle 30. `weight-normals` keep_sharp. `lattice` center, size, turn, resolution, points.

## Hair

One part `body/hair`. Think in layers: a cap that hides the scalp, then back, sides, and the fringe last.
- Cap: `shape.cover` of `body/face` and `body/skin` faces above the hairline, `gap` 0.006, `bind` head.
- Locks: `shape.strands`, 15–40 of them, wide at a third of their length and pointed at the end: `width` [0.02, 0.05, 0.045, 0.03, 0]. Start inside the cap, bulge outwards before falling, let neighbours overlap and vary length and curve. A path has 4–6 points.
- Look at the head from above and measure sections of `body/face` first, so that paths stay 5–15 mm outside it.
- Long locks lead behind or in front of the shoulders with room for the sleeves. `fit.clear` frees locks that touch, not ones that run through the body.
- `bones` 2–4 on long locks only; short ones stay on the head.
