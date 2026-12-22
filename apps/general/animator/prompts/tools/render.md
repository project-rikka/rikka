+++
name = "Render"

[params]
frames = "Up to {{most_frames}} frames; the playhead's when omitted."
camera = "`film` through the camera motion (the free view when there is none), `view` through the person's view, or a placement: `target` with `eye`, or `yaw`, `elevation`, `distance`, plus `roll` and `fov`."
width = "Pixels along the longer side of each frame, 64–{{widest}}; 640 when omitted."
+++

Draws frames exactly as the stage renders them, physics and look included, and shows them to you and the person as one contact sheet read left to right, top to bottom. Several frames show a motion; one frame through several cameras compares shots.
