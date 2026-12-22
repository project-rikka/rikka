use rikka_assist_steps::{Field, Fields, Op, Parsed, kind, schema, steps, unknown};
use serde_json::{Value, json};

const LAYER: Field = Field::new("layer", kind::text_or_integer);

static OPS: [Op; 2] = [
    Op::new(
        "layer.new",
        "Adds a layer.",
        &[&[Field::new("name", kind::text).needed()], &[LAYER]],
    ),
    Op::new(
        "draw.fill",
        "Fills a layer.",
        &[&[LAYER, Field::new("opacity", kind::number).about("%")]],
    ),
];

fn read(fields: &mut Fields) -> Parsed<(String, Option<f32>)> {
    let named = fields.text("name")?.unwrap_or_default();
    fields.value("layer");
    Ok((named, fields.percent("opacity")?))
}

fn parsed(value: Value) -> Parsed<Vec<(String, Option<f32>)>> {
    steps(value, &OPS, read)
}

#[test]
fn every_op_is_one_closed_variant() {
    let declared = schema(&OPS).into_value();
    let variants = declared["items"]["anyOf"].as_array().expect("variants");
    assert_eq!(
        variants[0],
        json!({
            "type": "object",
            "description": "Adds a layer.",
            "properties": {
                "op": { "type": "string", "enum": ["layer.new"] },
                "name": { "type": "string" },
                "layer": { "type": ["string", "integer"] },
            },
            "required": ["op", "name"],
            "additionalProperties": false,
        })
    );
    assert_eq!(variants.len(), 2);
}

#[test]
fn steps_read_and_every_refusal_is_named_at_once() {
    assert_eq!(
        parsed(json!([
            { "op": "layer.new", "name": "Sky", "layer": null },
            { "op": "draw.fill", "opacity": 50 },
        ])),
        Ok(vec![("Sky".to_owned(), None), (String::new(), Some(0.5))])
    );

    let refused = parsed(json!([
        { "op": "layer.new" },
        { "op": "draw.fil" },
        { "op": "draw.fill", "colour": "#fff" },
        { "op": "draw.fill", "opacity": 120 },
        "fill",
    ]))
    .expect_err("nothing fits");
    let lines: Vec<&str> = refused.lines().collect();
    assert_eq!(lines.len(), 5, "{refused}");
    for (line, says) in lines.iter().zip([
        "step 1 (layer.new): `name` is missing",
        "step 2 (draw.fil): there is no op \"draw.fil\"; did you mean `draw.fill`",
        "`colour` is no field here; draw.fill takes `layer`, `opacity`",
        "`opacity`: 120 is outside 0 to 100 %",
        "step 5: a step is an object",
    ]) {
        assert!(line.contains(says), "{line}");
    }
    assert!(parsed(json!([])).is_err());
}

#[test]
fn unknown_names_offer_the_closest() {
    let known = ["gaussian_blur", "glow", "levels"];
    assert_eq!(
        unknown("effect", "blur", known),
        "there is no effect \"blur\"; did you mean `gaussian_blur`"
    );
    assert_eq!(
        unknown("effect", "zzzz", known),
        "there is no effect \"zzzz\"; use `gaussian_blur`, `glow`, `levels`"
    );
}
