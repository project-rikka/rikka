+++
name = "Scene"
+++

Describes the open scene as JSON: playhead, length, playback, chosen subject, editing mode, the output size the stage is framed in, soundtrack; each figure's name, whether it is humanoid, its height and keyed parts with frames; the stage model, accessories (boards give their width and height; surfaces showing a screen list what they show: a camera item, a video with its start frame, speed and loop, a picture or a mirror) and camera items with their placement now (position in metres, rotation in degrees about X, Y and Z, scale and visibility, or a camera item's vertical field of view), what each item is attached to (a figure's bone, another item or one of its bones, or the world) and their key frames; camera keys, the camera cuts (from which frame the output shows a camera item, or the scene camera when `camera` is null) and the free view; the look's changed scene settings, lights, effect stack and edited figures with their key counts.

- Call it first, and again whenever the person may have changed the scene.
- Name figures exactly as given; a repeated model name reads `name (2)`.
