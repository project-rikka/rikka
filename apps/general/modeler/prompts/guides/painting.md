# Painting

A material's picture is a stack of layers worked out on the surface itself, in metres, by the GPU. Change any layer at any time; the picture is painted again. Nothing depends on the UV map except how fine texels are.

Order: finish the form, name regions, `uv.unwrap` each part (check with `{{view_tool}}` `checker`), then paint. Parts that share a material share one picture and one square, so give each large part a material of its own.

`material.set`: `toon` with `color`, `shade` for the shadow side and a thin `outline`, or `pbr` with `metallic` and `roughness`. Shadow colors are darker, more saturated and turned a little towards purple or red, never grey. The shadow picture is the painted one, tinted by `shade`.

`paint.layer` `content` and `mask` kinds. A mask lets the layer show where it is white:
- color {color}
- gradient {from, to, colors, round}: along a line in space, or outwards from `from`
- noise {size: [x, y, z], octaves, seed, colors}: patches this large; stretch one axis for fibres
- pattern {form: stripes|checks|dots, spacing: [across, up], share, first, second, origin, turn, softness, on_uv}
  Patterns run through space like grain through wood and look right from the front. For stripes that follow a skirt or sleeve set `on_uv`, with `spacing` as a share of the square, and keep the UV map its loft or tube came with: it runs straight along and around, where `uv.unwrap` lays a cone out as a fan.
- region {regions}: white on these regions; the best mask for panels and trims
- stroke {points, width, color, closed, softness}: a line over the surface, laid onto it; `width` may change along it
- shape {view: {from, center, width, height}, outline, line, closed, color, softness}: a drawing seen from a side; `outline` is [[x, y], …] in metres from the view's center, or {center, radii, angle}
- projection {reference} or {image, view}, with `hidden`, `most_angle`: a picture thrown onto the surface
- image {image, follows}: laid through the UV map; with `follows` it stays on the surface when the map changes
- drawing {}: an empty sheet the person draws on by hand. Layers told as "drawn by hand" are the person's work: put yours below or above them and leave them as they are unless asked
- surface {measure: openness|curvature|facing, direction, colors}: folds, edges, or what looks a way
- ramp {colors}, adjust {hue, saturation, brightness, contrast, invert}: change what lies below

`colors` are [share, color] pairs. A clear color such as `#00000000` leaves what lies below.

A good stack for cloth: base color; large soft noise at 5–8 % for life; `surface` openness, dark in folds, `multiply` at 30–50 %; `surface` curvature, light on edges, `soft-light` at 20–30 %; panels and trims by region; stitches and seams as strokes 1–2 mm wide; buttons and prints as shapes. For anime looks keep it calm: flat colors, one soft gradient towards hems or tips, crisp lines. Hair: a gradient from root to tip, fine noise stretched along the locks, a highlight band as a `gradient` mask around the crown.

Faces and eyes are painted already; change them with layers above, and `below` or `above` to restack. `paint.set` `size` 2048 for faces and hero pieces, 512 for small ones.
