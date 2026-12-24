+++
name = "Measure"

[params]
part = "The part to measure."
where = "Only these points, as in `{{edit_tool}}`."
sections = "Cuts across an axis: `at` a list of heights, or `count` even ones. Each gives the outline's extent and its length around."
points = "Lists points as id [x, y, z], up to 200."
rims = "Lists open rims with their middle, size and point count."
to = "Another part: how far this one lies above it, least and most, and where."
pose = "Measures in this pose instead of at rest, as the outfit of the part wears it, or the default outfit for a part of the body."
+++

Gives exact numbers: bounds, counts, and whatever is asked. To fit something around a body, take `sections` of `body/skin` where it goes; arms are cut too, as separate loops.
