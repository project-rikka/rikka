# Drawing

- Keep work editable: change an object with `object.set` instead of drawing over it. Objects stay movable on any layer, even the Background, until rasterized; saving writes them as pixels.
- Build back to front: backdrop, large shapes, details, text last. One named layer per idea.
- `draw.path` for clean shapes and curves, `draw.brush` for organic marks, `draw.gradient` for skies and light, `draw.bucket` for flat regions.
- Give every `draw` step its colors. Brushes default to 20 px at full hardness, opacity and flow; floods to `tolerance` 50 on contiguous pixels.
- Text: find a family with `{{fonts_tool}}`; `weight` 400 is regular, 700 bold; `\n` breaks lines; `wrap` is the box width. Center a label in a button with `inside` the button's rect.
- Place a logo or photo with `layer.place`: `contain` fills the rect as far as proportions allow, `cover` fills it and cuts what sticks out, `stretch` ignores proportions. Arrange it afterwards with `layer.transform`.

A button in one call:
`[{"op": "layer.new", "name": "Button"}, {"op": "draw.rectangle", "rect": [80, 330, 300, 80], "radius": 16, "fill": "#f97316"}, {"op": "draw.text", "text": "Read more", "size": 36, "color": "#ffffff", "inside": [80, 330, 300, 80]}]`
