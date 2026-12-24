use rikka_assist_steps::kind::{
    choice, flag, integer, number, object, points as pairs, text, texts, triple,
};
use rikka_assist_steps::{Field, Op};
use rikka_tool::Schema;

use crate::kind::{
    along, number_map, number_or_triple, part_slot, places, text_or_texts, texture_slot, wanted,
};

const fn field(name: &'static str, schema: fn() -> Schema) -> Field {
    Field::new(name, schema)
}

fn ends() -> Schema {
    choice(["open", "grid", "fan", "polygon"])
}

fn objects() -> Schema {
    Schema::array(object())
}

fn index_lists() -> Schema {
    Schema::array(Schema::array(integer()))
}

const PART: Field = field("part", text).needed();
const WHERE: Field = field("where", wanted);
const AT: Field = field("at", triple).needed();
const TURN: Field = field("turn", triple).about("degrees around x, y, z");
const SIDES: Field = field("sides", integer);
const ROWS: Field = field("rows", integer);
const START: Field = field("start", ends).about("open");
const END: Field = field("end", ends).about("open");
const MATERIAL: Field = field("material", text).needed();
const OWNER: Field = field("owner", text).about("body, or an outfit");
const NAME: Field = field("name", text);
const REGION: Field = field("region", text);
const MODIFIER: Field = field("modifier", text);

const ATTACH: [Field; 6] = [
    field("slot", part_slot),
    field("layer", integer),
    field("material", text),
    REGION,
    field("bind", text_or_texts).about("`body`, a bone, several bones, or `none`"),
    field("mirror", flag).about("adds the other side too"),
];

const GROW: [Field; 5] = [
    field("by", triple),
    field("height", number).about("along the normals, instead of `by`"),
    field("steps", integer),
    field("scale", number),
    TURN,
];

const SWING: [Field; 5] = [
    field("stiffness", number).about("0–4, 1"),
    field("drag", number).about("0–1, 0.5"),
    field("gravity", number).about("0–4, 0.1"),
    field("radius", number).about("metres, 0.02"),
    field("colliders", texts).about("the near ones"),
];

pub(crate) static STEPS: &[Op] = &[
    Op::new(
        "shape.loft",
        "Skin over sections: each {at, width, depth, roundness, turn} or {points: [[x, y, z], …]}. Width 0 makes a tip.",
        &[
            &[
                PART,
                field("sections", objects).needed(),
                ROWS.about("total rows, smoothly between the sections"),
                SIDES.about("24"),
                START,
                END,
                field("open", flag).about("sections are open lines, not rings"),
            ],
            &ATTACH,
        ],
    ),
    Op::new(
        "shape.tube",
        "Sweeps a ring along a smooth path.",
        &[
            &[
                PART,
                field("path", places).needed(),
                field("width", along)
                    .needed()
                    .about("or values from start to end"),
                field("depth", along),
                field("roundness", number).about("2 ellipse, more is boxier"),
                field("up", triple).about("where depth points at the start"),
                ROWS,
                SIDES.about("8"),
                field("closed", flag),
                START,
                END,
            ],
            &ATTACH,
        ],
    ),
    Op::new(
        "shape.revolve",
        "Turns an outline of [radius, height] around the upright axis.",
        &[
            &[
                PART,
                field("outline", pairs).needed(),
                field("at", triple),
                TURN,
                SIDES.about("24"),
                field("closed", flag),
            ],
            &ATTACH,
        ],
    ),
    Op::new(
        "shape.box",
        "",
        &[
            &[
                PART,
                AT.about("middle"),
                field("size", triple).needed(),
                TURN,
                field("round", number).about("edge radius"),
                field("segments", integer),
            ],
            &ATTACH,
        ],
    ),
    Op::new(
        "shape.ball",
        "",
        &[
            &[
                PART,
                AT.about("middle"),
                field("size", triple).needed(),
                TURN,
                SIDES.about("24"),
            ],
            &ATTACH,
        ],
    ),
    Op::new(
        "shape.plate",
        "A flat outline of [x, y] with a thickness along z: badges, buckles, blades.",
        &[
            &[
                PART,
                field("outline", pairs).needed(),
                AT,
                TURN,
                field("thickness", number).needed(),
                field("round", number),
                field("segments", integer),
            ],
            &ATTACH,
        ],
    ),
    Op::new(
        "shape.strands",
        "Hair locks: strands of {path, width, depth, up} from the root to the tip.",
        &[
            &[
                PART,
                field("strands", objects).needed(),
                field("width", along),
                field("depth", along),
                ROWS.about("10"),
                SIDES.about("6"),
                field("bones", integer).about("swinging bones per strand"),
                field("root", text).about("head"),
            ],
            &ATTACH,
        ],
    ),
    Op::new(
        "shape.mesh",
        "Your own points and faces, counter-clockwise from outside.",
        &[
            &[
                PART,
                field("points", places).needed(),
                field("faces", index_lists).needed(),
            ],
            &ATTACH,
        ],
    ),
    Op::new(
        "shape.cover",
        "Lifts the surface of another part, with its weights: the best start for close clothes.",
        &[
            &[
                PART,
                field("from", text).needed(),
                WHERE,
                field("gap", number).about("0.004"),
                field("even", integer).about("smoothing rounds"),
            ],
            &ATTACH,
        ],
    ),
    Op::new(
        "shape.repeat",
        "Repeats faces, each copy moved on from the last.",
        &[&[
            PART,
            WHERE,
            field("count", integer).needed().about("with the original"),
            field("by", triple),
            TURN,
            field("around", triple),
            field("scale", number_or_triple),
        ]],
    ),
    Op::new(
        "shape.combine",
        "Joins, cuts or intersects two closed parts.",
        &[&[
            PART,
            field("with", text).needed(),
            field("how", || choice(["union", "subtract", "intersect"])).needed(),
            field("keep", flag).about("keeps the other part"),
        ]],
    ),
    Op::new(
        "mesh.move",
        "Moves, turns and scales points; with `radius` softly. With `morph` it shapes that morph instead.",
        &[&[
            PART,
            WHERE,
            field("by", triple),
            TURN,
            field("scale", number_or_triple),
            field("around", triple).about("the middle"),
            field("raise", number).about("along the normals"),
            field("radius", number),
            field("falloff", || choice(["smooth", "linear", "sharp", "round"])),
            field("mirror", flag).about("the other side too"),
            field("morph", text),
        ]],
    ),
    Op::new(
        "mesh.points",
        "Sets points as [id, x, y, z].",
        &[&[
            PART,
            field("points", || {
                Schema::array(rikka_assist_steps::kind::numbers(4))
            })
            .needed(),
        ]],
    ),
    Op::new(
        "mesh.pin",
        "Bends the surface so that places `at` reach `to`, keeping its form.",
        &[&[
            PART,
            field("pins", objects).needed().about("{at, to}"),
            field("hold", wanted).about("stays where it is"),
            field("radius", number).about("nothing farther moves"),
        ]],
    ),
    Op::new(
        "mesh.smooth",
        "",
        &[&[
            PART,
            WHERE,
            field("strength", number).about("0–1, 0.5"),
            field("times", integer).about("5"),
            field("along_surface", flag).about("evens faces, keeps the form"),
        ]],
    ),
    Op::new(
        "mesh.extrude",
        "",
        &[
            &[
                PART,
                WHERE.needed(),
                field("each", flag).about("every face alone"),
            ],
            &GROW,
        ],
    ),
    Op::new(
        "mesh.inset",
        "",
        &[&[
            PART,
            WHERE.needed(),
            field("width", number).needed(),
            field("depth", number),
            field("each", flag),
        ]],
    ),
    Op::new(
        "mesh.rim",
        "Grows the open rim nearest to `at`.",
        &[&[PART, AT, REGION], &GROW],
    ),
    Op::new(
        "mesh.fill",
        "Closes the open rim nearest to `at`.",
        &[&[
            PART,
            AT,
            field("how", || choice(["grid", "fan", "polygon"])),
        ]],
    ),
    Op::new(
        "mesh.bridge",
        "Joins the rims nearest to `from` and `to`.",
        &[&[
            PART,
            field("from", triple).needed(),
            field("to", triple).needed(),
            field("segments", integer),
        ]],
    ),
    Op::new(
        "mesh.cut",
        "Loop cuts across the edge near `at` that runs `along`.",
        &[&[
            PART,
            AT,
            field("along", triple).needed(),
            field("count", integer),
            field("share", number).about("where along the edge, 0–1"),
        ]],
    ),
    Op::new(
        "mesh.bevel",
        "Rounds edges sharper than `angle` (30).",
        &[&[
            PART,
            WHERE,
            field("width", number).needed(),
            field("segments", integer),
            field("angle", number),
        ]],
    ),
    Op::new(
        "mesh.subdivide",
        "Smooth subdivision; `simple` only splits.",
        &[&[PART, field("levels", integer), field("simple", flag)]],
    ),
    Op::new(
        "mesh.thicken",
        "Gives a sheet a thickness, inwards unless `outwards`.",
        &[&[
            PART,
            field("thickness", number).needed(),
            field("outwards", flag),
            field("inside", text).about("names the new side as a region"),
        ]],
    ),
    Op::new("mesh.delete", "", &[&[PART, WHERE.needed()]]),
    Op::new(
        "mesh.merge",
        "Merges points closer than `distance`.",
        &[&[PART, WHERE, field("distance", number).needed()]],
    ),
    Op::new(
        "mesh.simplify",
        "",
        &[&[PART, field("triangles", integer), field("ratio", number)]],
    ),
    Op::new(
        "mesh.quads",
        "Joins triangles into quads.",
        &[&[PART, WHERE]],
    ),
    Op::new(
        "mesh.symmetrize",
        "Copies the kept side over the other.",
        &[&[PART, field("keep", || choice(["left", "right"])).needed()]],
    ),
    Op::new(
        "mesh.repair",
        "Removes broken faces and turns all outwards; with `where` it flips just those.",
        &[&[PART, WHERE]],
    ),
    Op::new(
        "mesh.shade",
        "Smooth, with hard edges above `angle`.",
        &[&[PART, field("angle", number).needed()]],
    ),
    Op::new(
        "mesh.region",
        "Names faces, to select, hide, paint or unwrap them later. Without `where` it forgets the region.",
        &[&[PART, REGION.needed(), WHERE, NAME]],
    ),
    Op::new("mesh.material", "", &[&[PART, MATERIAL, WHERE]]),
    Op::new(
        "mesh.detach",
        "Moves faces into another part, or copies them.",
        &[
            &[
                PART,
                WHERE.needed(),
                field("to", text).needed(),
                field("copy", flag),
            ],
            &ATTACH,
        ],
    ),
    Op::new(
        "mesh.join",
        "Takes other parts into this one.",
        &[&[PART, field("with", texts).needed()]],
    ),
    Op::new(
        "modifier.set",
        "Adds a modifier to a part or changes the values you give. The guide `shapes` lists the kinds.",
        &[&[
            PART,
            MODIFIER.needed(),
            field("does", object).about("{kind, …its values}"),
            NAME,
            field("enabled", flag),
            field("order", integer).about("0 runs first"),
        ]],
    ),
    Op::new("modifier.remove", "", &[&[PART, MODIFIER.needed()]]),
    Op::new(
        "modifier.apply",
        "Makes the result of the modifiers up to this one the edited mesh; of all without it.",
        &[&[PART, MODIFIER]],
    ),
    Op::new(
        "fit.clear",
        "Pushes a part out of everything worn below it, in every check pose.",
        &[&[
            PART,
            field("from", texts),
            field("gap", number).about("0.002"),
            field("reach", number).about("0.05"),
            field("poses", texts),
            field("hold", wanted),
        ]],
    ),
    Op::new(
        "fit.wrap",
        "Lays points onto other parts.",
        &[&[
            PART,
            field("onto", texts).needed(),
            WHERE,
            field("gap", number),
            field("strength", number),
        ]],
    ),
    Op::new(
        "fit.hide",
        "Hides what a part covers for sure, while it is worn.",
        &[&[
            PART,
            field("under", texts),
            field("reach", number).about("0.12"),
            field("rings", integer).about("faces left at the edges, 2"),
        ]],
    ),
    Op::new(
        "rig.bone",
        "Adds or moves a bone, on the skeleton or of a `part`.",
        &[&[
            field("bone", text).needed(),
            field("part", text),
            NAME,
            field("parent", text),
            field("at", triple),
            field("tail", triple),
            field("human", text).about("the VRM bone it is"),
        ]],
    ),
    Op::new(
        "rig.chain",
        "A swinging chain along a path, with the weights around it.",
        &[
            &[
                PART,
                NAME.needed(),
                field("root", text).needed(),
                field("path", places).needed(),
                field("bones", integer).needed(),
                WHERE,
                field("mirror", flag),
            ],
            &SWING,
        ],
    ),
    Op::new(
        "rig.hang",
        "Hangs a skirt, coat or cape on chains all around.",
        &[
            &[
                PART,
                NAME,
                field("root", text).about("hips"),
                field("chains", integer).about("8"),
                field("bones", integer).about("per chain, 3"),
                field("top", number).about("height it hangs from"),
                WHERE,
            ],
            &SWING,
        ],
    ),
    Op::new(
        "rig.bind",
        "",
        &[&[
            PART,
            field("to", text_or_texts)
                .needed()
                .about("`body`, a bone, or bones by distance"),
            WHERE,
        ]],
    ),
    Op::new(
        "rig.weight",
        "",
        &[&[
            PART,
            field("bone", text).needed(),
            WHERE.needed(),
            field("weight", number).needed(),
            field("radius", number),
        ]],
    ),
    Op::new(
        "rig.smooth",
        "Evens weights out.",
        &[&[
            PART,
            WHERE,
            field("times", integer).about("3"),
            field("strength", number).about("0.5"),
        ]],
    ),
    Op::new(
        "rig.swing",
        "Tunes how chains swing.",
        &[&[PART, field("swings", texts).about("all")], &SWING],
    ),
    Op::new(
        "rig.collider",
        "A ball, or a capsule to `to`, that swinging parts bounce off.",
        &[&[
            field("collider", text).needed(),
            field("bone", text).needed(),
            field("from", triple).needed(),
            field("to", triple),
            field("radius", number).needed(),
        ]],
    ),
    Op::new(
        "rig.remove",
        "",
        &[&[
            field("bone", text),
            field("swing", text),
            field("collider", text),
            field("pose", text),
            field("expression", text),
            field("morph", text),
        ]],
    ),
    Op::new(
        "pose.set",
        "Bones turned from rest by degrees [x, y, z] around the model's axes.",
        &[&[
            field("pose", text).needed(),
            NAME,
            field("bones", object),
            field("expressions", number_map),
            field("check", flag).about("true"),
        ]],
    ),
    Op::new("pose.standard", "Adds the usual check poses.", &[&[]]),
    Op::new(
        "expression.set",
        "",
        &[&[
            field("expression", text).needed(),
            NAME,
            field("morphs", number_map).about("owner/part#morph to 0–1"),
            field("preset", text).about("the VRM preset it is"),
            field("binary", flag),
        ]],
    ),
    Op::new(
        "part.set",
        "",
        &[&[
            PART,
            NAME,
            field("slot", part_slot),
            field("layer", integer),
            field("attach", text).about("a bone for a part without weights, or `none`"),
            field("requires", texts),
            field("hides", texts),
            field("morphs", number_map),
            field("floor_offset", number).about("how far soles lift the figure"),
            field("closed", flag).about("expects no holes"),
            field("openings", texts).about("regions around wanted holes"),
            field("crossings", || Schema::array(texts())).about("pairs of regions that may cross"),
            field("triangles", integer).about("the most allowed"),
            field("overlaps", objects).about(
                "{region, against, relation: inside|outside|touch|through|ignore, max_depth}",
            ),
        ]],
    ),
    Op::new(
        "part.copy",
        "",
        &[&[PART, field("to", text).needed(), field("mirror", flag)]],
    ),
    Op::new("part.rename", "", &[&[PART, field("to", text).needed()]]),
    Op::new("part.remove", "", &[&[PART]]),
    Op::new(
        "outfit.set",
        "",
        &[&[
            field("outfit", text).needed(),
            NAME,
            field("extends", text),
            field("wear", texts),
            field("remove", texts),
            field("optional", texts),
            field("replace", object),
            field("materials", object),
            field("morphs", number_map),
            field("default", flag),
        ]],
    ),
    Op::new("outfit.remove", "", &[&[field("outfit", text).needed()]]),
    Op::new(
        "model.set",
        "",
        &[&[NAME, field("authors", texts), field("license", text)]],
    ),
    Op::new(
        "material.set",
        "",
        &[&[
            MATERIAL,
            OWNER,
            NAME,
            field("style", || choice(["toon", "pbr"])),
            field("color", text),
            field("shade", text),
            field("emissive", text),
            field("alpha", || choice(["opaque", "mask", "blend"])),
            field("cutoff", number),
            field("double_sided", flag),
            field("metallic", number),
            field("roughness", number),
            field("toony", number),
            field("shift", number),
            field("outline", number).about("metres, 0.0008"),
            field("outline_color", text),
            field("rim", text),
            field("rim_power", number),
            field("matcap", || choice(["add", "multiply"])),
            field("textures", object)
                .about("slot to {image, uv, offset, scale, rotation, wrap, filter}, or null"),
        ]],
    ),
    Op::new("material.remove", "", &[&[MATERIAL, OWNER]]),
    Op::new(
        "image.add",
        "",
        &[&[
            field("image", text).needed(),
            OWNER,
            field("path", text),
            field("reference", text),
        ]],
    ),
    Op::new(
        "image.remove",
        "",
        &[&[field("image", text).needed(), OWNER]],
    ),
    Op::new(
        "uv.unwrap",
        "Lays a part out flat; it cuts by itself where it must.",
        &[&[
            PART,
            field("uv", text),
            field("angle", number).about("cuts sharper edges, 75"),
            field("charts", texts).about("regions that become pieces of their own"),
            field("margin", number),
            field("seams_only", flag),
        ]],
    ),
    Op::new(
        "uv.seam",
        "Marks seams along a `path` or a loop `around` a place; `clear` takes them away.",
        &[&[
            PART,
            field("path", places),
            field("around", triple),
            field("along", triple).about("which way the loop's edge runs"),
            WHERE,
            field("clear", flag),
        ]],
    ),
    Op::new(
        "paint.layer",
        "Adds or changes a layer of a material's picture. `content` and `mask` are {kind, …} as the painting guide lists.",
        &[&[
            MATERIAL.about("owner#material, or a body material"),
            field("layer", text).needed(),
            field("slot", texture_slot).about("base-color"),
            field("content", object),
            field("mask", object),
            field("blend", || {
                choice([
                    "normal",
                    "multiply",
                    "screen",
                    "overlay",
                    "add",
                    "subtract",
                    "darken",
                    "lighten",
                    "soft-light",
                ])
            }),
            field("opacity", number).about("0–1"),
            field("above", text),
            field("below", text),
            field("name", text).about("what the person sees"),
            field("hidden", flag),
        ]],
    ),
    Op::new(
        "paint.remove",
        "",
        &[&[MATERIAL, field("layer", text).needed()]],
    ),
    Op::new(
        "paint.set",
        "",
        &[&[
            MATERIAL,
            field("size", integer).about("texels, 1024; at most 4096"),
            field("uv", text),
        ]],
    ),
];
