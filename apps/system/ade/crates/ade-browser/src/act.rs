use std::sync::Arc;
use std::time::Duration;

use rikka_tool::Reply;
use rikka_types::Point;
use serde_json::{Value, json};

use crate::Told;
use crate::browser::Inner;
use crate::elements::Element;
use crate::keys;
use crate::look;
use crate::order::{After, MouseButton, Step, Target};
use crate::tab::Tab;

const DRAG_STEPS: u8 = 8;
const MOST_FRAMES: usize = 16;

const SELECT_ALL: &str = "function() {
    if (typeof this.select === 'function') { this.select(); return; }
    const range = document.createRange();
    range.selectNodeContents(this);
    const selection = getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
}";

const CHOOSE: &str = "function(wanted) {
    const options = [...(this.options || [])];
    const found = wanted.map(want => options.find(option => option.value === want || option.label.trim() === want));
    const missing = wanted.filter((_, at) => !found[at]);
    if (missing.length) return { missing, offered: options.map(option => option.label.trim()).slice(0, 60) };
    for (const option of options) option.selected = found.includes(option);
    this.dispatchEvent(new Event('input', { bubbles: true }));
    this.dispatchEvent(new Event('change', { bubbles: true }));
    return {};
}";

pub(crate) async fn act(
    browser: &Arc<Inner>,
    tab: &Arc<Tab>,
    steps: Vec<Step>,
    after: After,
) -> Told<Reply> {
    let stopped = perform(browser, tab, steps).await.err();
    let now = browser.tab(None).unwrap_or_else(|| Arc::clone(tab));
    let shown = match (&after, &stopped) {
        (After::Nothing, None) => Reply::new("done"),
        (After::Look(look), None) => look::look(&now, look).await?,
        _ => look::changes(&now).await.unwrap_or_else(Reply::new),
    };
    Ok(match stopped {
        Some(reason) => shown.prefaced(&format!("{reason}\n\n")).failed(),
        None => shown,
    })
}

pub(crate) async fn perform(browser: &Inner, tab: &Arc<Tab>, steps: Vec<Step>) -> Told<()> {
    let count = steps.len();
    for (index, step) in steps.into_iter().enumerate() {
        let settles = step.settles();
        browser.turns.rested().await;
        if let Err(reason) = perform_one(browser, tab, step).await {
            let left = match count - index - 1 {
                0 => String::new(),
                left => format!("; the {left} steps after it did not run"),
            };
            return Err(format!("step {} failed: {reason}{left}", index + 1));
        }
        if settles {
            tab.settle().await;
        }
    }
    Ok(())
}

impl Step {
    fn settles(&self) -> bool {
        !matches!(
            self,
            Step::Pause(_) | Step::WaitFor { .. } | Step::Type { submit: false, .. }
        )
    }
}

async fn perform_one(browser: &Inner, tab: &Arc<Tab>, step: Step) -> Told<()> {
    if let Step::Dialog { accept, text } = step {
        return tab.answer_dialog(accept, text, browser);
    }
    if tab.dialog(|_| ()).is_some() {
        return Err("the page waits for its dialog; answer it with a `dialog` step".to_owned());
    }
    match tab.unless_held(worked(tab, step)).await {
        Some(done) => done,
        None => Ok(()),
    }
}

async fn worked(tab: &Arc<Tab>, step: Step) -> Told<()> {
    match step {
        Step::Click {
            target,
            button,
            count,
            modifiers,
        } => {
            let at = aimed(tab, &target).await?;
            mouse(tab, "mouseMoved", at, None, modifiers, 0).await?;
            for click in 1..=count {
                mouse(tab, "mousePressed", at, Some(button), modifiers, click).await?;
                mouse(tab, "mouseReleased", at, Some(button), modifiers, click).await?;
            }
            Ok(())
        }
        Step::Hover(target) => {
            let at = aimed(tab, &target).await?;
            mouse(tab, "mouseMoved", at, None, 0, 0).await
        }
        Step::Drag { from, to } => drag(tab, &from, &to).await,
        Step::Type {
            target,
            text,
            keep,
            submit,
        } => {
            if let Some(target) = target {
                focus(tab, &target, keep).await?;
            }
            match text.is_empty() {
                true if !keep => key(tab, "Delete").await?,
                true => {}
                false => {
                    tab.call("Input.insertText", json!({ "text": text }))
                        .await?;
                }
            }
            match submit {
                true => key(tab, "Enter").await,
                false => Ok(()),
            }
        }
        Step::Key { chord, repeat } => {
            for _ in 0..repeat {
                key(tab, &chord).await?;
            }
            Ok(())
        }
        Step::Select { target, values } => {
            let element = tab.elements.lock().get(&target)?;
            let chosen = on_element(tab, &element, CHOOSE, json!([values])).await?;
            match chosen["missing"].as_array() {
                Some(missing) => Err(format!(
                    "{target} has no option {}; it offers {}",
                    Value::from(missing.clone()),
                    chosen["offered"]
                )),
                None => Ok(()),
            }
        }
        Step::Upload { target, paths } => {
            let element = tab.elements.lock().get(&target)?;
            tab.call_in(
                &element.session,
                "DOM.setFileInputFiles",
                json!({ "files": paths, "backendNodeId": element.node }),
            )
            .await
            .map(drop)
        }
        Step::Scroll { target, by } => {
            let at = match target {
                Some(target) => aimed(tab, &target).await?,
                None => middle(tab).await?,
            };
            tab.call(
                "Input.dispatchMouseEvent",
                json!({ "type": "mouseWheel", "x": at.x, "y": at.y, "deltaX": by.x, "deltaY": by.y }),
            )
            .await
            .map(drop)
        }
        Step::WaitFor { text, seconds } => shown(tab, &text, seconds).await,
        Step::Pause(seconds) => {
            tokio::time::sleep(Duration::from_secs_f32(seconds)).await;
            Ok(())
        }
        Step::Back => {
            tab.session.go_back();
            Ok(())
        }
        Step::Forward => {
            tab.session.go_forward();
            Ok(())
        }
        Step::Reload => {
            tab.session.reload();
            Ok(())
        }
        Step::Dialog { .. } => Ok(()),
    }
}

async fn mouse(
    tab: &Arc<Tab>,
    kind: &str,
    at: Point,
    button: Option<MouseButton>,
    modifiers: u8,
    count: u32,
) -> Told<()> {
    let (name, held) = match button {
        None => ("none", 0),
        Some(MouseButton::Left) => ("left", 1),
        Some(MouseButton::Right) => ("right", 2),
        Some(MouseButton::Middle) => ("middle", 4),
    };
    tab.call(
        "Input.dispatchMouseEvent",
        json!({
            "type": kind,
            "x": at.x,
            "y": at.y,
            "button": name,
            "buttons": held,
            "clickCount": count,
            "modifiers": modifiers,
        }),
    )
    .await
    .map(drop)
}

async fn drag(tab: &Arc<Tab>, from: &Target, to: &Target) -> Told<()> {
    let start = aimed(tab, from).await?;
    let button = Some(MouseButton::Left);
    let end = aimed(tab, to).await?;
    mouse(tab, "mouseMoved", start, None, 0, 0).await?;
    mouse(tab, "mousePressed", start, button, 0, 1).await?;
    for step in 1..=DRAG_STEPS {
        let share = f32::from(step) / f32::from(DRAG_STEPS);
        let at = Point::new(
            start.x + (end.x - start.x) * share,
            start.y + (end.y - start.y) * share,
        );
        mouse(tab, "mouseMoved", at, button, 0, 1).await?;
    }
    mouse(tab, "mouseReleased", end, button, 0, 1).await
}

async fn key(tab: &Arc<Tab>, chord: &str) -> Told<()> {
    let press = keys::press(chord)?;
    let event = |kind: &str| {
        let mut event = json!({
            "type": kind,
            "modifiers": press.modifiers,
            "key": press.key,
            "code": press.code,
            "windowsVirtualKeyCode": press.virtual_key,
        });
        if kind == "keyDown"
            && let Some(text) = &press.text
        {
            event["text"] = text.as_str().into();
        }
        event
    };
    let down = match press.text {
        Some(_) => "keyDown",
        None => "rawKeyDown",
    };
    tab.call("Input.dispatchKeyEvent", event(down)).await?;
    tab.call("Input.dispatchKeyEvent", event("keyUp"))
        .await
        .map(drop)
}

async fn focus(tab: &Arc<Tab>, target: &str, keep: bool) -> Told<()> {
    let element = tab.elements.lock().get(target)?;
    tab.call_in(
        &element.session,
        "DOM.focus",
        json!({ "backendNodeId": element.node }),
    )
    .await
    .map_err(|error| format!("{target} takes no text: {error}"))?;
    match keep {
        true => key(tab, "End").await,
        false => on_element(tab, &element, SELECT_ALL, json!([]))
            .await
            .map(drop),
    }
}

async fn on_element(
    tab: &Arc<Tab>,
    element: &Element,
    function: &str,
    arguments: Value,
) -> Told<Value> {
    let resolved = tab
        .call_in(
            &element.session,
            "DOM.resolveNode",
            json!({ "backendNodeId": element.node }),
        )
        .await?;
    let arguments: Vec<Value> = arguments
        .as_array()
        .into_iter()
        .flatten()
        .map(|argument| json!({ "value": argument }))
        .collect();
    let mut called = tab
        .call_in(
            &element.session,
            "Runtime.callFunctionOn",
            json!({
                "objectId": resolved["object"]["objectId"],
                "functionDeclaration": function,
                "arguments": arguments,
                "returnByValue": true,
            }),
        )
        .await?;
    match called["exceptionDetails"]["exception"]["description"].as_str() {
        Some(error) => Err(error.to_owned()),
        None => Ok(called["result"]["value"].take()),
    }
}

async fn aimed(tab: &Arc<Tab>, target: &Target) -> Told<Point> {
    let reference = match target {
        Target::Point(at) => {
            let scale = *tab.picture_scale.lock() as f32;
            return Ok(Point::new(at.x / scale, at.y / scale));
        }
        Target::Element(reference) => reference,
    };
    let element = tab.elements.lock().get(reference)?;
    let place = json!({ "backendNodeId": element.node });
    tab.call_in(
        &element.session,
        "DOM.scrollIntoViewIfNeeded",
        place.clone(),
    )
    .await
    .map_err(|error| format!("{reference} is gone or hidden; look again ({error})"))?;
    let mut at = centre(tab, &element)
        .await
        .map_err(|error| format!("{reference} has no place on the page ({error})"))?;
    let mut session = element.session;
    for _ in 0..MOST_FRAMES {
        let Some(owner) = tab.elements.lock().owner(&session) else {
            break;
        };
        let corner = corner(tab, &owner).await?;
        at = Point::new(at.x + corner.x, at.y + corner.y);
        session = owner.session;
    }
    Ok(at)
}

async fn centre(tab: &Arc<Tab>, element: &Element) -> Told<Point> {
    let quads = tab
        .call_in(
            &element.session,
            "DOM.getContentQuads",
            json!({ "backendNodeId": element.node }),
        )
        .await?;
    let quad: Vec<f32> = quads["quads"][0]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|side| side.as_f64().map(|side| side as f32))
        .collect();
    let [x1, y1, x2, y2, x3, y3, x4, y4] = quad[..] else {
        return Err("it is not drawn".to_owned());
    };
    Ok(Point::new(
        (x1 + x2 + x3 + x4) / 4.0,
        (y1 + y2 + y3 + y4) / 4.0,
    ))
}

async fn corner(tab: &Arc<Tab>, frame: &Element) -> Told<Point> {
    let model = tab
        .call_in(
            &frame.session,
            "DOM.getBoxModel",
            json!({ "backendNodeId": frame.node }),
        )
        .await?;
    let side = |at: usize| model["model"]["content"][at].as_f64().unwrap_or_default() as f32;
    Ok(Point::new(side(0), side(1)))
}

async fn middle(tab: &Tab) -> Told<Point> {
    let size = tab.read("[innerWidth / 2, innerHeight / 2]").await?;
    Ok(Point::new(
        size[0].as_f64().unwrap_or_default() as f32,
        size[1].as_f64().unwrap_or_default() as f32,
    ))
}

async fn shown(tab: &Tab, text: &str, seconds: f32) -> Told<()> {
    let wanted = Value::from(text);
    let waited = tab
        .read(&format!(
            "new Promise(done => {{
                const there = () => (document.body?.innerText ?? '').includes({wanted});
                if (there()) return done(true);
                const watching = new MutationObserver(() => {{ if (there()) {{ watching.disconnect(); done(true); }} }});
                watching.observe(document, {{ subtree: true, childList: true, characterData: true, attributes: true }});
                setTimeout(() => {{ watching.disconnect(); done(there()); }}, {});
            }})",
            seconds * 1000.0
        ))
        .await?;
    match waited == true {
        true => Ok(()),
        false => Err(format!("\"{text}\" did not show within {seconds} s")),
    }
}
