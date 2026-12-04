+++
name = "Sound"

[params]
frame = "The frame whose levels are read; the playhead's when omitted."
+++

Reads the scene's sound arrangement as JSON: whether it renders for headphones or speakers, then each track in order with its id, name, mute and solo, mode (`stereo` or `spatial`), the source a spatial track follows, its attenuation, its levels at the frame, its resting levels, its keys per setting, and its clips with id, file, start and end in seconds on the timeline, where the clip starts in its file, gain in dB and fades.

- Settings: {{sound_settings}}. `volume` is in dB; `pan` is -1 (left) to 1 (right); `distance` and `x`, `y`, `z` are in metres.
- A stereo track uses `volume`, `pan` and `distance` (distance only lowers the level, following the attenuation). A spatial track uses `volume` and `x`, `y`, `z`: a world position when its source is `free`, otherwise an offset from the bone, stage or accessory it follows.
- Times of clips are in seconds; key frames are at 30 frames per second.
