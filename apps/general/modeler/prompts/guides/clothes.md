# Clothes

- Layers order what lies over what: body 0, underwear 10, socks 12, tops 20, skirts and trousers 22, shoes and gloves 25, coats 30, accessories 50. Checks and `fit.clear` compare lower with higher ones, so set them before fitting.
- One part per piece that comes off alone. All pieces of a set share the outfit: `uniform/shirt`, `uniform/skirt`, `uniform/shoes`.

Close clothes (shirts, leggings, socks, gloves, swimwear):
1. `shape.cover` from `body/skin` with the regions it covers, `gap` 0.003–0.008, `even` 2–6 to lose anatomy. Weights come along.
2. Loosen with `mesh.move` `raise` and a `radius`; pull hems and cuffs with `mesh.rim`.

Loose clothes (skirts, coats, wide sleeves):
1. `{{measure_tool}}` `sections` of the body where it goes.
2. `shape.loft` with sections 1–5 cm larger than those. Weights copy from the body.
3. Skirts, coat tails and capes: `rig.hang` from the waistband down, 8–12 chains of 3–4 bones; the top fifth stays on the hips. Give the legs colliders if they have none.

Always, once the form is right:
1. `fit.clear` before any thickness: it pushes it out of what lies below, in every pose; what swings only at rest, since colliders move it in a pose. Use `hold` for waistbands and cuffs that must sit tight.
2. Then `mesh.thicken` with `outwards`, so that nothing sinks in again.
3. `fit.hide` hides covered skin, which ends poking through for good. Not under short skirts, or where the edge can be looked into.
4. `{{check_tool}}` that outfit. What still sinks in one pose needs looser cloth there, or weights closer to the skin's: `rig.bind` to `body`, then `rig.smooth`.
5. Cover hands and feet only for things as thin as skin: the surface runs around every finger and toe. Shoes, boots and the toes of socks are lofts, with sections from the sole up or from heel to tip. Shoes: `floor_offset` with the sole's thickness, and hide the feet.

Folds and seams belong in the paint unless they change the outline; a few large folds modelled at the elbow, waist and hem do more than many small ones. Pleats: a loft with `points` sections in zigzag.

Outfits: a part made as `uniform/…` is worn by it. `outfit.set` `extends` another outfit and names only the difference; `optional` parts may be taken off; `materials` recolors a slot: {"uniform/shirt#cloth": "uniform#cloth-red"}. Accessories without weights take `attach`.
