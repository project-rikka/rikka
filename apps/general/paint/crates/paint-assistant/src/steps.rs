use rikka_assist_steps::kind::{
    choice, flag, integer, number, object, pair, points, rect, text, text_or_integer,
};
use rikka_assist_steps::{Field, Op};
use rikka_tool::{Schema, json};

use crate::vocabulary::{
    ALIGNS, ANCHORS, BLENDS, CAPS, COMBINES, FILL_RULES, FITS, FLIPS, FLOODS, GRADIENTS, INTENTS,
    JOINS, RESAMPLINGS, SAMPLES, STACKINGS, TURNS, names,
};

const fn field(name: &'static str, schema: fn() -> Schema) -> Field {
    Field::new(name, schema)
}

fn named<T>(table: &[(&'static str, T)]) -> Schema {
    choice(names(table))
}

fn objects() -> Schema {
    Schema::array(text_or_integer())
}

fn colors() -> Schema {
    Schema::raw(json!({
        "type": "array", "items": { "type": "string" }, "minItems": 2, "maxItems": 2,
    }))
}

fn effects() -> Schema {
    choice(crate::effects::names())
}

fn mask() -> Schema {
    Schema::object()
        .optional("rect", rect())
        .optional("ellipse", rect())
        .optional("path", text())
        .optional("fill_rule", named(&FILL_RULES))
        .optional("feather", number())
        .optional("invert", flag())
        .closed()
}

const LAYER: Field = field("layer", text_or_integer);
const NAME: Field = field("name", text);
const RECT: Field = field("rect", rect);
const POINTS: Field = field("points", points);
const PATH: Field = field("d", text);
const FILL_RULE: Field = field("fill_rule", || named(&FILL_RULES));
const FROM: Field = field("from", pair);
const TO: Field = field("to", pair);
const AT: Field = field("at", pair);
const COLOR: Field = field("color", text);
const WIDTH: Field = field("width", number);
const FILL: Field = field("fill", text);
const STROKE: Field = field("stroke", text);
const ANGLE: Field = field("angle", number);
const RADIUS: Field = field("radius", number);
const LABEL: Field = field("as", text);
const ANTIALIAS: Field = field("antialias", flag);
const DEGREES: Field = field("degrees", number);
const RESAMPLING: Field = field("resampling", || named(&RESAMPLINGS));
const ANCHOR: Field = field("anchor", || named(&ANCHORS));
const COMBINE: Field = field("combine", || named(&COMBINES));
const OBJECTS: Field = field("objects", objects).needed();
const OFFSET: Field = field("offset", pair);
const BY: Field = field("by", number).needed();
const SIZES: [Field; 2] = [field("width", integer), field("height", integer)];

const BRUSH: [Field; 9] = [
    LAYER,
    POINTS,
    PATH,
    COLOR,
    field("size", number),
    field("hardness", number),
    field("opacity", number),
    field("flow", number),
    ANTIALIAS,
];
const FLOOD: [Field; 5] = [
    AT.needed(),
    field("tolerance", number),
    field("mode", || named(&FLOODS)),
    field("sample", || named(&SAMPLES)),
    ANTIALIAS,
];
const LETTERS: [Field; 7] = [
    field("font", text),
    field("weight", integer),
    field("italic", flag),
    field("align", || named(&ALIGNS)),
    field("wrap", integer),
    field("inside", rect),
    ANCHOR,
];

pub(crate) static STEPS: &[Op] = &[
    Op::new(
        "layer.new",
        "Adds an empty layer above `above`.",
        &[&[NAME.needed(), field("above", text_or_integer)]],
    ),
    Op::new(
        "layer.place",
        "Adds a picture file as a layer, fitted into `rect` (the canvas).",
        &[&[
            field("path", text).needed(),
            NAME,
            field("above", text_or_integer),
            RECT,
            field("fit", || named(&FITS)),
        ]],
    ),
    Op::new(
        "layer.transform",
        "Scales, turns, then moves a layer with its objects.",
        &[&[
            LAYER,
            field("move", pair),
            field("scale", || Schema::any_of([number(), pair()])).about("%, or [across, down]"),
            DEGREES,
            field("around", pair).about("center of its pixels"),
            RESAMPLING,
        ]],
    ),
    Op::new(
        "layer.set",
        "Changes how a layer shows.",
        &[&[
            LAYER,
            NAME,
            field("visible", flag),
            field("opacity", number),
            field("blend", || named(&BLENDS)),
        ]],
    ),
    Op::new(
        "layer.move",
        "Restacks a layer: one of the places, or `by` steps, up positive.",
        &[&[
            LAYER,
            field("above", text_or_integer),
            field("below", text_or_integer),
            field("into", text_or_integer),
            field("by", integer),
        ]],
    ),
    Op::new("layer.duplicate", "", &[&[LAYER, NAME]]),
    Op::new("layer.delete", "", &[&[LAYER]]),
    Op::new("layer.merge_down", "", &[&[LAYER]]),
    Op::new("layer.merge_visible", "", &[]),
    Op::new(
        "layer.flatten",
        "Merges everything into one Background.",
        &[],
    ),
    Op::new(
        "layer.from_background",
        "Makes the Background a layer that moves and holds transparency.",
        &[&[NAME]],
    ),
    Op::new(
        "draw.text",
        "Text object; its ink's `anchor` lands `at`, or sits `inside` a box.",
        &[
            &[
                LAYER,
                field("text", text).needed(),
                COLOR.needed(),
                field("size", number).needed(),
                AT,
                LABEL,
                ANTIALIAS,
            ],
            &LETTERS,
        ],
    ),
    Op::new(
        "draw.rectangle",
        "Rectangle object.",
        &[&[
            LAYER,
            RECT.needed(),
            FILL,
            STROKE,
            WIDTH,
            RADIUS,
            ANGLE,
            LABEL,
        ]],
    ),
    Op::new(
        "draw.ellipse",
        "Ellipse object.",
        &[&[LAYER, RECT.needed(), FILL, STROKE, WIDTH, ANGLE, LABEL]],
    ),
    Op::new(
        "draw.path",
        "Object from SVG path data.",
        &[&[
            LAYER,
            PATH.needed(),
            FILL,
            FILL_RULE,
            STROKE,
            WIDTH,
            field("join", || named(&JOINS)),
            field("cap", || named(&CAPS)),
            ANTIALIAS,
            LABEL,
        ]],
    ),
    Op::new(
        "draw.line",
        "Line object.",
        &[&[
            LAYER,
            FROM.needed(),
            TO.needed(),
            COLOR.needed(),
            WIDTH,
            LABEL,
        ]],
    ),
    Op::new(
        "draw.arrow",
        "Line object with its head at `to`.",
        &[&[
            LAYER,
            FROM.needed(),
            TO.needed(),
            COLOR.needed(),
            WIDTH,
            LABEL,
        ]],
    ),
    Op::new("draw.brush", "Paints along `points` or `d`.", &[&BRUSH]),
    Op::new(
        "draw.eraser",
        "Clears along `points` or `d`; `color` shows where a layer has no transparency.",
        &[&BRUSH],
    ),
    Op::new(
        "draw.pen",
        "",
        &[&[LAYER, POINTS.needed(), COLOR.needed(), WIDTH]],
    ),
    Op::new(
        "draw.highlighter",
        "",
        &[&[LAYER, POINTS.needed(), COLOR.needed(), WIDTH]],
    ),
    Op::new(
        "draw.gradient",
        "From `from` to `to`: `colors`, or `fade` of the layer's opacity in %.",
        &[&[
            LAYER,
            field("shape", || named(&GRADIENTS)),
            FROM.needed(),
            TO.needed(),
            field("colors", colors),
            field("fade", pair),
        ]],
    ),
    Op::new(
        "draw.bucket",
        "Fills the color region `at` a pixel.",
        &[&[LAYER, COLOR.needed()], &FLOOD],
    ),
    Op::new(
        "draw.fill",
        "Fills the selection or the whole layer.",
        &[&[LAYER, COLOR.needed()]],
    ),
    Op::new(
        "draw.erase",
        "Clears the selection or the whole layer.",
        &[&[LAYER, COLOR]],
    ),
    Op::new(
        "object.set",
        "Changes only the given fields of one object.",
        &[
            &[
                field("object", text_or_integer).needed(),
                RECT,
                FILL,
                STROKE,
                WIDTH,
                RADIUS,
                ANGLE,
                FROM,
                TO,
                COLOR,
                field("text", text),
                field("size", number),
                AT,
                ANTIALIAS,
            ],
            &LETTERS,
        ],
    ),
    Op::new("object.move", "", &[&[OBJECTS, OFFSET.needed()]]),
    Op::new(
        "object.rotate",
        "",
        &[&[
            OBJECTS,
            DEGREES.needed(),
            field("around", pair).about("their center"),
        ]],
    ),
    Op::new("object.duplicate", "", &[&[OBJECTS, OFFSET, LABEL]]),
    Op::new(
        "object.stack",
        "",
        &[&[OBJECTS, field("to", || named(&STACKINGS)).needed()]],
    ),
    Op::new("object.delete", "", &[&[OBJECTS]]),
    Op::new(
        "object.rasterize",
        "Presses every object of a layer into its pixels.",
        &[&[LAYER]],
    ),
    Op::new(
        "select.rectangle",
        "",
        &[&[RECT.needed(), COMBINE, ANTIALIAS]],
    ),
    Op::new(
        "select.ellipse",
        "",
        &[&[RECT.needed(), COMBINE, ANTIALIAS]],
    ),
    Op::new(
        "select.polygon",
        "",
        &[&[POINTS.needed(), COMBINE, ANTIALIAS]],
    ),
    Op::new(
        "select.path",
        "",
        &[&[PATH.needed(), FILL_RULE, COMBINE, ANTIALIAS]],
    ),
    Op::new(
        "select.wand",
        "The color region `at` a pixel.",
        &[&FLOOD, &[COMBINE]],
    ),
    Op::new("select.layer", "A layer's pixels.", &[&[LAYER, COMBINE]]),
    Op::new("select.all", "", &[]),
    Op::new("select.none", "", &[]),
    Op::new("select.invert", "", &[]),
    Op::new("select.expand", "", &[&[BY]]),
    Op::new("select.contract", "", &[&[BY]]),
    Op::new("select.feather", "", &[&[BY]]),
    Op::new("select.border", "", &[&[BY]]),
    Op::new("select.smooth", "", &[&[BY]]),
    Op::new("select.move", "", &[&[OFFSET.needed()]]),
    Op::new(
        "adjust",
        "Applies an effect with its `params` inside `mask`, else the selection.",
        &[&[
            LAYER,
            field("effect", effects).needed(),
            field("params", object),
            field("mask", mask),
        ]],
    ),
    Op::new("canvas.crop", "To `rect`, or to the selection.", &[&[RECT]]),
    Op::new(
        "canvas.resize",
        "Scales the picture; one side alone keeps proportions.",
        &[&SIZES, &[RESAMPLING]],
    ),
    Op::new(
        "canvas.extend",
        "Changes the canvas around the picture.",
        &[&SIZES, &[ANCHOR, FILL]],
    ),
    Op::new(
        "canvas.rotate",
        "",
        &[&[DEGREES.needed(), RESAMPLING, FILL]],
    ),
    Op::new(
        "canvas.turn",
        "",
        &[&[field("direction", || named(&TURNS)).needed()]],
    ),
    Op::new(
        "canvas.flip",
        "",
        &[&[field("axis", || named(&FLIPS)).needed()]],
    ),
    Op::new(
        "canvas.convert",
        "Converts to a color profile, by name or .icc path.",
        &[&[
            field("profile", text).needed(),
            field("intent", || named(&INTENTS)),
        ]],
    ),
];
