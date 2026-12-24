+++
name = "Reference"

[params]
reference = "Its key: `front`, `side`. An existing one is hung anew."
path = "Absolute path of the picture; keeps the old one when omitted."
from = "The side it shows, as in `{{view_tool}}`; front when omitted."
anchors = "Two places in the picture and the places of the model they show: [{pixel: [x, y], at: [x, y, z]}, …], pixels from the top-left. Without them the drawing is fitted to the model's height."
remove = "Takes it down."
+++

Hangs a picture in front of the model at true scale, to compare with, to measure from and to project as paint. Use anchors whenever the drawing and the model do not reach equally high: eyes and soles are good ones.
