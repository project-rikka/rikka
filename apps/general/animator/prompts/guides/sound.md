# Sound

- Tracks are named by id or name, clips by id, as Inspect `sound` lists them. Clip times are seconds on the timeline; key frames are at 30 frames per second.
- `sound.add_track` with a `file` places it `at` a time. Clips on a track never overlap: placing or moving one over others cuts away what it covers.
- `sound.trim_clip` moves the `edge` to `at`; `sound.fade` lengths are seconds, shapes {{fade_shapes}}; `gain_db` −60 to 24.
- Levels: {{sound_settings}}. `volume` is in dB, `pan` −1 left to 1 right, `distance`, `x`, `y`, `z` in metres. A stereo track uses `volume`, `pan` and `distance`; a spatial one `volume` and `x`, `y`, `z`, a world position when its source is `free`, else an offset from what it follows.
- A spatial track's `source`: {"kind": "free"}, {"kind": "bone", "figure": name, "bone": name}, {"kind": "stage"} or {"kind": "accessory", "name": name}. `attenuation`: `model`, `reference` and `maximum` metres (0.01–1000), `rolloff` 0–10.
- `muted` and `solo` apply at once; while any track is solo only solo tracks are heard. `sound.rendering` mixes binaural `headphones` or `speakers`.
- Cut action to beats the person names, or to the clip starts and ends.
