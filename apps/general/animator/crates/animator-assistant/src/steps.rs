use animator_body::{Expression, HandPreset, Side};
use animator_cloth::{Knob, PhysicsMode, preset_id};
use animator_fluid::{Aim, EmitterSetting, Preset as LiquidPreset};
use animator_motion::{GazeMode, Part, Tag};
use animator_refine::{Dial, Preset as RefinePreset};
use animator_sound::SoundSetting;
use animator_wind::WindSetting;
use rikka_assist_steps::kind::{
    choice, flag, integer, map, number, numbers, pair, text, text_or_integer, texts, triple,
};
use rikka_assist_steps::{Field, Op};
use rikka_model_core::PartSlot;
use rikka_physics_tailor::Preset;
use rikka_tool::{Schema, json};

use crate::vocabulary::side_name;

const fn field(name: &'static str, schema: fn() -> Schema) -> Field {
    Field::new(name, schema)
}

fn any() -> Schema {
    Schema::any()
}

fn curve() -> Schema {
    Schema::any_of([text(), numbers(4)])
}

fn side() -> Schema {
    choice(Side::BOTH.map(side_name))
}

fn bone() -> Schema {
    Schema::object()
        .param("figure", text())
        .param("bone", text())
        .closed()
}

fn bone_or_none() -> Schema {
    Schema::any_of([bone(), choice(["none"])])
}

fn settings<'a>(names: impl IntoIterator<Item = &'a str>) -> Schema {
    names
        .into_iter()
        .fold(Schema::object(), |settings, name| {
            settings.optional(name, number())
        })
        .closed()
}

fn feel() -> Schema {
    settings(Knob::ALL.map(Knob::id))
}

fn strengths() -> Schema {
    settings(Dial::ALL.map(Dial::name))
}

fn refine_preset() -> Schema {
    choice(RefinePreset::ALL.map(RefinePreset::name))
}

fn wind() -> Schema {
    settings(WindSetting::ALL.iter().map(|setting| setting.id()))
}

fn levels() -> Schema {
    settings(SoundSetting::ALL.iter().map(|setting| setting.id()))
}

fn emission() -> Schema {
    settings(
        EmitterSetting::ALL
            .iter()
            .filter(|setting| !matches!(setting, EmitterSetting::Launch | EmitterSetting::Target))
            .map(|setting| setting.id()),
    )
}

fn poses() -> Schema {
    let hips = Schema::object()
        .optional("position", triple())
        .optional("yaw", number())
        .optional("pitch", number())
        .optional("roll", number())
        .closed();
    let gaze = Schema::object()
        .optional("mode", choice(GazeMode::ALL.map(GazeMode::name)))
        .optional("target", triple())
        .optional("weight", number())
        .optional("headFollow", number())
        .optional("eyes", map(pair()))
        .closed();
    let hands = ["left", "right"]
        .into_iter()
        .fold(Schema::object(), |hands, hand| {
            hands.optional(hand, choice(HandPreset::ALL.map(HandPreset::name)))
        });
    let reach = ["leftHand", "rightHand", "leftFoot", "rightFoot"]
        .into_iter()
        .fold(Schema::object(), |reach, end| reach.optional(end, triple()));
    let pins = ["leftArm", "rightArm", "leftLeg", "rightLeg"]
        .into_iter()
        .fold(Schema::object(), |pins, limb| pins.optional(limb, flag()));
    let expressions = Expression::ALL
        .iter()
        .fold(Schema::object(), |expressions, expression| {
            expressions.optional(expression.name(), number())
        });
    let parts = Part::ALL
        .iter()
        .map(|part| part.name())
        .chain(["all"])
        .collect::<Vec<&str>>();
    Schema::array(
        Schema::object()
            .param("frame", integer())
            .optional("tag", choice(Tag::ALL.iter().map(|tag| tag.name())))
            .optional("rest", Schema::array(choice(parts)))
            .optional(
                "joints",
                map(map(number())).describe("degrees by joint, then bend, side or twist"),
            )
            .optional("hips", hips)
            .optional("hands", hands.closed())
            .optional("reach", reach.closed())
            .optional("pins", pins.closed())
            .optional("gaze", gaze)
            .optional("expressions", expressions.closed())
            .optional(
                "morphs",
                map(number()).describe("the model's own morphs, 0–1"),
            )
            .closed(),
    )
}

fn placements() -> Schema {
    Schema::array(
        placement()
            .param("frame", integer())
            .optional("curve", curve()),
    )
}

pub(crate) fn placement() -> Schema {
    Schema::object()
        .param("target", triple())
        .optional("eye", triple())
        .optional("yaw", number())
        .optional("elevation", number())
        .optional("distance", number())
        .optional("roll", number())
        .optional("fov", number())
        .closed()
}

fn pieces() -> Schema {
    Schema::array(
        Schema::object()
            .param("piece", text())
            .optional("preset", choice(Preset::ALL.map(preset_id)))
            .optional("enabled", flag())
            .optional("feel", feel())
            .optional("reset", flag())
            .closed(),
    )
}

fn bone_keys() -> Schema {
    Schema::array(
        Schema::object()
            .param("frame", integer())
            .param("bone", text())
            .optional("move", triple())
            .optional("turn", triple())
            .optional("curve", curve())
            .closed(),
    )
}

fn graph_edits() -> Schema {
    let end = || {
        Schema::raw(json!({
            "type": "array",
            "items": { "type": ["integer", "string"] },
            "minItems": 2,
            "maxItems": 2,
        }))
    };
    Schema::array(Schema::any_of([
        Schema::object()
            .param("add", any().describe("a node kind, \"world.light\""))
            .optional("name", text())
            .optional("at", pair())
            .optional("values", Schema::raw(json!({ "type": "object" })))
            .closed(),
        Schema::object().param("remove", text_or_integer()).closed(),
        Schema::object()
            .param("connect", end().describe("[node, output]"))
            .param("to", end().describe("[node, input]"))
            .closed(),
        Schema::object()
            .param("disconnect", end().describe("[node, input]"))
            .optional("from", end())
            .closed(),
        Schema::object()
            .param("set", end().describe("[node, input]"))
            .param("value", any())
            .closed(),
        Schema::object().param("unset", end()).closed(),
    ]))
}

fn additions() -> Schema {
    Schema::array(
        Schema::object()
            .param("name", text())
            .optional("preset", text())
            .closed(),
    )
}

fn renames() -> Schema {
    Schema::array(
        Schema::object()
            .param("from", text())
            .param("to", text())
            .closed(),
    )
}

fn assignments() -> Schema {
    Schema::array(
        Schema::object()
            .param("figure", text())
            .param(
                "slots",
                any().describe("\"all\", \"class:<class>\" or a list of indices and names"),
            )
            .param(
                "material",
                Schema::raw(json!({ "type": ["string", "null"] }))
                    .describe("a graph, \"preset:<key>\", or null for the imported one"),
            )
            .optional("unique", flag())
            .closed(),
    )
}

fn slot_values() -> Schema {
    Schema::array(
        Schema::object()
            .param("figure", text())
            .param("slot", text_or_integer())
            .param("parameter", text())
            .param("value", any())
            .closed(),
    )
}

fn look_target() -> Schema {
    Schema::raw(json!({ "type": "object" })).describe(
        "{graph, node, port} for a socket, {figure, slot, parameter} for a slot parameter",
    )
}

fn look_keys() -> Schema {
    Schema::array(
        Schema::object()
            .param("target", look_target())
            .param("frame", integer())
            .optional("value", any())
            .optional("curve", curve())
            .closed(),
    )
}

fn look_unkeys() -> Schema {
    Schema::array(
        Schema::object()
            .param("target", look_target())
            .optional("frame", integer())
            .closed(),
    )
}

fn starter() -> Schema {
    choice(["bare", "cinematic"])
}

fn wind_keys() -> Schema {
    Schema::array(
        Schema::object()
            .param("frame", integer())
            .param("values", wind())
            .optional("curve", curve())
            .closed(),
    )
}

fn attenuation() -> Schema {
    Schema::object()
        .optional("model", choice(["inverse", "linear", "exponential"]))
        .optional("reference", number())
        .optional("maximum", number())
        .optional("rolloff", number())
        .closed()
}

const FIGURE: Field = field("figure", text).needed();
const SUBJECT: Field = field("subject", text).needed();
const FRAME: Field = field("frame", integer);
const CURVE: Field = field("curve", curve);
const NAME: Field = field("name", text);
const ITEM: Field = field("item", text).needed();
const TRACK: Field = field("track", text_or_integer).needed();
const CLIP: Field = field("clip", integer).needed();
const AT: Field = field("at", number);
const EDGE: Field = field("edge", || choice(["start", "end"])).needed();
const LANES: [Field; 3] = [
    field("lanes", || Schema::array(any())),
    field("from", integer),
    field("to", integer),
];
const PLACE: [Field; 2] = [field("position", triple), field("rotation", triple)];
const BOARD: [Field; 2] = [field("width", number), field("height", number)];
const LIQUID: [Field; 13] = [
    field("shape", || {
        choice(["stream", "shower", "drip", "blob", "surface"])
    }),
    field("figure", text).about("whose skin a surface weeps from"),
    field("preset", || choice(LiquidPreset::ALL.map(LiquidPreset::id))),
    field("aim", || choice(Aim::ALL.map(Aim::id))),
    field("launch", triple),
    field("launch_on", bone_or_none),
    field("target", triple),
    field("target_on", bone_or_none),
    field("size", number).about("of a blob, m"),
    field("start", integer),
    field("length", integer),
    field("values", emission),
    FRAME,
];

pub(crate) static STEPS: &[Op] = &[
    Op::new(
        "figure.pose",
        "Keys poses on a humanoid figure; read the `posing` guide first.",
        &[&[FIGURE, field("keys", poses).needed()]],
    ),
    Op::new(
        "figure.cloth",
        "How cloth, hair and physics move; see the `cloth` guide.",
        &[&[
            FIGURE,
            field("physics", || choice(PhysicsMode::ALL.map(PhysicsMode::id))),
            field("gravity", number),
            field("feel", feel),
            field("pieces", pieces),
        ]],
    ),
    Op::new(
        "figure.outfit",
        "Shows or hides garments from `frame` on, or throughout.",
        &[&[
            field("subject", text).needed(),
            field("parts", || {
                Schema::array(choice(PartSlot::ALL.map(PartSlot::id)))
            }),
            field("materials", texts),
            field("shown", flag).needed(),
            FRAME,
        ]],
    ),
    Op::new(
        "figure.take_off",
        "Takes garments off, or copies them, as an item that hangs, lies or falls.",
        &[&[
            FIGURE,
            field("parts", || {
                Schema::array(choice(PartSlot::ALL.map(PartSlot::id)))
            }),
            field("materials", texts),
            field("how", || choice(["hang", "lay", "drop"])).needed(),
            field("on", text).about("the item that holds it; without it, `lay` uses the floor"),
            field("copy", flag).about("true leaves the figure dressed"),
            NAME,
            FRAME,
        ]],
    ),
    Op::new(
        "figure.parent",
        "Lets a bone (the whole figure) ride another figure's bone from `frame` on.",
        &[&[
            FIGURE,
            field("bone", text),
            field("to", || Schema::any_of([bone(), choice(["ground", "own"])])).needed(),
            FRAME,
        ]],
    ),
    Op::new(
        "figure.hold",
        "A hand grips cloth from `from` until `until`.",
        &[&[
            FIGURE,
            field("hand", side).needed(),
            field("garment", text).needed().about("a material name"),
            field("worn_by", text),
            field("at", triple)
                .needed()
                .about("0–1 within the garment: across to the figure's left, up, front"),
            field("reach", number),
            field("from", integer),
            field("until", integer),
            field("ease", integer),
        ]],
    ),
    Op::new(
        "figure.release",
        "A hand lets go of what it holds.",
        &[&[FIGURE, field("hand", side).needed(), FRAME]],
    ),
    Op::new(
        "bones.key",
        "Keys bones of a stage, accessory or figure directly.",
        &[&[SUBJECT, field("keys", bone_keys).needed()]],
    ),
    Op::new(
        "motion.refine",
        "Rewrites a figure's whole body motion to move like a person.",
        &[&[
            FIGURE,
            field("preset", refine_preset).about("\"natural\" if omitted"),
            field("strengths", strengths).about("0–1 over the preset; size and snap 0–2, 1 as is"),
            field("fits", flag).about("moves limbs out of the body"),
        ]],
    ),
    Op::new(
        "motion.clear",
        "Removes every key of a subject.",
        &[&[SUBJECT]],
    ),
    Op::new(
        "camera.key",
        "Keys the camera by `target` with `eye`, or `yaw`, `elevation`, `distance`.",
        &[&[field("keys", placements).needed()]],
    ),
    Op::new(
        "camera.follow",
        "The camera rides a bone from `frame` on.",
        &[&[field("bone", bone_or_none).needed(), FRAME]],
    ),
    Op::new(
        "camera.cut",
        "The output shows a camera item, or \"scene\", from `frame` on.",
        &[&[field("camera", text).needed(), FRAME]],
    ),
    Op::new("keys.delete", "", &[&[SUBJECT], &LANES]),
    Op::new(
        "keys.shift",
        "",
        &[&[SUBJECT, field("by", integer).needed()], &LANES],
    ),
    Op::new(
        "keys.copy",
        "Copies keys so the first lands `at`, on `onto` when given.",
        &[
            &[SUBJECT, field("at", integer).needed(), field("onto", text)],
            &LANES,
        ],
    ),
    Op::new(
        "keys.curve",
        "",
        &[&[SUBJECT, field("curve", curve).needed()], &LANES],
    ),
    Op::new(
        "keys.tag",
        "",
        &[
            &[
                SUBJECT,
                field("tag", || choice(Tag::ALL.iter().map(|tag| tag.name()))).needed(),
            ],
            &LANES,
        ],
    ),
    Op::new(
        "look.graph",
        "Edits one node graph in order; see the `look` guide.",
        &[&[
            field("graph", text).needed(),
            field("edits", graph_edits).needed(),
        ]],
    ),
    Op::new(
        "look.materials",
        "Adds, removes, renames, assigns, then sets values.",
        &[&[
            field("add", additions),
            field("remove", texts),
            field("rename", renames),
            field("assign", assignments),
            field("values", slot_values),
        ]],
    ),
    Op::new(
        "look.key",
        "Removes, then lays keys on sockets and slot parameters.",
        &[&[field("set", look_keys), field("remove", look_unkeys)]],
    ),
    Op::new(
        "look.reset",
        "Replaces the world or composite graph with a starter.",
        &[&[field("world", starter), field("composite", starter)]],
    ),
    Op::new(
        "wind.set",
        "Clears settings, sets resting values, then lays keys.",
        &[&[
            field("resting", wind),
            field("keys", wind_keys),
            field("clear", texts),
        ]],
    ),
    Op::new(
        "sound.rendering",
        "",
        &[&[field("rendering", || choice(["headphones", "speakers"])).needed()]],
    ),
    Op::new("sound.add_track", "", &[&[NAME, field("file", text), AT]]),
    Op::new(
        "sound.set_track",
        "",
        &[&[
            TRACK,
            NAME,
            field("muted", flag),
            field("solo", flag),
            field("mode", || choice(["stereo", "spatial"])),
            field("source", || Schema::raw(json!({ "type": "object" }))),
            field("attenuation", attenuation),
        ]],
    ),
    Op::new("sound.remove_track", "", &[&[TRACK]]),
    Op::new(
        "sound.add_clip",
        "",
        &[&[TRACK, field("file", text).needed(), AT.needed()]],
    ),
    Op::new(
        "sound.move_clip",
        "",
        &[&[CLIP, AT.needed(), field("track", text_or_integer)]],
    ),
    Op::new("sound.trim_clip", "", &[&[CLIP, EDGE, AT.needed()]]),
    Op::new("sound.split_clip", "", &[&[CLIP, AT.needed()]]),
    Op::new("sound.remove_clip", "", &[&[CLIP]]),
    Op::new(
        "sound.fade",
        "",
        &[&[
            CLIP,
            EDGE,
            field("length", number).needed(),
            field("shape", text),
        ]],
    ),
    Op::new(
        "sound.clip_gain",
        "",
        &[&[CLIP, field("gain_db", number).needed()]],
    ),
    Op::new(
        "sound.levels",
        "Resting levels, used where a setting has no keys.",
        &[&[TRACK, field("values", levels).needed()]],
    ),
    Op::new(
        "sound.key",
        "",
        &[&[
            TRACK,
            FRAME.needed(),
            field("values", levels).needed(),
            CURVE,
        ]],
    ),
    Op::new(
        "sound.clear_keys",
        "",
        &[&[TRACK, field("settings", texts).needed()]],
    ),
    Op::new(
        "item.add_camera",
        "A camera on the stage, looking down its −Z.",
        &[&[NAME.needed(), field("fov", number)], &PLACE],
    ),
    Op::new(
        "item.add_board",
        "A flat board standing on its bottom edge, facing +Z.",
        &[&[NAME.needed()], &BOARD, &PLACE],
    ),
    Op::new(
        "item.set",
        "Places the stage or an item: at rest, or keyed at `frame`.",
        &[
            &[ITEM],
            &PLACE,
            &[
                field("scale", number),
                field("visible", flag),
                field("fov", number),
                FRAME,
                CURVE,
                NAME,
            ],
            &BOARD,
        ],
    ),
    Op::new(
        "item.attach",
        "Fixes an item to a bone, a hand's palm, another item or the \"world\".",
        &[&[
            ITEM,
            field("to", || {
                Schema::any_of([
                    bone(),
                    Schema::object()
                        .param("figure", text())
                        .param("hand", side())
                        .closed(),
                    Schema::object()
                        .param("item", text())
                        .optional("bone", text())
                        .closed(),
                    choice(["world"]),
                ])
            })
            .needed(),
            FRAME,
        ]],
    ),
    Op::new(
        "item.screen",
        "Shows a camera, video, picture or mirror on an item's surface.",
        &[&[
            ITEM,
            field("surface", text).about("a material name"),
            field("camera", text),
            field("video", text),
            field("picture", text),
            field("mirror", flag),
            field("off", flag),
            field("start", integer),
            field("speed", number),
            field("loop", flag),
            field("fit", || choice(["fill", "fit", "stretch"])),
            field("brightness", number),
        ]],
    ),
    Op::new("item.remove", "Removes the stage or an item.", &[&[ITEM]]),
    Op::new(
        "liquid.add",
        "A liquid emitter; see the `items` guide.",
        &[&[NAME.needed()], &LIQUID],
    ),
    Op::new(
        "liquid.set",
        "Changes the given fields; with `frame`, keys `launch`, `target` and `values`.",
        &[&[field("liquid", text).needed()], &LIQUID, &[CURVE]],
    ),
    Op::new("liquid.remove", "", &[&[field("liquid", text).needed()]]),
    Op::new(
        "output.size",
        "The picture size in pixels.",
        &[&[
            field("width", integer).needed(),
            field("height", integer).needed(),
        ]],
    ),
];
