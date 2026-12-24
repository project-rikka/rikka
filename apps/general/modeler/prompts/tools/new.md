+++
name = "New"

[params]
path = "Absolute path ending in .rk3d where the model will live. It is written at once."
name = "The model's name."
body = "`female` or `male`: an anime body in a T-pose with skin, face, eyes, blinking and speech, but no hair or clothes. `none` starts empty."
kind = "`character`, or `prop` for things."
+++

Starts a model and answers like `{{model_tool}}`. The body has regions for each area (`chest`, `upper-legs`, `feet`, …) and check poses. Props need no bones.
