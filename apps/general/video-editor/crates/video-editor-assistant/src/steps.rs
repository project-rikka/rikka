use rikka_assist_steps::kind::{
    choice, flag, integer, integers, number, object, pair, text, text_or_integer,
};
use rikka_assist_steps::{Field, Op};
use rikka_tool::{Schema, json};

use crate::vocabulary::{
    ALIGNMENTS, ALIGNS, ATTRIBUTES, DIRECTIONS, EDGES, FADE_SHAPES, KEY_FITS, MARKER_COLORS,
    PLACINGS, SHAPES, STREAMS, TRANSITIONS,
};

const fn field(name: &'static str, schema: fn() -> Schema) -> Field {
    Field::new(name, schema)
}

fn clips() -> Schema {
    Schema::array(text_or_integer())
}

fn excerpts() -> Schema {
    Schema::array(
        Schema::object()
            .param("media", text().describe("path or id"))
            .optional("from", text_or_integer())
            .optional("to", text_or_integer())
            .optional("streams", choice(STREAMS.names()))
            .optional("as", text())
            .closed(),
    )
}

fn spans() -> Schema {
    Schema::array(
        Schema::object()
            .param("from", text_or_integer())
            .param("to", text_or_integer())
            .closed(),
    )
}

fn lines() -> Schema {
    Schema::array(
        Schema::object()
            .param("text", text())
            .param("from", text_or_integer())
            .param("to", text_or_integer())
            .closed(),
    )
}

fn stroke() -> Schema {
    Schema::object()
        .param("color", text())
        .param("width", number())
        .closed()
}

fn stroke_or_none() -> Schema {
    Schema::any_of([stroke(), choice(["none"])])
}

fn outlines() -> Schema {
    Schema::array(stroke())
}

fn shadow() -> Schema {
    Schema::any_of([
        Schema::object()
            .param("color", text())
            .optional("offset", pair())
            .optional("blur", number())
            .closed(),
        choice(["none"]),
    ])
}

fn band() -> Schema {
    Schema::any_of([
        Schema::object()
            .param("color", text())
            .optional("padding", number())
            .optional("radius", number())
            .closed(),
        choice(["none"]),
    ])
}

fn keys() -> Schema {
    Schema::array(
        Schema::object()
            .param("at", text_or_integer())
            .optional(
                "value",
                Schema::raw(json!({
                    "anyOf": [
                        { "type": "number" },
                        { "type": "array", "items": { "type": "number" } },
                        { "type": "string" },
                    ],
                })),
            )
            .optional("ease", text())
            .closed(),
    )
}

fn effects() -> Schema {
    choice(rikka_assist_effects::names())
}

const LABEL: Field = field("as", text);
const CLIP: Field = field("clip", text_or_integer).needed();
const CLIPS: Field = field("clips", clips).needed();
const ALONE: Field = field("alone", flag);
const AT: Field = field("at", text_or_integer);
const BY: Field = field("by", text_or_integer);
const TO: Field = field("to", text_or_integer);
const EDGE: Field = field("edge", || choice(EDGES.names())).needed();
const LENGTH: Field = field("length", text_or_integer);
const LAYER: Field = field("layer", integer);
const NAME: Field = field("name", text);
const COLOR: Field = field("color", text);
const WIDTH: Field = field("width", number);
const EASE: Field = field("ease", text);
const DIRECTION: Field = field("direction", || choice(DIRECTIONS.names()));
const PARAMS: Field = field("params", object);
const SLOT: Field = field("slot", integer).needed();
const PROPERTY: Field = field("property", text).needed();

const TIMING: [Field; 5] = [AT, LENGTH, field("until", text_or_integer), LAYER, LABEL];
const PLACE: [Field; 10] = [
    field("position", pair),
    field("anchor", pair),
    field("zoom", number),
    field("aspect", number),
    field("rotation", number),
    field("opacity", number),
    field("three_d", flag),
    field("depth", number),
    field("tilt_x", number),
    field("tilt_y", number),
];
const LETTERS: [Field; 12] = [
    field("font", text),
    field("size", number),
    field("weight", integer),
    field("italic", flag),
    COLOR,
    field("align", || choice(ALIGNS.names())),
    field("wrap", integer),
    field("letter_spacing", number),
    field("line_spacing", number),
    field("outlines", outlines),
    field("shadow", shadow),
    field("band", band),
];
const SHAPE: [Field; 7] = [
    WIDTH,
    field("height", number),
    field("corner", number),
    field("sides", integer),
    field("points", integer),
    field("fill", text),
    field("stroke", stroke_or_none),
];
const SHAPE_KIND: Field = field("shape", || choice(SHAPES.names()));
const AREA: [Field; 3] = [
    field("area", || {
        choice(std::iter::once("whole").chain(SHAPES.names()))
    }),
    field("feather", number),
    field("invert", flag),
];
const FILMING: [Field; 6] = [
    field("interest", pair),
    field("dolly", number),
    field("roll", number),
    field("pan", number),
    field("tilt", number),
    field("angle", number),
];
const MARKER: [Field; 5] = [
    AT,
    LENGTH,
    NAME,
    field("note", text),
    field("color", || choice(MARKER_COLORS.names())),
];

pub(crate) static STEPS: &[Op] = &[
    Op::new(
        "clip.lay",
        "Lays excerpts of media end to end from `at` (end) on `layer` (0).",
        &[&[
            field("excerpts", excerpts).needed(),
            AT,
            LAYER,
            field("placing", || choice(PLACINGS.names())),
        ]],
    ),
    Op::new(
        "clip.move",
        "Shifts clips in time and by `layers`, positive up.",
        &[&[CLIPS, BY, TO, field("layers", integer), ALONE]],
    ),
    Op::new(
        "clip.copy",
        "Copies clips with everything on them, the first starting `at`.",
        &[&[CLIPS, AT.needed(), field("layers", integer), LABEL]],
    ),
    Op::new(
        "clip.trim",
        "Moves an edge; `ripple` shifts everything after it.",
        &[&[CLIPS, EDGE, BY, TO, field("ripple", flag), ALONE]],
    ),
    Op::new(
        "clip.roll",
        "Moves the cut at an edge, trimming both neighbors.",
        &[&[CLIPS, EDGE, BY, TO, ALONE]],
    ),
    Op::new(
        "clip.slip",
        "Shows other source frames in the same place.",
        &[&[CLIPS, BY.needed(), ALONE]],
    ),
    Op::new(
        "clip.slide",
        "Moves clips between neighbors, which trim to fit.",
        &[&[CLIPS, BY.needed(), ALONE]],
    ),
    Op::new(
        "clip.split",
        "Cuts `clips` (every unlocked one there) `at` (playhead).",
        &[&[field("clips", clips), AT, ALONE]],
    ),
    Op::new(
        "clip.delete",
        "`ripple` closes the gap where every layer is clear.",
        &[&[CLIPS, field("ripple", flag), ALONE]],
    ),
    Op::new(
        "clip.speed",
        "`percent` 10–400; the clip changes length to cover the same source.",
        &[&[CLIPS, field("percent", number).needed(), ALONE]],
    ),
    Op::new(
        "clip.detach",
        "Separates sound onto a linked clip below.",
        &[&[CLIPS]],
    ),
    Op::new("clip.link", "", &[&[CLIPS]]),
    Op::new("clip.unlink", "", &[&[CLIPS]]),
    Op::new(
        "clip.paste",
        "Gives `clips` the `attributes` (all that fit) of `from`.",
        &[&[
            CLIPS,
            field("from", text_or_integer).needed(),
            field("attributes", || Schema::array(choice(ATTRIBUTES.names()))),
            field("keys", || choice(KEY_FITS.names())),
        ]],
    ),
    Op::new(
        "media.replace",
        "Points every clip of `media` at another file.",
        &[&[field("media", text).needed(), field("with", text).needed()]],
    ),
    Op::new(
        "timeline.extract",
        "Removes spans across every unlocked layer and closes them.",
        &[&[field("spans", spans).needed()]],
    ),
    Op::new(
        "timeline.format",
        "Frame size and rate; everything keeps its time and scales along.",
        &[&[
            field("width", integer),
            field("height", integer),
            field("fps", number),
        ]],
    ),
    Op::new(
        "timeline.layer",
        "",
        &[&[LAYER.needed(), field("shown", flag), field("locked", flag)]],
    ),
    Op::new("timeline.mark_in", "", &[&[AT]]),
    Op::new("timeline.mark_out", "Out ends just before `at`.", &[&[AT]]),
    Op::new("timeline.clear_marks", "", &[]),
    Op::new(
        "item.text",
        "",
        &[&[field("text", text).needed()], &TIMING, &LETTERS, &PLACE],
    ),
    Op::new("item.shape", "", &[&[SHAPE_KIND], &TIMING, &SHAPE, &PLACE]),
    Op::new(
        "item.line",
        "",
        &[
            &[
                field("from", pair).needed(),
                field("to", pair).needed(),
                COLOR,
                WIDTH,
                field("arrow", flag),
            ],
            &TIMING,
        ],
    ),
    Op::new(
        "item.range",
        "An effect over every layer below, inside `area` (whole).",
        &[
            &[
                field("effect", effects),
                PARAMS,
                WIDTH,
                field("height", number),
                field("corner", number),
            ],
            &AREA,
            &TIMING,
            &PLACE,
        ],
    ),
    Op::new(
        "item.camera",
        "A 2.5D camera that films every layer below.",
        &[&TIMING, &FILMING, &[field("zoom", number)]],
    ),
    Op::new(
        "item.captions",
        "Text items on one layer, from `lines` or an .srt or .vtt `file`.",
        &[
            &[field("lines", lines), field("file", text), LAYER],
            &LETTERS,
            &PLACE,
        ],
    ),
    Op::new(
        "item.set",
        "Changes only the given fields; each kind of clip takes its own.",
        &[
            &[
                CLIPS,
                field("text", text),
                SHAPE_KIND,
                field("radius", number).about("rounded footage"),
                field("flip_horizontal", flag),
                field("flip_vertical", flag),
            ],
            &PLACE,
            &LETTERS,
            &SHAPE,
            &AREA,
            &FILMING,
        ],
    ),
    Op::new(
        "effect.add",
        "",
        &[&[CLIPS, field("effect", effects).needed(), PARAMS]],
    ),
    Op::new(
        "effect.set",
        "Changes only the given `params`.",
        &[&[CLIP, SLOT, PARAMS.needed()]],
    ),
    Op::new(
        "effect.move",
        "",
        &[&[CLIP, SLOT, field("to", integer).needed()]],
    ),
    Op::new(
        "effect.enable",
        "",
        &[&[CLIP, SLOT, field("on", flag).needed()]],
    ),
    Op::new("effect.remove", "", &[&[CLIP, SLOT]]),
    Op::new("effect.clear", "", &[&[CLIPS]]),
    Op::new(
        "animate.key",
        "Keys a property; `ease` shapes the change leaving the key.",
        &[&[CLIP, PROPERTY, field("keys", keys).needed()]],
    ),
    Op::new(
        "animate.unkey",
        "Removes the key `at` a time, or every key.",
        &[&[CLIP, PROPERTY, AT]],
    ),
    Op::new(
        "animate.tween",
        "A simple motion between first and last frame.",
        &[&[CLIPS, field("on", flag), EASE, field("reverse", flag)]],
    ),
    Op::new(
        "animate.preset",
        "`kind` as the clip's `way`; `none` removes it.",
        &[&[
            CLIPS,
            field("way", || choice(["in", "out", "loop"])).needed(),
            field("kind", text).needed(),
            LENGTH,
            EASE,
            field("strength", number),
            DIRECTION,
            field("letters", || Schema::any_of([flag(), number()])),
        ]],
    ),
    Op::new(
        "transition.set",
        "At the cut on the `edge` of each clip, or fading a lone edge.",
        &[&[
            CLIPS,
            EDGE,
            field("kind", || choice(TRANSITIONS.names())).needed(),
            LENGTH,
            field("align", || choice(ALIGNMENTS.names())),
            DIRECTION,
            EASE,
            field("amount", number),
            field("softness", number),
            field("blur", number),
            field("size", number),
            field("shutter", number),
            field("tint", text),
            field("sound", flag).about("cross-fade the sound too, on"),
        ]],
    ),
    Op::new("transition.remove", "", &[&[CLIPS, EDGE]]),
    Op::new(
        "sound.level",
        "",
        &[&[
            CLIPS,
            field("volume", number),
            field("pan", number),
            field("mute", flag),
            field("fade_in", text_or_integer),
            field("fade_out", text_or_integer),
            field("shape", || choice(FADE_SHAPES.names())),
            ALONE,
        ]],
    ),
    Op::new(
        "sound.normalize",
        "Sets each clip to `lufs` (-14).",
        &[&[CLIPS, field("lufs", number)]],
    ),
    Op::new(
        "sound.duck",
        "Keys `clips` down `by` dB (-12) while others sound.",
        &[&[
            CLIPS,
            field("under", clips),
            field("under_layers", integers),
            field("by", number),
            field("ramp", text_or_integer),
        ]],
    ),
    Op::new(
        "marker.add",
        "On the timeline, or on `clip` where it follows the source.",
        &[&[field("clip", text_or_integer)], &MARKER],
    ),
    Op::new(
        "marker.set",
        "",
        &[
            &[
                field("clip", text_or_integer),
                field("marker", integer).needed(),
            ],
            &MARKER,
        ],
    ),
    Op::new(
        "marker.remove",
        "",
        &[&[
            field("clip", text_or_integer),
            field("marker", integer).needed(),
        ]],
    ),
    Op::new("marker.clear", "", &[&[field("clip", text_or_integer)]]),
];
