+++
name = "View"

[params]
from = "One or more of front, back, left, right, top, bottom, quarter, or {yaw, pitch} in degrees; yaw 90 looks at the figure's left. Front, quarter and back when omitted."
mode = "`shaded` as it will look; `clay` form; `wire` edges; `parts` a color each; `facing` red where a face shows its inside; `checker` UV map; `weights` of `bone`, blue to red."
bone = "The bone `weights` shows."
parts = "Shows only these, whole."
outfit = "The outfit to wear, or `body` for none; the default outfit when omitted."
pose = "A pose by key."
at = "The place in the middle; the whole model when omitted."
height = "What the picture shows from bottom to top, in metres, to look closer."
grid = "Lines at round coordinates: true, or the step in metres."
reference = "A reference by key, looked at from its own side unless `from` is given."
opacity = "How strongly the reference covers the model, 0–1; 0.5 when omitted."
compare = "Compares outlines with `reference`: red where only the model is, blue where only the picture is, and widths in metres at many heights."
width = "Pixels of the whole picture's longer side, 256–1568; 1200 when omitted."
uv = "Shows this material's picture with its UV map instead of the model."
slot = "Which picture of the material `uv` shows; base-color when omitted."
+++

Shows the model without perspective, so distances can be read off. The reply gives the scale and the middle of each view.
