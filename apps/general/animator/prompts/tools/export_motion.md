+++
name = "ExportMotion"

[params]
subject = "A figure's name, `camera`, `look`, `wind`, `stage`, an accessory's, liquid's or sound track's name, or `scene` for the whole scene."
format = "File format: {{export_formats}}."
path = "Absolute path of the file to write; the format's extension is added when missing."
meshes = "For glb, gltf and fbx of a figure, the stage, an accessory or the scene: write the models' meshes with their skeletons. Off by default."
+++

Writes one subject's motion, or the whole scene, to a file as the viewport plays it, and answers where it was written with any notes about what the format could not keep. A format that cannot hold the subject is refused with the reason.

- `rmotion` holds any single subject exactly and reloads into Animator; it cannot hold `scene` (SaveScene keeps the scene).
- `glb`, `gltf` and `fbx` hold every subject except sound tracks: figures, the camera, the stage and accessories (placement, bones, morphs, visibility), the look's lights (glTF punctual lights, FBX lights), liquids and wind (empty nodes whose placement and orientation move, with their settings as custom properties), and `scene` with all of them in one file and one animation.
- `vmd` holds figures (a figure that is not PMX is retargeted onto the standard MMD bones and needs a humanoid figure), the camera, a PMX stage or accessory, and the look's leading light.
- `bvh` holds the skeletons of figures, the stage and accessories; `vrma` holds humanoid ones only.
- Sound tracks are kept only as `rmotion`.
