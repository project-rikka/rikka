# Rigging

- The shipped bodies are rigged. For your own, `rig.bone` from hips outwards, each with `at`, `parent` and `human`, then `rig.bind` to the bones around each area and `rig.smooth`.
- `rig.bind`: `body` copies the skin's weights and is right for all cloth; one bone for rigid things; several bones share by distance.
- Look at `weights` of the bones around a joint, then at the pose that bends it. Tears mean that neighbours hang on different bones: `rig.smooth` there. At most four bones hold a point; the steps see to it.
- Swinging parts: `rig.chain` along one ribbon, tail or lock; `rig.hang` all around a skirt; `shape.strands` with `bones` for hair. `stiffness` 0.5–1 for hair, 0.3–0.6 for cloth, more for thick things; `drag` 0.4 lively to 0.8 heavy; `gravity` 0–0.3.
- Colliders sit on the body: thighs and hips for skirts, head, chest and upper arms for hair. Chains take the near ones by themselves; set `colliders` to choose.

Poses turn bones from rest, around the model's axes: x to the figure's left, y up, z forwards. Bring the left arm down with `leftUpperArm` [0, 0, -70] and the right with [0, 0, 70]; raise the left thigh forwards with `leftUpperLeg` [-45, 0, 0]; bend a knee with [40, 0, 0]. `pose.standard` adds arms up, down and forwards, a step, sitting, legs apart, a twist and a bow. Add the poses the character will really take.

Morphs: `mesh.move` with `morph` shapes one from the resting mesh, and more moves add to it. Bind them with `expression.set`; `preset` makes an expression a VRM one (happy, angry, sad, relaxed, surprised, aa, ih, ou, ee, oh, blink, blinkLeft, blinkRight). A blink closes both lids to one line below the middle of the eye.
