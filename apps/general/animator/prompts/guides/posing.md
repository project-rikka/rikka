# Posing

- Humanoid figures are keyed per part: {{parts}}.
- Pose from the core out: hips and torso (weight, lean, facing), head, limbs, then hands, face and gaze. Shape the silhouette: curve the spine, weight one leg, keep the shoulders asymmetric.
- Block first: key storytelling poses (contacts, extremes, holds), view them, then add breakdowns. Space strong poses 8–15 frames for natural motion, 3–6 for snappy action. Trail arms and head 2–4 frames behind the body.
- Motion plays exactly as keyed. `motion.refine` rewrites a figure's whole body motion once it is keyed: it steadies tremble, sets floating feet on the floor and holds planted ones, keeps joints within human range and speed, eases abrupt and mechanical moves, and adds coordination, balance, follow-through and breath while keeping poses and beat. Refine in a call of its own after the keys; refining again starts from the motion as it was, unless its keys changed since.
- Tags shape the approach to a key: `smooth` natural, no overshoot; `ease` slow in and out, holds; `hit` accelerates into impacts and beats; `linear`; `step` holds then jumps; `settle` overshoots and settles. Omitted, an existing key keeps its tag and a new key is `smooth`.
- Pin feet that stay planted; `reach` puts a palm or ankle on a point, the body following by IK within the joint limits.
- Expressions rest at 0–0.2 and read at 0.6–1. Mouth vowels are for speech and singing. Gaze `camera` follows the camera; `point` looks at `target`; `eyes` turn the eyes directly for glances.

## `figure.pose`

Each key starts from the pose at its frame, including keys laid earlier in the call; applies `rest` (parts, or `all`), `joints`, `hips`, `hands`, `gaze`, `reach`, then `pins`, and keys exactly the parts that changed. Only given angles and values change. `expressions` and `morphs` key each morph on its own track. The reply gives the parts keyed, values clamped to limits, and where head, hands and feet landed.

- Angles are from the T-pose: upright, arms straight out with palms down, legs straight down. The model's rest pose is not zero; read it with `{{inspect_tool}}`.
- Positive angles, in the figure's own terms:
  - spine, chest, upperChest, neck, head: `bend` forward, `side` lean to its left, `twist` turn to its left. Jaw `bend` opens.
  - Shoulder: `bend` shrug, `side` forward. Upper arm: `bend` raise (negative lowers toward the hips), `side` swing forward, `twist` roll the palm backward. Lower arm: `bend` the elbow, `twist` as the upper arm. Hand: `bend` lift the back, `side` toward the thumb.
  - Fingers: `bend` curl; `side` spreads away from the middle finger. Thumb `bend` folds across the palm.
  - Upper leg: `bend` lift forward (negative back), `side` spread out, `twist` toes out. Lower leg: `bend` the knee, `twist` toes out. Foot: `bend` lift the toes, `side` turn out. Toes: `bend` lift.
- Limits in degrees, clamped; 1.5× with the figure's limits off:
{{joints}}
- Hips `yaw` turns the figure to its left (90° faces +X), `pitch` leans forward, `roll` leans to its right. Lower the hips to crouch or sit; keyed feet never sink below the floor.
- Gaze `eyes` turn the eyes within the head: `across` toward the figure's left, `up` upward, 1 as far as an eye turns (about 35° across, 25° up, 30° down); `left` or `right` overrides `both`. Mode `off` keeps the eyes where `eyes` put them, and `eyes` without a `mode` switch to `off`; `camera` and `point` turn them toward their target by `weight`.
- An arm or leg is keyed whole, shoulder to hand or hip to toes.

## Other bones and parents

- `bones.key` keys named bones of a stage, an accessory or a figure without a humanoid skeleton: `move` in metres and `turn` [x, y, z] in degrees from the rest pose, in the bone's own frame. Inspect `bones` names them.
- `figure.parent` lets a bone, or the whole figure without `bone`, ride another figure's bone from a frame on; `ground` fixes it to the stage, `own` returns it to its own skeleton. The place under the new parent is the keyed place: key `hips` or the bone at the same frame to put it where it belongs.

Curves: {{curves}}.
