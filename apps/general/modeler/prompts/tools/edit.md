+++
name = "Edit"

[params]
name = "The history entry, in the person's language: \"Pleated skirt\"."
steps = "In order; each sees what the earlier ones did."
view = "true, or any parameters of `{{view_tool}}`, to show the result in the reply."
+++

Changes the model as one undo step: all steps land, or none and the reply says what is wrong with each. The reply tells what changed and which problems are new.

`where` picks points and faces of a part. A name is a region. An object's fields must all hold:
- `region`, `material`, `faces` or `points` (ids), `box` [[low], [high]], `ball` [x, y, z, radius], `side` left, right or middle
- `bone` with weight `over` 0.5; `facing` a direction `within` 45 degrees
- `piece` the connected piece at a place; `rim` the open rim nearest to a place
- `grow` rings outwards, or inwards when negative; `except` another `where`

A list means any of its members. Without `where`, everything.

- Shape steps make the part if it is new, and add to it if not. `slot` ({{slots}}) decides layer and weights unless told: hair follows the head, clothes copy the body's weights.
- Ids of points and faces last through edits; removed ones never return.
- Name areas with `mesh.region` while they are easy to pick. Later steps, paint and UV charts use the names.
- `mirror` works across x = 0.
