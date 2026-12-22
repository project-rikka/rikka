# Cloth, wind and outfits

## `figure.cloth`

Changes the `physics` mode ({{physics_modes}}), the bone `gravity` (0–2, 1 as the model was made), the whole figure's `feel` and its `pieces`, named as Inspect `cloth` gives them. Feels ({{feels}}) run 0–1, 0.5 leaving things as they are. A piece's `preset` ({{presets}}) drops detailed settings and keeps the feel; `reset` returns it to its preset; `enabled` false lets it follow the body.

- `sway` is how much and how long a piece swings on its own: low settles calmly, high swings freely and far.
- `response` is how strongly the body's own motion (hip sways, turns, steps) throws it: 0 rides along with the body, 1 swings out further than real inertia would.
- `weight` is how heavy it hangs: low floats and catches the air, high falls and drops heavier.
- Use the whole figure's `feel` for requests about everything the figure wears, a piece's `feel` for one piece. Set only the feels the request is about.
- Feels and pieces shape the `mesh` mode; in `bones` mode the model's own physics settings decide the motion, `gravity` lightens or weighs it down, and the mesh cloth rests.
- Choose `bones` when the person asks for the model's MMD physics, rigid bodies or spring bones; Inspect `cloth` tells whether the model has any.
- Physics runs during playback and renders; view a moving frame range to judge a change.

## `wind.set`

Settings: {{wind_settings}}. A setting with keys follows them; its resting value shows only once they are cleared. Calm is `speed` 0; a breeze 2–4, a strong wind 8–15. Key `speed` over a few frames for a gust.

## `figure.outfit`

Shows or hides `parts` or `materials` of a figure, the stage or an accessory, named as Inspect `outfit` gives them. Without `frame` the garment is on or off for the whole scene, and a hidden one leaves the simulation.

## `figure.take_off`

Takes `parts` or `materials` off at `frame` as a cloth item named `name`: `hang` it from the item `on` (a hanger, a chair), `lay` it on an item or the floor beside the figure, or `drop` it from where it was worn. `copy` leaves the figure dressed. The cloth settles over the next moments; view it afterwards with `{{render_tool}}`.

## `figure.hold`

A hand grips a garment of the figure, or of `worn_by`, and pulls it along: `at` picks the spot within the garment's rest bounds, [0.5, 0, 1] being the front of a hem. `reach` is the radius gripped in metres, `ease` the frames it takes to close and open. Pose the hand near the spot at `from`. Needs the `mesh` physics.
