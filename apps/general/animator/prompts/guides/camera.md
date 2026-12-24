# Camera

- `camera.key` keys a `target` with an `eye`, or an orbit: `yaw` around the target (0 in front on +Z, 90 on +X, 180 behind), `elevation` above it and `distance`; plus `roll` (positive counterclockwise) and vertical `fov` 1–179 (30).
- Frame figures from their Inspect `points`.
- A cut is two keys one frame apart; a hold is one key, or equal keys around it.
- `camera.follow` mounts the camera on a bone from a frame on; its keys then read in the bone's frame. `none` lets go.
- Camera items stand on the stage or ride a holder: `item.add_camera`, aim them with `rotation` [x, y, z], `item.attach` them to a hand or bone, and switch the output with `camera.cut` to their name, or `scene` for the keyed camera.
- Playback films through the camera motion only while the camera is the chosen subject. Render `film` for the camera, `view` for what the person sees.

Curves: {{curves}}.
