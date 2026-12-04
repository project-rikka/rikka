+++
name = "SetSound"

[params]
rendering = "Render the mix for `headphones` (binaural) or `speakers`."
edits = "Edits applied in order; the whole call is one undo step and nothing changes when any edit is refused."
op = "What the edit does."
track = "A track by its id, or by its name (also a track added earlier in the same call)."
clip = "A clip by its id."
file = "A sound file to place, by absolute path."
name = "The track's name."
at = "A time in seconds on the timeline: where a clip starts, the edge time for `trim_clip`, the cut for `split_clip`."
edge = "`start` or `end` of the clip."
length = "Fade length in seconds."
shape = "Fade shape: {{fade_shapes}}."
gain_db = "Clip gain in dB, -60 to 24."
muted = "Mutes or unmutes the track."
solo = "Solos the track; when any track is solo only solo tracks are heard."
mode = "`stereo` or `spatial`."
source = "What a spatial track follows: {\"kind\": \"free\"}, {\"kind\": \"bone\", \"figure\": name, \"bone\": name}, {\"kind\": \"stage\"} or {\"kind\": \"accessory\", \"name\": name}."
attenuation = "Distance attenuation: `model` (`inverse`, `linear`, `exponential`), `reference` and `maximum` distances in metres (0.01 to 1000) and `rolloff` (0 to 10)."
frame = "The frame to key."
values = "Values by setting name: {{sound_settings}}."
curve = "Easing from the previous key: {{curves}}, or [x1, y1, x2, y2] in 0–127. Omitted, an existing key keeps its curve and a new key is linear."
settings = "Settings whose keys are all removed."
+++

Edits the scene's sound tracks and clips. Each edit names its `op`:

- `add_track` (optional `name`, `file`, `at`): a new track, with the file placed on it when given.
- `add_clip` (`track`, `file`, `at`), `move_clip` (`clip`, `at`, optional `track`), `trim_clip` (`clip`, `edge`, `at`), `split_clip` (`clip`, `at`), `remove_clip` (`clip`).
- `remove_track` (`track`), `set_track` (`track` and any of `name`, `muted`, `solo`, `mode`, `source`, `attenuation`).
- `fade` (`clip`, `edge`, `length`, optional `shape`), `clip_gain` (`clip`, `gain_db`).
- `levels` (`track`, `values`): resting values used where a setting has no keys. `key` (`track`, `frame`, `values`, optional `curve`): lays keys, replacing any at that frame. `clear_keys` (`track`, `settings`).

Clips on a track never overlap: placing or moving a clip over others cuts away what it covers. Read the arrangement with `{{sound_tool}}` first to learn track and clip ids.
