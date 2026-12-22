+++
name = "Inspect"

[params]
subject = "A figure, item, liquid or sound track by name, `camera`, `wind`, `sound` for the whole arrangement, or `stage`."
aspects = "What to read: `pose` and `cloth` of a figure; `bones` (names) and `outfit` of a figure, stage or accessory; `holds` of a figure; `keys` of any subject. The pose of a figure, everything of the others, when omitted."
frame = "The frame to read; the playhead's when omitted."
+++

Reads one subject as JSON, in the terms `{{edit_tool}}` takes.

- `pose`: hips, non-zero joints in degrees, expressions, morphs, gaze, pins, stage `points` of hips, head, palms and ankles in metres, height and keyed frames (long runs as a count with the first and last); from keys, without physics or blinking. Aim `reach`, gaze and cameras from `points`.
- `cloth`: the physics mode, the model's own bone physics, and each cloth or hair piece with its preset, feel and whether it is on.
- `keys`: each key's lane, frame and tag or curve, in frame order. Beyond {{most_keys}} keys, the lanes with their counts and the first {{most_keys}} keys from `frame` on.
