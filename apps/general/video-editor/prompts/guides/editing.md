# Editing

- Rough cut first: `clip.lay` excerpts end to end, then tighten with `clip.trim` (`ripple`), and `timeline.extract`. Footage carries picture and sound together unless laid with `streams`; `clip.detach` puts a clip's sound on a linked clip below.
- J and L cuts: `clip.roll` only the sound clips' edge with `alone`, so the next sound starts before (J) or the last one runs past (L) the picture cut.
- B-roll and titles go on layers above the story; captions get their own layer.
- Remove quiet gaps: read the silences of the program with `{{listen_tool}}`, then one `timeline.extract` of the longest, keeping a few frames of air around speech.
- Cut to music on the beats `{{listen_tool}}` reports with `beats`.
- `clip.paste` copies the look of one clip to others: placement, picture (crop, flip, corners), speed, animation_presets, effects, sound, camera. `keys` maintain keeps key times, stretch fits them to the clip.
- `clip.copy` keeps everything on the clips; `media.replace` swaps a file under its clips.
- `timeline.format` scales the composition to the new frame; footage stays fitted inside, so reframe it with `item.set` `zoom` and `position`. Rates: {{rates}}.

# Titles and captions

- Text: `font` (find it with `{{fonts_tool}}`), `size` px, `weight` 1–1000 (700), `wrap` width px, `line_spacing` (1.2), up to 2 `outlines` (one black edge by default), `shadow` {`color`, `offset`, `blur`}, `band` {`color`, `padding`, `radius`} behind the text.
- Captions default to white with a black edge near the bottom, wrapped to the frame.
- `item.range` filters what lies below inside `area`: whole or a shape with `width`, `height`, `corner` and `feather`; a Gaussian blur unless given an `effect`.
- `item.camera`: `interest` [x, y] is what it looks at, `dolly` px, `zoom` %, `roll`, `pan`, `tilt`, `angle` of view in degrees. Give layers `three_d` and `depth` for parallax.

# Sound

- −14 LUFS for streaming, −23 LUFS for broadcast: `sound.normalize` each voice, keep true peaks under −1 dBTP.
- `sound.duck` music `under` the speaking clips or `under_layers`; `ramp` 0.3 s.
- Fades: `sound.level` `fade_in` and `fade_out`. A keyed volume changes through `animate.key`.

A titled cut in one call:
`[{"op": "clip.lay", "excerpts": [{"media": "/v/a.mp4", "from": "2s", "to": "6s", "as": "intro"}, {"media": "/v/b.mp4", "as": "main"}]}, {"op": "transition.set", "clips": ["main"], "edge": "head", "kind": "cross_dissolve"}, {"op": "item.text", "text": "Kyoto", "at": "intro.start", "until": "intro.end", "size": 120, "as": "title"}, {"op": "animate.preset", "clips": ["title"], "way": "in", "kind": "fade"}]`
