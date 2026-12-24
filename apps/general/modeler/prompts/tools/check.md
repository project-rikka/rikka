+++
name = "Check"

[params]
parts = "Only these parts."
outfits = "Only these outfits; all when omitted."
poses = "Only these poses besides rest; every check pose when omitted."
+++

Looks for broken surfaces, holes, faces that cut through their own part, parts that sink into a lower layer, weights that tear, missing or stretched UV maps and settings without effect. Each finding names the place, how bad it is and the poses it shows in.

What is meant to be so is said with `part.set`: `overlaps`, `openings`, `crossings`.
