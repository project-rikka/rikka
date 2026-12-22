+++
name = "Export"

[params]
target = "`video` (.mp4, .mov, .mkv), `picture` (.png), `sound` (.wav, .m4a) or `motion`."
path = "Absolute path of the file to write, its extension choosing the container. An existing file is replaced."
from = "First frame of a video or sound; 0 when omitted."
to = "Last frame; the scene's last when omitted."
fps = "23.976, 24, 25, 29.97, 30, 50, 59.94 or 60; the person's last choice when omitted."
quality = "1–100; the person's last choice when omitted."
projection = "`standard`, or a VR video: `360`, `360-3d`, `vr180`."
sound = "Write the sound tracks into the video; the person's last choice when omitted."
frame = "The frame a picture shows; the playhead's when omitted."
camera = "What a picture films, as in Render; `film` when omitted."
subject = "For motion: a subject by name, or `scene` for all of them in one file."
format = "For motion: {{export_formats}}."
meshes = "For motion as glb, gltf or fbx: write the models too."
+++

Writes a file while the person watches the progress, and answers once it is done.

- `rmotion` holds any one subject exactly and reloads into Animator. `glb`, `gltf` and `fbx` hold everything but sound, `scene` included. `vmd` holds figures, the camera, a PMX stage or accessory and the leading light. `bvh` holds skeletons, `vrma` humanoid ones. A format that cannot hold the subject is refused with the reason.
