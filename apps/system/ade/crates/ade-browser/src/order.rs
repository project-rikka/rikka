use std::path::PathBuf;
use std::time::Duration;

use rikka_assist_steps::kind::{choice, flag, integer, number, pair, text, texts};
use rikka_assist_steps::{Field, Fields, Op, Parsed, point, steps};
use rikka_tool::{Schema, Value};
use rikka_types::Point;

use crate::keys::{self, Press};

const DEFAULT_PATIENCE: u32 = 60;
const LONGEST_PATIENCE: u32 = 600;
const DEFAULT_WAIT: f32 = 10.0;
const LONGEST_WAIT: f32 = 60.0;
const MOST_CLICKS: u32 = 3;
const MOST_REPEATS: u32 = 100;

/// One call of a browser tool, read and checked.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Open {
        url: String,
        new_tab: bool,
    },
    Look {
        tab: Option<u64>,
        look: Look,
    },
    Act {
        tab: Option<u64>,
        steps: Vec<Step>,
        after: After,
    },
    Run {
        tab: Option<u64>,
        script: String,
        patience: Duration,
    },
    Tabs,
    Select(u64),
    Close(u64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    Elements { within: Option<String> },
    Text { from: usize },
    Picture { region: Option<[f32; 4]> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum After {
    Changes,
    Look(Look),
    Nothing,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Element(String),
    Point(Point),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Click {
        target: Target,
        button: MouseButton,
        count: u32,
        modifiers: u8,
    },
    Hover(Target),
    Drag {
        from: Target,
        to: Target,
    },
    Type {
        target: Option<String>,
        text: String,
        keep: bool,
        submit: bool,
    },
    Key {
        chord: String,
        repeat: u32,
    },
    Select {
        target: String,
        values: Vec<String>,
    },
    Upload {
        target: String,
        paths: Vec<PathBuf>,
    },
    Scroll {
        target: Option<Target>,
        by: Point,
    },
    WaitFor {
        text: String,
        seconds: f32,
    },
    Pause(f32),
    Dialog {
        accept: bool,
        text: Option<String>,
    },
    Back,
    Forward,
    Reload,
}

fn target() -> Schema {
    Schema::any_of([text(), pair()])
}

fn button() -> Schema {
    choice(BUTTONS.map(|(name, _)| name))
}

const BUTTONS: [(&str, MouseButton); 3] = [
    ("left", MouseButton::Left),
    ("middle", MouseButton::Middle),
    ("right", MouseButton::Right),
];

const LOOKS: [&str; 3] = ["elements", "text", "picture"];

pub(crate) const STEPS: &[Op] = &[
    Op::new(
        "click",
        "",
        &[&[
            Field::new("target", target).needed(),
            Field::new("button", button),
            Field::new("count", integer),
            Field::new("modifiers", text).about("such as ctrl+shift"),
        ]],
    ),
    Op::new("hover", "", &[&[Field::new("target", target).needed()]]),
    Op::new(
        "drag",
        "",
        &[&[
            Field::new("from", target).needed(),
            Field::new("to", target).needed(),
        ]],
    ),
    Op::new(
        "type",
        "replaces what `target` holds, or types at the caret without one",
        &[&[
            Field::new("text", text).needed(),
            Field::new("target", text),
            Field::new("keep", flag).about("add to what is there"),
            Field::new("submit", flag).about("press Enter after"),
        ]],
    ),
    Op::new(
        "key",
        "",
        &[&[
            Field::new("keys", text)
                .needed()
                .about("such as Enter or ctrl+a"),
            Field::new("repeat", integer),
        ]],
    ),
    Op::new(
        "select",
        "picks options of a select box by label or value",
        &[&[
            Field::new("target", text).needed(),
            Field::new("values", texts).needed(),
        ]],
    ),
    Op::new(
        "upload",
        "gives files to a file input",
        &[&[
            Field::new("target", text).needed(),
            Field::new("paths", texts).needed(),
        ]],
    ),
    Op::new(
        "scroll",
        "",
        &[&[
            Field::new("by", pair).needed().about("[right, down] in px"),
            Field::new("target", target).about("what to scroll; the page without one"),
        ]],
    ),
    Op::new(
        "wait",
        "until `text` shows, or only `seconds`",
        &[&[Field::new("text", text), Field::new("seconds", number)]],
    ),
    Op::new(
        "dialog",
        "answers the page's open dialog",
        &[&[
            Field::new("accept", flag).needed(),
            Field::new("text", text),
        ]],
    ),
    Op::new("back", "", &[]),
    Op::new("forward", "", &[]),
    Op::new("reload", "", &[]),
];

pub(crate) fn open(input: Value) -> Parsed<Order> {
    let mut fields = Fields::of(input, &["url", "new_tab"], "Open")?;
    let order = Order::Open {
        url: address(&fields.needed_text("url")?)?,
        new_tab: fields.flag("new_tab")?.unwrap_or(false),
    };
    fields.finish()?;
    Ok(order)
}

pub(crate) fn look_order(input: Value) -> Parsed<Order> {
    let mut fields = Fields::of(input, &["tab", "show", "within", "from", "region"], "Look")?;
    let order = Order::Look {
        tab: fields.whole("tab")?,
        look: look(&mut fields)?,
    };
    fields.finish()?;
    Ok(order)
}

fn look(fields: &mut Fields) -> Parsed<Look> {
    let show = fields.choice("show", &LOOKS.map(|name| (name, name)))?;
    Ok(match show.unwrap_or(LOOKS[0]) {
        "text" => Look::Text {
            from: fields
                .count("from")?
                .map_or(0, |from| usize::try_from(from).unwrap_or(usize::MAX)),
        },
        "picture" => Look::Picture {
            region: fields.read("region", region)?,
        },
        _ => Look::Elements {
            within: fields.name("within")?,
        },
    })
}

fn region(value: &Value) -> Parsed<[f32; 4]> {
    let read = value
        .as_array()
        .filter(|sides| sides.len() == 4)
        .and_then(|sides| {
            let mut region = [0.0; 4];
            for (side, value) in region.iter_mut().zip(sides) {
                *side = value.as_f64()? as f32;
            }
            Some(region)
        })
        .filter(|[_, _, width, height]| *width >= 1.0 && *height >= 1.0);
    read.ok_or_else(|| format!("{value} is no [x, y, width, height]"))
}

pub(crate) fn act(input: Value) -> Parsed<Order> {
    let mut fields = Fields::of(input, &["tab", "steps", "then"], "Act")?;
    let order = Order::Act {
        tab: fields.whole("tab")?,
        steps: read_steps(fields.needed_value("steps")?)?,
        after: match fields.choice("then", &AFTERS)?.unwrap_or("changes") {
            "elements" => After::Look(Look::Elements { within: None }),
            "text" => After::Look(Look::Text { from: 0 }),
            "picture" => After::Look(Look::Picture { region: None }),
            "nothing" => After::Nothing,
            _ => After::Changes,
        },
    };
    fields.finish()?;
    Ok(order)
}

pub(crate) const AFTERS: [(&str, &str); 5] = [
    ("changes", "changes"),
    ("elements", "elements"),
    ("text", "text"),
    ("picture", "picture"),
    ("nothing", "nothing"),
];

pub(crate) fn run(input: Value) -> Parsed<Order> {
    let mut fields = Fields::of(input, &["tab", "script", "seconds"], "Run")?;
    let order = Order::Run {
        tab: fields.whole("tab")?,
        script: fields.needed_text("script")?,
        patience: Duration::from_secs(u64::from(
            fields
                .count_in("seconds", 1..=LONGEST_PATIENCE)?
                .unwrap_or(DEFAULT_PATIENCE),
        )),
    };
    fields.finish()?;
    Ok(order)
}

pub(crate) fn tabs(input: Value) -> Parsed<Order> {
    let mut fields = Fields::of(input, &["select", "close"], "Tabs")?;
    let (select, close) = (fields.whole("select")?, fields.whole("close")?);
    fields.finish()?;
    match (select, close) {
        (None, None) => Ok(Order::Tabs),
        (Some(tab), None) => Ok(Order::Select(tab)),
        (None, Some(tab)) => Ok(Order::Close(tab)),
        (Some(_), Some(_)) => Err("give either `select` or `close`".to_owned()),
    }
}

pub(crate) fn read_look(input: Value) -> Parsed<Look> {
    match look_order(input)? {
        Order::Look { look, .. } => Ok(look),
        _ => Err("this looks at nothing".to_owned()),
    }
}

pub(crate) fn read_steps(value: Value) -> Parsed<Vec<Step>> {
    steps(value, STEPS, step)
}

fn step(fields: &mut Fields) -> Parsed<Step> {
    Ok(match fields.what() {
        "click" => Step::Click {
            target: fields.needed_read("target", aim)?,
            button: fields
                .choice("button", &BUTTONS)?
                .unwrap_or(MouseButton::Left),
            count: fields.count_in("count", 1..=MOST_CLICKS)?.unwrap_or(1),
            modifiers: fields
                .read("modifiers", |value| {
                    keys::modifiers(value.as_str().unwrap_or_default())
                })?
                .unwrap_or(0),
        },
        "hover" => Step::Hover(fields.needed_read("target", aim)?),
        "drag" => Step::Drag {
            from: fields.needed_read("from", aim)?,
            to: fields.needed_read("to", aim)?,
        },
        "type" => Step::Type {
            target: fields.name("target")?,
            text: fields.needed_text("text")?,
            keep: fields.flag("keep")?.unwrap_or(false),
            submit: fields.flag("submit")?.unwrap_or(false),
        },
        "key" => {
            let chord = fields.needed_text("keys")?;
            let _: Press = keys::press(&chord)?;
            Step::Key {
                chord,
                repeat: fields.count_in("repeat", 1..=MOST_REPEATS)?.unwrap_or(1),
            }
        }
        "select" => Step::Select {
            target: fields.needed_text("target")?,
            values: fields.need("values")?,
        },
        "upload" => Step::Upload {
            target: fields.needed_text("target")?,
            paths: fields
                .need::<Vec<String>>("paths")?
                .iter()
                .map(|path| existing(path))
                .collect::<Parsed<Vec<PathBuf>>>()?,
        },
        "scroll" => Step::Scroll {
            by: fields.needed_point("by")?,
            target: fields.read("target", aim)?,
        },
        "wait" => {
            let seconds = fields.number_in("seconds", 0.0..=LONGEST_WAIT, " s")?;
            match (fields.text("text")?, seconds) {
                (Some(text), seconds) => Step::WaitFor {
                    text,
                    seconds: seconds.unwrap_or(DEFAULT_WAIT),
                },
                (None, Some(seconds)) => Step::Pause(seconds),
                (None, None) => return Err("wait needs `text` or `seconds`".to_owned()),
            }
        }
        "dialog" => Step::Dialog {
            accept: fields.flag("accept")?.unwrap_or(false),
            text: fields.text("text")?,
        },
        "back" => Step::Back,
        "forward" => Step::Forward,
        "reload" => Step::Reload,
        other => return Err(format!("\"{other}\" cannot be done here")),
    })
}

fn aim(value: &Value) -> Parsed<Target> {
    match value.as_str() {
        Some(element) => Ok(Target::Element(element.trim().to_owned())),
        None => point(value).map(Target::Point),
    }
}

fn existing(path: &str) -> Parsed<PathBuf> {
    let path = rikka_assist_steps::absolute(path)?;
    match path.is_file() {
        true => Ok(path),
        false => Err(format!("{} is no file", path.display())),
    }
}

pub(crate) fn address(typed: &str) -> Parsed<String> {
    let typed = typed.trim();
    if typed.is_empty() || typed.contains(char::is_whitespace) {
        return Err(format!("\"{typed}\" is no address"));
    }
    let host = typed.split(['/', '?', '#']).next().unwrap_or_default();
    let name = host.split(':').next().unwrap_or_default();
    let local = name == "localhost" || name.starts_with("127.") || name.starts_with('[');
    let has_scheme = typed.contains("://")
        || ["about:", "data:", "blob:", "file:"]
            .iter()
            .any(|scheme| typed.starts_with(scheme));
    Ok(match (has_scheme, local, typed.starts_with('/')) {
        (true, ..) => typed.to_owned(),
        (false, _, true) => format!("file://{typed}"),
        (false, true, false) => format!("http://{typed}"),
        (false, false, false) => format!("https://{typed}"),
    })
}
